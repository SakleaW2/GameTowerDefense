"""
Generate ALL 18 AAA-detailed modular 3D towers (6 kinds x 3 themes) in Blender 5.3.0:
  Themes: scifi, fantasy, military
  Kinds:  rapid, slow, splash, tesla, sniper, venom

Upgraded v2 pipeline:
  - Dramatic 3-point + cool-fill + crisp-rim lighting + dynamic per-tower colored accent point lights
  - AgX Medium High Contrast color management, 320x320 @ 24 TAA samples
  - Multi-tiered masonry/sandbag/armor pedestals with real individual stone courses, sandbag berms,
    bolted corner buttresses, recessed vents, and machined bearing rings
  - Intricate multi-part rotating turrets with barrels, cooling jackets, coils, claws, radar trusses,
    missile pods, glowing cores, hoses, optics, and dynamic point-light spill

Outputs:
  1. z:/Game/assets/models/tower_{theme}_{kind}.glb   (clean Base + Turret hierarchy)
  2. Scratch 32-angle RGBA 320x320 renders:
     <artifact_dir>/scratch/tower_frames_v2/{theme}_{kind}/frame_00..31.png

CLI flags:
  --only scifi_rapid,fantasy_splash,military_splash   Render only specified theme_kind pairs
  --frames 32                                         Number of rotation frames (default 32)
  --theme scifi                                       Render all 6 kinds for one theme
"""

import bpy
import bmesh
import math
import os
import sys
from mathutils import Vector, Euler, Matrix

MODELS_DIR = r"z:\Game\assets\models"
FRAMES_ROOT = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\tower_frames_v2"
)

THEMES = ["scifi", "fantasy", "military"]
KINDS = ["rapid", "slow", "splash", "tesla", "sniper", "venom"]


# ======================== MATERIALS & SHADERS ========================

def set_in(node, name, value):
    if name in node.inputs:
        node.inputs[name].default_value = value


def mat_stone(name, col_a, col_b, r_min=0.58, r_max=0.88, bump_s=0.30, noise_scale=8.0):
    mat = bpy.data.materials.new(name)
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    set_in(bsdf, "Metallic", 0.04)
    set_in(bsdf, "Specular IOR Level", 0.38)

    tc = nt.nodes.new("ShaderNodeTexCoord")
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = noise_scale
    noise.inputs["Detail"].default_value = 9.0
    noise.inputs["Roughness"].default_value = 0.68

    vor = nt.nodes.new("ShaderNodeTexVoronoi")
    vor.feature = "DISTANCE_TO_EDGE"
    vor.inputs["Scale"].default_value = noise_scale * 0.65

    mix_col = nt.nodes.new("ShaderNodeMix")
    mix_col.data_type = "RGBA"
    mix_col.inputs["A"].default_value = col_a
    mix_col.inputs["B"].default_value = col_b

    ao = nt.nodes.new("ShaderNodeAmbientOcclusion")
    ao.samples = 8
    ao.inputs["Distance"].default_value = 0.38

    ao_mix = nt.nodes.new("ShaderNodeMix")
    ao_mix.data_type = "RGBA"
    ao_mix.blend_type = "MULTIPLY"
    ao_mix.inputs["Factor"].default_value = 0.80

    ramp = nt.nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position = 0.25
    ramp.color_ramp.elements[0].color = (r_min, r_min, r_min, 1.0)
    ramp.color_ramp.elements[1].position = 0.78
    ramp.color_ramp.elements[1].color = (r_max, r_max, r_max, 1.0)

    mb = nt.nodes.new("ShaderNodeMath")
    mb.operation = "MULTIPLY_ADD"
    mb.inputs[1].default_value = 0.65

    bump = nt.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = bump_s
    bump.inputs["Distance"].default_value = 0.025

    nt.links.new(tc.outputs["Object"], noise.inputs["Vector"])
    nt.links.new(tc.outputs["Object"], vor.inputs["Vector"])
    nt.links.new(noise.outputs["Fac"], mix_col.inputs["Factor"])
    nt.links.new(mix_col.outputs["Result"], ao_mix.inputs["A"])
    nt.links.new(ao.outputs["AO"], ao_mix.inputs["B"])
    nt.links.new(ao_mix.outputs["Result"], bsdf.inputs["Base Color"])
    nt.links.new(noise.outputs["Fac"], ramp.inputs["Fac"])
    nt.links.new(ramp.outputs["Color"], bsdf.inputs["Roughness"])
    nt.links.new(noise.outputs["Fac"], mb.inputs[0])
    nt.links.new(vor.outputs["Distance"], mb.inputs[2])
    nt.links.new(mb.outputs["Value"], bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    return mat


def mat_metal(name, col, metallic=0.88, r_min=0.18, r_max=0.38, bump_s=0.028, coat=0.16):
    mat = bpy.data.materials.new(name)
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    set_in(bsdf, "Metallic", metallic)
    set_in(bsdf, "Specular IOR Level", 0.62)
    set_in(bsdf, "Coat Weight", coat)
    set_in(bsdf, "Coat Roughness", 0.16)

    tc = nt.nodes.new("ShaderNodeTexCoord")
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 18.0
    noise.inputs["Detail"].default_value = 6.0
    noise.inputs["Roughness"].default_value = 0.60

    ao = nt.nodes.new("ShaderNodeAmbientOcclusion")
    ao.samples = 8
    ao.inputs["Distance"].default_value = 0.30

    ao_mix = nt.nodes.new("ShaderNodeMix")
    ao_mix.data_type = "RGBA"
    ao_mix.blend_type = "MULTIPLY"
    ao_mix.inputs["Factor"].default_value = 0.78
    ao_mix.inputs["A"].default_value = col

    ramp = nt.nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position = 0.22
    ramp.color_ramp.elements[0].color = (r_min, r_min, r_min, 1.0)
    ramp.color_ramp.elements[1].position = 0.76
    ramp.color_ramp.elements[1].color = (r_max, r_max, r_max, 1.0)

    bump = nt.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = bump_s
    bump.inputs["Distance"].default_value = 0.014

    nt.links.new(tc.outputs["Object"], noise.inputs["Vector"])
    nt.links.new(ao.outputs["AO"], ao_mix.inputs["B"])
    nt.links.new(ao_mix.outputs["Result"], bsdf.inputs["Base Color"])
    nt.links.new(noise.outputs["Fac"], ramp.inputs["Fac"])
    nt.links.new(ramp.outputs["Color"], bsdf.inputs["Roughness"])
    nt.links.new(noise.outputs["Fac"], bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    return mat


def mat_flat(name, col, metallic=0.78, rough=0.42, coat=0.08):
    mat = bpy.data.materials.new(name)
    bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    set_in(bsdf, "Base Color", col)
    set_in(bsdf, "Metallic", metallic)
    set_in(bsdf, "Roughness", rough)
    set_in(bsdf, "Coat Weight", coat)
    return mat


def mat_glow(name, rgb, strength=3.2):
    mat = bpy.data.materials.new(name)
    bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    r, g, b = rgb
    set_in(bsdf, "Base Color", (r * 0.75, g * 0.75, b * 0.75, 1.0))
    set_in(bsdf, "Roughness", 0.10)
    set_in(bsdf, "Emission Color", (r, g, b, 1.0))
    set_in(bsdf, "Emission Strength", strength)
    return mat


GLOW_LIGHT_RGB = {
    "glow_cyan": (0.04, 0.78, 1.0),
    "glow_indigo": (0.34, 0.42, 1.0),
    "glow_ice": (0.14, 0.76, 1.0),
    "glow_orange": (1.0, 0.36, 0.04),
    "glow_fire": (1.0, 0.24, 0.03),
    "glow_arc": (0.06, 0.88, 1.0),
    "glow_magenta": (1.0, 0.10, 0.62),
    "glow_green": (0.12, 0.96, 0.34),
    "glow_lime": (0.46, 1.0, 0.08),
    "glow_gold": (1.0, 0.68, 0.08),
}


def build_palette():
    return {
        # Sci-Fi
        "sf_stone": mat_stone("SF_Stone", (0.055, 0.070, 0.095, 1.0), (0.115, 0.142, 0.180, 1.0), 0.56, 0.84, 0.22),
        "sf_dark": mat_metal("SF_Dark", (0.095, 0.135, 0.200, 1.0), 0.88, 0.22, 0.38, 0.025, 0.22),
        "sf_mid": mat_metal("SF_Mid", (0.18, 0.24, 0.33, 1.0), 0.88, 0.20, 0.34, 0.022, 0.20),
        "sf_light": mat_metal("SF_Light", (0.44, 0.52, 0.62, 1.0), 0.92, 0.16, 0.30, 0.018, 0.25),
        "sf_gun": mat_flat("SF_Gun", (0.055, 0.070, 0.095, 1.0), 0.84, 0.38, 0.12),
        "sf_copper": mat_metal("SF_Copper", (0.76, 0.38, 0.16, 1.0), 0.94, 0.16, 0.30, 0.02, 0.22),
        "sf_hazard": mat_flat("SF_Hazard", (0.85, 0.62, 0.06, 1.0), 0.25, 0.36, 0.10),
        # Fantasy
        "fn_stone": mat_stone("FN_Stone", (0.15, 0.138, 0.122, 1.0), (0.28, 0.260, 0.225, 1.0), 0.62, 0.90, 0.34, 7.5),
        "fn_stone_hi": mat_stone("FN_StoneHi", (0.22, 0.205, 0.180, 1.0), (0.36, 0.335, 0.295, 1.0), 0.58, 0.86, 0.28, 9.0),
        "fn_darkstone": mat_stone("FN_DarkStone", (0.075, 0.082, 0.102, 1.0), (0.155, 0.165, 0.190, 1.0), 0.58, 0.86, 0.32, 8.0),
        "fn_moss": mat_stone("FN_Moss", (0.08, 0.14, 0.06, 1.0), (0.15, 0.22, 0.09, 1.0), 0.72, 0.94, 0.36, 12.0),
        "fn_wood": mat_stone("FN_Wood", (0.16, 0.082, 0.036, 1.0), (0.29, 0.155, 0.072, 1.0), 0.52, 0.78, 0.18, 12.0),
        "fn_iron": mat_metal("FN_Iron", (0.12, 0.13, 0.15, 1.0), 0.86, 0.28, 0.48, 0.045, 0.12),
        "fn_gold": mat_metal("FN_Gold", (0.82, 0.58, 0.18, 1.0), 0.94, 0.15, 0.28, 0.018, 0.28),
        "fn_crimson": mat_flat("FN_Crimson", (0.52, 0.07, 0.06, 1.0), 0.18, 0.45, 0.06),
        # Military
        "ml_concrete": mat_stone("ML_Concrete", (0.15, 0.155, 0.145, 1.0), (0.25, 0.255, 0.240, 1.0), 0.64, 0.92, 0.30, 9.5),
        "ml_sandbag": mat_stone("ML_Sandbag", (0.30, 0.25, 0.17, 1.0), (0.44, 0.37, 0.25, 1.0), 0.76, 0.95, 0.26, 14.0),
        "ml_olive": mat_metal("ML_Olive", (0.15, 0.21, 0.12, 1.0), 0.52, 0.30, 0.50, 0.030, 0.16),
        "ml_olive_hi": mat_metal("ML_OliveHi", (0.23, 0.30, 0.18, 1.0), 0.48, 0.32, 0.50, 0.028, 0.14),
        "ml_tan": mat_metal("ML_Tan", (0.40, 0.35, 0.23, 1.0), 0.48, 0.34, 0.52, 0.028, 0.12),
        "ml_steel": mat_metal("ML_Steel", (0.20, 0.23, 0.26, 1.0), 0.88, 0.20, 0.38, 0.025, 0.20),
        "ml_dark": mat_flat("ML_Dark", (0.065, 0.072, 0.078, 1.0), 0.80, 0.40, 0.10),
        "ml_red": mat_flat("ML_Red", (0.78, 0.12, 0.08, 1.0), 0.30, 0.32, 0.18),
        "ml_yellow": mat_flat("ML_Yellow", (0.88, 0.66, 0.08, 1.0), 0.28, 0.34, 0.12),
        # Glows (vibrant under AgX Medium High Contrast + selective post-bloom)
        "glow_cyan": mat_glow("Glow_Cyan", (0.0, 0.72, 1.0), 2.5),
        "glow_indigo": mat_glow("Glow_Indigo", (0.28, 0.34, 1.0), 2.6),
        "glow_ice": mat_glow("Glow_Ice", (0.06, 0.68, 1.0), 2.5),
        "glow_orange": mat_glow("Glow_Orange", (1.0, 0.28, 0.01), 2.6),
        "glow_fire": mat_glow("Glow_Fire", (1.0, 0.14, 0.01), 2.7),
        "glow_arc": mat_glow("Glow_Arc", (0.02, 0.86, 1.0), 2.6),
        "glow_magenta": mat_glow("Glow_Magenta", (1.0, 0.06, 0.52), 2.6),
        "glow_green": mat_glow("Glow_Green", (0.06, 0.94, 0.26), 2.5),
        "glow_lime": mat_glow("Glow_Lime", (0.38, 1.0, 0.04), 2.4),
        "glow_gold": mat_glow("Glow_Gold", (1.0, 0.62, 0.02), 2.5),
    }


# ======================== GEOMETRY PRIMITIVES ========================

def make_empty(name, parent=None, loc=(0.0, 0.0, 0.0), rot=(0.0, 0.0, 0.0)):
    obj = bpy.data.objects.new(name, None)
    bpy.context.scene.collection.objects.link(obj)
    obj.location = loc
    obj.rotation_euler = Euler(rot, "XYZ")
    if parent:
        obj.parent = parent
    return obj


def add_point_light(name, parent, loc, rgb, energy=32.0, radius=0.22):
    ld = bpy.data.lights.new(name=name, type="POINT")
    ld.color = rgb
    ld.energy = energy
    ld.shadow_soft_size = radius
    lo = bpy.data.objects.new(name=name, object_data=ld)
    bpy.context.scene.collection.objects.link(lo)
    lo.location = loc
    lo.parent = parent
    return lo


def add_mesh(bm, name, mat, parent, loc=(0.0, 0.0, 0.0), rot=(0.0, 0.0, 0.0), bevel_w=0.015, segs=2):
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name + "_M")
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj.location = loc
    obj.rotation_euler = Euler(rot, "XYZ")
    obj.data.materials.append(mat)
    if parent:
        obj.parent = parent
    if bevel_w > 0.0:
        mod = obj.modifiers.new("Bevel", "BEVEL")
        mod.width = bevel_w
        mod.segments = segs
        mod.limit_method = "ANGLE"
        mod.angle_limit = math.radians(28.0)
        mod.use_clamp_overlap = True
    return obj


def bm_frustum(n, r0, r1, z0, z1, angle_off=0.0):
    bm = bmesh.new()
    b_v = [bm.verts.new((r0 * math.cos(2 * math.pi * i / n + angle_off),
                         r0 * math.sin(2 * math.pi * i / n + angle_off), z0)) for i in range(n)]
    t_v = [bm.verts.new((r1 * math.cos(2 * math.pi * i / n + angle_off),
                         r1 * math.sin(2 * math.pi * i / n + angle_off), z1)) for i in range(n)]
    bm.faces.new(list(reversed(b_v)))
    bm.faces.new(t_v)
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new([b_v[i], b_v[j], t_v[j], t_v[i]])
    return bm


def bm_ring_z(r_out, r_in, z0, z1, n=28, angle_off=0.0):
    bm = bmesh.new()
    ob, ot, ib, it = [], [], [], []
    for i in range(n):
        a = 2 * math.pi * i / n + angle_off
        ca, sa = math.cos(a), math.sin(a)
        ob.append(bm.verts.new((r_out * ca, r_out * sa, z0)))
        ot.append(bm.verts.new((r_out * ca, r_out * sa, z1)))
        ib.append(bm.verts.new((r_in * ca, r_in * sa, z0)))
        it.append(bm.verts.new((r_in * ca, r_in * sa, z1)))
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new([ob[i], ob[j], ot[j], ot[i]])
        bm.faces.new([ib[j], ib[i], it[i], it[j]])
        bm.faces.new([ot[i], ot[j], it[j], it[i]])
        bm.faces.new([ob[j], ob[i], ib[i], ib[j]])
    return bm


def bm_box(sx, sy, sz, taper=1.0):
    bm = bmesh.new()
    hx, hy, hz = sx * 0.5, sy * 0.5, sz * 0.5
    thx, thy = hx * taper, hy * taper
    v = [
        bm.verts.new((-hx, -hy, -hz)), bm.verts.new((hx, -hy, -hz)),
        bm.verts.new((hx, hy, -hz)), bm.verts.new((-hx, hy, -hz)),
        bm.verts.new((-thx, -thy, hz)), bm.verts.new((thx, -thy, hz)),
        bm.verts.new((thx, thy, hz)), bm.verts.new((-thx, thy, hz)),
    ]
    for f in [(3, 2, 1, 0), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]:
        bm.faces.new([v[k] for k in f])
    return bm


def bm_cyl_x(r0, r1, x0, x1, n=18):
    bm = bmesh.new()
    v0 = [bm.verts.new((x0, r0 * math.cos(2 * math.pi * i / n), r0 * math.sin(2 * math.pi * i / n))) for i in range(n)]
    v1 = [bm.verts.new((x1, r1 * math.cos(2 * math.pi * i / n), r1 * math.sin(2 * math.pi * i / n))) for i in range(n)]
    bm.faces.new(list(reversed(v0)))
    bm.faces.new(v1)
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new([v0[i], v0[j], v1[j], v1[i]])
    return bm


def bm_sphere(r, subdiv=3, sx=1.0, sy=1.0, sz=1.0):
    bm = bmesh.new()
    bmesh.ops.create_icosphere(bm, subdivisions=subdiv, radius=r)
    for v in bm.verts:
        v.co.x *= sx
        v.co.y *= sy
        v.co.z *= sz
    return bm


def bm_crystal(rx, ry, z_bot, z_top, n=6):
    bm = bmesh.new()
    vb = bm.verts.new((0, 0, -z_bot))
    vt = bm.verts.new((0, 0, z_top))
    ring = [bm.verts.new((rx * math.cos(2 * math.pi * i / n), ry * math.sin(2 * math.pi * i / n), 0.0)) for i in range(n)]
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new([vb, ring[j], ring[i]])
        bm.faces.new([vt, ring[i], ring[j]])
    return bm


def bm_sloped_hull(scale_x=1.0, scale_y=1.0, scale_z=1.0):
    bm = bmesh.new()
    pts = [
        (-0.52, -0.44, 0.00), (0.38, -0.44, 0.00), (0.58, -0.26, 0.00), (0.58, 0.26, 0.00),
        (0.38, 0.44, 0.00), (-0.52, 0.44, 0.00), (-0.64, 0.24, 0.00), (-0.64, -0.24, 0.00),
        (-0.42, -0.34, 0.52), (0.28, -0.34, 0.52), (0.44, -0.20, 0.47), (0.44, 0.20, 0.47),
        (0.28, 0.34, 0.52), (-0.42, 0.34, 0.52), (-0.52, 0.18, 0.50), (-0.52, -0.18, 0.50),
    ]
    v = [bm.verts.new((x * scale_x, y * scale_y, z * scale_z)) for (x, y, z) in pts]
    bm.faces.new(list(reversed(v[:8])))
    bm.faces.new(v[8:])
    for i in range(8):
        j = (i + 1) % 8
        bm.faces.new([v[i], v[j], v[8 + j], v[8 + i]])
    return bm


def bm_parabolic_dish(r_max=0.58, depth=0.22, n_rad=24, n_rings=6):
    bm = bmesh.new()
    thick = 0.045
    front_c = bm.verts.new((0.0, 0.0, 0.0))
    back_c = bm.verts.new((-thick, 0.0, 0.0))
    f_rings, b_rings = [], []
    for k in range(1, n_rings + 1):
        t = k / n_rings
        r = r_max * t
        x = depth * (t * t)
        fr, br = [], []
        for i in range(n_rad):
            a = 2 * math.pi * i / n_rad
            y, z = r * math.cos(a), r * math.sin(a)
            fr.append(bm.verts.new((x, y, z)))
            br.append(bm.verts.new((x - thick, y, z)))
        f_rings.append(fr)
        b_rings.append(br)
    for i in range(n_rad):
        j = (i + 1) % n_rad
        bm.faces.new([front_c, f_rings[0][i], f_rings[0][j]])
        bm.faces.new([back_c, b_rings[0][j], b_rings[0][i]])
    for k in range(n_rings - 1):
        for i in range(n_rad):
            j = (i + 1) % n_rad
            bm.faces.new([f_rings[k][i], f_rings[k + 1][i], f_rings[k + 1][j], f_rings[k][j]])
            bm.faces.new([b_rings[k][j], b_rings[k + 1][j], b_rings[k + 1][i], b_rings[k][i]])
    for i in range(n_rad):
        j = (i + 1) % n_rad
        bm.faces.new([f_rings[-1][i], b_rings[-1][i], b_rings[-1][j], f_rings[-1][j]])
    return bm


def bm_lightning_bolt(p0, p1, jitter=0.07, segs=5, r=0.022):
    """Create a jagged glowing energy arc polyline mesh between two 3D points."""
    bm = bmesh.new()
    v0, v1 = Vector(p0), Vector(p1)
    pts = [v0]
    for i in range(1, segs):
        t = i / segs
        p = v0.lerp(v1, t)
        sgn = 1.0 if (i % 2 == 1) else -1.0
        p.y += sgn * jitter
        p.z += (0.5 - abs(t - 0.5)) * jitter * 1.4
        pts.append(p)
    pts.append(v1)
    for i in range(len(pts) - 1):
        a, b = pts[i], pts[i + 1]
        d = b - a
        length = d.length
        if length < 1e-4:
            continue
        mid = (a + b) * 0.5
        q = d.normalized().to_track_quat("Z", "Y")
        mat = Matrix.Translation(mid) @ q.to_matrix().to_4x4()
        bmesh.ops.create_cone(
            bm, cap_ends=True, cap_tris=False, segments=6,
            radius1=r, radius2=r * 0.85, depth=length + r * 0.6, matrix=mat
        )
    return bm


# ======================== AAA THEME PEDESTALS ========================

def add_scifi_pedestal(base, P, glow_key, height=0.92, stairs=True):
    """Multi-tiered sci-fi armored fortress pedestal with foundation glow seam,
    corner knee-buttresses, recessed vents, bolts, and machined bearing gear ring."""
    off = math.pi / 8.0
    # Lower armored skirt + glowing recessed foundation seam + upper armored plinth
    add_mesh(bm_frustum(8, 1.18, 1.12, 0.0, 0.13, off), "B_Skirt", P["sf_gun"], base, bevel_w=0.014)
    add_mesh(bm_ring_z(1.10, 1.00, 0.12, 0.175, 8, off), "B_GlowSeam", P[glow_key], base, bevel_w=0.004)
    add_mesh(bm_frustum(8, 1.08, 1.02, 0.17, 0.24, off), "B_Plinth", P["sf_mid"], base, bevel_w=0.012)
    add_mesh(bm_frustum(8, 0.96, 0.78, 0.23, height - 0.08, off), "B_Hull", P["sf_stone"], base, bevel_w=0.016)
    add_mesh(bm_frustum(8, 0.83, 0.77, height - 0.10, height, off), "B_TopDeck", P["sf_dark"], base, bevel_w=0.014)

    # Machined rotating bearing collar + 16 mechanical gear teeth
    add_mesh(bm_ring_z(0.71, 0.55, height - 0.01, height + 0.095, 28), "B_Collar", P["sf_light"], base, bevel_w=0.009)
    add_mesh(bm_ring_z(0.57, 0.48, height - 0.01, height + 0.06, 24), "B_InnerRing", P["sf_gun"], base, bevel_w=0.005)
    add_mesh(bm_frustum(24, 0.50, 0.50, height - 0.02, height + 0.03), "B_DeckPlate", P["sf_dark"], base, bevel_w=0.004)
    for g in range(16):
        ga = g * (2.0 * math.pi / 16.0)
        add_mesh(
            bm_box(0.06, 0.055, 0.05), f"B_Gear{g}", P["sf_gun"], base,
            loc=(math.cos(ga) * 0.72, math.sin(ga) * 0.72, height + 0.03),
            rot=(0, 0, ga), bevel_w=0.004,
        )

    # 8 armored corner knee buttresses with foot anchor pads & top rivet bolts
    for i in range(8):
        ang = i * math.pi / 4.0 + off
        c, s = math.cos(ang), math.sin(ang)
        add_mesh(
            bm_box(0.18, 0.16, height - 0.14, taper=0.72), f"B_Buttress{i}", P["sf_dark"], base,
            loc=(c * 0.93, s * 0.93, 0.16 + (height - 0.14) * 0.45),
            rot=(0, -0.22, ang), bevel_w=0.012,
        )
        add_mesh(
            bm_box(0.24, 0.22, 0.10, taper=0.84), f"B_FootPad{i}", P["sf_light"], base,
            loc=(c * 1.07, s * 1.07, 0.06), rot=(0, 0, ang), bevel_w=0.008,
        )
        add_mesh(
            bm_frustum(6, 0.035, 0.035, 0.0, 0.035), f"B_Bolt{i}", P["sf_light"], base,
            loc=(c * 0.80, s * 0.80, height - 0.01), bevel_w=0.004,
        )

    # 8 recessed glowing energy conduits on each face
    for i in range(8):
        ang = i * math.pi / 4.0
        c, s = math.cos(ang), math.sin(ang)
        add_mesh(
            bm_box(0.11, 0.20, height * 0.44), f"B_Frame{i}", P["sf_gun"], base,
            loc=(c * 0.83, s * 0.83, 0.20 + height * 0.30),
            rot=(0, -0.18, ang), bevel_w=0.008,
        )
        add_mesh(
            bm_box(0.08, 0.085, height * 0.36), f"B_Glow{i}", P[glow_key], base,
            loc=(c * 0.875, s * 0.875, 0.20 + height * 0.30),
            rot=(0, -0.18, ang), bevel_w=0.004,
        )

    if stairs:
        for k in range(3):
            add_mesh(
                bm_box(0.14, 0.44 - k * 0.05, 0.065), f"B_Step{k}", P["sf_light"], base,
                loc=(1.15 - k * 0.075, 0.0, 0.035 + k * 0.065), bevel_w=0.006,
            )

    # Subtle base ambient accent light
    add_point_light("L_BaseGlow", base, (0.0, 0.0, height + 0.08), GLOW_LIGHT_RGB[glow_key], energy=12.0, radius=0.35)
    return height + 0.08


def add_fantasy_pedestal(base, P, glow_key, tall=True, stone_key="fn_stone", moss=False):
    """Medieval castle stone bastion with dressed ashlar stone courses, carved corner pilasters,
    iron wall-hoop with rivets, arched glowing rune niches, and individual beveled battlements."""
    h = 0.96 if tall else 0.82
    off = math.pi / 8.0
    # Heavy chamfered plinth foundation + optional mossy base ledges
    add_mesh(bm_frustum(8, 1.18, 1.08, 0.0, 0.16, off), "B_Plinth", P["fn_darkstone"], base, bevel_w=0.020)
    if moss:
        for i in range(4):
            a = i * math.pi / 2.0 + 0.35
            add_mesh(bm_sphere(0.16, 2, 1.4, 0.9, 0.45), f"B_Moss{i}", P["fn_moss"], base,
                     loc=(math.cos(a) * 1.06, math.sin(a) * 1.06, 0.07), rot=(0, 0, a), bevel_w=0.0)

    # Core tapered keep tower
    add_mesh(bm_frustum(8, 0.98, 0.84, 0.14, h - 0.08, off), "B_KeepCore", P[stone_key], base, bevel_w=0.018)

    # 2 staggered courses of individual chamfered ashlar stone blocks wrapping the wall
    block_mat_alt = P["fn_stone_hi"] if stone_key == "fn_stone" else P["fn_stone"]
    for course_i, (cz, cr, ang_shift) in enumerate([(0.28, 0.93, 0.0), (0.50, 0.88, math.pi / 8.0)]):
        for b in range(8):
            ang = b * math.pi / 4.0 + ang_shift
            bm_mat = block_mat_alt if (b + course_i) % 2 == 0 else P[stone_key]
            add_mesh(
                bm_box(0.14, 0.48, 0.18, taper=0.92), f"B_Ashlar_{course_i}_{b}", bm_mat, base,
                loc=(math.cos(ang) * cr, math.sin(ang) * cr, cz),
                rot=(0, -0.10, ang), bevel_w=0.016,
            )

    # 8 carved stone corner pilasters + iron strapping band with rivets
    for i in range(8):
        ang = i * math.pi / 4.0 + off
        add_mesh(
            bm_box(0.16, 0.17, h - 0.14, taper=0.82), f"B_Pilaster{i}", P["fn_darkstone"], base,
            loc=(math.cos(ang) * 0.96, math.sin(ang) * 0.96, 0.12 + (h - 0.14) * 0.48),
            rot=(0, -0.12, ang), bevel_w=0.014,
        )
    add_mesh(bm_ring_z(0.91, 0.84, h * 0.62, h * 0.68, 16), "B_IronBand", P["fn_iron"], base, bevel_w=0.008)
    for i in range(8):
        ang = i * math.pi / 4.0 + off
        add_mesh(bm_sphere(0.036, 1), f"B_Rivet{i}", P["fn_gold"], base,
                 loc=(math.cos(ang) * 0.915, math.sin(ang) * 0.915, h * 0.65), bevel_w=0.0)

    # Overhanging machicolation cornice + wooden/iron parapet deck
    add_mesh(bm_frustum(12, 0.84, 0.95, h - 0.14, h, 0.0), "B_Cornice", P["fn_darkstone"], base, bevel_w=0.016)
    add_mesh(bm_frustum(16, 0.80, 0.80, h - 0.02, h + 0.04), "B_Deck", P["fn_wood"], base, bevel_w=0.008)
    add_mesh(bm_ring_z(0.76, 0.66, h, h + 0.07, 16), "B_DeckRim", P["fn_iron"], base, bevel_w=0.006)

    # 12 individual beveled stone battlements (merlons) with cap ledges
    for i in range(12):
        ang = i * (2.0 * math.pi / 12.0)
        add_mesh(
            bm_box(0.18, 0.24, 0.19, taper=0.90), f"B_Merlon{i}", P[stone_key], base,
            loc=(math.cos(ang) * 0.86, math.sin(ang) * 0.86, h + 0.085),
            rot=(0, 0, ang), bevel_w=0.014,
        )
        add_mesh(
            bm_box(0.21, 0.27, 0.04), f"B_MerlonCap{i}", P["fn_darkstone"], base,
            loc=(math.cos(ang) * 0.86, math.sin(ang) * 0.86, h + 0.185),
            rot=(0, 0, ang), bevel_w=0.006,
        )

    # 4 Gothic glowing rune windows framed by dark stone arches
    for i in range(4):
        ang = i * math.pi / 2.0
        c, s = math.cos(ang), math.sin(ang)
        add_mesh(
            bm_box(0.12, 0.24, 0.42), f"B_RuneArch{i}", P["fn_darkstone"], base,
            loc=(c * 0.92, s * 0.92, h * 0.46), rot=(0, -0.08, ang), bevel_w=0.010,
        )
        add_mesh(
            bm_box(0.08, 0.10, 0.30), f"B_RuneGlow{i}", P[glow_key], base,
            loc=(c * 0.965, s * 0.965, h * 0.46), rot=(0, -0.08, ang), bevel_w=0.004,
        )

    add_point_light("L_BaseGlow", base, (0.0, 0.0, h + 0.14), GLOW_LIGHT_RGB[glow_key], energy=12.0, radius=0.35)
    return h + 0.04


def add_military_pedestal(base, P, accent_key="ml_yellow", low=False, sandbags=True, glow_key=None):
    """Fortified concrete bunker pillbox with sculpted sandbag berm, bolted steel corner plates,
    recessed blast door, hazard chevron badges, and heavy riveted tank turret bearing ring."""
    h = 0.72 if low else 0.84
    off = math.pi / 8.0
    # Heavy concrete slab foundation
    add_mesh(bm_frustum(8, 1.18, 1.12, 0.0, 0.12, off), "B_Slab", P["ml_dark"], base, bevel_w=0.014)
    add_mesh(bm_frustum(8, 1.06, 0.86, 0.11, h - 0.04, off), "B_Bunker", P["ml_concrete"], base, bevel_w=0.018)
    add_mesh(bm_frustum(8, 0.89, 0.82, h - 0.06, h + 0.02, off), "B_Cap", P["ml_steel"], base, bevel_w=0.012)

    # Ring of sculpted sandbags tucked around lower perimeter (2 staggered tiers!)
    if sandbags:
        for i in range(12):
            ang = i * (2.0 * math.pi / 12.0)
            if abs(ang) < 0.35:
                continue  # leave blast door clear
            add_mesh(
                bm_sphere(0.12, 2, 0.85, 1.65, 0.62), f"B_BagLo{i}", P["ml_sandbag"], base,
                loc=(math.cos(ang) * 1.09, math.sin(ang) * 1.09, 0.15),
                rot=(0, 0, ang), bevel_w=0.0,
            )
            if i % 2 == 0:
                add_mesh(
                    bm_sphere(0.11, 2, 0.85, 1.55, 0.58), f"B_BagHi{i}", P["ml_sandbag"], base,
                    loc=(math.cos(ang + 0.14) * 1.04, math.sin(ang + 0.14) * 1.04, 0.26),
                    rot=(0, 0, ang + 0.14), bevel_w=0.0,
                )

    # 8 bolted steel corner armor brackets + rivets
    for i in range(8):
        ang = i * math.pi / 4.0 + off
        c, s = math.cos(ang), math.sin(ang)
        add_mesh(
            bm_box(0.15, 0.18, h - 0.16, taper=0.78), f"B_Plate{i}", P["ml_olive"], base,
            loc=(c * 0.96, s * 0.96, 0.14 + (h - 0.16) * 0.46),
            rot=(0, -0.22, ang), bevel_w=0.010,
        )
        add_mesh(
            bm_box(0.17, 0.10, 0.07), f"B_Accent{i}", P[accent_key], base,
            loc=(c * 0.99, s * 0.99, h * 0.52), rot=(0, -0.22, ang), bevel_w=0.004,
        )

    # Recessed front steel blast door with frame & handle
    add_mesh(bm_box(0.10, 0.36, 0.44), "B_DoorFrame", P["ml_dark"], base, loc=(0.94, 0.0, 0.34), rot=(0, -0.20, 0), bevel_w=0.008)
    add_mesh(bm_box(0.08, 0.26, 0.34), "B_DoorPanel", P["ml_steel"], base, loc=(0.97, 0.0, 0.34), rot=(0, -0.20, 0), bevel_w=0.006)
    add_mesh(bm_box(0.05, 0.22, 0.05), "B_DoorStripe", P[accent_key], base, loc=(1.00, 0.0, 0.46), rot=(0, -0.20, 0), bevel_w=0.003)

    # Heavy riveted steel tank turret ring on top
    add_mesh(bm_ring_z(0.75, 0.56, h, h + 0.11, 28), "B_TurretRing", P["ml_steel"], base, bevel_w=0.009)
    add_mesh(bm_frustum(24, 0.58, 0.58, h, h + 0.05), "B_Deck", P["ml_dark"], base, bevel_w=0.004)
    for r_i in range(12):
        ra = r_i * (2.0 * math.pi / 12.0)
        add_mesh(bm_sphere(0.026, 1), f"B_RingBolt{r_i}", P["ml_tan"], base,
                 loc=(math.cos(ra) * 0.69, math.sin(ra) * 0.69, h + 0.115), bevel_w=0.0)

    if glow_key:
        add_point_light("L_BaseGlow", base, (0.0, 0.0, h + 0.16), GLOW_LIGHT_RGB[glow_key], energy=12.0, radius=0.35)
    return h + 0.08


# ======================== SCI-FI TOWERS (6) ========================

def build_scifi_rapid(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_scifi_pedestal(base, P, "glow_cyan", 0.94, True)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Multi-layered armored turret housing + side armor cheeks + rear dual capacitor cells
    add_mesh(bm_sloped_hull(1.06, 1.06, 1.02), "T_Hull", P["sf_dark"], turret, bevel_w=0.016)
    add_mesh(bm_box(0.62, 0.58, 0.11, taper=0.84), "T_RoofCap", P["sf_light"], turret, loc=(-0.08, 0, 0.54), bevel_w=0.010)
    add_mesh(bm_box(0.32, 0.38, 0.06), "T_RoofGlow", P["glow_cyan"], turret, loc=(-0.08, 0, 0.605), bevel_w=0.003)

    for sy in (-0.49, 0.49):
        add_mesh(bm_box(0.76, 0.14, 0.34, taper=0.84), f"T_Cheek_{int(sy*10)}", P["sf_mid"], turret, loc=(-0.04, sy, 0.26), bevel_w=0.010)
        add_mesh(bm_box(0.46, 0.04, 0.06), f"T_CheekGlow_{int(sy*10)}", P["glow_cyan"], turret, loc=(0.0, sy * 1.12, 0.28), bevel_w=0.003)

    # Rear capacitor pack with twin glowing vertical charge cells + twin comms antennas
    add_mesh(bm_box(0.38, 0.66, 0.38, taper=0.90), "T_Reactor", P["sf_gun"], turret, loc=(-0.66, 0, 0.25), bevel_w=0.012)
    for sy in (-0.20, 0.20):
        add_mesh(bm_frustum(12, 0.095, 0.095, 0.08, 0.44), f"T_Cell_{int(sy*10)}", P["glow_cyan"], turret, loc=(-0.74, sy, 0.0), bevel_w=0.004)
        add_mesh(bm_frustum(12, 0.115, 0.115, 0.42, 0.49), f"T_CellCap_{int(sy*10)}", P["sf_light"], turret, loc=(-0.74, sy, 0.0), bevel_w=0.005)
    add_mesh(bm_frustum(8, 0.020, 0.008, 0.48, 0.94), "T_Ant1", P["sf_light"], turret, loc=(-0.56, -0.30, 0.0), bevel_w=0.002)
    add_mesh(bm_frustum(8, 0.016, 0.007, 0.48, 0.80), "T_Ant2", P["sf_light"], turret, loc=(-0.56, -0.20, 0.0), bevel_w=0.002)

    # Dorsal targeting sensor pod
    add_mesh(bm_box(0.32, 0.24, 0.16), "T_OpticsPod", P["sf_dark"], turret, loc=(0.24, 0.0, 0.58), bevel_w=0.008)
    add_mesh(bm_cyl_x(0.055, 0.055, 0.36, 0.42, 14), "T_OpticsLens", P["glow_cyan"], turret, loc=(0, 0, 0.58), bevel_w=0.002)

    # Twin pulse laser barrels with slotted cooling jackets, glowing energy rails & muzzle brakes
    for sy in (-0.20, 0.20):
        add_mesh(bm_cyl_x(0.125, 0.115, 0.38, 0.72, 18), f"T_Mantlet_{int(sy*10)}", P["sf_light"], turret, loc=(0, sy, 0.29), bevel_w=0.008)
        add_mesh(bm_cyl_x(0.082, 0.068, 0.68, 1.38, 18), f"T_Barrel_{int(sy*10)}", P["sf_gun"], turret, loc=(0, sy, 0.29), bevel_w=0.006)
        add_mesh(bm_box(0.58, 0.036, 0.044), f"T_RailGlow_{int(sy*10)}", P["glow_cyan"], turret, loc=(1.02, sy, 0.355), bevel_w=0.002)
        for rx in (0.82, 1.00, 1.18):
            add_mesh(bm_cyl_x(0.098, 0.098, rx - 0.035, rx + 0.035, 16), f"T_Ring_{int(sy*10)}_{int(rx*10)}", P["sf_light"], turret, loc=(0, sy, 0.29), bevel_w=0.005)
        add_mesh(bm_cyl_x(0.095, 0.105, 1.35, 1.48, 16), f"T_Muzzle_{int(sy*10)}", P["sf_dark"], turret, loc=(0, sy, 0.29), bevel_w=0.006)
        add_mesh(bm_cyl_x(0.058, 0.058, 1.46, 1.50, 14), f"T_Tip_{int(sy*10)}", P["glow_cyan"], turret, loc=(0, sy, 0.29), bevel_w=0.002)

    add_point_light("L_Turret", turret, (0.55, 0.0, 0.55), GLOW_LIGHT_RGB["glow_cyan"], energy=34.0, radius=0.20)
    return root, turret


def build_scifi_slow(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_scifi_pedestal(base, P, "glow_indigo", 0.88, False)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Central dark-titanium cryo emitter pedestal + 4 armored liquid-nitrogen tanks with pipes
    add_mesh(bm_frustum(12, 0.56, 0.36, 0.0, 0.34), "T_CryoCore", P["sf_dark"], turret, bevel_w=0.012)
    add_mesh(bm_ring_z(0.42, 0.30, 0.26, 0.34, 18), "T_CryoGlowRing", P["glow_ice"], turret, bevel_w=0.004)
    for k in range(4):
        ang = k * math.pi / 2.0 + math.pi / 4.0
        tx, ty = math.cos(ang) * 0.56, math.sin(ang) * 0.56
        add_mesh(bm_frustum(14, 0.14, 0.13, 0.0, 0.50), f"T_Tank{k}", P["sf_mid"], turret, loc=(tx, ty, 0.0), bevel_w=0.008)
        add_mesh(bm_frustum(14, 0.155, 0.155, 0.14, 0.22), f"T_TankGlow{k}", P["glow_ice"], turret, loc=(tx, ty, 0.0), bevel_w=0.004)
        add_mesh(bm_frustum(14, 0.155, 0.10, 0.48, 0.58), f"T_TankDome{k}", P["sf_light"], turret, loc=(tx, ty, 0.0), bevel_w=0.006)
        # Curved feeder prong rising toward crystal
        add_mesh(bm_box(0.28, 0.075, 0.38, taper=0.70), f"T_Prong{k}", P["sf_light"], turret,
                 loc=(math.cos(ang) * 0.42, math.sin(ang) * 0.42, 0.56), rot=(0, -0.35, ang), bevel_w=0.007)

    # Dual intersecting metallic + glowing gimbal stabilizer rings
    add_mesh(bm_ring_z(0.64, 0.54, 0.52, 0.60, 28), "T_Gimbal1", P["sf_light"], turret, rot=(0.46, 0.20, 0.0), bevel_w=0.008)
    add_mesh(bm_ring_z(0.55, 0.49, 0.54, 0.58, 28), "T_Gimbal1Glow", P["glow_indigo"], turret, rot=(0.46, 0.20, 0.0), bevel_w=0.003)
    add_mesh(bm_ring_z(0.50, 0.42, 0.62, 0.69, 28), "T_Gimbal2", P["glow_ice"], turret, rot=(-0.40, -0.26, 0.5), bevel_w=0.004)

    # Faceted levitating cryo-crystal diamond + 3 orbiting frost nodes
    add_mesh(bm_crystal(0.25, 0.25, 0.34, 0.54, 6), "T_Crystal", P["glow_ice"], turret, loc=(0, 0, 0.72), bevel_w=0.006)
    for k in range(3):
        a = k * 2.0 * math.pi / 3.0
        add_mesh(bm_crystal(0.075, 0.075, 0.12, 0.16, 4), f"T_Node{k}", P["glow_indigo"], turret,
                 loc=(math.cos(a) * 0.66, math.sin(a) * 0.66, 0.78), bevel_w=0.002)

    add_point_light("L_Turret", turret, (0.0, 0.0, 0.85), GLOW_LIGHT_RGB["glow_ice"], energy=42.0, radius=0.24)
    return root, turret


def build_scifi_splash(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_scifi_pedestal(base, P, "glow_orange", 0.90, True)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Heavy twin-cheeked siege plasma breech + rear ribbed radiator fins
    add_mesh(bm_sloped_hull(1.16, 1.18, 1.12), "T_SiegeHull", P["sf_dark"], turret, bevel_w=0.018)
    for sy in (-0.54, 0.54):
        add_mesh(bm_box(0.84, 0.18, 0.48, taper=0.80), f"T_ArmorCheek_{int(sy*10)}", P["sf_mid"], turret, loc=(0.0, sy, 0.30), bevel_w=0.012)
        add_mesh(bm_box(0.42, 0.05, 0.14), f"T_SideVent_{int(sy*10)}", P["glow_orange"], turret, loc=(-0.08, sy * 1.12, 0.32), bevel_w=0.003)
    # Rear heat-sink fins glowing orange inside
    add_mesh(bm_box(0.32, 0.54, 0.32), "T_HeatCore", P["glow_orange"], turret, loc=(-0.64, 0, 0.28), bevel_w=0.005)
    for rz in (0.18, 0.28, 0.38):
        add_mesh(bm_box(0.38, 0.64, 0.045), f"T_Fin_{int(rz*100)}", P["sf_light"], turret, loc=(-0.66, 0, rz), bevel_w=0.004)

    # Elevated heavy plasma mortar cannon with 3 glowing accelerator rings + hydraulic recoil pistons
    bp = make_empty("T_BarrelPivot", turret, (0.16, 0.0, 0.38), (0.0, math.radians(-18.0), 0.0))
    add_mesh(bm_cyl_x(0.28, 0.24, -0.25, 0.52, 20), "T_Breech", P["sf_gun"], bp, bevel_w=0.012)
    add_mesh(bm_cyl_x(0.22, 0.19, 0.48, 1.18, 20), "T_PlasmaTube", P["sf_dark"], bp, bevel_w=0.010)
    for rx in (0.60, 0.80, 1.00):
        add_mesh(bm_cyl_x(0.25, 0.25, rx - 0.04, rx + 0.04, 20), f"T_AccelGlow_{int(rx*10)}", P["glow_orange"], bp, bevel_w=0.004)
        add_mesh(bm_cyl_x(0.27, 0.27, rx - 0.075, rx - 0.035, 18), f"T_AccelCol_{int(rx*10)}", P["sf_light"], bp, bevel_w=0.005)
    add_mesh(bm_cyl_x(0.21, 0.26, 1.14, 1.32, 20), "T_MuzzleCrown", P["sf_light"], bp, bevel_w=0.008)
    add_mesh(bm_cyl_x(0.18, 0.18, 1.28, 1.34, 18), "T_PlasmaCore", P["glow_fire"], bp, bevel_w=0.003)
    for sy in (-0.28, 0.28):
        add_mesh(bm_cyl_x(0.065, 0.065, -0.05, 0.78, 14), f"T_Piston_{int(sy*10)}", P["sf_light"], bp, loc=(0, sy, -0.08), bevel_w=0.005)

    add_point_light("L_Turret", turret, (0.85, 0.0, 0.65), GLOW_LIGHT_RGB["glow_orange"], energy=38.0, radius=0.22)
    return root, turret


def build_scifi_tesla(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_scifi_pedestal(base, P, "glow_arc", 0.86, False)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Tall ribbed insulator spire + 5 copper induction coils + 3 vertical stabilizer pylons
    add_mesh(bm_frustum(16, 0.50, 0.22, -0.02, 0.96), "T_SpireCore", P["sf_gun"], turret, bevel_w=0.012)
    for idx, (rz, r_out, r_in) in enumerate([(0.12, 0.60, 0.44), (0.30, 0.53, 0.38), (0.48, 0.46, 0.32), (0.66, 0.40, 0.27), (0.82, 0.34, 0.22)]):
        add_mesh(bm_ring_z(r_out, r_in, rz, rz + 0.075, 28), f"T_Coil{idx}", P["sf_copper"], turret, bevel_w=0.010)
        if idx % 2 == 0:
            add_mesh(bm_ring_z(r_in + 0.03, r_in - 0.02, rz + 0.075, rz + 0.11, 24), f"T_CoilGlow{idx}", P["glow_arc"], turret, bevel_w=0.003)

    for k in range(3):
        a = k * 2.0 * math.pi / 3.0 + math.pi
        add_mesh(bm_box(0.14, 0.08, 0.72, taper=0.65), f"T_Busbar{k}", P["sf_light"], turret,
                 loc=(math.cos(a) * 0.44, math.sin(a) * 0.44, 0.38), rot=(0, -0.24, a), bevel_w=0.006)

    # Directional articulated twin discharge prongs + central glowing Tesla orb + live jagged lightning arcs!
    add_mesh(bm_box(0.56, 0.22, 0.12), "T_ArcYoke", P["sf_light"], turret, loc=(0.30, 0.0, 0.96), bevel_w=0.008)
    for sy in (-0.20, 0.20):
        add_mesh(bm_cyl_x(0.048, 0.028, 0.38, 0.98, 12), f"T_Prong_{int(sy*10)}", P["sf_copper"], turret, loc=(0, sy, 0.99), bevel_w=0.004)
        add_mesh(bm_sphere(0.068, 2), f"T_SparkTip_{int(sy*10)}", P["glow_arc"], turret, loc=(1.00, sy, 0.99), bevel_w=0.0)
        add_mesh(bm_lightning_bolt((0.0, sy * 0.35, 1.12), (0.98, sy, 0.99), jitter=0.055, segs=4, r=0.020),
                 f"T_ArcBolt_{int(sy*10)}", P["glow_arc"], turret, bevel_w=0.0)
    add_mesh(bm_sphere(0.24, 3), "T_TeslaOrb", P["glow_arc"], turret, loc=(0.0, 0.0, 1.12), bevel_w=0.0)
    add_mesh(bm_ring_z(0.32, 0.28, 1.09, 1.14, 24), "T_OrbHalo", P["sf_copper"], turret, rot=(0.35, 0.2, 0.0), bevel_w=0.004)

    add_point_light("L_Turret", turret, (0.25, 0.0, 1.18), GLOW_LIGHT_RGB["glow_arc"], energy=46.0, radius=0.25)
    return root, turret


def build_scifi_sniper(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_scifi_pedestal(base, P, "glow_magenta", 0.94, False)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Angular stealth railgun chassis + rear counterweight reactor + side stabilizer pods
    add_mesh(bm_sloped_hull(1.26, 0.88, 0.88), "T_StealthHull", P["sf_dark"], turret, loc=(-0.14, 0, 0), bevel_w=0.015)
    add_mesh(bm_box(0.56, 0.54, 0.28, taper=0.84), "T_Battery", P["sf_mid"], turret, loc=(-0.68, 0, 0.28), bevel_w=0.012)
    add_mesh(bm_box(0.12, 0.38, 0.16), "T_RearGlow", P["glow_magenta"], turret, loc=(-0.96, 0, 0.28), bevel_w=0.004)
    for sy in (-0.42, 0.42):
        add_mesh(bm_box(0.68, 0.14, 0.22, taper=0.80), f"T_SidePod_{int(sy*10)}", P["sf_light"], turret, loc=(-0.22, sy, 0.24), bevel_w=0.008)
        add_mesh(bm_box(0.44, 0.03, 0.055), f"T_SideGlow_{int(sy*10)}", P["glow_magenta"], turret, loc=(-0.22, sy * 1.14, 0.24), bevel_w=0.002)

    # Long precision twin electromagnetic rails + glowing magenta accelerator core + segmented clamps + muzzle vanes
    for sy in (-0.135, 0.135):
        add_mesh(bm_box(1.48, 0.08, 0.16, taper=0.88), f"T_Rail_{int(sy*100)}", P["sf_light"], turret, loc=(0.92, sy, 0.27), bevel_w=0.008)
        add_mesh(bm_box(0.32, 0.04, 0.22), f"T_Vane_{int(sy*100)}", P["sf_dark"], turret, loc=(1.48, sy * 1.25, 0.27), bevel_w=0.005)
    add_mesh(bm_box(1.46, 0.065, 0.075), "T_RailCore", P["glow_magenta"], turret, loc=(0.92, 0.0, 0.27), bevel_w=0.003)
    for rx in (0.48, 0.80, 1.12, 1.44):
        add_mesh(bm_box(0.095, 0.38, 0.22), f"T_Clamp_{int(rx*100)}", P["sf_gun"], turret, loc=(rx, 0.0, 0.27), bevel_w=0.006)
    add_mesh(bm_box(0.06, 0.09, 0.09), "T_MuzzleFlashCore", P["glow_magenta"], turret, loc=(1.66, 0.0, 0.27), bevel_w=0.002)

    # Dorsal holographic sniper scope + laser rangefinder
    add_mesh(bm_box(0.18, 0.14, 0.14), "T_ScopeMount", P["sf_gun"], turret, loc=(0.06, 0.0, 0.48), bevel_w=0.006)
    add_mesh(bm_cyl_x(0.085, 0.072, -0.22, 0.48, 16), "T_Scope", P["sf_dark"], turret, loc=(0, 0, 0.58), bevel_w=0.006)
    add_mesh(bm_cyl_x(0.060, 0.060, 0.47, 0.51, 14), "T_ScopeLens", P["glow_magenta"], turret, loc=(0, 0, 0.58), bevel_w=0.002)

    add_point_light("L_Turret", turret, (0.75, 0.0, 0.55), GLOW_LIGHT_RGB["glow_magenta"], energy=36.0, radius=0.22)
    return root, turret


def build_scifi_venom(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_scifi_pedestal(base, P, "glow_green", 0.92, True)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Armored bio-hazmat hull + top pressure valve wheel + twin ribbed glowing acid vats + feed hoses
    add_mesh(bm_sloped_hull(0.98, 0.96, 0.98), "T_BioHull", P["sf_dark"], turret, bevel_w=0.016)
    add_mesh(bm_frustum(14, 0.22, 0.18, 0.48, 0.58), "T_ValveDome", P["sf_mid"], turret, loc=(-0.06, 0, 0.0), bevel_w=0.008)
    add_mesh(bm_ring_z(0.18, 0.12, 0.59, 0.64, 16), "T_ValveWheel", P["sf_hazard"], turret, loc=(-0.06, 0, 0.0), bevel_w=0.005)

    for sy in (-0.46, 0.46):
        add_mesh(bm_cyl_x(0.19, 0.19, -0.50, 0.26, 20), f"T_Vat_{int(sy*10)}", P["glow_green"], turret, loc=(0, sy, 0.32), bevel_w=0.005)
        for rx in (-0.48, -0.22, 0.04, 0.26):
            add_mesh(bm_cyl_x(0.225, 0.225, rx - 0.038, rx + 0.038, 20), f"T_VatCap_{int(sy*10)}_{int(rx*10)}", P["sf_light"], turret, loc=(0, sy, 0.32), bevel_w=0.006)
        add_mesh(bm_box(0.76, 0.05, 0.06), f"T_VatGuard_{int(sy*10)}", P["sf_gun"], turret, loc=(-0.12, sy * 1.46, 0.32), bevel_w=0.004)
        # Feed hose from tank to forward nozzle
        add_mesh(bm_cyl_x(0.055, 0.055, 0.24, 0.56, 12), f"T_Hose_{int(sy*10)}", P["sf_copper"], turret, loc=(0, sy * 0.72, 0.28), bevel_w=0.004)

    # Twin heavy chemical atomizer nozzles with glowing green cores
    for sy in (-0.19, 0.19):
        add_mesh(bm_cyl_x(0.115, 0.095, 0.34, 0.98, 18), f"T_Pipe_{int(sy*10)}", P["sf_light"], turret, loc=(0, sy, 0.27), bevel_w=0.007)
        add_mesh(bm_cyl_x(0.13, 0.13, 0.62, 0.70, 16), f"T_Collar_{int(sy*10)}", P["sf_hazard"], turret, loc=(0, sy, 0.27), bevel_w=0.005)
        add_mesh(bm_cyl_x(0.095, 0.175, 0.94, 1.26, 18), f"T_Cone_{int(sy*10)}", P["sf_dark"], turret, loc=(0, sy, 0.27), bevel_w=0.007)
        add_mesh(bm_cyl_x(0.125, 0.125, 1.24, 1.29, 16), f"T_SprayGlow_{int(sy*10)}", P["glow_green"], turret, loc=(0, sy, 0.27), bevel_w=0.002)

    add_point_light("L_Turret", turret, (0.35, 0.0, 0.56), GLOW_LIGHT_RGB["glow_green"], energy=36.0, radius=0.24)
    return root, turret


# ======================== FANTASY TOWERS (6) ========================

def build_fantasy_rapid(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_fantasy_pedestal(base, P, "glow_green", tall=True, stone_key="fn_stone", moss=True)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Heavy oak & iron swivel pedestal + Roman/medieval torsion ballista with bronze spring coils,
    # taut bowstring, crank wheel, iron-banded stock, and glowing emerald war-bolt!
    add_mesh(bm_frustum(16, 0.50, 0.44, 0.0, 0.14), "T_SwivelDeck", P["fn_wood"], turret, bevel_w=0.008)
    add_mesh(bm_ring_z(0.51, 0.45, 0.04, 0.12, 16), "T_SwivelIron", P["fn_iron"], turret, bevel_w=0.005)
    add_mesh(bm_box(1.24, 0.22, 0.18), "T_Stock", P["fn_wood"], turret, loc=(0.14, 0, 0.28), bevel_w=0.010)
    add_mesh(bm_box(0.46, 0.30, 0.22), "T_IronFrame", P["fn_iron"], turret, loc=(-0.16, 0, 0.30), bevel_w=0.010)
    # Rear ratchet windlass crank + gold gear
    add_mesh(bm_cyl_x(0.11, 0.11, -0.52, -0.44, 14), "T_Winch", P["fn_gold"], turret, loc=(0, 0, 0.30), bevel_w=0.005)
    add_mesh(bm_box(0.06, 0.36, 0.05), "T_Crank", P["fn_iron"], turret, loc=(-0.48, 0, 0.30), bevel_w=0.004)

    # Vertical bronze torsion cylinders + swept heavy timber prod arms + taut bowstring
    for sgn in (-1.0, 1.0):
        add_mesh(bm_frustum(12, 0.10, 0.10, 0.14, 0.46), f"T_Torsion_{int(sgn)}", P["fn_gold"], turret, loc=(0.56, sgn * 0.22, 0.0), bevel_w=0.006)
        add_mesh(bm_box(0.15, 0.78, 0.11, taper=0.72), f"T_BowArm_{int(sgn)}", P["fn_wood"], turret,
                 loc=(0.42, sgn * 0.48, 0.31), rot=(0, 0, sgn * -0.46), bevel_w=0.008)
        add_mesh(bm_box(0.17, 0.14, 0.13), f"T_BowTip_{int(sgn)}", P["fn_gold"], turret,
                 loc=(0.18, sgn * 0.80, 0.31), rot=(0, 0, sgn * -0.46), bevel_w=0.005)
        # Taut bowstring from tip back to trigger catch
        add_mesh(bm_lightning_bolt((0.18, sgn * 0.80, 0.34), (-0.24, 0.0, 0.37), jitter=0.002, segs=2, r=0.016),
                 f"T_String_{int(sgn)}", P["fn_gold"], turret, bevel_w=0.0)

    # Glowing emerald crystal war-bolt with golden fletching
    add_mesh(bm_cyl_x(0.040, 0.024, -0.26, 1.24, 12), "T_BoltShaft", P["glow_green"], turret, loc=(0, 0, 0.39), bevel_w=0.002)
    add_mesh(bm_crystal(0.095, 0.095, 0.08, 0.28, 4), "T_BoltHead", P["glow_green"], turret, loc=(1.24, 0, 0.39), rot=(0, math.pi / 2, 0), bevel_w=0.002)
    add_mesh(bm_box(0.18, 0.18, 0.025), "T_Fletch", P["fn_gold"], turret, loc=(-0.14, 0, 0.39), bevel_w=0.002)

    add_point_light("L_Turret", turret, (0.75, 0.0, 0.55), GLOW_LIGHT_RGB["glow_green"], energy=28.0, radius=0.22)
    return root, turret


def build_fantasy_slow(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_fantasy_pedestal(base, P, "glow_ice", tall=False, stone_key="fn_darkstone", moss=False)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Carved darkstone & gold plinth claws gripping a tall jagged multifaceted crystal ice obelisk
    add_mesh(bm_frustum(6, 0.44, 0.34, 0.0, 0.22), "T_ObsPlinth", P["fn_iron"], turret, bevel_w=0.010)
    for k in range(4):
        a = k * math.pi / 2.0 + math.pi / 4.0
        add_mesh(bm_box(0.14, 0.09, 0.46, taper=0.55), f"T_Claw{k}", P["fn_gold"], turret,
                 loc=(math.cos(a) * 0.38, math.sin(a) * 0.38, 0.24), rot=(0, -0.25, a), bevel_w=0.006)
    add_mesh(bm_frustum(6, 0.34, 0.20, 0.06, 0.90), "T_IceMain", P["glow_ice"], turret, bevel_w=0.008)
    add_mesh(bm_crystal(0.24, 0.24, 0.06, 0.44, 6), "T_IceCrown", P["glow_ice"], turret, loc=(0, 0, 0.90), bevel_w=0.005)
    # Secondary flanking jagged ice spikes at base of obelisk
    for k in range(3):
        a = k * 2.0 * math.pi / 3.0
        add_mesh(bm_crystal(0.12, 0.12, 0.06, 0.46, 5), f"T_SideSpike{k}", P["glow_ice"], turret,
                 loc=(math.cos(a) * 0.28, math.sin(a) * 0.28, 0.24), rot=(math.sin(a) * 0.26, -math.cos(a) * 0.26, a), bevel_w=0.003)

    # Dual ornate tilted bronze-gold & iron arcane astrolabe rings + 4 floating ice shards
    add_mesh(bm_ring_z(0.64, 0.52, 0.34, 0.43, 24), "T_Astrolabe1", P["fn_gold"], turret, rot=(0.34, 0.18, 0.0), bevel_w=0.008)
    add_mesh(bm_ring_z(0.50, 0.40, 0.64, 0.72, 24), "T_Astrolabe2", P["fn_iron"], turret, rot=(-0.28, 0.26, 0.5), bevel_w=0.008)
    for k in range(4):
        a = k * math.pi / 2.0
        add_mesh(bm_crystal(0.085, 0.085, 0.14, 0.22, 5), f"T_Shard{k}", P["glow_ice"], turret,
                 loc=(math.cos(a) * 0.60, math.sin(a) * 0.60, 0.58 + (k % 2) * 0.12), bevel_w=0.003)

    add_point_light("L_Turret", turret, (0.0, 0.0, 0.85), GLOW_LIGHT_RGB["glow_ice"], energy=44.0, radius=0.25)
    return root, turret


def build_fantasy_splash(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_fantasy_pedestal(base, P, "glow_fire", tall=True, stone_key="fn_darkstone", moss=False)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Gilded dragon-claw arcane fire brazier with 4 curved iron-and-gold talons + multi-layer blazing fireball
    add_mesh(bm_frustum(12, 0.44, 0.56, 0.0, 0.28), "T_Brazier", P["fn_gold"], turret, bevel_w=0.012)
    add_mesh(bm_ring_z(0.58, 0.44, 0.25, 0.33, 18), "T_BrazierRim", P["fn_iron"], turret, bevel_w=0.008)
    add_mesh(bm_frustum(12, 0.43, 0.43, 0.22, 0.30), "T_EmberBed", P["glow_fire"], turret, bevel_w=0.004)

    for k, ang in enumerate([-0.95, 0.95, 2.35, -2.35]):
        px, py = math.cos(ang) * 0.48, math.sin(ang) * 0.48
        add_mesh(bm_frustum(6, 0.085, 0.04, 0.22, 0.78), f"T_Talon{k}", P["fn_iron"], turret, loc=(px, py, 0.0), bevel_w=0.006)
        add_mesh(bm_crystal(0.06, 0.06, 0.04, 0.14, 5), f"T_TalonGem{k}", P["fn_gold"], turret, loc=(px, py, 0.80), bevel_w=0.003)

    # Multi-layered blazing arcane fireball + inner molten spire + orbiting flame embers
    add_mesh(bm_sphere(0.28, 3), "T_FireOrb", P["glow_orange"], turret, loc=(0.0, 0.0, 0.65), bevel_w=0.0)
    add_mesh(bm_crystal(0.18, 0.18, 0.22, 0.40, 6), "T_FlameSpire", P["glow_fire"], turret, loc=(0.0, 0.0, 0.76), bevel_w=0.004)
    add_mesh(bm_ring_z(0.42, 0.37, 0.62, 0.66, 20), "T_FireHalo", P["fn_gold"], turret, rot=(0.30, -0.25, 0.0), bevel_w=0.004)

    # Ornate forward-pointing gilded arcane staff + blazing focus crystal
    add_mesh(bm_cyl_x(0.075, 0.042, 0.20, 0.90, 14), "T_FocusStaff", P["fn_gold"], turret, loc=(0.0, 0.0, 0.58), bevel_w=0.005)
    add_mesh(bm_cyl_x(0.095, 0.095, 0.64, 0.72, 12), "T_StaffCollar", P["fn_iron"], turret, loc=(0.0, 0.0, 0.58), bevel_w=0.004)
    add_mesh(bm_sphere(0.125, 2), "T_ForwardEmber", P["glow_fire"], turret, loc=(0.94, 0.0, 0.58), bevel_w=0.0)

    add_point_light("L_Turret", turret, (0.20, 0.0, 0.85), GLOW_LIGHT_RGB["glow_fire"], energy=46.0, radius=0.25)
    return root, turret


def build_fantasy_tesla(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_fantasy_pedestal(base, P, "glow_arc", tall=True, stone_key="fn_stone", moss=False)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Tall bronze & iron gothic lightning conductor spire + 4 flying-buttress fins + copper coil rings
    add_mesh(bm_frustum(8, 0.42, 0.16, 0.0, 0.82), "T_BronzeSpire", P["fn_gold"], turret, bevel_w=0.010)
    for rz, rr in [(0.26, 0.38), (0.48, 0.30), (0.68, 0.24)]:
        add_mesh(bm_ring_z(rr, rr - 0.06, rz, rz + 0.05, 16), f"T_Ring_{int(rz*10)}", P["sf_copper"], turret, bevel_w=0.005)
    for k in range(4):
        ang = k * math.pi / 2.0 + math.pi / 4.0
        add_mesh(bm_box(0.46, 0.065, 0.28, taper=0.65), f"T_Vane{k}", P["fn_iron"], turret,
                 loc=(math.cos(ang) * 0.36, math.sin(ang) * 0.36, 0.42), rot=(0, -0.18, ang), bevel_w=0.006)
        add_mesh(bm_sphere(0.045, 1), f"T_VaneOrb{k}", P["glow_arc"], turret,
                 loc=(math.cos(ang) * 0.56, math.sin(ang) * 0.56, 0.54), bevel_w=0.0)

    # Forward brass storm rod + crackling lightning arc from crown orb to tip spark!
    add_mesh(bm_cyl_x(0.062, 0.028, 0.14, 0.96, 12), "T_StormRod", P["fn_gold"], turret, loc=(0, 0, 0.74), bevel_w=0.004)
    add_mesh(bm_sphere(0.25, 3), "T_StormOrb", P["glow_arc"], turret, loc=(0.0, 0.0, 0.94), bevel_w=0.0)
    add_mesh(bm_sphere(0.09, 2), "T_TipSpark", P["glow_arc"], turret, loc=(0.98, 0.0, 0.74), bevel_w=0.0)
    add_mesh(bm_lightning_bolt((0.0, 0.0, 0.94), (0.98, 0.0, 0.74), jitter=0.065, segs=4, r=0.022),
             "T_StormArc", P["glow_arc"], turret, bevel_w=0.0)

    add_point_light("L_Turret", turret, (0.25, 0.0, 1.05), GLOW_LIGHT_RGB["glow_arc"], energy=44.0, radius=0.25)
    return root, turret


def build_fantasy_sniper(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_fantasy_pedestal(base, P, "glow_gold", tall=False, stone_key="fn_stone", moss=True)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Dwarven cast-iron & gilded-bronze siege bombard mortar on iron-shod oak gun carriage with wheels & ammo stack
    add_mesh(bm_frustum(16, 0.58, 0.54, 0.0, 0.12), "T_CarriageBase", P["fn_iron"], turret, bevel_w=0.010)
    for sy in (-0.36, 0.36):
        add_mesh(bm_box(0.76, 0.14, 0.44, taper=0.80), f"T_Cheek_{int(sy*10)}", P["fn_wood"], turret, loc=(-0.06, sy, 0.28), bevel_w=0.012)
        add_mesh(bm_box(0.50, 0.18, 0.12), f"T_GoldTrim_{int(sy*10)}", P["fn_gold"], turret, loc=(-0.06, sy, 0.45), bevel_w=0.006)
        # Iron-rimmed artillery side wheels
        add_mesh(bm_frustum(14, 0.18, 0.18, -0.05, 0.05), f"T_Wheel_{int(sy*10)}", P["fn_iron"], turret,
                 loc=(0.14, sy * 1.24, 0.18), rot=(math.pi / 2, 0, 0), bevel_w=0.006)
        add_mesh(bm_frustum(10, 0.07, 0.07, -0.07, 0.07), f"T_Hub_{int(sy*10)}", P["fn_gold"], turret,
                 loc=(0.14, sy * 1.24, 0.18), rot=(math.pi / 2, 0, 0), bevel_w=0.004)

    # Stacked cannonballs at rear of carriage
    for bx, by, bz in [(-0.48, -0.10, 0.18), (-0.48, 0.10, 0.18), (-0.48, 0.0, 0.30)]:
        add_mesh(bm_sphere(0.095, 2), f"T_Ball_{int(bx*10)}_{int(by*10)}_{int(bz*10)}", P["fn_iron"], turret, loc=(bx, by, bz), bevel_w=0.0)

    # Massive elevated dwarven bombard barrel with gilded reinforcing rings & glowing molten core
    bp = make_empty("T_MortarPivot", turret, (0.0, 0.0, 0.40), (0.0, math.radians(-28.0), 0.0))
    add_mesh(bm_cyl_x(0.30, 0.23, -0.38, 0.94, 22), "T_MortarTube", P["fn_iron"], bp, bevel_w=0.014)
    add_mesh(bm_sphere(0.24, 2), "T_BreechKnob", P["fn_gold"], bp, loc=(-0.44, 0.0, 0.0), bevel_w=0.0)
    for rx in (-0.22, 0.16, 0.54, 0.84):
        add_mesh(bm_cyl_x(0.325 - rx * 0.03, 0.325 - rx * 0.03, rx - 0.05, rx + 0.05, 22), f"T_Band_{int(rx*100)}", P["fn_gold"], bp, bevel_w=0.008)
    add_mesh(bm_cyl_x(0.18, 0.18, 0.90, 0.98, 18), "T_MortarGlow", P["glow_gold"], bp, bevel_w=0.003)

    add_point_light("L_Turret", turret, (0.70, 0.0, 0.72), GLOW_LIGHT_RGB["glow_gold"], energy=34.0, radius=0.22)
    return root, turret


def build_fantasy_venom(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_fantasy_pedestal(base, P, "glow_lime", tall=False, stone_key="fn_darkstone", moss=True)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Riveted black-iron alchemist cauldron on iron tripod legs + glowing bubbling lime brew + copper distillery alembic
    add_mesh(bm_frustum(18, 0.36, 0.48, 0.04, 0.40), "T_Cauldron", P["fn_iron"], turret, bevel_w=0.014)
    add_mesh(bm_ring_z(0.52, 0.40, 0.36, 0.44, 20), "T_CauldronRim", P["fn_iron"], turret, bevel_w=0.009)
    add_mesh(bm_ring_z(0.45, 0.42, 0.18, 0.24, 20), "T_CauldronBand", P["sf_copper"], turret, bevel_w=0.005)
    add_mesh(bm_frustum(18, 0.40, 0.40, 0.32, 0.40), "T_Brew", P["glow_lime"], turret, bevel_w=0.004)
    for idx, (bx, by, br) in enumerate([(-0.14, 0.11, 0.085), (0.14, -0.09, 0.075), (-0.03, -0.15, 0.065), (0.04, 0.14, 0.055)]):
        add_mesh(bm_sphere(br, 2), f"T_Bubble{idx}", P["glow_lime"], turret, loc=(bx, by, 0.44), bevel_w=0.0)

    # Angled copper distillery alembic with spiral brass cooling rings + flared gold nozzle
    alembic = make_empty("T_Alembic", turret, (0.04, 0.0, 0.42), (0.0, -0.22, 0.0))
    add_mesh(bm_cyl_x(0.09, 0.062, 0.0, 0.90, 16), "T_AlembicPipe", P["sf_copper"], alembic, bevel_w=0.006)
    for rx in (0.30, 0.50, 0.70):
        add_mesh(bm_cyl_x(0.11, 0.11, rx - 0.035, rx + 0.035, 16), f"T_CoolRing_{int(rx*10)}", P["fn_gold"], alembic, bevel_w=0.005)
    add_mesh(bm_cyl_x(0.065, 0.145, 0.86, 1.08, 16), "T_AlembicNozzle", P["fn_gold"], alembic, bevel_w=0.006)
    add_mesh(bm_sphere(0.095, 2), "T_AcidDrop", P["glow_lime"], alembic, loc=(1.10, 0.0, 0.0), bevel_w=0.0)

    # Rear iron rack holding 2 glowing glass potion vials with brass corks
    for sy in (-0.48, 0.48):
        add_mesh(bm_frustum(12, 0.115, 0.105, 0.0, 0.11), f"T_FlaskBase_{int(sy*10)}", P["fn_iron"], turret, loc=(-0.24, sy, 0.0), bevel_w=0.005)
        add_mesh(bm_frustum(12, 0.10, 0.048, 0.11, 0.34), f"T_Flask_{int(sy*10)}", P["glow_lime"], turret, loc=(-0.24, sy, 0.0), bevel_w=0.004)
        add_mesh(bm_frustum(10, 0.058, 0.058, 0.33, 0.40), f"T_FlaskCork_{int(sy*10)}", P["fn_gold"], turret, loc=(-0.24, sy, 0.0), bevel_w=0.003)

    add_point_light("L_Turret", turret, (0.15, 0.0, 0.65), GLOW_LIGHT_RGB["glow_lime"], energy=36.0, radius=0.24)
    return root, turret


# ======================== MILITARY TOWERS (6) ========================

def build_military_rapid(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_military_pedestal(base, P, "ml_yellow", low=True, sandbags=True)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Armored olive-drab DOT turret with commander cupola, hatch, smoke launchers, ammo drums & twin perforated MGs
    add_mesh(bm_sloped_hull(1.08, 1.08, 0.94), "T_DOT_Hull", P["ml_olive"], turret, bevel_w=0.016)
    add_mesh(bm_box(0.56, 0.56, 0.08, taper=0.86), "T_RoofArmor", P["ml_olive_hi"], turret, loc=(-0.08, 0, 0.50), bevel_w=0.008)
    add_mesh(bm_frustum(16, 0.24, 0.22, 0.50, 0.62), "T_Cupola", P["ml_steel"], turret, loc=(-0.14, -0.06, 0.0), bevel_w=0.008)
    add_mesh(bm_frustum(8, 0.018, 0.008, 0.50, 0.96), "T_WhipAnt", P["ml_dark"], turret, loc=(-0.44, 0.28, 0.0), bevel_w=0.002)

    # Side heavy tan ammo boxes + smoke grenade tubes
    for sy in (-0.48, 0.48):
        add_mesh(bm_box(0.46, 0.18, 0.26), f"T_AmmoBox_{int(sy*10)}", P["ml_tan"], turret, loc=(-0.06, sy, 0.26), bevel_w=0.008)
        add_mesh(bm_box(0.48, 0.05, 0.06), f"T_AmmoStrap_{int(sy*10)}", P["ml_dark"], turret, loc=(-0.06, sy * 1.16, 0.26), bevel_w=0.003)
        add_mesh(bm_cyl_x(0.045, 0.045, 0.16, 0.34, 10), f"T_Smoke_{int(sy*10)}", P["ml_steel"], turret, loc=(0, sy * 0.92, 0.40), rot=(0, -0.45, 0), bevel_w=0.003)

    # Twin heavy rotary/shrouded autocannon barrels with flash hiders
    for sy in (-0.21, 0.21):
        add_mesh(bm_cyl_x(0.115, 0.105, 0.36, 0.72, 16), f"T_Shroud_{int(sy*10)}", P["ml_steel"], turret, loc=(0, sy, 0.28), bevel_w=0.008)
        add_mesh(bm_cyl_x(0.065, 0.055, 0.68, 1.38, 16), f"T_MG_{int(sy*10)}", P["ml_dark"], turret, loc=(0, sy, 0.28), bevel_w=0.005)
        for rx in (0.86, 1.06, 1.24):
            add_mesh(bm_cyl_x(0.082, 0.082, rx - 0.03, rx + 0.03, 14), f"T_Cool_{int(sy*10)}_{int(rx*10)}", P["ml_steel"], turret, loc=(0, sy, 0.28), bevel_w=0.004)
        add_mesh(bm_cyl_x(0.078, 0.088, 1.35, 1.48, 14), f"T_FlashHider_{int(sy*10)}", P["ml_steel"], turret, loc=(0, sy, 0.28), bevel_w=0.005)

    return root, turret


def build_military_slow(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_military_pedestal(base, P, "ml_yellow", low=False, sandbags=True, glow_key="glow_cyan")
    turret = make_empty("Turret", root, (0, 0, pz))

    # Armored radar pedestal + generator pack + hydraulic yoke + ribbed parabolic EMP dish + glowing feed emitter
    add_mesh(bm_frustum(14, 0.48, 0.36, 0.0, 0.36), "T_RadarPed", P["ml_olive"], turret, bevel_w=0.012)
    add_mesh(bm_box(0.36, 0.44, 0.28), "T_GenPack", P["ml_tan"], turret, loc=(-0.44, 0.0, 0.20), bevel_w=0.008)
    add_mesh(bm_box(0.08, 0.26, 0.14), "T_GenGrill", P["ml_dark"], turret, loc=(-0.62, 0.0, 0.20), bevel_w=0.004)
    for sy in (-0.28, 0.28):
        add_mesh(bm_box(0.24, 0.10, 0.44, taper=0.82), f"T_Yoke_{int(sy*10)}", P["ml_steel"], turret, loc=(-0.08, sy, 0.48), bevel_w=0.008)

    dish_p = make_empty("T_DishPivot", turret, (0.04, 0.0, 0.68), (0.0, math.radians(-16.0), 0.0))
    add_mesh(bm_parabolic_dish(0.60, 0.24, 28, 6), "T_Dish", P["ml_steel"], dish_p, bevel_w=0.006)
    add_mesh(bm_ring_z(0.62, 0.56, -0.02, 0.04, 28), "T_DishRim", P["ml_olive_hi"], dish_p, loc=(0.24, 0, 0), rot=(0, math.pi / 2, 0), bevel_w=0.005)
    add_mesh(bm_cyl_x(0.24, 0.18, -0.26, 0.02, 16), "T_DishCounter", P["ml_olive"], dish_p, bevel_w=0.008)
    # 3 tripod struts converging on glowing cyan EMP wave emitter
    for k in range(3):
        a = k * 2.0 * math.pi / 3.0
        add_mesh(bm_lightning_bolt((0.20, math.cos(a) * 0.48, math.sin(a) * 0.48), (0.56, 0.0, 0.0), jitter=0.001, segs=2, r=0.024),
                 f"T_Tripod{k}", P["ml_dark"], dish_p, bevel_w=0.0)
    add_mesh(bm_cyl_x(0.055, 0.032, 0.0, 0.52, 12), "T_FeedArm", P["ml_steel"], dish_p, bevel_w=0.004)
    add_mesh(bm_sphere(0.135, 3), "T_EMPEmitter", P["glow_cyan"], dish_p, loc=(0.56, 0.0, 0.0), bevel_w=0.0)
    add_mesh(bm_ring_z(0.20, 0.16, -0.02, 0.02, 20), "T_EMPRing", P["glow_cyan"], dish_p, loc=(0.44, 0, 0), rot=(0, math.pi / 2, 0), bevel_w=0.002)

    add_point_light("L_Turret", turret, (0.55, 0.0, 0.80), GLOW_LIGHT_RGB["glow_cyan"], energy=36.0, radius=0.24)
    return root, turret


def build_military_splash(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_military_pedestal(base, P, "ml_red", low=False, sandbags=True)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Armored MLRS launcher turret + twin 6-tube (3x2) missile pods with red warheads + central tracker dome
    add_mesh(bm_sloped_hull(0.96, 1.00, 0.78), "T_BaseHull", P["ml_olive"], turret, bevel_w=0.014)
    add_mesh(bm_frustum(16, 0.22, 0.14, 0.36, 0.62), "T_TrackerPed", P["ml_steel"], turret, loc=(0.06, 0, 0.0), bevel_w=0.008)
    add_mesh(bm_sphere(0.16, 2), "T_TrackerDome", P["ml_tan"], turret, loc=(0.06, 0, 0.64), bevel_w=0.0)
    add_mesh(bm_box(0.24, 0.76, 0.26), "T_BlastShield", P["ml_dark"], turret, loc=(-0.56, 0, 0.26), bevel_w=0.008)

    pod_p = make_empty("T_PodPivot", turret, (0.04, 0.0, 0.48), (0.0, math.radians(-22.0), 0.0))
    for sy in (-0.42, 0.42):
        add_mesh(bm_box(0.92, 0.42, 0.38), f"T_Pod_{int(sy*10)}", P["ml_olive_hi"], pod_p, loc=(0.04, sy, 0.06), bevel_w=0.012)
        add_mesh(bm_box(0.08, 0.44, 0.40), f"T_PodRim_{int(sy*10)}", P["ml_steel"], pod_p, loc=(0.48, sy, 0.06), bevel_w=0.006)
        add_mesh(bm_box(0.46, 0.44, 0.05), f"T_PodStripe_{int(sy*10)}", P["ml_yellow"], pod_p, loc=(0.04, sy, 0.24), bevel_w=0.003)
        # 3x2 = 6 protruding red missile warheads per pod!
        for dy in (-0.12, 0.0, 0.12):
            for dz in (-0.08, 0.08):
                add_mesh(bm_cyl_x(0.046, 0.014, 0.46, 0.66, 12), f"T_Msl_{int(sy*10)}_{int(dy*100)}_{int(dz*100)}",
                         P["ml_red"], pod_p, loc=(0, sy + dy, 0.06 + dz), bevel_w=0.002)

    return root, turret


def build_military_tesla(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_military_pedestal(base, P, "ml_yellow", low=False, sandbags=True, glow_key="glow_arc")
    turret = make_empty("Turret", root, (0, 0, pz))

    # Tactical armored shock-cannon turret + twin armored side capacitor banks with copper cables + 4 glowing accelerator rings
    add_mesh(bm_sloped_hull(1.06, 1.02, 0.96), "T_ShockHull", P["ml_olive"], turret, bevel_w=0.016)
    add_mesh(bm_box(0.44, 0.46, 0.10), "T_TopPlate", P["ml_steel"], turret, loc=(-0.10, 0, 0.50), bevel_w=0.008)

    for sy in (-0.50, 0.50):
        add_mesh(bm_box(0.68, 0.22, 0.34), f"T_CapBank_{int(sy*10)}", P["ml_steel"], turret, loc=(-0.10, sy, 0.28), bevel_w=0.010)
        add_mesh(bm_box(0.44, 0.05, 0.12), f"T_CapGlow_{int(sy*10)}", P["glow_arc"], turret, loc=(-0.10, sy * 1.24, 0.28), bevel_w=0.003)
        # Heavy copper power conduit feeding forward barrel
        add_mesh(bm_cyl_x(0.042, 0.042, 0.20, 0.62, 10), f"T_Cable_{int(sy*10)}", P["sf_copper"], turret, loc=(0, sy * 0.72, 0.24), bevel_w=0.003)

    # Segmented electromagnetic shock barrel with 4 bright induction coils + arcing emitter orb
    add_mesh(bm_cyl_x(0.11, 0.075, 0.32, 1.32, 16), "T_ShockCore", P["ml_dark"], turret, loc=(0, 0, 0.29), bevel_w=0.006)
    for idx, rx in enumerate([0.52, 0.72, 0.92, 1.12]):
        rr = 0.24 - idx * 0.025
        add_mesh(bm_cyl_x(rr, rr, rx - 0.04, rx + 0.04, 20), f"T_IndCoil{idx}", P["glow_arc"], turret, loc=(0, 0, 0.29), bevel_w=0.005)
        add_mesh(bm_cyl_x(rr + 0.02, rr + 0.02, rx - 0.07, rx - 0.035, 18), f"T_IndCap{idx}", P["sf_copper"], turret, loc=(0, 0, 0.29), bevel_w=0.004)
    add_mesh(bm_sphere(0.145, 3), "T_EmitterOrb", P["glow_arc"], turret, loc=(1.36, 0.0, 0.29), bevel_w=0.0)

    add_point_light("L_Turret", turret, (0.95, 0.0, 0.50), GLOW_LIGHT_RGB["glow_arc"], energy=40.0, radius=0.22)
    return root, turret


def build_military_sniper(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_military_pedestal(base, P, "ml_tan", low=True, sandbags=True)
    turret = make_empty("Turret", root, (0, 0, pz))

    # Modern SPG howitzer turret with bustle rack, commander cupola, thermal optics, fume extractor & muzzle brake
    add_mesh(bm_sloped_hull(1.24, 1.00, 0.90), "T_SPG_Hull", P["ml_olive"], turret, loc=(-0.10, 0, 0), bevel_w=0.016)
    add_mesh(bm_box(0.42, 0.72, 0.34, taper=0.90), "T_Bustle", P["ml_olive_hi"], turret, loc=(-0.74, 0, 0.26), bevel_w=0.012)
    add_mesh(bm_box(0.16, 0.64, 0.22), "T_Rack", P["ml_tan"], turret, loc=(-0.98, 0, 0.28), bevel_w=0.008)
    add_mesh(bm_frustum(14, 0.20, 0.18, 0.44, 0.58), "T_Cupola", P["ml_steel"], turret, loc=(-0.22, -0.18, 0.0), bevel_w=0.008)
    # Thermal targeting optics pod with orange/amber lens
    add_mesh(bm_box(0.22, 0.18, 0.14), "T_ThermalPod", P["ml_steel"], turret, loc=(0.14, 0.22, 0.50), bevel_w=0.006)
    add_mesh(bm_box(0.05, 0.12, 0.08), "T_ThermalLens", P["glow_gold"], turret, loc=(0.25, 0.22, 0.50), bevel_w=0.002)

    # Heavy mantlet + long rifled artillery barrel + cylindrical fume extractor + slotted muzzle brake
    add_mesh(bm_box(0.28, 0.48, 0.32), "T_Mantlet", P["ml_steel"], turret, loc=(0.46, 0, 0.26), bevel_w=0.010)
    bp = make_empty("T_GunPivot", turret, (0.44, 0.0, 0.27), (0.0, math.radians(-8.0), 0.0))
    add_mesh(bm_cyl_x(0.125, 0.075, -0.05, 1.18, 20), "T_ArtBarrel", P["ml_olive_hi"], bp, bevel_w=0.006)
    add_mesh(bm_cyl_x(0.145, 0.145, 0.34, 0.64, 20), "T_FumeExtractor", P["ml_steel"], bp, bevel_w=0.008)
    add_mesh(bm_box(0.28, 0.22, 0.16), "T_MuzzleBrake", P["ml_dark"], bp, loc=(1.26, 0, 0), bevel_w=0.008)
    add_mesh(bm_box(0.06, 0.24, 0.06), "T_BrakeSlot", P["ml_tan"], bp, loc=(1.26, 0, 0), bevel_w=0.002)

    return root, turret


def build_military_venom(P):
    root = make_empty("TowerRoot")
    base = make_empty("Base", root)
    pz = add_military_pedestal(base, P, "ml_yellow", low=False, sandbags=True, glow_key="glow_lime")
    turret = make_empty("Turret", root, (0, 0, pz))

    # Armored chemical mortar turret + twin pressurized gas cylinders with lime bands & braided hoses + heavy chem-mortar
    add_mesh(bm_sloped_hull(0.98, 0.96, 0.88), "T_ChemHull", P["ml_olive"], turret, bevel_w=0.016)
    for sy in (-0.48, 0.48):
        add_mesh(bm_cyl_x(0.18, 0.18, -0.44, 0.22, 18), f"T_GasTank_{int(sy*10)}", P["ml_tan"], turret, loc=(0, sy, 0.30), bevel_w=0.008)
        add_mesh(bm_cyl_x(0.195, 0.195, -0.22, -0.02, 18), f"T_GasGlow_{int(sy*10)}", P["glow_lime"], turret, loc=(0, sy, 0.30), bevel_w=0.004)
        for rx in (-0.42, 0.20):
            add_mesh(bm_cyl_x(0.205, 0.205, rx - 0.035, rx + 0.035, 18), f"T_TankStrap_{int(sy*10)}_{int(rx*10)}", P["ml_dark"], turret, loc=(0, sy, 0.30), bevel_w=0.004)
        add_mesh(bm_cyl_x(0.05, 0.05, 0.22, 0.50, 10), f"T_ChemHose_{int(sy*10)}", P["ml_dark"], turret, loc=(0, sy * 0.72, 0.26), bevel_w=0.003)

    bp = make_empty("T_ChemPivot", turret, (0.06, 0.0, 0.38), (0.0, math.radians(-22.0), 0.0))
    add_mesh(bm_cyl_x(0.23, 0.20, -0.18, 0.92, 20), "T_ChemTube", P["ml_steel"], bp, bevel_w=0.012)
    add_mesh(bm_cyl_x(0.25, 0.25, 0.34, 0.44, 20), "T_ChemCollar", P["ml_yellow"], bp, bevel_w=0.006)
    add_mesh(bm_cyl_x(0.22, 0.27, 0.88, 1.06, 20), "T_ChemBell", P["ml_dark"], bp, bevel_w=0.008)
    add_mesh(bm_cyl_x(0.18, 0.18, 1.02, 1.08, 18), "T_ChemGlow", P["glow_lime"], bp, bevel_w=0.003)

    add_point_light("L_Turret", turret, (0.75, 0.0, 0.65), GLOW_LIGHT_RGB["glow_lime"], energy=34.0, radius=0.22)
    return root, turret


BUILDERS = {
    ("scifi", "rapid"): build_scifi_rapid,
    ("scifi", "slow"): build_scifi_slow,
    ("scifi", "splash"): build_scifi_splash,
    ("scifi", "tesla"): build_scifi_tesla,
    ("scifi", "sniper"): build_scifi_sniper,
    ("scifi", "venom"): build_scifi_venom,
    ("fantasy", "rapid"): build_fantasy_rapid,
    ("fantasy", "slow"): build_fantasy_slow,
    ("fantasy", "splash"): build_fantasy_splash,
    ("fantasy", "tesla"): build_fantasy_tesla,
    ("fantasy", "sniper"): build_fantasy_sniper,
    ("fantasy", "venom"): build_fantasy_venom,
    ("military", "rapid"): build_military_rapid,
    ("military", "slow"): build_military_slow,
    ("military", "splash"): build_military_splash,
    ("military", "tesla"): build_military_tesla,
    ("military", "sniper"): build_military_sniper,
    ("military", "venom"): build_military_venom,
}


# ======================== SCENE, STUDIO LIGHTING & RENDER LOOP ========================

def setup_scene_once():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene

    # Isometric orthographic camera matching src/render.rs (SLOPE = 0.48 -> pitch = 28.685 deg)
    cam_data = bpy.data.cameras.new("IsoCam")
    cam_data.type = "ORTHO"
    cam_data.ortho_scale = 4.15
    cam_data.clip_start = 0.1
    cam_data.clip_end = 100.0
    cam_obj = bpy.data.objects.new("IsoCam", cam_data)
    scene.collection.objects.link(cam_obj)

    target = Vector((0.0, 0.0, 0.84))
    d_xy = 4.8
    d_z = math.sqrt(2.0) * d_xy * math.tan(math.asin(0.48))
    cam_obj.location = Vector((d_xy, -d_xy, target.z + d_z))
    cam_obj.rotation_euler = (target - cam_obj.location).to_track_quat("-Z", "Y").to_euler()
    scene.camera = cam_obj

    # Dramatic AAA 3-point studio lighting + crisp rim backlight
    def add_sun(name, energy, color, angle_deg, loc, look_at):
        ld = bpy.data.lights.new(name, "SUN")
        ld.energy = energy
        ld.color = color
        ld.angle = math.radians(angle_deg)
        lo = bpy.data.objects.new(name, ld)
        scene.collection.objects.link(lo)
        lo.location = loc
        lo.rotation_euler = (Vector(look_at) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()

    # Warm crisp key light (upper left-front)
    add_sun("KeySun", 4.6, (1.0, 0.95, 0.88), 11.0, (4.8, -2.4, 8.2), (0, 0, 0.8))
    # Cool blue-slate shadow fill (right-front)
    add_sun("FillSun", 1.35, (0.46, 0.66, 1.0), 34.0, (-5.2, -3.4, 4.0), (0, 0, 0.8))
    # Bright ice-white silhouette rim backlight
    add_sun("RimSun", 3.8, (0.74, 0.88, 1.0), 14.0, (-4.2, 5.2, 5.4), (0, 0, 0.8))

    # Deep navy studio world ambient so dark crevices stay rich & dramatic
    world = bpy.data.worlds.new("StudioWorld")
    scene.world = world
    bg = next((n for n in world.node_tree.nodes if n.type == "BACKGROUND"), None)
    if bg:
        bg.inputs["Color"].default_value = (0.045, 0.068, 0.115, 1.0)
        bg.inputs["Strength"].default_value = 0.72

    scene.render.engine = "BLENDER_EEVEE"
    scene.render.film_transparent = True
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.resolution_x = 320
    scene.render.resolution_y = 320
    scene.render.resolution_percentage = 100
    if hasattr(scene.eevee, "taa_render_samples"):
        scene.eevee.taa_render_samples = 24
    if hasattr(scene.view_settings, "view_transform"):
        scene.view_settings.view_transform = "AgX"
    try:
        scene.view_settings.look = "AgX - Medium High Contrast"
    except Exception:
        pass

    return build_palette()


def collect_hierarchy(obj):
    out = [obj]
    for c in obj.children:
        out.extend(collect_hierarchy(c))
    return out


def remove_hierarchy(root):
    objs = collect_hierarchy(root)
    meshes = [o.data for o in objs if o.type == "MESH" and o.data is not None]
    lights = [o.data for o in objs if o.type == "LIGHT" and o.data is not None]
    for o in objs:
        bpy.data.objects.remove(o, do_unlink=True)
    for m in meshes:
        if m.users == 0:
            bpy.data.meshes.remove(m)
    for l in lights:
        if l.users == 0:
            bpy.data.lights.remove(l)


def render_one_tower(theme, kind, palette, count=32, export_glb=True):
    os.makedirs(MODELS_DIR, exist_ok=True)
    out_dir = os.path.join(FRAMES_ROOT, f"{theme}_{kind}")
    os.makedirs(out_dir, exist_ok=True)

    root, turret = BUILDERS[(theme, kind)](palette)

    glb_bytes = 0
    if export_glb:
        bpy.ops.object.select_all(action="DESELECT")
        objs = [o for o in collect_hierarchy(root) if o.type != "LIGHT"]
        for o in objs:
            o.select_set(True)
        bpy.context.view_layer.objects.active = root
        glb_path = os.path.join(MODELS_DIR, f"tower_{theme}_{kind}.glb")
        bpy.ops.export_scene.gltf(
            filepath=glb_path,
            export_format="GLB",
            use_selection=True,
            export_apply=True,
        )
        glb_bytes = os.path.getsize(glb_path)

    scene = bpy.context.scene
    for k in range(count):
        ang = -k * (2.0 * math.pi / count)
        turret.rotation_euler = Euler((0.0, 0.0, ang), "XYZ")
        scene.render.filepath = os.path.join(out_dir, f"frame_{k:02d}.png")
        bpy.ops.render.render(write_still=True)

    remove_hierarchy(root)
    print(f"DONE_TOWER {theme}_{kind} glb_bytes={glb_bytes} frames={count}", flush=True)


def main():
    args = sys.argv
    count = 32
    if "--frames" in args:
        idx = args.index("--frames")
        if idx + 1 < len(args):
            count = int(args[idx + 1])

    targets = []
    if "--only" in args:
        idx = args.index("--only")
        if idx + 1 < len(args):
            for tok in args[idx + 1].split(","):
                t, k = tok.strip().split("_", 1)
                targets.append((t, k))
    elif "--theme" in args:
        idx = args.index("--theme")
        if idx + 1 < len(args):
            t = args[idx + 1].strip()
            targets = [(t, k) for k in KINDS]
    else:
        targets = [(t, k) for t in THEMES for k in KINDS]

    palette = setup_scene_once()
    for theme, kind in targets:
        render_one_tower(theme, kind, palette, count=count, export_glb=(count >= 32))


if __name__ == "__main__":
    main()

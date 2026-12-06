"""Build and render a modular hard-surface 3D Sci-Fi Dual Laser Turret in Blender 5.3."""
import math
import os
import sys
import bpy
import bmesh
from mathutils import Euler, Matrix, Vector

GLB_OUT = r"z:\Game\assets\models\tower_scifi_rapid.glb"
SCRATCH_OUT = r"C:\Users\mayko\.gemini\antigravity\brain\aff09011-7344-4265-834d-874ac3d9d5ee\scratch"
FRAMES_OUT = os.path.join(SCRATCH_OUT, "rapid_frames")


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def set_bsdf_input(bsdf, name, value):
    if name in bsdf.inputs:
        bsdf.inputs[name].default_value = value


def make_stone_material(name):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()

    out = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    set_bsdf_input(bsdf, "Metallic", 0.05)
    set_bsdf_input(bsdf, "Specular IOR Level", 0.35)

    tex_coord = nt.nodes.new("ShaderNodeTexCoord")
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 9.0
    noise.inputs["Detail"].default_value = 8.0
    noise.inputs["Roughness"].default_value = 0.65

    vor = nt.nodes.new("ShaderNodeTexVoronoi")
    vor.inputs["Scale"].default_value = 7.5
    vor.feature = "DISTANCE_TO_EDGE"

    mix_col = nt.nodes.new("ShaderNodeMix")
    mix_col.data_type = "RGBA"
    mix_col.inputs["A"].default_value = (0.085, 0.10, 0.125, 1.0)
    mix_col.inputs["B"].default_value = (0.145, 0.168, 0.205, 1.0)

    ramp_r = nt.nodes.new("ShaderNodeValToRGB")
    ramp_r.color_ramp.elements[0].position = 0.25
    ramp_r.color_ramp.elements[0].color = (0.62, 0.62, 0.62, 1.0)
    ramp_r.color_ramp.elements[1].position = 0.80
    ramp_r.color_ramp.elements[1].color = (0.88, 0.88, 0.88, 1.0)

    math_bump = nt.nodes.new("ShaderNodeMath")
    math_bump.operation = "MULTIPLY_ADD"
    math_bump.inputs[1].default_value = 0.55

    bump = nt.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.22
    bump.inputs["Distance"].default_value = 0.03

    nt.links.new(tex_coord.outputs["Object"], noise.inputs["Vector"])
    nt.links.new(tex_coord.outputs["Object"], vor.inputs["Vector"])
    nt.links.new(noise.outputs["Fac"], mix_col.inputs["Factor"])
    nt.links.new(mix_col.outputs["Result"], bsdf.inputs["Base Color"])
    nt.links.new(noise.outputs["Fac"], ramp_r.inputs["Fac"])
    nt.links.new(ramp_r.outputs["Color"], bsdf.inputs["Roughness"])
    nt.links.new(vor.outputs["Distance"], math_bump.inputs[0])
    nt.links.new(noise.outputs["Fac"], math_bump.inputs[2])
    nt.links.new(math_bump.outputs["Value"], bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    return mat


def make_armor_material(name, base_col, metallic, rough_min, rough_max, bump_strength):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()

    out = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    set_bsdf_input(bsdf, "Metallic", metallic)
    set_bsdf_input(bsdf, "Specular IOR Level", 0.55)

    tex_coord = nt.nodes.new("ShaderNodeTexCoord")
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 14.0
    noise.inputs["Detail"].default_value = 6.0
    noise.inputs["Roughness"].default_value = 0.55

    ao = nt.nodes.new("ShaderNodeAmbientOcclusion")
    ao.samples = 8
    ao.inputs["Distance"].default_value = 0.28
    ao.inputs["Color"].default_value = base_col

    ao_dark = nt.nodes.new("ShaderNodeMix")
    ao_dark.data_type = "RGBA"
    ao_dark.blend_type = "MULTIPLY"
    ao_dark.inputs["Factor"].default_value = 0.72
    ao_dark.inputs["A"].default_value = base_col

    ramp_r = nt.nodes.new("ShaderNodeValToRGB")
    ramp_r.color_ramp.elements[0].position = 0.25
    ramp_r.color_ramp.elements[0].color = (rough_min, rough_min, rough_min, 1.0)
    ramp_r.color_ramp.elements[1].position = 0.78
    ramp_r.color_ramp.elements[1].color = (rough_max, rough_max, rough_max, 1.0)

    bump = nt.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = bump_strength
    bump.inputs["Distance"].default_value = 0.015

    nt.links.new(tex_coord.outputs["Object"], noise.inputs["Vector"])
    nt.links.new(ao.outputs["AO"], ao_dark.inputs["B"])
    nt.links.new(ao_dark.outputs["Result"], bsdf.inputs["Base Color"])
    nt.links.new(noise.outputs["Fac"], ramp_r.inputs["Fac"])
    nt.links.new(ramp_r.outputs["Color"], bsdf.inputs["Roughness"])
    nt.links.new(noise.outputs["Fac"], bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    return mat


def make_gunmetal_material(name):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    set_bsdf_input(bsdf, "Base Color", (0.075, 0.095, 0.125, 1.0))
    set_bsdf_input(bsdf, "Metallic", 0.78)
    set_bsdf_input(bsdf, "Roughness", 0.50)
    return mat


def make_glow_material(name):
    mat = bpy.data.materials.new(name)
    nt = mat.node_tree
    bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    set_bsdf_input(bsdf, "Base Color", (0.02, 0.58, 0.98, 1.0))
    set_bsdf_input(bsdf, "Roughness", 0.12)
    set_bsdf_input(bsdf, "Emission Color", (0.0, 0.74, 1.0, 1.0))
    set_bsdf_input(bsdf, "Emission Strength", 4.2)
    return mat


def make_empty(name, parent=None, loc=(0.0, 0.0, 0.0)):
    obj = bpy.data.objects.new(name, None)
    bpy.context.scene.collection.objects.link(obj)
    obj.empty_display_type = "PLAIN_AXES"
    obj.empty_display_size = 0.25
    obj.location = loc
    if parent is not None:
        obj.parent = parent
    return obj


def finalize_mesh(bm, name, mat, parent, loc=(0.0, 0.0, 0.0), rot=(0.0, 0.0, 0.0), bevel_w=0.018, bevel_segs=2):
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name + "_Mesh")
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj.parent = parent
    obj.location = loc
    obj.rotation_euler = Euler(rot, "XYZ")
    obj.data.materials.append(mat)

    for poly in mesh.polygons:
        poly.use_smooth = True

    if bevel_w > 0.0:
        bev = obj.modifiers.new("Bevel", "BEVEL")
        bev.width = bevel_w
        bev.segments = bevel_segs
        bev.limit_method = "ANGLE"
        bev.angle_limit = math.radians(28.0)

    wn = obj.modifiers.new("WeightedNormal", "WEIGHTED_NORMAL")
    wn.keep_sharp = True
    return obj


def bm_frustum(segs, r_bot, r_top, z_bot, z_top, rot_offset=0.0):
    bm = bmesh.new()
    v_bot = [
        bm.verts.new((math.cos(rot_offset + i * 2.0 * math.pi / segs) * r_bot,
                      math.sin(rot_offset + i * 2.0 * math.pi / segs) * r_bot, z_bot))
        for i in range(segs)
    ]
    v_top = [
        bm.verts.new((math.cos(rot_offset + i * 2.0 * math.pi / segs) * r_top,
                      math.sin(rot_offset + i * 2.0 * math.pi / segs) * r_top, z_top))
        for i in range(segs)
    ]
    bm.faces.new(list(reversed(v_bot)))
    bm.faces.new(v_top)
    for i in range(segs):
        j = (i + 1) % segs
        bm.faces.new([v_bot[i], v_bot[j], v_top[j], v_top[i]])
    return bm


def bm_box(sx, sy, sz, center=(0.0, 0.0, 0.0), taper_top=1.0):
    bm = bmesh.new()
    hx, hy, hz = sx * 0.5, sy * 0.5, sz * 0.5
    cx, cy, cz = center
    b = [
        bm.verts.new((cx - hx, cy - hy, cz - hz)),
        bm.verts.new((cx + hx, cy - hy, cz - hz)),
        bm.verts.new((cx + hx, cy + hy, cz - hz)),
        bm.verts.new((cx - hx, cy + hy, cz - hz)),
    ]
    t = [
        bm.verts.new((cx - hx * taper_top, cy - hy * taper_top, cz + hz)),
        bm.verts.new((cx + hx * taper_top, cy - hy * taper_top, cz + hz)),
        bm.verts.new((cx + hx * taper_top, cy + hy * taper_top, cz + hz)),
        bm.verts.new((cx - hx * taper_top, cy + hy * taper_top, cz + hz)),
    ]
    bm.faces.new([b[3], b[2], b[1], b[0]])
    bm.faces.new([t[0], t[1], t[2], t[3]])
    for i in range(4):
        j = (i + 1) % 4
        bm.faces.new([b[i], b[j], t[j], t[i]])
    return bm


def bm_cyl_x(r1, r2, x0, x1, segs=24):
    bm = bmesh.new()
    v0 = [
        bm.verts.new((x0, math.cos(i * 2.0 * math.pi / segs) * r1, math.sin(i * 2.0 * math.pi / segs) * r1))
        for i in range(segs)
    ]
    v1 = [
        bm.verts.new((x1, math.cos(i * 2.0 * math.pi / segs) * r2, math.sin(i * 2.0 * math.pi / segs) * r2))
        for i in range(segs)
    ]
    bm.faces.new(list(reversed(v0)))
    bm.faces.new(v1)
    for i in range(segs):
        j = (i + 1) % segs
        bm.faces.new([v0[i], v0[j], v1[j], v1[i]])
    return bm


def bm_sloped_hull():
    """Create a beveled hard-surface armored gun housing pointing along +X."""
    bm = bmesh.new()
    # Bottom footprint (z=0.0): rear chamfered box, front tapered nose
    b = [
        bm.verts.new((-0.56, -0.34, 0.0)),
        bm.verts.new((-0.34, -0.46, 0.0)),
        bm.verts.new((0.36, -0.42, 0.0)),
        bm.verts.new((0.50, -0.26, 0.0)),
        bm.verts.new((0.50, 0.26, 0.0)),
        bm.verts.new((0.36, 0.42, 0.0)),
        bm.verts.new((-0.34, 0.46, 0.0)),
        bm.verts.new((-0.56, 0.34, 0.0)),
    ]
    # Mid shoulder (z=0.34)
    m = [
        bm.verts.new((-0.54, -0.32, 0.34)),
        bm.verts.new((-0.32, -0.44, 0.34)),
        bm.verts.new((0.38, -0.39, 0.32)),
        bm.verts.new((0.48, -0.22, 0.30)),
        bm.verts.new((0.48, 0.22, 0.30)),
        bm.verts.new((0.38, 0.39, 0.32)),
        bm.verts.new((-0.32, 0.44, 0.34)),
        bm.verts.new((-0.54, 0.32, 0.34)),
    ]
    # Sloped upper roof (z=0.56 rear -> z=0.45 front)
    t = [
        bm.verts.new((-0.44, -0.24, 0.56)),
        bm.verts.new((-0.24, -0.30, 0.57)),
        bm.verts.new((0.28, -0.27, 0.50)),
        bm.verts.new((0.42, -0.16, 0.44)),
        bm.verts.new((0.42, 0.16, 0.44)),
        bm.verts.new((0.28, 0.27, 0.50)),
        bm.verts.new((-0.24, 0.30, 0.57)),
        bm.verts.new((-0.44, 0.24, 0.56)),
    ]
    bm.faces.new(list(reversed(b)))
    bm.faces.new(t)
    n = len(b)
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new([b[i], b[j], m[j], m[i]])
        bm.faces.new([m[i], m[j], t[j], t[i]])
    return bm


def build_tower():
    mat_stone = make_stone_material("Mat_StonePlinth")
    mat_dark = make_armor_material("Mat_DarkArmor", (0.12, 0.165, 0.23, 1.0), 0.86, 0.28, 0.44, 0.025)
    mat_light = make_armor_material("Mat_LightSteel", (0.37, 0.44, 0.53, 1.0), 0.90, 0.22, 0.35, 0.02)
    mat_gun = make_gunmetal_material("Mat_Gunmetal")
    mat_glow = make_glow_material("Mat_CyanGlow")

    root = make_empty("TowerRoot")
    base = make_empty("Base", root, (0.0, 0.0, 0.0))
    turret = make_empty("Turret", root, (0.0, 0.0, 1.15))

    # --- BASE (stationary) ---
    # 1. Heavy octagonal stone foundation plinth
    finalize_mesh(
        bm_frustum(8, 1.18, 1.08, 0.0, 0.26, math.pi / 8.0),
        "Base_StoneFoundation",
        mat_stone,
        base,
        bevel_w=0.025,
    )
    # Stone lip trim
    finalize_mesh(
        bm_frustum(8, 1.06, 0.98, 0.25, 0.33, math.pi / 8.0),
        "Base_StoneCap",
        mat_dark,
        base,
        bevel_w=0.015,
    )

    # 2. Front-right armored access steps (3 treads facing forward-right +X,-Y)
    step_ang = -math.pi / 4.0
    step_dir = Vector((math.cos(step_ang), math.sin(step_ang), 0.0))
    for s in range(3):
        dist = 1.16 - s * 0.12
        sz = 0.09 + s * 0.08
        pos = step_dir * dist + Vector((0.0, 0.0, sz * 0.5))
        finalize_mesh(
            bm_box(0.24, 0.42, sz),
            f"Base_Step_{s}",
            mat_light if s == 2 else mat_dark,
            base,
            loc=tuple(pos),
            rot=(0.0, 0.0, step_ang),
            bevel_w=0.010,
        )

    # 3. Main tapered octagonal armored core
    finalize_mesh(
        bm_frustum(8, 0.92, 0.70, 0.30, 0.96, math.pi / 8.0),
        "Base_ArmorCore",
        mat_dark,
        base,
        bevel_w=0.020,
    )

    # 4. Six radial beveled titanium buttress armor ribs + recessed cyan glow slits + rivets
    for k in range(6):
        ang = k * (2.0 * math.pi / 6.0) + math.pi / 6.0
        ca, sa = math.cos(ang), math.sin(ang)
        # Buttress rib block angled inward
        bm_rib = bm_box(0.28, 0.24, 0.66, taper_top=0.78)
        finalize_mesh(
            bm_rib,
            f"Base_Buttress_{k}",
            mat_light,
            base,
            loc=(ca * 0.84, sa * 0.84, 0.57),
            rot=(0.0, -0.18, ang),
            bevel_w=0.016,
        )
        # Dark recessed frame + glowing cyan energy slit on outer rib face
        finalize_mesh(
            bm_box(0.06, 0.11, 0.38),
            f"Base_SlitFrame_{k}",
            mat_gun,
            base,
            loc=(ca * 0.945, sa * 0.945, 0.56),
            rot=(0.0, -0.18, ang),
            bevel_w=0.005,
        )
        finalize_mesh(
            bm_box(0.04, 0.065, 0.31),
            f"Base_GlowSlit_{k}",
            mat_glow,
            base,
            loc=(ca * 0.96, sa * 0.96, 0.56),
            rot=(0.0, -0.18, ang),
            bevel_w=0.004,
        )
        # Top corner hex bolt
        finalize_mesh(
            bm_frustum(6, 0.036, 0.030, -0.02, 0.02),
            f"Base_Bolt_{k}",
            mat_gun,
            base,
            loc=(ca * 0.78, sa * 0.78, 0.91),
            rot=(0.0, 0.0, ang),
            bevel_w=0.004,
        )

    # 5. Stepped circular turret bearing ring + 12 collar bolts
    finalize_mesh(
        bm_frustum(32, 0.72, 0.66, 0.94, 1.07),
        "Base_BearingOuter",
        mat_light,
        base,
        bevel_w=0.014,
    )
    finalize_mesh(
        bm_frustum(32, 0.56, 0.54, 1.05, 1.16),
        "Base_BearingInner",
        mat_gun,
        base,
        bevel_w=0.010,
    )
    for b in range(12):
        ba = b * (2.0 * math.pi / 12.0)
        finalize_mesh(
            bm_frustum(6, 0.024, 0.020, 0.0, 0.028),
            f"Base_CollarBolt_{b}",
            mat_dark,
            base,
            loc=(math.cos(ba) * 0.62, math.sin(ba) * 0.62, 1.06),
            bevel_w=0.003,
        )

    # --- TURRET (rotates cleanly around Z at pivot (0,0,1.15)) ---
    # 1. Turret swivel ring
    finalize_mesh(
        bm_frustum(28, 0.50, 0.46, -0.02, 0.08),
        "Turret_SwivelCollar",
        mat_dark,
        turret,
        bevel_w=0.010,
    )

    # 2. Sloped armored main gun housing
    finalize_mesh(
        bm_sloped_hull(),
        "Turret_MainHousing",
        mat_dark,
        turret,
        bevel_w=0.018,
    )

    # 3. Stepped top light-steel cheek armor plates (left & right)
    for side_idx, sy in enumerate([-0.24, 0.24]):
        finalize_mesh(
            bm_box(0.62, 0.19, 0.09, taper_top=0.86),
            f"Turret_TopPlate_{side_idx}",
            mat_light,
            turret,
            loc=(-0.05, sy, 0.53),
            rot=(0.0, 0.14, 0.0),
            bevel_w=0.012,
        )

    # 4. Side louver cooling vents (3 angled slats per side)
    for side_idx, sy in enumerate([-0.42, 0.42]):
        tilt = 0.25 if sy > 0 else -0.25
        for v in range(3):
            finalize_mesh(
                bm_box(0.11, 0.07, 0.16),
                f"Turret_Vent_{side_idx}_{v}",
                mat_light,
                turret,
                loc=(-0.20 + v * 0.15, sy, 0.21),
                rot=(tilt, 0.0, 0.0),
                bevel_w=0.006,
            )

    # 5. Dual rear cylindrical power canisters
    for c_idx, cy in enumerate([-0.21, 0.21]):
        finalize_mesh(
            bm_cyl_x(0.11, 0.10, -0.72, -0.45, 20),
            f"Turret_Canister_{c_idx}",
            mat_light,
            turret,
            loc=(0.0, cy, 0.24),
            bevel_w=0.008,
        )
        finalize_mesh(
            bm_cyl_x(0.065, 0.065, -0.74, -0.70, 16),
            f"Turret_CanisterGlow_{c_idx}",
            mat_glow,
            turret,
            loc=(0.0, cy, 0.24),
            bevel_w=0.004,
        )

    # 6. Recessed dorsal cyan energy capacitor bay + protective roll-bars
    finalize_mesh(
        bm_box(0.32, 0.20, 0.07),
        "Turret_CoreBay",
        mat_gun,
        turret,
        loc=(-0.04, 0.0, 0.51),
        rot=(0.0, 0.14, 0.0),
        bevel_w=0.008,
    )
    finalize_mesh(
        bm_cyl_x(0.058, 0.058, -0.16, 0.10, 18),
        "Turret_CoreCell",
        mat_glow,
        turret,
        loc=(0.0, 0.0, 0.56),
        rot=(0.0, 0.14, 0.0),
        bevel_w=0.004,
    )
    for bar_idx, bx in enumerate([-0.10, 0.04]):
        finalize_mesh(
            bm_box(0.03, 0.24, 0.04),
            f"Turret_RollBar_{bar_idx}",
            mat_light,
            turret,
            loc=(bx, 0.0, 0.60),
            rot=(0.0, 0.14, 0.0),
            bevel_w=0.005,
        )

    # 7. Twin heavy laser barrels + breech + cooling collars + glowing tubes + magnetic rail fins + muzzle brakes
    for b_idx, by in enumerate([-0.21, 0.21]):
        bz = 0.27
        # Armored breech cuff
        finalize_mesh(
            bm_cyl_x(0.135, 0.125, 0.34, 0.62, 20),
            f"Turret_Breech_{b_idx}",
            mat_light,
            turret,
            loc=(0.0, by, bz),
            bevel_w=0.008,
        )
        # Inner glowing laser plasma barrel core
        finalize_mesh(
            bm_cyl_x(0.068, 0.064, 0.58, 1.44, 20),
            f"Turret_LaserTube_{b_idx}",
            mat_glow,
            turret,
            loc=(0.0, by, bz),
            bevel_w=0.004,
        )
        # 3 brushed titanium cooling rings around glowing barrel
        for r_idx, rx in enumerate([0.74, 0.96, 1.18]):
            finalize_mesh(
                bm_cyl_x(0.095, 0.095, rx, rx + 0.065, 20),
                f"Turret_Ring_{b_idx}_{r_idx}",
                mat_light,
                turret,
                loc=(0.0, by, bz),
                bevel_w=0.006,
            )
        # Top & bottom dark magnetic rail fins framing each glowing barrel
        for f_idx, fz in enumerate([-0.088, 0.088]):
            finalize_mesh(
                bm_box(0.76, 0.045, 0.036),
                f"Turret_RailFin_{b_idx}_{f_idx}",
                mat_dark,
                turret,
                loc=(0.98, by, bz + fz),
                bevel_w=0.005,
            )
        # Stepped flared muzzle brake + glowing tip bore
        finalize_mesh(
            bm_cyl_x(0.105, 0.115, 1.36, 1.50, 20),
            f"Turret_MuzzleBrake_{b_idx}",
            mat_light,
            turret,
            loc=(0.0, by, bz),
            bevel_w=0.007,
        )
        finalize_mesh(
            bm_cyl_x(0.065, 0.065, 1.49, 1.515, 16),
            f"Turret_MuzzleTip_{b_idx}",
            mat_glow,
            turret,
            loc=(0.0, by, bz),
            bevel_w=0.002,
        )

    # Empty muzzle sockets
    make_empty("Muzzle_L", turret, (1.52, 0.21, 0.27))
    make_empty("Muzzle_R", turret, (1.52, -0.21, 0.27))

    return root, turret


def collect_hierarchy(obj):
    out = [obj]
    for child in obj.children:
        out.extend(collect_hierarchy(child))
    return out


def setup_lighting_and_camera():
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"

    # Dark studio world
    world = bpy.data.worlds.new("StudioWorld")
    scene.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg:
        bg.inputs["Color"].default_value = (0.022, 0.034, 0.056, 1.0)
        bg.inputs["Strength"].default_value = 0.85

    # 1. Key directional sun light (crisp top-left cool daylight)
    key_data = bpy.data.lights.new("KeySun", "SUN")
    key_data.energy = 3.6
    key_data.color = (0.94, 0.97, 1.0)
    key_data.angle = math.radians(3.5)
    key_obj = bpy.data.objects.new("KeySun", key_data)
    scene.collection.objects.link(key_obj)
    key_obj.rotation_euler = Euler((math.radians(42.0), math.radians(-18.0), math.radians(125.0)), "XYZ")

    # 2. Cyan rim area light from back-right catching metallic bevels
    rim_data = bpy.data.lights.new("CyanRim", "AREA")
    rim_data.energy = 260.0
    rim_data.size = 3.5
    rim_data.color = (0.28, 0.85, 1.0)
    rim_obj = bpy.data.objects.new("CyanRim", rim_data)
    scene.collection.objects.link(rim_obj)
    rim_obj.location = (-3.0, 3.2, 2.8)
    rim_obj.rotation_euler = (Vector((0.0, 0.0, 0.9)) - rim_obj.location).to_track_quat("-Z", "Y").to_euler()

    # 3. Subtle warm front fill area light so dark steel undersides remain legible
    fill_data = bpy.data.lights.new("FrontFill", "AREA")
    fill_data.energy = 120.0
    fill_data.size = 4.5
    fill_data.color = (1.0, 0.90, 0.80)
    fill_obj = bpy.data.objects.new("FrontFill", fill_data)
    scene.collection.objects.link(fill_obj)
    fill_obj.location = (3.4, -3.4, 1.6)
    fill_obj.rotation_euler = (Vector((0.0, 0.0, 0.8)) - fill_obj.location).to_track_quat("-Z", "Y").to_euler()

    # 4. Cyan point accent right above turret reactor bay + subtle barrel glow bounce
    pt_data = bpy.data.lights.new("CoreBounce", "POINT")
    pt_data.energy = 16.0
    pt_data.color = (0.04, 0.78, 1.0)
    pt_data.shadow_soft_size = 0.28
    pt_obj = bpy.data.objects.new("CoreBounce", pt_data)
    scene.collection.objects.link(pt_obj)
    pt_obj.location = (0.35, 0.0, 1.92)

    # Studio shadow-catcher ground pad (excluded from GLB export)
    bm_pad = bm_frustum(48, 2.2, 2.2, -0.04, 0.0)
    pad_mat = make_armor_material("Mat_StudioPad", (0.04, 0.06, 0.09, 1.0), 0.15, 0.55, 0.72, 0.02)
    pad_obj = finalize_mesh(bm_pad, "StudioPad", pad_mat, None, bevel_w=0.008)

    # Isometric 3/4 camera pitched ~35 deg down, rotated 45 deg so +X points forward-right
    cam_data = bpy.data.cameras.new("IsoCam")
    cam_data.type = "ORTHO"
    cam_data.ortho_scale = 3.85
    cam_obj = bpy.data.objects.new("IsoCam", cam_data)
    scene.collection.objects.link(cam_obj)
    cam_pos = Vector((4.8, -4.8, 4.75))
    target = Vector((0.08, 0.0, 0.82))
    cam_obj.location = cam_pos
    cam_obj.rotation_euler = (target - cam_pos).to_track_quat("-Z", "Y").to_euler()
    scene.camera = cam_obj

    # Subtle bloom via Eevee or compositor Glare (Blender 5.3 compatible)
    if hasattr(scene.eevee, "use_bloom"):
        scene.eevee.use_bloom = True
        scene.eevee.bloom_intensity = 0.08
    else:
        try:
            scene.use_nodes = True
            nt = getattr(scene, "node_tree", None)
            if nt is not None:
                rl = next((n for n in nt.nodes if n.type == "R_LAYERS"), None)
                comp = next((n for n in nt.nodes if n.type == "COMPOSITE"), None)
                if rl and comp:
                    glare = nt.nodes.new("CompositorNodeGlare")
                    glare.glare_type = "FOG_GLOW"
                    glare.quality = "HIGH"
                    if hasattr(glare, "threshold"):
                        glare.threshold = 1.2
                    if hasattr(glare, "mix"):
                        glare.mix = -0.35
                    nt.links.new(rl.outputs["Image"], glare.inputs["Image"])
                    nt.links.new(glare.outputs["Image"], comp.inputs["Image"])
        except Exception as exc:
            print("Compositor glare skipped:", exc)

    if hasattr(scene.eevee, "taa_render_samples"):
        scene.eevee.taa_render_samples = 32
    if hasattr(scene.view_settings, "view_transform"):
        scene.view_settings.view_transform = "AgX"

    return pad_obj


def export_glb(root):
    os.makedirs(os.path.dirname(GLB_OUT), exist_ok=True)
    bpy.ops.object.select_all(action="DESELECT")
    objs = collect_hierarchy(root)
    mesh_count = 0
    poly_count = 0
    for o in objs:
        o.select_set(True)
        if o.type == "MESH":
            mesh_count += 1
            depsgraph = bpy.context.evaluated_depsgraph_get()
            eval_obj = o.evaluated_get(depsgraph)
            poly_count += len(eval_obj.to_mesh().polygons)
            eval_obj.to_mesh_clear()

    bpy.context.view_layer.objects.active = root
    bpy.ops.export_scene.gltf(
        filepath=GLB_OUT,
        export_format="GLB",
        use_selection=True,
        export_apply=True,
    )
    print(f"GLB_EXPORTED: {GLB_OUT} bytes={os.path.getsize(GLB_OUT)} meshes={mesh_count} polys={poly_count}")


def render_views(turret, pad_obj):
    os.makedirs(SCRATCH_OUT, exist_ok=True)
    scene = bpy.context.scene
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.resolution_percentage = 100

    # 4 rotated studio angles at 640x640
    scene.render.resolution_x = 640
    scene.render.resolution_y = 640
    scene.render.film_transparent = False
    pad_obj.hide_render = False
    for deg in (0, 75, 165, 255):
        turret.rotation_euler = Euler((0.0, 0.0, math.radians(deg)), "XYZ")
        scene.render.filepath = os.path.join(SCRATCH_OUT, f"raw_angle_{deg}.png")
        bpy.ops.render.render(write_still=True)
        print(f"RENDERED raw_angle_{deg}.png")

    # 1 transparent isometric sprite at 512x512 (turret 0 deg)
    turret.rotation_euler = Euler((0.0, 0.0, 0.0), "XYZ")
    pad_obj.hide_render = True
    scene.render.film_transparent = True
    scene.render.resolution_x = 512
    scene.render.resolution_y = 512
    scene.render.filepath = os.path.join(SCRATCH_OUT, "raw_iso_transparent.png")
    bpy.ops.render.render(write_still=True)
    print("RENDERED raw_iso_transparent.png")


def render_sheet_frames(turret, pad_obj, count=32):
    os.makedirs(FRAMES_OUT, exist_ok=True)
    scene = bpy.context.scene
    cam_obj = scene.camera
    # Match ArenaTransform::SLOPE = 0.48 -> pitch = asin(0.48) = 28.685 deg
    target = Vector((0.0, 0.0, 0.78))
    cam_pos = Vector((4.8, -4.8, 0.78 + 3.715))
    cam_obj.location = cam_pos
    cam_obj.rotation_euler = (target - cam_pos).to_track_quat("-Z", "Y").to_euler()
    cam_obj.data.type = "ORTHO"
    cam_obj.data.ortho_scale = 3.75

    pad_obj.hide_render = True
    scene.render.film_transparent = True
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.resolution_x = 256
    scene.render.resolution_y = 256
    scene.render.resolution_percentage = 100
    if hasattr(scene.eevee, "taa_render_samples"):
        scene.eevee.taa_render_samples = 24

    for k in range(count):
        # Negative Z rotation aligns Blender Z-up with game's screen-Y-down world angles
        ang = -k * (2.0 * math.pi / count)
        turret.rotation_euler = Euler((0.0, 0.0, ang), "XYZ")
        scene.render.filepath = os.path.join(FRAMES_OUT, f"frame_{k:02d}.png")
        bpy.ops.render.render(write_still=True)
    print(f"RENDERED_SHEET_FRAMES count={count} dir={FRAMES_OUT}")


def main():
    sheet_mode = "--sheet" in sys.argv
    clear_scene()
    root, turret = build_tower()
    pad_obj = setup_lighting_and_camera()
    if sheet_mode:
        render_sheet_frames(turret, pad_obj, count=32)
    else:
        export_glb(root)
        render_views(turret, pad_obj)


if __name__ == "__main__":
    main()

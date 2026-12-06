"""
Generate ALL 24 AAA-detailed 3D isometric enemy units (8 kinds x 3 themes) in Blender 5.3.0:
  Themes: scifi (2077), fantasy (1500), military (2026)
  Kinds:  scout, soldier, swarm, runner, tank, healer, specter, boss

v2 Polish:
  - Dynamic combat stances (striding legs, angled arms, articulated joints, belts & gear)
  - High-contrast dark-core tactical energy shields with crisp emissive perimeter bezels (no white blowout)
  - Calibrated studio + low-firefly soft accent point lights + 32 TAA samples
  - Sculpted Dragon wings/horns, Lupine wolves, Goblin/Orc anatomy, compact 3-bot swarms
"""

import bpy
import bmesh
import math
import os
import sys
from mathutils import Vector, Euler

TOOLS_DIR = os.path.dirname(os.path.abspath(__file__))
if TOOLS_DIR not in sys.path:
    sys.path.insert(0, TOOLS_DIR)

import blender_all_towers as tw

MODELS_DIR = r"z:\Game\assets\models"
FRAMES_DIR = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\unit_frames"
)

THEMES = ["scifi", "fantasy", "military"]
KINDS = ["scout", "soldier", "swarm", "runner", "tank", "healer", "specter", "boss"]


def add_box(name, mat, parent, size, loc=(0, 0, 0), rot=(0, 0, 0), taper=1.0, bev=0.015):
    return tw.add_mesh(
        tw.bm_box(*size, taper=taper), name, mat, parent, loc=loc, rot=rot, bevel_w=bev, segs=2
    )


def add_cyl_z(name, mat, parent, r0, r1, z0, z1, n=18, loc=(0, 0, 0), rot=(0, 0, 0), bev=0.012):
    return tw.add_mesh(
        tw.bm_frustum(n, r0, r1, z0, z1), name, mat, parent, loc=loc, rot=rot, bevel_w=bev, segs=2
    )


def add_cyl_x(name, mat, parent, r0, r1, x0, x1, n=18, loc=(0, 0, 0), rot=(0, 0, 0), bev=0.01):
    return tw.add_mesh(
        tw.bm_cyl_x(r0, r1, x0, x1, n=n), name, mat, parent, loc=loc, rot=rot, bevel_w=bev, segs=2
    )


def add_cyl_y(name, mat, parent, r0, r1, len_y, loc=(0, 0, 0), bev=0.012):
    return tw.add_mesh(
        tw.bm_frustum(18, r0, r1, -len_y * 0.5, len_y * 0.5),
        name, mat, parent, loc=loc, rot=(math.pi * 0.5, 0.0, 0.0), bevel_w=bev, segs=2
    )


def add_sphere(name, mat, parent, r, loc=(0, 0, 0), scale=(1, 1, 1), subdiv=3):
    return tw.add_mesh(
        tw.bm_sphere(r, subdiv=subdiv, sx=scale[0], sy=scale[1], sz=scale[2]),
        name, mat, parent, loc=loc, bevel_w=0.0
    )


def add_wheel(name, tire_mat, rim_mat, parent, radius, width, loc):
    add_cyl_y(f"{name}_Tire", tire_mat, parent, radius, radius, width, loc=loc, bev=0.018)
    add_cyl_y(f"{name}_Rim", rim_mat, parent, radius * 0.58, radius * 0.58, width + 0.025, loc=loc, bev=0.008)


def add_tread_track(name, track_mat, wheel_mat, parent, length, y_pos, h=0.26, w=0.22):
    r = h * 0.5
    half = length * 0.5 - r
    add_box(f"{name}_Belt", track_mat, parent, (length - h, w, h), loc=(0.0, y_pos, r), bev=0.015)
    for idx, x in enumerate([-half, 0.0, half]):
        add_cyl_y(f"{name}_Roller{idx}", wheel_mat, parent, r * 0.96, r * 0.96, w + 0.02, loc=(x, y_pos, r), bev=0.012)


def add_tactical_shield(name, core_mat, rim_glow_mat, frame_mat, parent, loc, rot=(0, 0, 0), r=0.52, thick=0.05):
    """Armored hex energy shield: dark armored metallic/glass core + bright glowing neon perimeter rim."""
    sh = tw.make_empty(name, parent, loc=loc, rot=rot)
    bm_core = tw.bm_cyl_x(r * 0.86, r * 0.86, -thick * 0.45, thick * 0.45, n=6)
    tw.add_mesh(bm_core, f"{name}_Core", core_mat, sh, bevel_w=0.006)
    # Cross bar rib inside shield for tactical detail
    add_box(f"{name}_Rib", frame_mat, sh, (thick * 1.15, r * 0.92, 0.09), bev=0.006)
    # Outer metallic bezel
    bm_f = tw.bm_ring_z(r * 1.04, r * 0.90, -thick * 0.65, thick * 0.65, n=6)
    tw.add_mesh(bm_f, f"{name}_Frame", frame_mat, sh, rot=(0.0, math.pi * 0.5, 0.0), bevel_w=0.010)
    # Inner glowing neon rim ring (no blowout across the whole chest!)
    bm_g = tw.bm_ring_z(r * 0.91, r * 0.78, -thick * 0.72, thick * 0.72, n=6)
    tw.add_mesh(bm_g, f"{name}_GlowRim", rim_glow_mat, sh, rot=(0.0, math.pi * 0.5, 0.0), bevel_w=0.006)
    return sh


def add_striding_legs(prefix, boot_mat, thigh_mat, knee_mat, parent, stance_x=0.14, y_sep=0.20, leg_h=0.52):
    """Two articulated striding combat legs (front leg bent forward, rear leg bracing back)."""
    for idx, (sy, fx, pitch) in enumerate([(-y_sep, stance_x, -0.22), (y_sep, -stance_x, 0.24)]):
        add_box(f"{prefix}_Boot{idx}", boot_mat, parent, (0.28, 0.16, 0.14), loc=(fx + 0.04, sy, 0.07), bev=0.012)
        add_box(f"{prefix}_Shin{idx}", thigh_mat, parent, (0.17, 0.15, leg_h * 0.52), loc=(fx * 0.65, sy, leg_h * 0.34), rot=(0, pitch * 0.5, 0))
        add_box(f"{prefix}_Knee{idx}", knee_mat, parent, (0.20, 0.17, 0.11), loc=(fx * 0.55 + 0.04, sy, leg_h * 0.56), bev=0.010)
        add_box(f"{prefix}_Thigh{idx}", thigh_mat, parent, (0.19, 0.16, leg_h * 0.50), loc=(fx * 0.25, sy, leg_h * 0.80), rot=(0, -pitch * 0.35, 0))


def build_unit_palette(pal):
    u = dict(pal)
    u["fn_goblin"] = tw.mat_stone("UN_Goblin", (0.14, 0.28, 0.09, 1.0), (0.24, 0.40, 0.14, 1.0), 0.52, 0.76, 0.14, 14.0)
    u["fn_orc"] = tw.mat_stone("UN_Orc", (0.11, 0.22, 0.08, 1.0), (0.19, 0.33, 0.12, 1.0), 0.54, 0.78, 0.16, 12.0)
    u["fn_wolf"] = tw.mat_stone("UN_Wolf", (0.09, 0.095, 0.11, 1.0), (0.19, 0.20, 0.23, 1.0), 0.56, 0.82, 0.22, 16.0)
    u["fn_wolf_fur"] = tw.mat_flat("UN_WolfFur", (0.16, 0.17, 0.20, 1.0), 0.18, 0.65, 0.04)
    u["fn_steel"] = tw.mat_metal("UN_KnightSteel", (0.36, 0.40, 0.46, 1.0), 0.88, 0.24, 0.40, 0.022, 0.18)
    u["fn_robe"] = tw.mat_flat("UN_DarkRobe", (0.09, 0.06, 0.14, 1.0), 0.06, 0.78, 0.02)
    u["fn_dragon"] = tw.mat_stone("UN_DragonScale", (0.36, 0.045, 0.035, 1.0), (0.60, 0.09, 0.05, 1.0), 0.38, 0.62, 0.24, 18.0)
    u["fn_wing"] = tw.mat_flat("UN_DragonWing", (0.16, 0.03, 0.035, 1.0), 0.10, 0.54, 0.06)
    u["fn_bone"] = tw.mat_stone("UN_Bone", (0.58, 0.54, 0.42, 1.0), (0.76, 0.71, 0.56, 1.0), 0.50, 0.72, 0.12, 10.0)
    u["fn_ghost"] = tw.mat_stone("UN_Ghost", (0.04, 0.13, 0.24, 1.0), (0.09, 0.32, 0.54, 1.0), 0.35, 0.48, 0.10, 12.0)
    u["shield_glass_blue"] = tw.mat_metal("UN_ShieldCoreB", (0.04, 0.14, 0.24, 1.0), 0.55, 0.12, 0.22, 0.01, 0.45)
    u["shield_glass_purp"] = tw.mat_metal("UN_ShieldCoreP", (0.12, 0.05, 0.20, 1.0), 0.55, 0.12, 0.22, 0.01, 0.45)
    u["glow_violet"] = tw.mat_glow("Glow_Violet", (0.54, 0.16, 1.0), 2.3)
    u["glow_red"] = tw.mat_glow("Glow_Red", (1.0, 0.12, 0.06), 2.4)
    u["rubber"] = tw.mat_flat("UN_Rubber", (0.04, 0.045, 0.05, 1.0), 0.08, 0.72, 0.02)
    return u


# =====================================================================
#                     THEME 1: MILITARY (2026)
# =====================================================================

def build_military_scout(pal):
    """Armored Tactical Recon Quad-Bike / Moto-Scout."""
    root = tw.make_empty("Military_Scout")
    for sx in (-0.42, 0.42):
        for sy in (-0.34, 0.34):
            add_wheel(f"W_{sx}_{sy}", pal["rubber"], pal["ml_steel"], root, 0.22, 0.17, (sx, sy, 0.22))
    add_box("Chassis", pal["ml_dark"], root, (0.95, 0.52, 0.18), loc=(0.0, 0.0, 0.28))
    add_box("Cowling", pal["ml_olive"], root, (0.74, 0.46, 0.24), loc=(0.10, 0.0, 0.46), taper=0.82)
    add_box("NoseSlope", pal["ml_olive_hi"], root, (0.36, 0.38, 0.18), loc=(0.44, 0.0, 0.40), rot=(0, 0.25, 0))
    add_cyl_x("HeadlightL", pal["glow_gold"], root, 0.055, 0.055, 0.58, 0.64, loc=(0.0, -0.14, 0.44))
    add_cyl_x("HeadlightR", pal["glow_gold"], root, 0.055, 0.055, 0.58, 0.64, loc=(0.0, 0.14, 0.44))
    # Armored Recon Rider with handlebars & arms
    add_box("Torso", pal["ml_olive"], root, (0.32, 0.36, 0.38), loc=(-0.10, 0.0, 0.72), rot=(0, 0.24, 0), taper=0.90)
    for sy in (-0.22, 0.22):
        add_box(f"RiderArm_{sy}", pal["ml_olive_hi"], root, (0.34, 0.10, 0.10), loc=(0.08, sy, 0.76), rot=(0, 0.36, 0))
    add_sphere("Helm", pal["ml_steel"], root, 0.15, loc=(0.0, 0.0, 1.02), scale=(1.08, 0.95, 0.92))
    add_box("Visor", pal["glow_cyan"], root, (0.10, 0.20, 0.08), loc=(0.12, 0.0, 1.02), bev=0.008)
    add_cyl_z("Ant", pal["ml_dark"], root, 0.015, 0.010, 0.52, 1.24, loc=(-0.42, -0.18, 0.0))
    add_box("BagL", pal["ml_tan"], root, (0.30, 0.14, 0.22), loc=(-0.32, -0.26, 0.48))
    add_box("BagR", pal["ml_tan"], root, (0.30, 0.14, 0.22), loc=(-0.32, 0.26, 0.48))
    tw.add_point_light("Light", root, (0.72, 0.0, 0.55), (1.0, 0.74, 0.25), energy=14.0, radius=0.35)
    return root


def build_military_soldier(pal):
    """Heavy Tactical Stormtrooper with Striding Stance & Scoped Rifle."""
    root = tw.make_empty("Military_Soldier")
    add_striding_legs("Mil", pal["ml_dark"], pal["ml_olive"], pal["ml_steel"], root, stance_x=0.14, y_sep=0.19, leg_h=0.52)
    add_box("Belt", pal["ml_tan"], root, (0.36, 0.44, 0.12), loc=(0.0, 0.0, 0.56))
    add_box("Chest", pal["ml_olive_hi"], root, (0.38, 0.50, 0.42), loc=(0.0, 0.0, 0.80), taper=1.12)
    add_box("VestPlate", pal["ml_steel"], root, (0.42, 0.36, 0.28), loc=(0.04, 0.0, 0.82))
    add_box("Backpack", pal["ml_tan"], root, (0.22, 0.36, 0.34), loc=(-0.26, 0.0, 0.82))
    for sy in (-0.34, 0.34):
        add_box(f"Pauldron_{sy}", pal["ml_steel"], root, (0.28, 0.20, 0.20), loc=(0.0, sy, 0.94), taper=0.82)
        add_box(f"Arm_{sy}", pal["ml_olive"], root, (0.32, 0.12, 0.12), loc=(0.18, sy * 0.78, 0.78), rot=(0, 0.18, -0.25 if sy > 0 else 0.10))
    add_sphere("Helm", pal["ml_olive"], root, 0.20, loc=(0.04, 0.0, 1.18), scale=(1.08, 1.0, 0.96))
    add_box("HelmRim", pal["ml_dark"], root, (0.30, 0.34, 0.12), loc=(0.06, 0.0, 1.14))
    add_box("Goggles", pal["glow_cyan"], root, (0.14, 0.26, 0.08), loc=(0.18, 0.0, 1.18), bev=0.006)
    # Bullpup assault rifle + PROPERLY elevated Scope!
    add_box("RifleBody", pal["ml_dark"], root, (0.62, 0.10, 0.16), loc=(0.44, -0.16, 0.74))
    add_cyl_x("RifleBarrel", pal["ml_steel"], root, 0.028, 0.024, 0.70, 1.00, loc=(0.0, -0.16, 0.76))
    add_cyl_x("Scope", pal["ml_dark"], root, 0.036, 0.036, 0.30, 0.56, loc=(0.0, -0.16, 0.87))
    add_cyl_x("ScopeLens", pal["glow_cyan"], root, 0.026, 0.026, 0.55, 0.59, loc=(0.0, -0.16, 0.87))
    tw.add_point_light("Light", root, (0.55, 0.0, 1.15), (0.2, 0.78, 1.0), energy=12.0, radius=0.35)
    return root


def build_military_swarm(pal):
    """Tight Squad of 3 Compact Tracked Assault Crawlers."""
    root = tw.make_empty("Military_Swarm")
    offsets = [(0.30, 0.0, 1.08), (-0.28, -0.34, 0.98), (-0.28, 0.34, 0.98)]
    for idx, (ox, oy, sc) in enumerate(offsets):
        sub = tw.make_empty(f"Drone_{idx}", root, loc=(ox, oy, 0.0))
        sub.scale = (sc, sc, sc)
        add_tread_track(f"TL_{idx}", pal["rubber"], pal["ml_steel"], sub, 0.62, -0.24, h=0.20, w=0.14)
        add_tread_track(f"TR_{idx}", pal["rubber"], pal["ml_steel"], sub, 0.62, 0.24, h=0.20, w=0.14)
        add_box(f"Hull_{idx}", pal["ml_olive"], sub, (0.54, 0.38, 0.22), loc=(0.0, 0.0, 0.22), taper=0.84)
        add_box(f"Turret_{idx}", pal["ml_steel"], sub, (0.30, 0.26, 0.16), loc=(-0.02, 0.0, 0.38), taper=0.80)
        add_cyl_x(f"Gun_{idx}", pal["ml_dark"], sub, 0.036, 0.030, 0.08, 0.48, loc=(0.0, 0.0, 0.38))
        add_box(f"Optic_{idx}", pal["glow_gold"], sub, (0.06, 0.16, 0.07), loc=(0.14, 0.0, 0.40), bev=0.006)
    tw.add_point_light("Light", root, (0.4, 0.0, 0.65), (1.0, 0.7, 0.12), energy=14.0, radius=0.35)
    return root


def build_military_runner(pal):
    """High-Speed Desert Tactical Raider Buggy."""
    root = tw.make_empty("Military_Runner")
    for sx, r in [(-0.48, 0.24), (0.48, 0.21)]:
        for sy in (-0.38, 0.38):
            add_wheel(f"BW_{sx}_{sy}", pal["rubber"], pal["ml_tan"], root, r, 0.16, (sx, sy, r))
    add_box("Floor", pal["ml_dark"], root, (1.16, 0.56, 0.16), loc=(0.0, 0.0, 0.26))
    add_box("Hood", pal["ml_tan"], root, (0.52, 0.46, 0.20), loc=(0.30, 0.0, 0.40), rot=(0, 0.18, 0), taper=0.82)
    for sy in (-0.24, 0.24):
        add_cyl_x(f"CageTop_{sy}", pal["ml_olive"], root, 0.03, 0.03, -0.34, 0.12, loc=(0.0, sy, 0.76))
        add_cyl_z(f"CagePostF_{sy}", pal["ml_olive"], root, 0.03, 0.03, 0.44, 0.76, loc=(0.12, sy, 0.0))
        add_cyl_z(f"CagePostB_{sy}", pal["ml_olive"], root, 0.03, 0.03, 0.34, 0.76, loc=(-0.34, sy, 0.0))
    add_cyl_x("Engine", pal["ml_steel"], root, 0.13, 0.10, -0.62, -0.22, loc=(0.0, 0.0, 0.44))
    add_cyl_x("Flame", pal["glow_orange"], root, 0.09, 0.02, -0.80, -0.62, loc=(0.0, 0.0, 0.44))
    add_cyl_x("RoofMG", pal["ml_dark"], root, 0.035, 0.028, -0.10, 0.56, loc=(0.0, 0.0, 0.86))
    add_box("Ammo", pal["ml_yellow"], root, (0.16, 0.12, 0.12), loc=(-0.05, 0.12, 0.85))
    tw.add_point_light("Light", root, (-0.85, 0.0, 0.55), (1.0, 0.38, 0.06), energy=18.0, radius=0.35)
    return root


def build_military_tank(pal):
    """Heavy 8x8 Armored BTR Carrier with RCWS Autocannon Turret."""
    root = tw.make_empty("Military_Tank")
    for sx in (-0.54, -0.18, 0.18, 0.54):
        for sy in (-0.42, 0.42):
            add_wheel(f"BTR_{sx}_{sy}", pal["rubber"], pal["ml_olive"], root, 0.20, 0.15, (sx, sy, 0.20))
    tw.add_mesh(tw.bm_sloped_hull(1.22, 0.82, 0.78), "Hull", pal["ml_olive"], root, loc=(0.0, 0.0, 0.24), bevel_w=0.018)
    for sy in (-0.42, 0.42):
        add_box(f"Skirt_{sy}", pal["ml_steel"], root, (1.16, 0.08, 0.24), loc=(0.0, sy, 0.40))
    add_box("Slit", pal["glow_gold"], root, (0.08, 0.42, 0.07), loc=(0.48, 0.0, 0.54), bev=0.005)
    add_cyl_z("Ring", pal["ml_dark"], root, 0.30, 0.32, 0.64, 0.72, loc=(-0.05, 0.0, 0.0))
    add_box("Turret", pal["ml_olive_hi"], root, (0.48, 0.42, 0.24), loc=(-0.06, 0.0, 0.84), taper=0.80)
    add_cyl_x("Gun", pal["ml_steel"], root, 0.045, 0.036, 0.14, 0.84, loc=(0.0, 0.0, 0.85))
    add_box("SmokeL", pal["ml_dark"], root, (0.18, 0.09, 0.10), loc=(0.05, -0.25, 0.84), rot=(0, -0.3, -0.2))
    add_box("SmokeR", pal["ml_dark"], root, (0.18, 0.09, 0.10), loc=(0.05, 0.25, 0.84), rot=(0, -0.3, 0.2))
    tw.add_point_light("Light", root, (0.65, 0.0, 0.70), (1.0, 0.7, 0.16), energy=14.0, radius=0.35)
    return root


def build_military_healer(pal):
    """BREM Tracked Repair Recovery Vehicle with Emerald Emitter Crane."""
    root = tw.make_empty("Military_Healer")
    for sy in (-0.40, 0.40):
        add_tread_track(f"HTrack_{sy}", pal["rubber"], pal["ml_steel"], root, 1.32, sy, h=0.28, w=0.22)
    tw.add_mesh(tw.bm_sloped_hull(1.06, 0.72, 0.76), "Body", pal["ml_olive"], root, loc=(-0.04, 0.0, 0.22))
    add_box("Dozer", pal["ml_steel"], root, (0.12, 0.88, 0.26), loc=(0.64, 0.0, 0.20), rot=(0, -0.22, 0))
    add_box("SidePod", pal["ml_tan"], root, (0.64, 0.16, 0.30), loc=(-0.10, -0.34, 0.62))
    add_cyl_z("Pylon", pal["ml_steel"], root, 0.14, 0.12, 0.60, 0.88, loc=(-0.18, 0.16, 0.0))
    add_box("Boom", pal["ml_tan"], root, (0.68, 0.12, 0.12), loc=(0.10, 0.16, 0.96), rot=(0, -0.38, 0))
    add_sphere("HealOrb", pal["glow_green"], root, 0.17, loc=(0.42, 0.16, 1.12))
    add_box("CrossA", pal["glow_green"], root, (0.30, 0.09, 0.06), loc=(-0.06, -0.08, 0.64))
    add_box("CrossB", pal["glow_green"], root, (0.09, 0.30, 0.06), loc=(-0.06, -0.08, 0.64))
    tw.add_point_light("Light", root, (0.50, 0.18, 1.22), (0.14, 1.0, 0.38), energy=18.0, radius=0.40)
    return root


def build_military_specter(pal):
    """Faceted Stealth Infiltration Operative with Dark-Core Active Cloak Shield."""
    root = tw.make_empty("Military_Specter")
    add_striding_legs("Spec", pal["ml_dark"], pal["ml_dark"], pal["ml_steel"], root, stance_x=0.16, y_sep=0.18, leg_h=0.50)
    add_box("Torso", pal["ml_steel"], root, (0.36, 0.46, 0.44), loc=(0.0, 0.0, 0.74), taper=0.80)
    add_box("Mantle", pal["ml_dark"], root, (0.30, 0.56, 0.22), loc=(-0.08, 0.0, 0.94), rot=(0, 0.24, 0))
    add_cyl_z("Helm", pal["ml_dark"], root, 0.19, 0.14, 0.98, 1.26, n=6, loc=(0.04, 0.0, 0.0))
    add_box("NVG", pal["glow_violet"], root, (0.12, 0.24, 0.07), loc=(0.18, 0.0, 1.14), bev=0.006)
    add_cyl_x("SMG", pal["ml_steel"], root, 0.038, 0.030, 0.20, 0.86, loc=(0.0, -0.26, 0.72))
    add_tactical_shield(
        "CloakShield", pal["shield_glass_purp"], pal["glow_violet"], pal["ml_steel"],
        root, loc=(0.36, 0.22, 0.72), rot=(0, 0.08, -0.35), r=0.42, thick=0.045
    )
    tw.add_point_light("Light", root, (0.55, 0.25, 0.95), (0.62, 0.22, 1.0), energy=16.0, radius=0.40)
    return root


def build_military_boss(pal):
    """Massive Double-Tracked Heavy Main Battle Tank (Juggernaut)."""
    root = tw.make_empty("Military_Boss")
    for sy in (-0.58, 0.58):
        add_tread_track(f"BossTrack_{sy}", pal["rubber"], pal["ml_steel"], root, 1.76, sy, h=0.34, w=0.28)
    tw.add_mesh(tw.bm_sloped_hull(1.44, 0.96, 0.84), "BossHull", pal["ml_olive"], root, loc=(0.0, 0.0, 0.22))
    for sx in (-0.42, -0.05, 0.32):
        for sy in (-0.52, 0.52):
            add_box(f"ERA_{sx}_{sy}", pal["ml_tan"], root, (0.28, 0.10, 0.22), loc=(sx, sy, 0.44))
    for sy in (-0.28, 0.28):
        add_cyl_y(f"Fuel_{sy}", pal["ml_red"], root, 0.12, 0.12, 0.34, loc=(-0.74, sy, 0.54))
    add_cyl_z("TurretRing", pal["ml_dark"], root, 0.48, 0.50, 0.64, 0.74, loc=(-0.06, 0.0, 0.0))
    add_box("BossTurret", pal["ml_olive_hi"], root, (0.86, 0.74, 0.36), loc=(-0.06, 0.0, 0.92), taper=0.76, bev=0.025)
    add_cyl_x("MainGun", pal["ml_steel"], root, 0.082, 0.064, 0.26, 1.38, loc=(0.0, 0.0, 0.92))
    add_box("Muzzle", pal["ml_dark"], root, (0.16, 0.17, 0.16), loc=(1.36, 0.0, 0.92))
    add_cyl_x("CoaxMG", pal["ml_dark"], root, 0.032, 0.028, 0.26, 0.72, loc=(0.0, -0.22, 0.90))
    add_cyl_z("Cupola", pal["ml_steel"], root, 0.16, 0.14, 1.10, 1.24, loc=(-0.20, 0.18, 0.0))
    add_box("RedEye", pal["glow_red"], root, (0.10, 0.20, 0.08), loc=(0.36, 0.18, 0.96), bev=0.008)
    tw.add_point_light("Light", root, (0.65, 0.20, 1.15), (1.0, 0.16, 0.08), energy=16.0, radius=0.40)
    return root


# =====================================================================
#                     THEME 2: SCI-FI (2077)
# =====================================================================

def build_scifi_scout(pal):
    """Sleek Hovering Delta-Wing Recon Drone."""
    root = tw.make_empty("Scifi_Scout")
    add_box("Body", pal["sf_mid"], root, (0.88, 0.44, 0.26), loc=(0.0, 0.0, 0.56), taper=0.76)
    add_box("WingL", pal["sf_light"], root, (0.58, 0.62, 0.08), loc=(-0.10, -0.36, 0.54), rot=(0.14, 0.0, 0.35), taper=0.65)
    add_box("WingR", pal["sf_light"], root, (0.58, 0.62, 0.08), loc=(-0.10, 0.36, 0.54), rot=(-0.14, 0.0, -0.35), taper=0.65)
    add_sphere("Eye", pal["glow_cyan"], root, 0.13, loc=(0.40, 0.0, 0.56), scale=(0.8, 1.1, 0.9))
    for sy in (-0.16, 0.16):
        add_cyl_x(f"Jet_{sy}", pal["glow_ice"], root, 0.08, 0.02, -0.68, -0.42, loc=(0.0, sy, 0.56))
    tw.add_point_light("Light", root, (0.55, 0.0, 0.68), (0.04, 0.85, 1.0), energy=16.0, radius=0.35)
    return root


def build_scifi_soldier(pal):
    """Cybernetic Assault Android Trooper."""
    root = tw.make_empty("Scifi_Soldier")
    add_striding_legs("Sci", pal["sf_dark"], pal["sf_mid"], pal["sf_light"], root, stance_x=0.14, y_sep=0.20, leg_h=0.52)
    add_box("Chest", pal["sf_mid"], root, (0.38, 0.50, 0.44), loc=(0.0, 0.0, 0.78), taper=1.12)
    add_box("CoreGlow", pal["glow_cyan"], root, (0.08, 0.16, 0.14), loc=(0.18, 0.0, 0.82))
    for sy in (-0.34, 0.34):
        add_box(f"Shoulder_{sy}", pal["sf_light"], root, (0.26, 0.20, 0.22), loc=(0.0, sy, 0.94), rot=(0, 0.15, 0))
        add_box(f"Arm_{sy}", pal["sf_dark"], root, (0.32, 0.12, 0.12), loc=(0.18, sy * 0.78, 0.74), rot=(0, 0.18, -0.22 if sy > 0 else 0.10))
    add_cyl_z("Helm", pal["sf_light"], root, 0.19, 0.16, 1.02, 1.28, n=8, loc=(0.02, 0.0, 0.0))
    add_box("Visor", pal["glow_cyan"], root, (0.12, 0.26, 0.08), loc=(0.16, 0.0, 1.16))
    add_box("PulseRifle", pal["sf_gun"], root, (0.72, 0.12, 0.18), loc=(0.44, -0.18, 0.72))
    add_box("PlasmaCoil", pal["glow_cyan"], root, (0.34, 0.14, 0.06), loc=(0.50, -0.18, 0.78))
    tw.add_point_light("Light", root, (0.55, 0.0, 1.10), (0.05, 0.85, 1.0), energy=15.0, radius=0.38)
    return root


def build_scifi_swarm(pal):
    """Compact Triad of 3 Floating Cyber-Nanobot Hornets."""
    root = tw.make_empty("Scifi_Swarm")
    for idx, (ox, oy, oz, sc) in enumerate([(0.28, 0.0, 0.56, 1.12), (-0.26, -0.34, 0.48, 1.0), (-0.26, 0.34, 0.48, 1.0)]):
        sub = tw.make_empty(f"Nano_{idx}", root, loc=(ox, oy, oz))
        sub.scale = (sc, sc, sc)
        add_sphere(f"Pod_{idx}", pal["sf_dark"], sub, 0.24, scale=(1.2, 0.95, 0.9))
        add_box(f"FinL_{idx}", pal["sf_light"], sub, (0.28, 0.38, 0.05), loc=(-0.05, -0.25, 0.06), rot=(0.25, 0, 0.2))
        add_box(f"FinR_{idx}", pal["sf_light"], sub, (0.28, 0.38, 0.05), loc=(-0.05, 0.25, 0.06), rot=(-0.25, 0, -0.2))
        add_sphere(f"Eye_{idx}", pal["glow_gold"], sub, 0.12, loc=(0.22, 0.0, 0.0))
        add_cyl_x(f"Sting_{idx}", pal["sf_copper"], sub, 0.03, 0.01, 0.18, 0.44, loc=(0.0, 0.0, -0.06))
    tw.add_point_light("Light", root, (0.4, 0.0, 0.75), (1.0, 0.65, 0.06), energy=14.0, radius=0.35)
    return root


def build_scifi_runner(pal):
    """High-Velocity Plasma Hover-Interceptor Bike."""
    root = tw.make_empty("Scifi_Runner")
    add_box("Chassis", pal["sf_dark"], root, (1.18, 0.46, 0.24), loc=(0.0, 0.0, 0.44), taper=0.72)
    add_box("BladeL", pal["sf_light"], root, (0.82, 0.14, 0.20), loc=(0.14, -0.28, 0.46), rot=(0.22, -0.1, 0))
    add_box("BladeR", pal["sf_light"], root, (0.82, 0.14, 0.20), loc=(0.14, 0.28, 0.46), rot=(-0.22, -0.1, 0))
    add_box("Canopy", pal["sf_mid"], root, (0.44, 0.24, 0.16), loc=(0.10, 0.0, 0.62), rot=(0, 0.20, 0), taper=0.78)
    add_box("CanopyVisor", pal["glow_orange"], root, (0.20, 0.22, 0.07), loc=(0.24, 0.0, 0.63), rot=(0, 0.28, 0))
    for sy in (-0.18, 0.18):
        add_cyl_x(f"Thruster_{sy}", pal["glow_cyan"], root, 0.10, 0.02, -0.84, -0.52, loc=(0.0, sy, 0.44))
    tw.add_point_light("Light", root, (0.45, 0.0, 0.75), (1.0, 0.45, 0.06), energy=16.0, radius=0.38)
    return root


def build_scifi_tank(pal):
    """Heavy Exo-Mech Bastion Unit Carrying Dark-Core Energy Riot Shield."""
    root = tw.make_empty("Scifi_Tank")
    add_striding_legs("SciT", pal["sf_dark"], pal["sf_mid"], pal["sf_light"], root, stance_x=0.14, y_sep=0.24, leg_h=0.54)
    add_box("Hull", pal["sf_mid"], root, (0.56, 0.70, 0.56), loc=(-0.04, 0.0, 0.84), taper=1.10)
    add_box("ChestCore", pal["sf_light"], root, (0.20, 0.40, 0.28), loc=(0.16, 0.0, 0.86))
    add_box("Head", pal["sf_light"], root, (0.30, 0.34, 0.24), loc=(0.08, 0.0, 1.22))
    add_box("Eye", pal["glow_cyan"], root, (0.08, 0.24, 0.07), loc=(0.22, 0.0, 1.22))
    add_box("ShoulderPod", pal["sf_copper"], root, (0.30, 0.26, 0.26), loc=(-0.10, -0.44, 1.14))
    add_tactical_shield(
        "AegisShield", pal["shield_glass_blue"], pal["glow_cyan"], pal["sf_light"],
        root, loc=(0.50, 0.12, 0.72), rot=(0.0, 0.05, -0.22), r=0.54, thick=0.055
    )
    tw.add_point_light("Light", root, (0.72, 0.15, 0.75), (0.04, 0.85, 1.0), energy=16.0, radius=0.45)
    return root


def build_scifi_healer(pal):
    """Octagonal Floating Nano-Repair Medical Drone with Holographic Cross & Claws."""
    root = tw.make_empty("Scifi_Healer")
    add_cyl_z("Saucer", pal["sf_light"], root, 0.48, 0.42, 0.54, 0.74, n=8, loc=(0.0, 0.0, 0.0))
    add_cyl_z("TopDome", pal["sf_dark"], root, 0.32, 0.22, 0.74, 0.90, n=8, loc=(0.0, 0.0, 0.0))
    # Floating holographic emerald medical cross atop dome!
    add_box("MedCrossA", pal["glow_green"], root, (0.36, 0.10, 0.10), loc=(0.0, 0.0, 1.04))
    add_box("MedCrossB", pal["glow_green"], root, (0.10, 0.10, 0.36), loc=(0.0, 0.0, 1.04))
    add_sphere("Core", pal["glow_green"], root, 0.20, loc=(0.0, 0.0, 0.50))
    tw.add_mesh(tw.bm_ring_z(0.58, 0.50, 0.52, 0.58, n=24), "HaloRing", pal["glow_green"], root)
    for k in range(3):
        ang = k * math.tau / 3.0 + 0.35
        add_box(f"Arm_{k}", pal["sf_mid"], root, (0.16, 0.10, 0.30),
                loc=(math.cos(ang) * 0.42, math.sin(ang) * 0.42, 0.38), rot=(0, 0.3, ang))
    tw.add_point_light("Light", root, (0.45, 0.0, 0.95), (0.12, 1.0, 0.36), energy=18.0, radius=0.40)
    return root


def build_scifi_specter(pal):
    """Cyber-Phase Wraith with Dual Energy Halo Shield & Plasma Blade."""
    root = tw.make_empty("Scifi_Specter")
    add_cyl_z("Skirt", pal["sf_dark"], root, 0.34, 0.18, 0.22, 0.74, n=6, loc=(0.0, 0.0, 0.0))
    add_box("Upper", pal["sf_mid"], root, (0.34, 0.48, 0.42), loc=(0.0, 0.0, 0.88), taper=1.18)
    add_box("Cowl", pal["sf_dark"], root, (0.28, 0.28, 0.28), loc=(0.06, 0.0, 1.20), rot=(0, 0.2, 0))
    add_box("Eyes", pal["glow_magenta"], root, (0.10, 0.22, 0.07), loc=(0.20, 0.0, 1.20))
    add_tactical_shield(
        "PhaseShield", pal["shield_glass_purp"], pal["glow_magenta"], pal["sf_light"],
        root, loc=(0.44, 0.16, 0.82), rot=(0, 0, -0.25), r=0.46, thick=0.05
    )
    add_box("Blade", pal["glow_arc"], root, (0.58, 0.05, 0.10), loc=(0.38, -0.34, 0.72), rot=(0, 0.18, 0))
    tw.add_point_light("Light", root, (0.55, 0.20, 0.95), (1.0, 0.14, 0.65), energy=16.0, radius=0.42)
    return root


def build_scifi_boss(pal):
    """Towering Heavy Assault Siege Titan Mech."""
    root = tw.make_empty("Scifi_Boss")
    for sy in (-0.40, 0.40):
        add_box(f"Foot_{sy}", pal["sf_dark"], root, (0.56, 0.32, 0.22), loc=(0.08, sy, 0.11))
        add_box(f"Shin_{sy}", pal["sf_mid"], root, (0.34, 0.28, 0.48), loc=(0.0, sy, 0.44), rot=(0, -0.15, 0))
    add_box("Pelvis", pal["sf_dark"], root, (0.52, 0.66, 0.24), loc=(0.0, 0.0, 0.72))
    add_box("Chassis", pal["sf_mid"], root, (0.72, 0.94, 0.68), loc=(0.02, 0.0, 1.10), taper=1.14, bev=0.025)
    add_sphere("Reactor", pal["glow_red"], root, 0.20, loc=(0.36, 0.0, 1.10))
    for sy in (-0.56, 0.56):
        add_box(f"ShoulderPod_{sy}", pal["sf_light"], root, (0.54, 0.34, 0.36), loc=(-0.06, sy, 1.44))
        add_box(f"PodGlow_{sy}", pal["glow_orange"], root, (0.08, 0.24, 0.22), loc=(0.22, sy, 1.44))
        add_box(f"ArmMount_{sy}", pal["sf_dark"], root, (0.50, 0.26, 0.28), loc=(0.14, sy * 1.08, 0.94))
        add_cyl_x(f"Gatling_{sy}", pal["sf_copper"], root, 0.085, 0.072, 0.34, 0.92, loc=(0.0, sy * 1.08, 0.94))
    add_box("SensorHead", pal["sf_dark"], root, (0.32, 0.38, 0.24), loc=(0.16, 0.0, 1.50))
    add_box("Visor", pal["glow_red"], root, (0.12, 0.28, 0.08), loc=(0.30, 0.0, 1.50))
    tw.add_point_light("Light", root, (0.75, 0.0, 1.25), (1.0, 0.16, 0.08), energy=18.0, radius=0.45)
    return root


# =====================================================================
#                     THEME 3: FANTASY (1500)
# =====================================================================

def build_fantasy_scout(pal):
    """Agile Armored Goblin Raider with Horned Iron Helm & Curved Dagger."""
    root = tw.make_empty("Fantasy_Scout")
    add_striding_legs("Gob", pal["fn_wood"], pal["fn_goblin"], pal["fn_iron"], root, stance_x=0.14, y_sep=0.16, leg_h=0.40)
    add_box("Tunic", pal["fn_wood"], root, (0.32, 0.38, 0.40), loc=(0.04, 0.0, 0.58), rot=(0, 0.26, 0), taper=0.88)
    add_box("Belt", pal["fn_gold"], root, (0.34, 0.40, 0.08), loc=(0.02, 0.0, 0.44))
    for sy in (-0.24, 0.24):
        add_box(f"GobArm_{sy}", pal["fn_goblin"], root, (0.28, 0.11, 0.11), loc=(0.18, sy, 0.62), rot=(0, 0.25, 0))
    add_sphere("Head", pal["fn_goblin"], root, 0.20, loc=(0.14, 0.0, 0.88), scale=(1.15, 1.0, 0.95))
    add_box("Snout", pal["fn_goblin"], root, (0.16, 0.12, 0.10), loc=(0.32, 0.0, 0.85), taper=0.65)
    for sy, ry in [(-0.22, -0.45), (0.22, 0.45)]:
        add_cyl_z(f"Ear_{sy}", pal["fn_goblin"], root, 0.075, 0.01, 0.0, 0.22, n=4,
                  loc=(0.10, sy, 0.88), rot=(ry * 1.4, -0.3, 0.0))
    add_cyl_z("Helm", pal["fn_iron"], root, 0.20, 0.06, 0.94, 1.18, n=8, loc=(0.12, 0.0, 0.0))
    add_box("Eyes", pal["glow_lime"], root, (0.08, 0.18, 0.06), loc=(0.31, 0.0, 0.90))
    add_box("Blade", pal["fn_steel"], root, (0.48, 0.06, 0.12), loc=(0.44, -0.24, 0.56), rot=(0, -0.25, 0), taper=0.55)
    tw.add_point_light("Light", root, (0.55, 0.0, 0.95), (0.45, 1.0, 0.15), energy=12.0, radius=0.35)
    return root


def build_fantasy_soldier(pal):
    """Orc Ironclad Warrior with Spiked Pauldrons & Great Axe."""
    root = tw.make_empty("Fantasy_Soldier")
    add_striding_legs("Orc", pal["fn_iron"], pal["fn_orc"], pal["fn_steel"], root, stance_x=0.14, y_sep=0.20, leg_h=0.50)
    add_box("Armor", pal["fn_iron"], root, (0.42, 0.56, 0.48), loc=(0.0, 0.0, 0.72), taper=1.14)
    add_box("Trim", pal["fn_crimson"], root, (0.44, 0.20, 0.40), loc=(0.02, 0.0, 0.62))
    for sy in (-0.36, 0.36):
        add_box(f"Pauldron_{sy}", pal["fn_steel"], root, (0.30, 0.24, 0.24), loc=(0.0, sy, 0.92))
        add_cyl_z(f"Spike_{sy}", pal["fn_bone"], root, 0.06, 0.01, 1.02, 1.24, loc=(0.0, sy, 0.0))
        add_box(f"Arm_{sy}", pal["fn_orc"], root, (0.28, 0.14, 0.14), loc=(0.16, sy * 0.88, 0.74))
    add_sphere("OrcHead", pal["fn_orc"], root, 0.21, loc=(0.06, 0.0, 1.12))
    add_cyl_z("Helm", pal["fn_iron"], root, 0.22, 0.16, 1.12, 1.32, n=8, loc=(0.06, 0.0, 0.0))
    add_box("Eyes", pal["glow_fire"], root, (0.08, 0.20, 0.06), loc=(0.24, 0.0, 1.12))
    add_cyl_z("AxeHaft", pal["fn_wood"], root, 0.04, 0.04, 0.24, 1.24, loc=(0.34, -0.28, 0.0), rot=(0, 0.35, 0))
    add_box("AxeHead", pal["fn_steel"], root, (0.32, 0.06, 0.36), loc=(0.56, -0.28, 1.04), rot=(0, 0.35, 0), taper=0.80)
    add_cyl_x("Shield", pal["fn_wood"], root, 0.28, 0.28, 0.28, 0.36, n=12, loc=(0.0, 0.34, 0.68))
    add_cyl_x("Boss", pal["fn_gold"], root, 0.10, 0.12, 0.34, 0.40, n=8, loc=(0.0, 0.34, 0.68))
    tw.add_point_light("Light", root, (0.50, 0.0, 1.15), (1.0, 0.34, 0.08), energy=14.0, radius=0.38)
    return root


def build_fantasy_swarm(pal):
    """Fierce Hunting Pack of 3 Dark-Iron Dire-Wolves with Spiked Manes."""
    root = tw.make_empty("Fantasy_Swarm")
    for idx, (ox, oy, sc) in enumerate([(0.30, 0.0, 1.10), (-0.28, -0.34, 0.98), (-0.28, 0.34, 0.98)]):
        sub = tw.make_empty(f"Wolf_{idx}", root, loc=(ox, oy, 0.0))
        sub.scale = (sc, sc, sc)
        for lx, pitch in [(-0.22, 0.24), (0.22, -0.24)]:
            for ly in (-0.12, 0.12):
                add_box(f"Leg_{idx}_{lx}_{ly}", pal["fn_wolf"], sub, (0.10, 0.10, 0.30), loc=(lx, ly, 0.15), rot=(0, pitch, 0))
        add_box(f"Body_{idx}", pal["fn_wolf"], sub, (0.58, 0.26, 0.26), loc=(0.0, 0.0, 0.36), taper=0.84)
        add_box(f"Mane_{idx}", pal["fn_wolf_fur"], sub, (0.34, 0.32, 0.24), loc=(0.14, 0.0, 0.44))
        add_box(f"Head_{idx}", pal["fn_wolf"], sub, (0.30, 0.20, 0.20), loc=(0.36, 0.0, 0.50), taper=0.68)
        for ey in (-0.08, 0.08):
            add_cyl_z(f"WEar_{idx}_{ey}", pal["fn_wolf"], sub, 0.05, 0.01, 0.56, 0.72, n=4, loc=(0.28, ey, 0.0))
        add_box(f"Eyes_{idx}", pal["glow_gold"], sub, (0.06, 0.14, 0.05), loc=(0.48, 0.0, 0.54))
        add_box(f"Tail_{idx}", pal["fn_wolf_fur"], sub, (0.30, 0.09, 0.09), loc=(-0.38, 0.0, 0.40), rot=(0, -0.45, 0))
    tw.add_point_light("Light", root, (0.5, 0.0, 0.65), (1.0, 0.68, 0.12), energy=14.0, radius=0.35)
    return root


def build_fantasy_runner(pal):
    """Dark Knight Shadow Rider on Armored War-Charger."""
    root = tw.make_empty("Fantasy_Runner")
    for lx in (-0.34, 0.34):
        for ly in (-0.18, 0.18):
            add_box(f"HLeg_{lx}_{ly}", pal["fn_darkstone"], root, (0.12, 0.12, 0.44), loc=(lx, ly, 0.22), rot=(0, -0.22 if lx > 0 else 0.22, 0))
    add_box("HBody", pal["fn_darkstone"], root, (0.94, 0.36, 0.36), loc=(0.0, 0.0, 0.56))
    add_box("Barding", pal["fn_crimson"], root, (0.98, 0.40, 0.20), loc=(0.0, 0.0, 0.50))
    add_box("HNeck", pal["fn_iron"], root, (0.28, 0.22, 0.40), loc=(0.44, 0.0, 0.80), rot=(0, 0.35, 0))
    add_box("HHead", pal["fn_steel"], root, (0.34, 0.20, 0.20), loc=(0.64, 0.0, 0.94), rot=(0, 0.30, 0), taper=0.68)
    add_box("RTorso", pal["fn_iron"], root, (0.32, 0.38, 0.42), loc=(-0.06, 0.0, 0.94), rot=(0, 0.20, 0))
    add_cyl_z("RHelm", pal["fn_steel"], root, 0.16, 0.10, 1.14, 1.36, n=8, loc=(0.02, 0.0, 0.0))
    add_cyl_x("Lance", pal["fn_gold"], root, 0.045, 0.010, -0.25, 1.36, loc=(0.0, -0.24, 0.92))
    add_box("EyeGlow", pal["glow_fire"], root, (0.08, 0.16, 0.05), loc=(0.74, 0.0, 0.95))
    tw.add_point_light("Light", root, (0.75, 0.0, 1.05), (1.0, 0.28, 0.06), energy=15.0, radius=0.38)
    return root


def build_fantasy_tank(pal):
    """Heavy Plate Bastion Paladin / Knight with Giant Tower Shield."""
    root = tw.make_empty("Fantasy_Tank")
    add_striding_legs("KnT", pal["fn_iron"], pal["fn_steel"], pal["fn_gold"], root, stance_x=0.14, y_sep=0.22, leg_h=0.50)
    add_box("Cuirass", pal["fn_steel"], root, (0.48, 0.62, 0.56), loc=(-0.04, 0.0, 0.76), taper=1.14)
    add_box("GoldTrim", pal["fn_gold"], root, (0.50, 0.18, 0.44), loc=(0.0, 0.0, 0.76))
    add_cyl_z("GreatHelm", pal["fn_steel"], root, 0.22, 0.20, 1.02, 1.34, n=8, loc=(0.0, 0.0, 0.0))
    add_box("Plume", pal["fn_crimson"], root, (0.28, 0.10, 0.22), loc=(-0.08, 0.0, 1.40))
    add_box("Visor", pal["glow_gold"], root, (0.08, 0.24, 0.06), loc=(0.18, 0.0, 1.18))
    add_box("TowerShield", pal["fn_steel"], root, (0.12, 0.74, 1.02), loc=(0.46, 0.10, 0.66), rot=(0, -0.08, -0.18), bev=0.02)
    add_box("ShieldRim", pal["fn_gold"], root, (0.14, 0.18, 0.86), loc=(0.47, 0.10, 0.66), rot=(0, -0.08, -0.18))
    add_box("ShieldGlow", pal["glow_gold"], root, (0.15, 0.44, 0.12), loc=(0.47, 0.10, 0.70), rot=(0, -0.08, -0.18))
    tw.add_point_light("Light", root, (0.65, 0.12, 0.90), (1.0, 0.72, 0.12), energy=15.0, radius=0.40)
    return root


def build_fantasy_healer(pal):
    """Arcane Cleric Priest with Glowing Emerald Rune Staff."""
    root = tw.make_empty("Fantasy_Healer")
    add_cyl_z("Robe", pal["fn_robe"], root, 0.40, 0.24, 0.0, 0.88, n=12, loc=(0.0, 0.0, 0.0))
    add_box("Stole", pal["fn_gold"], root, (0.32, 0.34, 0.46), loc=(0.04, 0.0, 0.64))
    add_cyl_z("Hood", pal["fn_robe"], root, 0.24, 0.12, 0.86, 1.24, n=10, loc=(0.0, 0.0, 0.0))
    add_box("Eyes", pal["glow_green"], root, (0.08, 0.18, 0.06), loc=(0.16, 0.0, 1.02))
    add_cyl_z("Staff", pal["fn_wood"], root, 0.042, 0.036, 0.0, 1.28, loc=(0.30, -0.28, 0.0), rot=(0, 0.14, 0))
    add_cyl_z("StaffRing", pal["fn_gold"], root, 0.14, 0.14, 1.24, 1.32, loc=(0.38, -0.28, 0.0))
    tw.add_mesh(tw.bm_crystal(0.14, 0.14, 0.18, 0.24, n=6), "HealGem", pal["glow_green"], root, loc=(0.38, -0.28, 1.44))
    tw.add_point_light("Light", root, (0.50, -0.28, 1.45), (0.12, 1.0, 0.35), energy=20.0, radius=0.40)
    return root


def build_fantasy_specter(pal):
    """Spectral Wraith Knight in Haunted Shroud with Runic Kite Shield & Soul Blade."""
    root = tw.make_empty("Fantasy_Specter")
    add_cyl_z("Trail", pal["fn_ghost"], root, 0.14, 0.34, 0.16, 0.78, n=8, loc=(0.0, 0.0, 0.0))
    add_cyl_z("WispRim", pal["glow_arc"], root, 0.31, 0.35, 0.10, 0.16, n=8, loc=(0.0, 0.0, 0.0))
    add_box("Chest", pal["fn_iron"], root, (0.34, 0.48, 0.44), loc=(0.02, 0.0, 0.88), taper=1.18)
    for sy in (-0.30, 0.30):
        add_box(f"Pauldron_{sy}", pal["fn_steel"], root, (0.22, 0.18, 0.20), loc=(0.0, sy, 1.06), rot=(sy * 0.6, 0, 0), taper=0.75)
    add_cyl_z("CrownHelm", pal["fn_iron"], root, 0.20, 0.12, 1.08, 1.38, n=6, loc=(0.04, 0.0, 0.0))
    add_box("Eyes", pal["glow_arc"], root, (0.08, 0.22, 0.06), loc=(0.20, 0.0, 1.18))
    # Medieval pointed Kite/Tower Rune Shield (dark steel plate + cyan rune rim & cross)
    add_box("KiteFrame", pal["fn_steel"], root, (0.06, 0.56, 0.76), loc=(0.40, 0.22, 0.78), rot=(0, 0, -0.26), taper=0.72)
    add_box("KiteCore", pal["shield_glass_blue"], root, (0.07, 0.44, 0.62), loc=(0.42, 0.22, 0.78), rot=(0, 0, -0.26), taper=0.74)
    add_box("RuneV", pal["glow_arc"], root, (0.08, 0.07, 0.48), loc=(0.44, 0.22, 0.78), rot=(0, 0, -0.26))
    add_box("RuneH", pal["glow_arc"], root, (0.08, 0.30, 0.07), loc=(0.44, 0.22, 0.86), rot=(0, 0, -0.26))
    add_box("Sword", pal["glow_arc"], root, (0.68, 0.06, 0.12), loc=(0.34, -0.34, 0.72), rot=(0, -0.28, 0))
    tw.add_point_light("Light", root, (0.55, 0.15, 0.95), (0.06, 0.85, 1.0), energy=15.0, radius=0.45)
    return root


def build_fantasy_boss(pal):
    """Majestic Crimson Elder Wyvern Dragon with Sweeping Arched Wings & Flame Maw."""
    root = tw.make_empty("Fantasy_Boss")
    for sx in (-0.28, 0.28):
        for sy in (-0.34, 0.34):
            add_box(f"DLeg_{sx}_{sy}", pal["fn_dragon"], root, (0.24, 0.22, 0.44), loc=(sx, sy, 0.22))
    add_box("DTorso", pal["fn_dragon"], root, (1.06, 0.66, 0.54), loc=(-0.08, 0.0, 0.62), taper=0.86, bev=0.025)
    add_box("Belly", pal["fn_gold"], root, (0.86, 0.46, 0.18), loc=(-0.02, 0.0, 0.42))
    # Spinal crest spikes!
    for i, dx in enumerate([-0.38, -0.14, 0.10]):
        add_cyl_z(f"DSpine_{i}", pal["fn_bone"], root, 0.07, 0.01, 0.86, 1.06, n=4, loc=(dx, 0.0, 0.0))
    add_box("Tail", pal["fn_dragon"], root, (0.84, 0.22, 0.22), loc=(-0.82, 0.0, 0.48), rot=(0, 0.28, 0), taper=0.40)
    add_box("Neck", pal["fn_dragon"], root, (0.36, 0.30, 0.56), loc=(0.44, 0.0, 1.02), rot=(0, 0.42, 0))
    add_box("Head", pal["fn_dragon"], root, (0.58, 0.36, 0.30), loc=(0.76, 0.0, 1.24), rot=(0, 0.18, 0), taper=0.60)
    add_box("FireMaw", pal["glow_fire"], root, (0.18, 0.20, 0.09), loc=(0.98, 0.0, 1.18))
    add_box("Eyes", pal["glow_gold"], root, (0.08, 0.28, 0.07), loc=(0.78, 0.0, 1.32))
    for sy, rz in [(-0.14, -0.3), (0.14, 0.3)]:
        add_cyl_z(f"Horn_{sy}", pal["fn_bone"], root, 0.075, 0.01, 0.0, 0.46,
                  loc=(0.56, sy, 1.34), rot=(rz, -0.65, 0))
    # Large sweeping upright-angled wyvern bat wings anchored directly into the torso shoulders!
    for sy_sign in (-1.0, 1.0):
        add_box(f"WingRoot_{sy_sign}", pal["fn_dragon"], root, (0.26, 0.22, 0.22), loc=(-0.02, sy_sign * 0.28, 0.84))
        add_box(f"WingInner_{sy_sign}", pal["fn_wing"], root, (0.96, 1.04, 0.055),
                loc=(-0.18, sy_sign * 0.64, 1.08), rot=(sy_sign * 0.58, -0.06, sy_sign * -0.20), taper=0.76)
        add_box(f"WingSpar_{sy_sign}", pal["fn_dragon"], root, (0.14, 1.08, 0.10),
                loc=(0.18, sy_sign * 0.64, 1.10), rot=(sy_sign * 0.58, -0.06, sy_sign * -0.20))
    tw.add_point_light("Light", root, (1.05, 0.0, 1.28), (1.0, 0.26, 0.04), energy=18.0, radius=0.45)
    return root


UNIT_BUILDERS = {
    ("scifi", "scout"): build_scifi_scout,
    ("scifi", "soldier"): build_scifi_soldier,
    ("scifi", "swarm"): build_scifi_swarm,
    ("scifi", "runner"): build_scifi_runner,
    ("scifi", "tank"): build_scifi_tank,
    ("scifi", "healer"): build_scifi_healer,
    ("scifi", "specter"): build_scifi_specter,
    ("scifi", "boss"): build_scifi_boss,
    ("fantasy", "scout"): build_fantasy_scout,
    ("fantasy", "soldier"): build_fantasy_soldier,
    ("fantasy", "swarm"): build_fantasy_swarm,
    ("fantasy", "runner"): build_fantasy_runner,
    ("fantasy", "tank"): build_fantasy_tank,
    ("fantasy", "healer"): build_fantasy_healer,
    ("fantasy", "specter"): build_fantasy_specter,
    ("fantasy", "boss"): build_fantasy_boss,
    ("military", "scout"): build_military_scout,
    ("military", "soldier"): build_military_soldier,
    ("military", "swarm"): build_military_swarm,
    ("military", "runner"): build_military_runner,
    ("military", "tank"): build_military_tank,
    ("military", "healer"): build_military_healer,
    ("military", "specter"): build_military_specter,
    ("military", "boss"): build_military_boss,
}


def setup_unit_scene():
    pal = tw.setup_scene_once()
    scene = bpy.context.scene
    if hasattr(scene.eevee, "taa_render_samples"):
        scene.eevee.taa_render_samples = 32
    cam = scene.camera
    cam.data.ortho_scale = 3.20
    target = Vector((0.0, 0.0, 0.62))
    d_xy = 4.6
    d_z = math.sqrt(2.0) * d_xy * math.tan(math.asin(0.48))
    cam.location = Vector((d_xy, -d_xy, target.z + d_z))
    cam.rotation_euler = (target - cam.location).to_track_quat("-Z", "Y").to_euler()
    return build_unit_palette(pal)


def render_one_unit(theme, kind, pal, export_glb=True):
    os.makedirs(MODELS_DIR, exist_ok=True)
    os.makedirs(FRAMES_DIR, exist_ok=True)
    root = UNIT_BUILDERS[(theme, kind)](pal)

    glb_bytes = 0
    if export_glb:
        bpy.ops.object.select_all(action="DESELECT")
        objs = [o for o in tw.collect_hierarchy(root) if o.type != "LIGHT"]
        for o in objs:
            o.select_set(True)
        bpy.context.view_layer.objects.active = root
        glb_path = os.path.join(MODELS_DIR, f"unit_{theme}_{kind}.glb")
        bpy.ops.export_scene.gltf(
            filepath=glb_path,
            export_format="GLB",
            use_selection=True,
            export_apply=True,
        )
        glb_bytes = os.path.getsize(glb_path)

    out_f = os.path.join(FRAMES_DIR, f"{theme}_{kind}_f.png")
    bpy.context.scene.render.filepath = out_f
    bpy.ops.render.render(write_still=True)

    # Rotate model 180 deg around Z to render rear/away-facing view (-X -> screen up-left)
    root.rotation_euler = (0.0, 0.0, math.pi)
    out_b = os.path.join(FRAMES_DIR, f"{theme}_{kind}_b.png")
    bpy.context.scene.render.filepath = out_b
    bpy.ops.render.render(write_still=True)

    tw.remove_hierarchy(root)
    print(f"DONE_UNIT {theme}_{kind} glb_bytes={glb_bytes}", flush=True)


def build_prop_scifi_pylon(pal):
    root = tw.make_empty("Prop_SciFi_1")
    add_cyl_z("Plinth", pal["sf_dark"], root, 0.44, 0.36, 0.0, 0.24, n=6)
    add_cyl_z("CoreRing", pal["glow_cyan"], root, 0.30, 0.30, 0.24, 0.32, n=6)
    add_cyl_z("Spire", pal["sf_mid"], root, 0.20, 0.08, 0.30, 1.55, n=6)
    add_cyl_z("Beacon", pal["glow_cyan"], root, 0.11, 0.02, 1.55, 1.92, n=6)
    for ang in (0.4, 2.5, 4.6):
        dx, dy = math.cos(ang) * 0.24, math.sin(ang) * 0.24
        add_box(f"Fin_{ang:.1f}", pal["sf_light"], root, (0.22, 0.07, 0.92), loc=(dx, dy, 0.80), rot=(0, 0, ang), taper=0.7)
    tw.add_point_light("Light", root, (0.0, 0.0, 1.65), (0.06, 0.88, 1.0), energy=14.0, radius=0.45)
    return root


def build_prop_scifi_relay(pal):
    root = tw.make_empty("Prop_SciFi_2")
    add_box("Base", pal["sf_dark"], root, (0.76, 0.76, 0.26), loc=(0, 0, 0.13), taper=0.88)
    add_box("Rack", pal["sf_mid"], root, (0.48, 0.44, 0.88), loc=(-0.06, 0.04, 0.66), taper=0.82)
    add_box("LEDStrip", pal["glow_cyan"], root, (0.06, 0.30, 0.56), loc=(0.18, 0.04, 0.72))
    add_cyl_z("DishPost", pal["sf_light"], root, 0.07, 0.06, 1.05, 1.38)
    add_cyl_x("Dish", pal["sf_light"], root, 0.34, 0.12, 0.0, 0.16, n=12, loc=(0.06, -0.04, 1.44), rot=(0.2, -0.45, -0.35))
    add_box("SolarWing", pal["shield_glass_blue"], root, (0.06, 0.70, 0.28), loc=(-0.08, -0.34, 0.96), rot=(0.28, 0, 0))
    return root


def build_prop_scifi_crystals(pal):
    root = tw.make_empty("Prop_SciFi_3")
    add_cyl_z("RockBase", pal["sf_dark"], root, 0.56, 0.42, 0.0, 0.28, n=7)
    for name, dx, dy, h, r, rx, ry, mat in [
        ("C1", 0.02, -0.02, 1.55, 0.17, 0.08, -0.06, pal["glow_cyan"]),
        ("C2", -0.20, 0.14, 1.12, 0.14, -0.24, -0.22, pal["glow_arc"]),
        ("C3", 0.22, 0.18, 0.98, 0.12, 0.22, 0.18, pal["glow_cyan"]),
        ("C4", -0.04, -0.22, 0.88, 0.11, -0.18, 0.24, pal["shield_glass_purp"]),
    ]:
        tw.add_mesh(tw.bm_crystal(r, r * 0.85, 0.14, h * 0.92, n=6), name, mat, root, loc=(dx, dy, 0.34), rot=(rx, ry, 0.3))
    tw.add_point_light("Light", root, (0.0, 0.0, 1.25), (0.08, 0.85, 1.0), energy=12.0, radius=0.50)
    return root


def build_prop_military_radar(pal):
    root = tw.make_empty("Prop_Mil_1")
    add_box("ConcretePad", pal["ml_steel"], root, (0.88, 0.88, 0.20), loc=(0, 0, 0.10), taper=0.92)
    add_box("Hesco1", pal["ml_tan"], root, (0.34, 0.74, 0.34), loc=(-0.22, 0.0, 0.34))
    add_box("Cabin", pal["ml_olive"], root, (0.48, 0.50, 0.52), loc=(0.10, -0.04, 0.44))
    add_cyl_z("Mast", pal["ml_dark"], root, 0.06, 0.05, 0.68, 1.46)
    add_box("RadarBar", pal["ml_olive_hi"], root, (0.14, 0.72, 0.20), loc=(0.10, -0.04, 1.52), rot=(0, 0, 0.52))
    add_box("Beacon", pal["glow_orange"], root, (0.08, 0.08, 0.10), loc=(0.10, -0.04, 1.66))
    return root


def build_prop_military_barricade(pal):
    root = tw.make_empty("Prop_Mil_2")
    add_box("BunkerSlab", pal["ml_steel"], root, (0.92, 0.78, 0.22), loc=(0, 0, 0.11), taper=0.94)
    add_box("WallMain", pal["ml_tan"], root, (0.28, 0.68, 0.46), loc=(0.16, 0.0, 0.42), taper=0.80)
    add_box("Drums", pal["ml_olive"], root, (0.28, 0.28, 0.38), loc=(-0.20, -0.16, 0.38))
    add_cyl_z("TankBarrelDrum", pal["ml_olive_hi"], root, 0.12, 0.12, 0.20, 0.56, loc=(-0.18, 0.16, 0.0))
    # Hedghog X bars
    for rz in (-0.4, 0.4):
        add_box(f"Hog_{rz}", pal["ml_dark"], root, (0.46, 0.07, 0.07), loc=(0.34, -0.18, 0.30), rot=(0.6, rz, 0.5))
    return root


def build_prop_military_watchtower(pal):
    root = tw.make_empty("Prop_Mil_3")
    for sx in (-0.24, 0.24):
        for sy in (-0.24, 0.24):
            add_box(f"Leg_{sx}_{sy}", pal["ml_dark"], root, (0.09, 0.09, 0.92), loc=(sx, sy, 0.46))
    add_box("Deck", pal["ml_olive"], root, (0.76, 0.76, 0.14), loc=(0, 0, 0.94))
    add_box("SandRim", pal["ml_tan"], root, (0.70, 0.70, 0.26), loc=(0, 0, 1.12))
    add_box("Roof", pal["ml_olive_hi"], root, (0.82, 0.82, 0.10), loc=(0, 0, 1.56), taper=0.82)
    for sx in (-0.26, 0.26):
        for sy in (-0.26, 0.26):
            add_box(f"Post_{sx}_{sy}", pal["ml_dark"], root, (0.06, 0.06, 0.40), loc=(sx, sy, 1.38))
    add_box("Searchlight", pal["glow_cyan"], root, (0.14, 0.14, 0.12), loc=(0.28, -0.22, 1.28))
    return root


ENV_PROPS = [
    ("scifi_1", build_prop_scifi_pylon),
    ("scifi_2", build_prop_scifi_relay),
    ("scifi_3", build_prop_scifi_crystals),
    ("military_1", build_prop_military_radar),
    ("military_2", build_prop_military_barricade),
    ("military_3", build_prop_military_watchtower),
]


def render_env_props(pal):
    os.makedirs(FRAMES_DIR, exist_ok=True)
    for name, fn in ENV_PROPS:
        root = fn(pal)
        out_png = os.path.join(FRAMES_DIR, f"prop_{name}.png")
        bpy.context.scene.render.filepath = out_png
        bpy.ops.render.render(write_still=True)
        tw.remove_hierarchy(root)
        print(f"DONE_PROP prop_{name}", flush=True)


def main():
    args = sys.argv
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
    elif "--props-only" not in args:
        targets = [(t, k) for t in THEMES for k in KINDS]

    pal = setup_unit_scene()
    for theme, kind in targets:
        render_one_unit(theme, kind, pal, export_glb=("--no-glb" not in args))
    if "--props" in args or "--props-only" in args or not ("--only" in args or "--theme" in args):
        render_env_props(pal)


if __name__ == "__main__":
    main()

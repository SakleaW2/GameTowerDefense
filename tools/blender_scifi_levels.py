"""
Generate Clash-of-Clans style multi-level 3D upgrades (Lv.2..Lv.5) for all 6 Sci-Fi (2077) towers:
  Kinds: rapid, slow, splash, tesla, sniper, venom
  Levels: 2, 3, 4, 5  (Lv.1 keeps original assets/iso/tower_scifi_{kind}_sheet.png)

Progressive visual evolution:
  Lv.2: Reinforced alloy armor cheeks, dual vents, secondary barrels/coils
  Lv.3: Multi-barrel / multi-crystal / twin-canon heavy industrial alloy + copper manifolds
  Lv.4: Dreadnought quad/tri arrays + Royal Gold power conduits & orbital halos
  Lv.5: Apex Obsidian + Royal Gold citadel bastion with dual halos, heavy cores & blazing emitters

Outputs 32-angle RGBA 320x320 frames to:
  <artifact_dir>/scratch/tower_frames_scifi_lv/scifi_{kind}_lv{level}/frame_00..31.png

CLI flags:
  --only rapid_2,tesla_5     Render specific kind_level pairs
  --level 5                  Render all 6 kinds for one level
  --frames 32                Rotation frame count (default 32)
"""

import math
import os
import sys

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
if SCRIPT_DIR not in sys.path:
    sys.path.insert(0, SCRIPT_DIR)

import bpy
from mathutils import Euler
import blender_all_towers as bat

LV_FRAMES_ROOT = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\tower_frames_scifi_lv"
)
KINDS = ["rapid", "slow", "splash", "tesla", "sniper", "venom"]
LEVELS = [2, 3, 4, 5]


def enhance_palette(P):
    P["sf_obsidian"] = bat.mat_metal("SF_Obsidian", (0.032, 0.042, 0.068, 1.0), 0.94, 0.14, 0.24, 0.018, 0.42)
    P["sf_gold"] = bat.mat_metal("SF_Gold", (0.92, 0.68, 0.14, 1.0), 0.96, 0.12, 0.24, 0.016, 0.36)
    P["sf_chrome"] = bat.mat_metal("SF_Chrome", (0.68, 0.76, 0.86, 1.0), 0.96, 0.10, 0.20, 0.012, 0.32)
    return P


def add_scifi_pedestal_lv(base, P, glow_key, level, base_height=0.92, stairs=True):
    """Progressive armored sci-fi base pedestal scaling visibly from Lv.2 to Lv.5."""
    h = base_height + (level - 1) * 0.045
    off = math.pi / 8.0
    hull_mat = P["sf_obsidian"] if level >= 5 else (P["sf_dark"] if level >= 4 else P["sf_stone"])
    skirt_mat = P["sf_obsidian"] if level >= 4 else P["sf_gun"]
    trim_mat = P["sf_gold"] if level >= 4 else (P["sf_copper"] if level == 3 else P["sf_light"])
    skirt_r = 1.18 + (level - 1) * 0.035

    # Tiered foundation skirt + double glowing seam on higher tiers
    bat.add_mesh(bat.bm_frustum(8, skirt_r, skirt_r - 0.06, 0.0, 0.14, off), "B_Skirt", skirt_mat, base, bevel_w=0.014)
    bat.add_mesh(bat.bm_ring_z(skirt_r - 0.06, skirt_r - 0.16, 0.13, 0.185, 8, off), "B_GlowSeam", P[glow_key], base, bevel_w=0.004)
    if level >= 3:
        bat.add_mesh(bat.bm_ring_z(skirt_r + 0.02, skirt_r - 0.05, 0.06, 0.11, 8, off), "B_TrimBand", trim_mat, base, bevel_w=0.006)
    bat.add_mesh(bat.bm_frustum(8, 1.10, 1.04, 0.18, 0.26, off), "B_Plinth", P["sf_mid"] if level < 5 else P["sf_dark"], base, bevel_w=0.012)
    bat.add_mesh(bat.bm_frustum(8, 0.98 + (level - 2) * 0.02, 0.80 + (level - 2) * 0.02, 0.25, h - 0.08, off), "B_Hull", hull_mat, base, bevel_w=0.016)
    bat.add_mesh(bat.bm_frustum(8, 0.86 + (level - 2) * 0.02, 0.80 + (level - 2) * 0.02, h - 0.10, h, off), "B_TopDeck", trim_mat if level >= 5 else P["sf_dark"], base, bevel_w=0.014)

    # Rotating bearing collar + gear teeth (gold gear collar at Lv.4-5!)
    collar_mat = P["sf_gold"] if level >= 4 else P["sf_light"]
    bat.add_mesh(bat.bm_ring_z(0.74, 0.56, h - 0.01, h + 0.095, 28), "B_Collar", collar_mat, base, bevel_w=0.009)
    bat.add_mesh(bat.bm_ring_z(0.58, 0.48, h - 0.01, h + 0.06, 24), "B_InnerRing", P["sf_gun"], base, bevel_w=0.005)
    bat.add_mesh(bat.bm_frustum(24, 0.51, 0.51, h - 0.02, h + 0.03), "B_DeckPlate", P["sf_dark"], base, bevel_w=0.004)
    if level >= 4:
        bat.add_mesh(bat.bm_ring_z(0.76, 0.72, h + 0.01, h + 0.055, 24), "B_HaloGlowRing", P[glow_key], base, bevel_w=0.003)

    # Corner armor buttresses + progressive crystal pylons around base perimeter
    n_but = 8
    for i in range(n_but):
        ang = i * math.pi / 4.0 + off
        c, s = math.cos(ang), math.sin(ang)
        but_w = 0.19 + (level - 2) * 0.018
        bat.add_mesh(
            bat.bm_box(but_w, 0.18, h - 0.12, taper=0.72), f"B_Buttress{i}", P["sf_dark"] if level < 5 else P["sf_obsidian"], base,
            loc=(c * (0.94 + (level - 2) * 0.015), s * (0.94 + (level - 2) * 0.015), 0.16 + (h - 0.14) * 0.45),
            rot=(0, -0.22, ang), bevel_w=0.012,
        )
        bat.add_mesh(
            bat.bm_box(0.26, 0.24, 0.11, taper=0.84), f"B_FootPad{i}", trim_mat if (level >= 4 and i % 2 == 0) else P["sf_light"], base,
            loc=(c * (1.09 + (level - 2) * 0.018), s * (1.09 + (level - 2) * 0.018), 0.065),
            rot=(0, 0, ang), bevel_w=0.008,
        )
        # Lv.3+ extra corner shoulder crystal/conduit caps on alternating corners
        if level >= 3 and i % 2 == 0:
            bat.add_mesh(
                bat.bm_frustum(6, 0.065, 0.045, h - 0.03, h + 0.11 + (level - 3) * 0.04), f"B_Pylon{i}", trim_mat, base,
                loc=(c * 0.88, s * 0.88, 0.0), bevel_w=0.005,
            )
            if level >= 4:
                bat.add_mesh(
                    bat.bm_crystal(0.055, 0.055, 0.05, 0.12, 6), f"B_PylonGlow{i}", P[glow_key], base,
                    loc=(c * 0.88, s * 0.88, h + 0.14 + (level - 3) * 0.04), bevel_w=0.002,
                )

    # Glowing side energy conduits (wider on higher levels)
    conduit_w = 0.09 + (level - 1) * 0.022
    for i in range(8):
        ang = i * math.pi / 4.0
        c, s = math.cos(ang), math.sin(ang)
        bat.add_mesh(
            bat.bm_box(0.11, conduit_w + 0.12, h * 0.48), f"B_Frame{i}", P["sf_gun"], base,
            loc=(c * 0.84, s * 0.84, 0.20 + h * 0.30), rot=(0, -0.18, ang), bevel_w=0.008,
        )
        bat.add_mesh(
            bat.bm_box(0.08, conduit_w, h * 0.40), f"B_Glow{i}", P[glow_key], base,
            loc=(c * 0.89, s * 0.89, 0.20 + h * 0.30), rot=(0, -0.18, ang), bevel_w=0.004,
        )

    if stairs:
        for k in range(3):
            bat.add_mesh(
                bat.bm_box(0.14, 0.46 - k * 0.05, 0.068), f"B_Step{k}", trim_mat if level >= 5 else P["sf_light"], base,
                loc=(1.16 - k * 0.075 + (level - 1) * 0.02, 0.0, 0.035 + k * 0.068), bevel_w=0.006,
            )

    bat.add_point_light("L_BaseGlow", base, (0.0, 0.0, h + 0.10), bat.GLOW_LIGHT_RGB[glow_key], energy=12.0 + level * 2.5, radius=0.38)
    return h + 0.08


# ======================== 1. RAPID LASER (Lv.2..Lv.5) ========================

def build_scifi_rapid_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_scifi_pedestal_lv(base, P, "glow_cyan", level, 0.94, True)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    hull_mat = P["sf_obsidian"] if level >= 5 else P["sf_dark"]
    trim_mat = P["sf_gold"] if level >= 4 else (P["sf_copper"] if level == 3 else P["sf_light"])
    barrel_mat = P["sf_chrome"] if level >= 4 else P["sf_gun"]

    scale_h = 1.0 + (level - 1) * 0.055
    bat.add_mesh(bat.bm_sloped_hull(1.06 * scale_h, 1.08 * scale_h, 1.04 * scale_h), "T_Hull", hull_mat, turret, bevel_w=0.016)
    bat.add_mesh(bat.bm_box(0.68, 0.62, 0.12, taper=0.84), "T_RoofCap", trim_mat if level >= 4 else P["sf_light"], turret, loc=(-0.08, 0, 0.54 * scale_h), bevel_w=0.010)
    bat.add_mesh(bat.bm_box(0.38, 0.44, 0.07), "T_RoofGlow", P["glow_cyan"], turret, loc=(-0.08, 0, 0.61 * scale_h), bevel_w=0.003)

    for sy in (-0.52, 0.52):
        bat.add_mesh(bat.bm_box(0.84, 0.17 + level * 0.01, 0.38, taper=0.84), f"T_Cheek_{int(sy*10)}", P["sf_mid"] if level < 5 else P["sf_dark"], turret, loc=(-0.04, sy * scale_h, 0.28), bevel_w=0.010)
        bat.add_mesh(bat.bm_box(0.56, 0.045, 0.075), f"T_CheekGlow_{int(sy*10)}", P["glow_cyan"], turret, loc=(0.0, sy * scale_h * 1.15, 0.30), bevel_w=0.003)
        if level >= 3:
            # Side armored cooling fins / trim wing
            bat.add_mesh(bat.bm_box(0.46, 0.14, 0.12, taper=0.72), f"T_Wing_{int(sy*10)}", trim_mat, turret, loc=(-0.18, sy * (1.28 + (level - 3) * 0.06), 0.40), bevel_w=0.006)

    # Rear multi-cell capacitor reactor block
    bat.add_mesh(bat.bm_box(0.42, 0.72 + (level - 2) * 0.05, 0.42, taper=0.90), "T_Reactor", P["sf_gun"], turret, loc=(-0.68, 0, 0.27), bevel_w=0.012)
    cell_ys = [-0.24, 0.24] if level < 4 else [-0.30, 0.0, 0.30]
    for ci, sy in enumerate(cell_ys):
        ch = 0.46 + (level - 2) * 0.045
        bat.add_mesh(bat.bm_frustum(12, 0.105, 0.105, 0.08, ch), f"T_Cell{ci}", P["glow_cyan"], turret, loc=(-0.76, sy, 0.0), bevel_w=0.004)
        bat.add_mesh(bat.bm_frustum(12, 0.125, 0.125, ch - 0.02, ch + 0.06), f"T_CellCap{ci}", trim_mat, turret, loc=(-0.76, sy, 0.0), bevel_w=0.005)

    # Dorsal targeting pod + Lv.4-5 holographic halo crown
    bat.add_mesh(bat.bm_box(0.36, 0.28, 0.18), "T_OpticsPod", hull_mat, turret, loc=(0.24, 0.0, 0.58 * scale_h), bevel_w=0.008)
    bat.add_mesh(bat.bm_cyl_x(0.065, 0.065, 0.38, 0.46, 14), "T_OpticsLens", P["glow_cyan"], turret, loc=(0, 0, 0.58 * scale_h), bevel_w=0.002)
    if level >= 5:
        bat.add_mesh(bat.bm_ring_z(0.46, 0.38, 0.80, 0.86, 24), "T_ApexCrown", P["sf_gold"], turret, loc=(-0.06, 0, 0.0), bevel_w=0.005)
        bat.add_mesh(bat.bm_ring_z(0.39, 0.34, 0.81, 0.85, 24), "T_ApexCrownGlow", P["glow_cyan"], turret, loc=(-0.06, 0, 0.0), bevel_w=0.003)

    # Barrels evolve cleanly by level: Lv.2 heavy twin, Lv.3 tri-cluster, Lv.4 quad stacked, Lv.5 hex twin-rotary!
    if level == 2:
        offsets = [(-0.22, 0.30), (0.22, 0.30)]
        b_len = 1.46
    elif level == 3:
        offsets = [(-0.24, 0.26), (0.24, 0.26), (0.0, 0.44)]
        b_len = 1.50
    elif level == 4:
        offsets = [(-0.24, 0.23), (0.24, 0.23), (-0.24, 0.41), (0.24, 0.41)]
        b_len = 1.54
    else:
        offsets = [(-0.28, 0.21), (0.28, 0.21), (-0.28, 0.37), (0.28, 0.37), (-0.12, 0.47), (0.12, 0.47)]
        b_len = 1.60

    for bi, (sy, sz) in enumerate(offsets):
        bat.add_mesh(bat.bm_cyl_x(0.115, 0.105, 0.38, 0.72, 16), f"T_Mantlet{bi}", trim_mat if level >= 4 else P["sf_light"], turret, loc=(0, sy, sz), bevel_w=0.006)
        bat.add_mesh(bat.bm_cyl_x(0.076, 0.064, 0.68, b_len, 16), f"T_Barrel{bi}", barrel_mat, turret, loc=(0, sy, sz), bevel_w=0.005)
        bat.add_mesh(bat.bm_box(0.56, 0.032, 0.038), f"T_RailGlow{bi}", P["glow_cyan"], turret, loc=(1.04, sy, sz + 0.062), bevel_w=0.002)
        bat.add_mesh(bat.bm_cyl_x(0.092, 0.102, b_len - 0.04, b_len + 0.09, 14), f"T_Muzzle{bi}", trim_mat if level >= 5 else P["sf_dark"], turret, loc=(0, sy, sz), bevel_w=0.005)
        bat.add_mesh(bat.bm_cyl_x(0.056, 0.056, b_len + 0.08, b_len + 0.12, 12), f"T_Tip{bi}", P["glow_cyan"], turret, loc=(0, sy, sz), bevel_w=0.002)

    bat.add_point_light("L_Turret", turret, (0.55, 0.0, 0.58), bat.GLOW_LIGHT_RGB["glow_cyan"], energy=36.0 + level * 4.0, radius=0.22)
    return root, turret


# ======================== 2. CRYO OBELISK (Lv.2..Lv.5) ========================

def build_scifi_slow_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_scifi_pedestal_lv(base, P, "glow_indigo", level, 0.88, False)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    trim_mat = P["sf_gold"] if level >= 4 else (P["sf_copper"] if level == 3 else P["sf_light"])
    core_mat = P["sf_obsidian"] if level >= 5 else P["sf_dark"]

    bat.add_mesh(bat.bm_frustum(12, 0.58, 0.38, 0.0, 0.36 + level * 0.03), "T_CryoCore", core_mat, turret, bevel_w=0.012)
    bat.add_mesh(bat.bm_ring_z(0.44, 0.32, 0.28, 0.36, 18), "T_CryoGlowRing", P["glow_ice"], turret, bevel_w=0.004)

    # Number of surrounding liquid-nitrogen tanks scales 4 -> 4 -> 6 -> 6 -> 8!
    n_tanks = 4 if level == 2 else (6 if level in (3, 4) else 8)
    t_rad = 0.58 + (level - 2) * 0.03
    t_h = 0.52 + (level - 2) * 0.05
    for k in range(n_tanks):
        ang = k * (2.0 * math.pi / n_tanks) + math.pi / 4.0
        tx, ty = math.cos(ang) * t_rad, math.sin(ang) * t_rad
        bat.add_mesh(bat.bm_frustum(14, 0.145, 0.135, 0.0, t_h), f"T_Tank{k}", P["sf_mid"] if level < 5 else P["sf_dark"], turret, loc=(tx, ty, 0.0), bevel_w=0.008)
        bat.add_mesh(bat.bm_frustum(14, 0.16, 0.16, 0.14, 0.24), f"T_TankGlow{k}", P["glow_ice"], turret, loc=(tx, ty, 0.0), bevel_w=0.004)
        bat.add_mesh(bat.bm_frustum(14, 0.16, 0.10, t_h - 0.02, t_h + 0.08), f"T_TankDome{k}", trim_mat, turret, loc=(tx, ty, 0.0), bevel_w=0.006)
        bat.add_mesh(
            bat.bm_box(0.28, 0.075, 0.42 + (level - 2) * 0.04, taper=0.70), f"T_Prong{k}", trim_mat if level >= 4 else P["sf_light"], turret,
            loc=(math.cos(ang) * (t_rad * 0.72), math.sin(ang) * (t_rad * 0.72), 0.56 + (level - 2) * 0.04),
            rot=(0, -0.35, ang), bevel_w=0.007,
        )

    # Intersecting gimbal rings scale up to triple gold/glow rings at Lv.4-5!
    cz = 0.74 + (level - 2) * 0.06
    bat.add_mesh(bat.bm_ring_z(0.68, 0.58, cz - 0.20, cz - 0.11, 28), "T_Gimbal1", trim_mat, turret, rot=(0.48, 0.22, 0.0), bevel_w=0.008)
    bat.add_mesh(bat.bm_ring_z(0.58, 0.52, cz - 0.18, cz - 0.13, 28), "T_Gimbal1Glow", P["glow_indigo"], turret, rot=(0.48, 0.22, 0.0), bevel_w=0.003)
    bat.add_mesh(bat.bm_ring_z(0.54, 0.46, cz - 0.10, cz - 0.02, 28), "T_Gimbal2", P["glow_ice"], turret, rot=(-0.42, -0.26, 0.5), bevel_w=0.004)
    if level >= 3:
        bat.add_mesh(bat.bm_ring_z(0.74, 0.66, cz - 0.04, cz + 0.04, 28), "T_Gimbal3", trim_mat, turret, rot=(0.18, -0.52, 1.1), bevel_w=0.007)

    # Central crystal grows larger & gains crown crystal + more orbiting frost nodes
    cr_r = 0.26 + (level - 2) * 0.025
    bat.add_mesh(bat.bm_crystal(cr_r, cr_r, 0.36, 0.58 + (level - 2) * 0.06, 6 if level < 5 else 8), "T_Crystal", P["glow_ice"], turret, loc=(0, 0, cz), bevel_w=0.006)
    if level >= 4:
        bat.add_mesh(bat.bm_ring_z(0.40, 0.33, cz + 0.26, cz + 0.32, 24), "T_ApexCrown", P["sf_gold"], turret, bevel_w=0.004)
    n_nodes = 3 + (level - 1)
    for k in range(n_nodes):
        a = k * (2.0 * math.pi / n_nodes)
        bat.add_mesh(bat.bm_crystal(0.085, 0.085, 0.13, 0.18, 4), f"T_Node{k}", P["glow_indigo"] if k % 2 == 0 else P["glow_cyan"], turret,
                     loc=(math.cos(a) * (0.68 + (level - 2) * 0.04), math.sin(a) * (0.68 + (level - 2) * 0.04), cz + 0.08), bevel_w=0.002)

    bat.add_point_light("L_Turret", turret, (0.0, 0.0, cz + 0.15), bat.GLOW_LIGHT_RGB["glow_ice"], energy=42.0 + level * 5.0, radius=0.25)
    return root, turret


# ======================== 3. SIEGE PLASMA CANNON (Lv.2..Lv.5) ========================

def build_scifi_splash_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_scifi_pedestal_lv(base, P, "glow_orange", level, 0.90, True)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    hull_mat = P["sf_obsidian"] if level >= 5 else P["sf_dark"]
    trim_mat = P["sf_gold"] if level >= 4 else (P["sf_copper"] if level == 3 else P["sf_light"])
    sc = 1.0 + (level - 1) * 0.055

    bat.add_mesh(bat.bm_sloped_hull(1.18 * sc, 1.20 * sc, 1.12 * sc), "T_SiegeHull", hull_mat, turret, bevel_w=0.018)
    for sy in (-0.56, 0.56):
        bat.add_mesh(bat.bm_box(0.90, 0.20, 0.50, taper=0.80), f"T_ArmorCheek_{int(sy*10)}", P["sf_mid"] if level < 5 else P["sf_dark"], turret, loc=(0.0, sy * sc, 0.30), bevel_w=0.012)
        bat.add_mesh(bat.bm_box(0.50, 0.055, 0.16), f"T_SideVent_{int(sy*10)}", P["glow_orange"], turret, loc=(-0.08, sy * sc * 1.14, 0.32), bevel_w=0.003)
        # Side shoulder missile/capacitor rack from Lv.2+ (bigger & more tubes per level!)
        if level >= 2:
            pod_x = -0.10
            pod_y = sy * (sc + 0.16)
            pod_z = 0.54
            bat.add_mesh(bat.bm_box(0.48, 0.22, 0.24 + (level - 2) * 0.03), f"T_SidePod_{int(sy*10)}", trim_mat, turret, loc=(pod_x, pod_y, pod_z), bevel_w=0.008)
            rows = 2 if level < 4 else 3
            for r_i in range(rows):
                bat.add_mesh(bat.bm_cyl_x(0.05, 0.05, 0.12, 0.28, 12), f"T_PodGlow_{int(sy*10)}_{r_i}", P["glow_fire"], turret,
                             loc=(pod_x + 0.02, pod_y, pod_z - 0.05 + r_i * 0.075), bevel_w=0.002)

    # Rear glowing radiator core + copper/gold exhaust fins
    bat.add_mesh(bat.bm_box(0.36, 0.62, 0.36), "T_HeatCore", P["glow_orange"], turret, loc=(-0.68, 0, 0.30), bevel_w=0.005)
    for rz in (0.18, 0.28, 0.38, 0.48):
        bat.add_mesh(bat.bm_box(0.42, 0.72, 0.045), f"T_Fin_{int(rz*100)}", trim_mat, turret, loc=(-0.70, 0, rz), bevel_w=0.004)

    # Heavy cannons: Lv.2 single mega mortar; Lv.3-4 twin heavy siege barrels; Lv.5 twin mega barrels + dorsal plasma cannon!
    bp = bat.make_empty("T_BarrelPivot", turret, (0.16, 0.0, 0.40), (0.0, math.radians(-18.0), 0.0))
    if level == 2:
        barrel_list = [(0.0, 0.0, 0.29, 1.38)]
    elif level in (3, 4):
        barrel_list = [(-0.24, 0.0, 0.22, 1.42), (0.24, 0.0, 0.22, 1.42)]
    else:
        barrel_list = [(-0.27, -0.02, 0.22, 1.48), (0.27, -0.02, 0.22, 1.48), (0.0, 0.24, 0.20, 1.32)]

    for bi, (by, bz, br, blen) in enumerate(barrel_list):
        bat.add_mesh(bat.bm_cyl_x(br * 1.15, br * 0.98, -0.25, 0.52, 20), f"T_Breech{bi}", trim_mat if level >= 4 else P["sf_gun"], bp, loc=(0, by, bz), bevel_w=0.010)
        bat.add_mesh(bat.bm_cyl_x(br * 0.92, br * 0.80, 0.48, blen - 0.14, 20), f"T_Tube{bi}", hull_mat, bp, loc=(0, by, bz), bevel_w=0.009)
        for rx in (0.60, 0.82, 1.04):
            bat.add_mesh(bat.bm_cyl_x(br * 1.06, br * 1.06, rx - 0.04, rx + 0.04, 18), f"T_AccelGlow{bi}_{int(rx*10)}", P["glow_orange"], bp, loc=(0, by, bz), bevel_w=0.004)
            bat.add_mesh(bat.bm_cyl_x(br * 1.14, br * 1.14, rx - 0.075, rx - 0.035, 18), f"T_AccelCol{bi}_{int(rx*10)}", trim_mat, bp, loc=(0, by, bz), bevel_w=0.005)
        bat.add_mesh(bat.bm_cyl_x(br * 0.88, br * 1.12, blen - 0.18, blen, 20), f"T_Muzzle{bi}", trim_mat, bp, loc=(0, by, bz), bevel_w=0.008)
        bat.add_mesh(bat.bm_cyl_x(br * 0.78, br * 0.78, blen - 0.04, blen + 0.03, 16), f"T_Core{bi}", P["glow_fire"], bp, loc=(0, by, bz), bevel_w=0.003)

    bat.add_point_light("L_Turret", turret, (0.85, 0.0, 0.68), bat.GLOW_LIGHT_RGB["glow_orange"], energy=40.0 + level * 4.5, radius=0.24)
    return root, turret


# ======================== 4. TESLA COIL (Lv.2..Lv.5) ========================

def build_scifi_tesla_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_scifi_pedestal_lv(base, P, "glow_arc", level, 0.86, False)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    trim_mat = P["sf_gold"] if level >= 4 else P["sf_copper"]
    spire_mat = P["sf_obsidian"] if level >= 5 else P["sf_gun"]

    top_h = 1.00 + (level - 2) * 0.075
    bat.add_mesh(bat.bm_frustum(16, 0.52 + (level - 2) * 0.02, 0.24, -0.02, top_h), "T_SpireCore", spire_mat, turret, bevel_w=0.012)

    # Stacked copper/gold induction coils scale 6..8 rings
    n_coils = 5 + (level - 1)
    for idx in range(n_coils):
        t = idx / max(1, n_coils - 1)
        rz = 0.10 + t * (top_h - 0.22)
        r_out = 0.64 - t * 0.26
        r_in = r_out - 0.16
        bat.add_mesh(bat.bm_ring_z(r_out, r_in, rz, rz + 0.075, 28), f"T_Coil{idx}", trim_mat, turret, bevel_w=0.010)
        if idx % 2 == 0 or level >= 4:
            bat.add_mesh(bat.bm_ring_z(r_in + 0.03, r_in - 0.02, rz + 0.072, rz + 0.108, 24), f"T_CoilGlow{idx}", P["glow_arc"], turret, bevel_w=0.003)

    # Heavy vertical busbar pylons surround coil (3 -> 4 at Lv.4-5)
    n_bars = 3 if level < 4 else 4
    for k in range(n_bars):
        a = k * (2.0 * math.pi / n_bars) + math.pi
        bat.add_mesh(bat.bm_box(0.15, 0.09, top_h * 0.78, taper=0.65), f"T_Busbar{k}", trim_mat if level >= 5 else P["sf_light"], turret,
                     loc=(math.cos(a) * 0.48, math.sin(a) * 0.48, top_h * 0.40), rot=(0, -0.22, a), bevel_w=0.006)
        if level >= 3:
            bat.add_mesh(bat.bm_sphere(0.065, 2), f"T_BusOrb{k}", P["glow_arc"], turret,
                         loc=(math.cos(a) * 0.36, math.sin(a) * 0.36, top_h * 0.84), bevel_w=0.0)

    # Directional discharge focus prongs (2 -> 3 at Lv.3-4 -> 4 at Lv.5!)
    orb_z = top_h + 0.16
    bat.add_mesh(bat.bm_box(0.58, 0.28, 0.12), "T_ArcYoke", trim_mat, turret, loc=(0.32, 0.0, top_h), bevel_w=0.008)
    prong_ys = [-0.24, 0.24] if level == 2 else ([-0.28, 0.0, 0.28] if level in (3, 4) else [-0.34, -0.14, 0.14, 0.34])
    for pi, sy in enumerate(prong_ys):
        pz_off = 0.08 if (abs(sy) < 0.05 and level >= 3) else 0.0
        px_end = 1.05 + (level - 2) * 0.05
        bat.add_mesh(bat.bm_cyl_x(0.052, 0.028, 0.38, px_end, 12), f"T_Prong{pi}", trim_mat, turret, loc=(0, sy, top_h + 0.04 + pz_off), bevel_w=0.004)
        bat.add_mesh(bat.bm_sphere(0.072, 2), f"T_SparkTip{pi}", P["glow_arc"], turret, loc=(px_end + 0.02, sy, top_h + 0.04 + pz_off), bevel_w=0.0)
        bat.add_mesh(bat.bm_lightning_bolt((0.0, sy * 0.3, orb_z), (px_end, sy, top_h + 0.04 + pz_off), jitter=0.06, segs=4, r=0.022),
                     f"T_ArcBolt{pi}", P["glow_arc"], turret, bevel_w=0.0)

    orb_r = 0.25 + (level - 2) * 0.022
    bat.add_mesh(bat.bm_sphere(orb_r, 3), "T_TeslaOrb", P["glow_arc"], turret, loc=(0.0, 0.0, orb_z), bevel_w=0.0)
    bat.add_mesh(bat.bm_ring_z(orb_r + 0.11, orb_r + 0.06, orb_z - 0.025, orb_z + 0.025, 24), "T_OrbHalo1", trim_mat, turret, rot=(0.35, 0.2, 0.0), bevel_w=0.004)
    if level >= 4:
        bat.add_mesh(bat.bm_ring_z(orb_r + 0.16, orb_r + 0.11, orb_z - 0.02, orb_z + 0.02, 24), "T_OrbHalo2", P["glow_cyan"] if level == 5 else trim_mat, turret, rot=(-0.42, -0.25, 0.4), bevel_w=0.004)

    bat.add_point_light("L_Turret", turret, (0.25, 0.0, orb_z + 0.05), bat.GLOW_LIGHT_RGB["glow_arc"], energy=46.0 + level * 5.0, radius=0.26)
    return root, turret


# ======================== 5. RAILGUN SNIPER (Lv.2..Lv.5) ========================

def build_scifi_sniper_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_scifi_pedestal_lv(base, P, "glow_magenta", level, 0.94, False)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    hull_mat = P["sf_obsidian"] if level >= 5 else P["sf_dark"]
    trim_mat = P["sf_gold"] if level >= 4 else (P["sf_copper"] if level == 3 else P["sf_light"])
    sc = 1.0 + (level - 1) * 0.045

    bat.add_mesh(bat.bm_sloped_hull(1.30 * sc, 0.92 * sc, 0.92 * sc), "T_StealthHull", hull_mat, turret, loc=(-0.14, 0, 0), bevel_w=0.015)
    bat.add_mesh(bat.bm_box(0.60, 0.58, 0.30, taper=0.84), "T_Battery", trim_mat if level >= 4 else P["sf_mid"], turret, loc=(-0.70, 0, 0.30), bevel_w=0.012)
    bat.add_mesh(bat.bm_box(0.14, 0.44, 0.20), "T_RearGlow", P["glow_magenta"], turret, loc=(-0.98, 0, 0.30), bevel_w=0.004)

    for sy in (-0.46, 0.46):
        bat.add_mesh(bat.bm_box(0.76, 0.16, 0.24, taper=0.80), f"T_SidePod_{int(sy*10)}", P["sf_chrome"] if level >= 4 else P["sf_light"], turret, loc=(-0.22, sy * sc, 0.25), bevel_w=0.008)
        bat.add_mesh(bat.bm_box(0.50, 0.035, 0.065), f"T_SideGlow_{int(sy*10)}", P["glow_magenta"], turret, loc=(-0.22, sy * sc * 1.15, 0.25), bevel_w=0.002)
        if level >= 3:
            bat.add_mesh(bat.bm_box(0.52, 0.24, 0.07, taper=0.68), f"T_WingBlade_{int(sy*10)}", trim_mat, turret,
                         loc=(-0.34, sy * (1.30 + (level - 3) * 0.08), 0.36), rot=(sy * 0.28, 0.0, sy * -0.22), bevel_w=0.005)

    # Precision accelerator rails grow longer & multiply (2 -> 3 at Lv.3 -> 4 open-frame at Lv.5!)
    r_len = 1.50 + (level - 2) * 0.08
    if level == 2:
        rails = [(-0.145, 0.28), (0.145, 0.28)]
    elif level in (3, 4):
        rails = [(-0.155, 0.24), (0.155, 0.24), (0.0, 0.42)]
    else:
        rails = [(-0.165, 0.22), (0.165, 0.22), (-0.165, 0.40), (0.165, 0.40)]

    for ri, (sy, sz) in enumerate(rails):
        bat.add_mesh(bat.bm_box(r_len, 0.085, 0.14, taper=0.88), f"T_Rail{ri}", P["sf_chrome"] if level >= 4 else P["sf_light"], turret, loc=(0.94 + (level - 2) * 0.04, sy, sz), bevel_w=0.007)
        bat.add_mesh(bat.bm_box(0.36, 0.04, 0.22), f"T_Vane{ri}", trim_mat if level >= 4 else hull_mat, turret, loc=(1.50 + (level - 2) * 0.07, sy * 1.24, sz), bevel_w=0.005)

    bat.add_mesh(bat.bm_box(r_len, 0.08 + level * 0.008, 0.09 + level * 0.008), "T_RailCore", P["glow_magenta"], turret, loc=(0.94 + (level - 2) * 0.04, 0.0, 0.31), bevel_w=0.003)
    for rx in (0.48, 0.78, 1.08, 1.38):
        bat.add_mesh(bat.bm_box(0.10, 0.42 + (level - 2) * 0.02, 0.26), f"T_Clamp_{int(rx*100)}", trim_mat if (level >= 4 and int(rx * 100) % 20 == 0) else P["sf_gun"], turret, loc=(rx, 0.0, 0.30), bevel_w=0.006)
    bat.add_mesh(bat.bm_box(0.08, 0.12, 0.12), "T_MuzzleFlashCore", P["glow_magenta"], turret, loc=(1.70 + (level - 2) * 0.07, 0.0, 0.31), bevel_w=0.002)

    # Dorsal scope + Lv.4-5 laser projector module
    bat.add_mesh(bat.bm_box(0.22, 0.16, 0.16), "T_ScopeMount", trim_mat if level >= 4 else P["sf_gun"], turret, loc=(0.06, 0.0, 0.50), bevel_w=0.006)
    bat.add_mesh(bat.bm_cyl_x(0.095, 0.080, -0.24, 0.52, 16), "T_Scope", hull_mat, turret, loc=(0, 0, 0.62), bevel_w=0.006)
    bat.add_mesh(bat.bm_cyl_x(0.070, 0.070, 0.50, 0.55, 14), "T_ScopeLens", P["glow_magenta"], turret, loc=(0, 0, 0.62), bevel_w=0.002)

    bat.add_point_light("L_Turret", turret, (0.78, 0.0, 0.58), bat.GLOW_LIGHT_RGB["glow_magenta"], energy=38.0 + level * 4.5, radius=0.24)
    return root, turret


# ======================== 6. NEURO-VENOM (Lv.2..Lv.5) ========================

def build_scifi_venom_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_scifi_pedestal_lv(base, P, "glow_green", level, 0.92, True)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    hull_mat = P["sf_obsidian"] if level >= 5 else P["sf_dark"]
    trim_mat = P["sf_gold"] if level >= 4 else (P["sf_copper"] if level == 3 else P["sf_light"])
    sc = 1.0 + (level - 1) * 0.055

    bat.add_mesh(bat.bm_sloped_hull(1.02 * sc, 1.00 * sc, 1.02 * sc), "T_BioHull", hull_mat, turret, bevel_w=0.016)
    bat.add_mesh(bat.bm_frustum(14, 0.26 * sc, 0.21 * sc, 0.48, 0.62 + (level - 2) * 0.05), "T_ValveDome", P["sf_mid"] if level < 5 else hull_mat, turret, loc=(-0.06, 0, 0.0), bevel_w=0.008)
    bat.add_mesh(bat.bm_ring_z(0.22 * sc, 0.14 * sc, 0.62 + (level - 2) * 0.05, 0.68 + (level - 2) * 0.05, 16), "T_ValveWheel", trim_mat if level >= 4 else P["sf_hazard"], turret, loc=(-0.06, 0, 0.0), bevel_w=0.005)
    if level >= 3:
        bat.add_mesh(bat.bm_sphere(0.16 + (level - 3) * 0.03, 3), "T_DorsalVatOrb", P["glow_lime"], turret, loc=(-0.06, 0, 0.66 + (level - 2) * 0.05), bevel_w=0.0)

    # Enlarged dual acid vats + extra dorsal vertical vats at Lv.4-5!
    for sy in (-0.49, 0.49):
        vr = 0.21 + (level - 2) * 0.015
        bat.add_mesh(bat.bm_cyl_x(vr, vr, -0.52, 0.28, 20), f"T_Vat_{int(sy*10)}", P["glow_green"], turret, loc=(0, sy * sc, 0.34), bevel_w=0.005)
        for rx in (-0.50, -0.24, 0.02, 0.28):
            bat.add_mesh(bat.bm_cyl_x(vr + 0.035, vr + 0.035, rx - 0.038, rx + 0.038, 20), f"T_VatCap_{int(sy*10)}_{int(rx*10)}", trim_mat, turret, loc=(0, sy * sc, 0.34), bevel_w=0.006)
        bat.add_mesh(bat.bm_box(0.80, 0.055, 0.065), f"T_VatGuard_{int(sy*10)}", P["sf_gun"], turret, loc=(-0.12, sy * sc * 1.48, 0.34), bevel_w=0.004)
        bat.add_mesh(bat.bm_cyl_x(0.06, 0.06, 0.24, 0.60, 12), f"T_Hose_{int(sy*10)}", P["sf_copper"], turret, loc=(0, sy * sc * 0.72, 0.30), bevel_w=0.004)

    if level >= 4:
        for sy in (-0.24, 0.24):
            bat.add_mesh(bat.bm_frustum(12, 0.11, 0.11, 0.40, 0.74 + (level - 4) * 0.08), f"T_RearVat_{int(sy*10)}", P["glow_green"], turret, loc=(-0.48, sy, 0.0), bevel_w=0.004)
            bat.add_mesh(bat.bm_frustum(12, 0.13, 0.09, 0.72 + (level - 4) * 0.08, 0.80 + (level - 4) * 0.08), f"T_RearVatCap_{int(sy*10)}", trim_mat, turret, loc=(-0.48, sy, 0.0), bevel_w=0.005)

    # Atomizer nozzles multiply 2 -> 3 at Lv.2-3 -> 4 quad array at Lv.4 -> 5 apex cluster at Lv.5!
    if level == 2:
        nozzles = [(-0.22, 0.27), (0.22, 0.27), (0.0, 0.40)]
    elif level == 3:
        nozzles = [(-0.24, 0.26), (0.24, 0.26), (0.0, 0.42)]
    elif level == 4:
        nozzles = [(-0.24, 0.22), (0.24, 0.22), (-0.16, 0.39), (0.16, 0.39)]
    else:
        nozzles = [(-0.27, 0.21), (0.27, 0.21), (-0.18, 0.38), (0.18, 0.38), (0.0, 0.47)]

    for ni, (sy, sz) in enumerate(nozzles):
        n_end = 1.28 + (level - 2) * 0.05
        bat.add_mesh(bat.bm_cyl_x(0.11, 0.092, 0.34, n_end - 0.28, 16), f"T_Pipe{ni}", P["sf_chrome"] if level >= 4 else P["sf_light"], turret, loc=(0, sy, sz), bevel_w=0.007)
        bat.add_mesh(bat.bm_cyl_x(0.125, 0.125, 0.62, 0.70, 14), f"T_Collar{ni}", trim_mat if level >= 4 else P["sf_hazard"], turret, loc=(0, sy, sz), bevel_w=0.005)
        bat.add_mesh(bat.bm_cyl_x(0.092, 0.17, n_end - 0.32, n_end, 16), f"T_Cone{ni}", hull_mat, turret, loc=(0, sy, sz), bevel_w=0.007)
        bat.add_mesh(bat.bm_cyl_x(0.122, 0.122, n_end - 0.02, n_end + 0.03, 14), f"T_SprayGlow{ni}", P["glow_green"], turret, loc=(0, sy, sz), bevel_w=0.002)

    bat.add_point_light("L_Turret", turret, (0.35, 0.0, 0.62), bat.GLOW_LIGHT_RGB["glow_green"], energy=38.0 + level * 4.5, radius=0.25)
    return root, turret


LV_BUILDERS = {
    "rapid": build_scifi_rapid_lv,
    "slow": build_scifi_slow_lv,
    "splash": build_scifi_splash_lv,
    "tesla": build_scifi_tesla_lv,
    "sniper": build_scifi_sniper_lv,
    "venom": build_scifi_venom_lv,
}


def render_tower_level(kind, level, P, count=32):
    out_dir = os.path.join(LV_FRAMES_ROOT, f"scifi_{kind}_lv{level}")
    os.makedirs(out_dir, exist_ok=True)
    root, turret = LV_BUILDERS[kind](P, level)
    scene = bpy.context.scene
    for k in range(count):
        ang = -k * (2.0 * math.pi / count)
        turret.rotation_euler = Euler((0.0, 0.0, ang), "XYZ")
        scene.render.filepath = os.path.join(out_dir, f"frame_{k:02d}.png")
        bpy.ops.render.render(write_still=True)
    bat.remove_hierarchy(root)
    print(f"DONE_LV scifi_{kind}_lv{level} frames={count}", flush=True)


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
                k, lv = tok.strip().split("_", 1)
                targets.append((k, int(lv)))
    elif "--level" in args:
        idx = args.index("--level")
        if idx + 1 < len(args):
            lv = int(args[idx + 1].strip())
            targets = [(k, lv) for k in KINDS]
    else:
        targets = [(k, lv) for k in KINDS for lv in LEVELS]

    P = enhance_palette(bat.setup_scene_once())
    for kind, lv in targets:
        render_tower_level(kind, lv, P, count=count)


if __name__ == "__main__":
    main()

"""
Generate Clash-of-Clans style multi-level 3D upgrades (Lv.2..Lv.5) for:
  - Epoch 1500 (Fantasy): all 6 kinds x Lv.2..Lv.5 (24 models)
  - Epoch 2026 (Military): all 6 kinds x Lv.2..Lv.5 (24 models)

Outputs 32-angle RGBA 320x320 frames matching exact Lv.1 orthographic framing:
  <artifact_dir>/scratch/tower_frames_epochs_lv/{theme}_{kind}_lv{level}/frame_00..31.png

CLI flags:
  --only fantasy_rapid_2,military_splash_5
  --theme fantasy|military
  --frames 32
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
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\tower_frames_epochs_lv"
)
KINDS = ["rapid", "slow", "splash", "tesla", "sniper", "venom"]
LEVELS = [2, 3, 4, 5]


def enhance_palette(P):
    P["ep_obsidian"] = bat.mat_metal("EP_Obsidian", (0.042, 0.046, 0.062, 1.0), 0.88, 0.18, 0.30, 0.022, 0.36)
    P["ep_gold"] = bat.mat_metal("EP_Gold", (0.92, 0.68, 0.14, 1.0), 0.96, 0.12, 0.24, 0.016, 0.36)
    P["ep_bronze"] = bat.mat_metal("EP_Bronze", (0.76, 0.42, 0.16, 1.0), 0.92, 0.16, 0.28, 0.018, 0.26)
    P["ep_stealth"] = bat.mat_metal("EP_Stealth", (0.075, 0.088, 0.098, 1.0), 0.82, 0.24, 0.38, 0.024, 0.22)
    return P


# ======================== FANTASY (1500) PEDESTAL & 6 TOWERS ========================

def add_fantasy_pedestal_lv(base, P, glow_key, level, tall=True, stone_key="fn_stone", moss=False):
    h = (0.96 if tall else 0.82) + (level - 1) * 0.045
    off = math.pi / 8.0
    stone_mat = P["ep_obsidian"] if level >= 5 else (P["fn_darkstone"] if level >= 4 else P[stone_key])
    trim_mat = P["ep_gold"] if level >= 4 else (P["ep_bronze"] if level == 3 else P["fn_iron"])
    r_plinth = 1.18 + (level - 1) * 0.032

    bat.add_mesh(bat.bm_frustum(8, r_plinth, r_plinth - 0.10, 0.0, 0.16, off), "B_Plinth", P["fn_darkstone"] if level < 5 else P["ep_obsidian"], base, bevel_w=0.020)
    if level >= 3:
        bat.add_mesh(bat.bm_ring_z(r_plinth - 0.05, r_plinth - 0.15, 0.12, 0.18, 8, off), "B_PlinthTrim", trim_mat, base, bevel_w=0.006)
    if moss and level < 4:
        for i in range(4):
            a = i * math.pi / 2.0 + 0.35
            bat.add_mesh(bat.bm_sphere(0.16, 2, 1.4, 0.9, 0.45), f"B_Moss{i}", P["fn_moss"], base,
                         loc=(math.cos(a) * 1.06, math.sin(a) * 1.06, 0.07), rot=(0, 0, a), bevel_w=0.0)

    bat.add_mesh(bat.bm_frustum(8, 0.98 + (level - 2) * 0.02, 0.84 + (level - 2) * 0.02, 0.14, h - 0.08, off), "B_KeepCore", stone_mat, base, bevel_w=0.018)

    for i in range(8):
        ang = i * math.pi / 4.0 + off
        bat.add_mesh(
            bat.bm_box(0.18 + (level - 2) * 0.015, 0.19, h - 0.12, taper=0.80), f"B_Pilaster{i}",
            P["ep_obsidian"] if level >= 5 else P["fn_darkstone"], base,
            loc=(math.cos(ang) * (0.98 + (level - 2) * 0.018), math.sin(ang) * (0.98 + (level - 2) * 0.018), 0.12 + (h - 0.14) * 0.48),
            rot=(0, -0.12, ang), bevel_w=0.014,
        )
        # Lv.3+ corner bastion finials + Lv.4-5 crimson heraldic banners / rune crystals
        if level >= 3 and i % 2 == 0:
            bat.add_mesh(bat.bm_frustum(6, 0.08, 0.04, h + 0.14, h + 0.30 + (level - 3) * 0.05), f"B_Spire{i}", trim_mat, base,
                         loc=(math.cos(ang) * 0.88, math.sin(ang) * 0.88, 0.0), bevel_w=0.005)
            if level >= 4:
                bat.add_mesh(bat.bm_crystal(0.055, 0.055, 0.04, 0.13, 5), f"B_FinialGem{i}", P[glow_key], base,
                             loc=(math.cos(ang) * 0.88, math.sin(ang) * 0.88, h + 0.32 + (level - 3) * 0.05), bevel_w=0.002)

    bat.add_mesh(bat.bm_ring_z(0.94, 0.86, h * 0.62, h * 0.69, 16), "B_TrimHoop", trim_mat, base, bevel_w=0.008)
    bat.add_mesh(bat.bm_frustum(12, 0.86, 0.98, h - 0.14, h, 0.0), "B_Cornice", trim_mat if level >= 5 else P["fn_darkstone"], base, bevel_w=0.016)
    bat.add_mesh(bat.bm_frustum(16, 0.82, 0.82, h - 0.02, h + 0.04), "B_Deck", P["fn_wood"], base, bevel_w=0.008)
    bat.add_mesh(bat.bm_ring_z(0.78, 0.68, h, h + 0.08, 16), "B_DeckRim", trim_mat, base, bevel_w=0.006)

    for i in range(12):
        ang = i * (2.0 * math.pi / 12.0)
        bat.add_mesh(bat.bm_box(0.19, 0.25, 0.20, taper=0.90), f"B_Merlon{i}", stone_mat, base,
                     loc=(math.cos(ang) * 0.88, math.sin(ang) * 0.88, h + 0.085), rot=(0, 0, ang), bevel_w=0.014)
        bat.add_mesh(bat.bm_box(0.22, 0.28, 0.045), f"B_MerlonCap{i}", trim_mat if level >= 4 else P["fn_darkstone"], base,
                     loc=(math.cos(ang) * 0.88, math.sin(ang) * 0.88, h + 0.19), rot=(0, 0, ang), bevel_w=0.006)

    for i in range(4):
        ang = i * math.pi / 2.0
        c, s = math.cos(ang), math.sin(ang)
        bat.add_mesh(bat.bm_box(0.12, 0.25, 0.44), f"B_RuneArch{i}", trim_mat if level >= 4 else P["fn_darkstone"], base,
                     loc=(c * 0.94, s * 0.94, h * 0.46), rot=(0, -0.08, ang), bevel_w=0.010)
        bat.add_mesh(bat.bm_box(0.08, 0.12 + (level - 2) * 0.015, 0.34), f"B_RuneGlow{i}", P[glow_key], base,
                     loc=(c * 0.99, s * 0.99, h * 0.46), rot=(0, -0.08, ang), bevel_w=0.004)
        if level >= 4:
            # Crimson royal shield crest below parapet
            bat.add_mesh(bat.bm_box(0.06, 0.22, 0.26, taper=0.72), f"B_Banner{i}", P["fn_crimson"], base,
                         loc=(c * 1.00, s * 1.00, h * 0.78), rot=(0, 0, ang), bevel_w=0.004)

    bat.add_point_light("L_BaseGlow", base, (0.0, 0.0, h + 0.15), bat.GLOW_LIGHT_RGB[glow_key], energy=12.0 + level * 2.5, radius=0.35)
    return h + 0.04


def build_fantasy_rapid_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_fantasy_pedestal_lv(base, P, "glow_green", level, tall=True, stone_key="fn_stone", moss=True)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    trim_mat = P["ep_gold"] if level >= 4 else (P["ep_bronze"] if level == 3 else P["fn_iron"])
    wood_mat = P["ep_obsidian"] if level >= 5 else P["fn_wood"]
    bat.add_mesh(bat.bm_frustum(16, 0.54, 0.48, 0.0, 0.16), "T_SwivelDeck", wood_mat, turret, bevel_w=0.008)
    bat.add_mesh(bat.bm_ring_z(0.55, 0.48, 0.04, 0.14, 16), "T_SwivelTrim", trim_mat, turret, bevel_w=0.005)
    bat.add_mesh(bat.bm_box(1.30, 0.26, 0.22), "T_Stock", wood_mat, turret, loc=(0.14, 0, 0.30), bevel_w=0.010)
    bat.add_mesh(bat.bm_box(0.50, 0.36, 0.26), "T_Frame", trim_mat, turret, loc=(-0.16, 0, 0.32), bevel_w=0.010)

    # Stacked ballista tiers: Lv.2 heavy single -> Lv.3 double-tiered twin prod -> Lv.4 triple -> Lv.5 quad royal golden arbalest!
    bow_heights = [0.34] if level == 2 else ([0.26, 0.48] if level == 3 else ([0.24, 0.46, 0.66] if level == 4 else [0.22, 0.42, 0.62]))
    for bi, bz in enumerate(bow_heights):
        span_y = 0.48 + (level - 2) * 0.03 - bi * 0.05
        for sgn in (-1.0, 1.0):
            bat.add_mesh(bat.bm_frustum(12, 0.105, 0.105, bz - 0.14, bz + 0.14), f"T_Tor{bi}_{int(sgn)}", trim_mat, turret, loc=(0.56, sgn * 0.24, 0.0), bevel_w=0.006)
            bat.add_mesh(bat.bm_box(0.15, span_y + 0.30, 0.10, taper=0.72), f"T_Arm{bi}_{int(sgn)}", wood_mat if bi == 0 else trim_mat, turret,
                         loc=(0.42, sgn * span_y, bz), rot=(0, 0, sgn * -0.46), bevel_w=0.008)
            bat.add_mesh(bat.bm_lightning_bolt((0.18, sgn * (span_y + 0.32), bz + 0.02), (-0.24, 0.0, bz + 0.05), jitter=0.002, segs=2, r=0.016),
                         f"T_Str{bi}_{int(sgn)}", P["ep_gold"], turret, bevel_w=0.0)
        bat.add_mesh(bat.bm_cyl_x(0.042, 0.024, -0.26, 1.26, 10), f"T_Bolt{bi}", P["glow_green"], turret, loc=(0, 0, bz + 0.06), bevel_w=0.002)
        bat.add_mesh(bat.bm_crystal(0.10, 0.10, 0.08, 0.28, 4), f"T_Tip{bi}", P["glow_green"], turret, loc=(1.26, 0, bz + 0.06), rot=(0, math.pi / 2, 0), bevel_w=0.002)

    if level >= 4:
        bat.add_mesh(bat.bm_box(0.12, 0.62, 0.44, taper=0.84), "T_MantletShield", trim_mat, turret, loc=(0.52, 0, 0.42), rot=(0, -0.15, 0), bevel_w=0.008)
    if level >= 5:
        bat.add_mesh(bat.bm_ring_z(0.44, 0.37, 0.78, 0.84, 20), "T_CrownHalo", P["ep_gold"], turret, loc=(-0.10, 0, 0.0), bevel_w=0.004)

    bat.add_point_light("L_Turret", turret, (0.75, 0.0, 0.65), bat.GLOW_LIGHT_RGB["glow_green"], energy=30.0 + level * 3.5, radius=0.22)
    return root, turret


def build_fantasy_slow_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_fantasy_pedestal_lv(base, P, "glow_ice", level, tall=False, stone_key="fn_darkstone", moss=False)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    trim_mat = P["ep_gold"] if level >= 4 else (P["ep_bronze"] if level == 3 else P["fn_iron"])
    plinth_mat = P["ep_obsidian"] if level >= 5 else P["fn_iron"]
    bat.add_mesh(bat.bm_frustum(8, 0.48, 0.36, 0.0, 0.24), "T_ObsPlinth", plinth_mat, turret, bevel_w=0.010)
    for k in range(4 if level < 4 else 6):
        a = k * (2.0 * math.pi / (4 if level < 4 else 6)) + math.pi / 4.0
        bat.add_mesh(bat.bm_box(0.14, 0.095, 0.48 + (level - 2) * 0.05, taper=0.55), f"T_Claw{k}", trim_mat, turret,
                     loc=(math.cos(a) * 0.40, math.sin(a) * 0.40, 0.26), rot=(0, -0.25, a), bevel_w=0.006)

    ob_h = 0.94 + (level - 2) * 0.07
    bat.add_mesh(bat.bm_frustum(6 if level < 5 else 8, 0.36, 0.21, 0.06, ob_h), "T_IceMain", P["glow_ice"], turret, bevel_w=0.008)
    bat.add_mesh(bat.bm_crystal(0.26 + (level - 2) * 0.02, 0.26 + (level - 2) * 0.02, 0.06, 0.46, 6), "T_IceCrown", P["glow_ice"], turret, loc=(0, 0, ob_h), bevel_w=0.005)
    for k in range(3 + (level - 2)):
        a = k * (2.0 * math.pi / (3 + level - 2))
        bat.add_mesh(bat.bm_crystal(0.13, 0.13, 0.06, 0.48 + level * 0.04, 5), f"T_Spike{k}", P["glow_ice"], turret,
                     loc=(math.cos(a) * 0.31, math.sin(a) * 0.31, 0.26), rot=(math.sin(a) * 0.26, -math.cos(a) * 0.26, a), bevel_w=0.003)

    bat.add_mesh(bat.bm_ring_z(0.66, 0.54, 0.36, 0.46, 24), "T_Astrolabe1", trim_mat, turret, rot=(0.36, 0.18, 0.0), bevel_w=0.008)
    bat.add_mesh(bat.bm_ring_z(0.54, 0.44, 0.66, 0.74, 24), "T_Astrolabe2", P["ep_gold"] if level >= 4 else P["fn_iron"], turret, rot=(-0.28, 0.26, 0.5), bevel_w=0.008)
    if level >= 3:
        bat.add_mesh(bat.bm_ring_z(0.72, 0.64, 0.52, 0.60, 24), "T_Astrolabe3", P["glow_ice"] if level == 3 else P["ep_gold"], turret, rot=(0.15, -0.45, 0.9), bevel_w=0.005)

    for k in range(4 + level - 2):
        a = k * (2.0 * math.pi / (4 + level - 2))
        bat.add_mesh(bat.bm_crystal(0.09, 0.09, 0.14, 0.22, 5), f"T_Shard{k}", P["glow_ice"], turret,
                     loc=(math.cos(a) * 0.64, math.sin(a) * 0.64, 0.60 + (k % 2) * 0.14), bevel_w=0.003)

    bat.add_point_light("L_Turret", turret, (0.0, 0.0, 0.90), bat.GLOW_LIGHT_RGB["glow_ice"], energy=44.0 + level * 4.5, radius=0.25)
    return root, turret


def build_fantasy_splash_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_fantasy_pedestal_lv(base, P, "glow_fire", level, tall=True, stone_key="fn_darkstone", moss=False)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    trim_mat = P["ep_gold"] if level >= 4 else (P["ep_bronze"] if level == 3 else P["fn_gold"])
    bat.add_mesh(bat.bm_frustum(12, 0.48, 0.60, 0.0, 0.30), "T_Brazier", trim_mat, turret, bevel_w=0.012)
    bat.add_mesh(bat.bm_ring_z(0.62, 0.46, 0.26, 0.35, 18), "T_BrazierRim", P["ep_obsidian"] if level >= 5 else P["fn_iron"], turret, bevel_w=0.008)
    bat.add_mesh(bat.bm_frustum(12, 0.45, 0.45, 0.24, 0.32), "T_EmberBed", P["glow_fire"], turret, bevel_w=0.004)

    n_tal = 4 if level < 4 else 6
    for k in range(n_tal):
        ang = k * (2.0 * math.pi / n_tal) + 0.35
        px, py = math.cos(ang) * 0.52, math.sin(ang) * 0.52
        bat.add_mesh(bat.bm_frustum(6, 0.09, 0.045, 0.24, 0.84 + (level - 2) * 0.06), f"T_Talon{k}", trim_mat if level >= 5 else P["fn_iron"], turret, loc=(px, py, 0.0), bevel_w=0.006)
        bat.add_mesh(bat.bm_crystal(0.065, 0.065, 0.04, 0.16, 5), f"T_Gem{k}", P["glow_fire"] if level >= 4 else trim_mat, turret, loc=(px, py, 0.86 + (level - 2) * 0.06), bevel_w=0.003)

    orb_z = 0.68 + (level - 2) * 0.05
    bat.add_mesh(bat.bm_sphere(0.30 + (level - 2) * 0.025, 3), "T_FireOrb", P["glow_orange"], turret, loc=(0.0, 0.0, orb_z), bevel_w=0.0)
    bat.add_mesh(bat.bm_crystal(0.20, 0.20, 0.24, 0.44, 6), "T_FlameSpire", P["glow_fire"], turret, loc=(0.0, 0.0, orb_z + 0.10), bevel_w=0.004)
    bat.add_mesh(bat.bm_ring_z(0.46, 0.40, orb_z - 0.02, orb_z + 0.03, 20), "T_FireHalo1", trim_mat, turret, rot=(0.30, -0.25, 0.0), bevel_w=0.004)
    if level >= 4:
        bat.add_mesh(bat.bm_ring_z(0.54, 0.48, orb_z + 0.04, orb_z + 0.09, 20), "T_FireHalo2", P["ep_gold"], turret, rot=(-0.34, 0.28, 0.4), bevel_w=0.004)

    # Staves scale: 1 at Lv.2, 2 twin staves at Lv.3-4, 3 triple archmage staves at Lv.5!
    staves = [(0.0, 0.60)] if level == 2 else ([(-0.22, 0.60), (0.22, 0.60)] if level in (3, 4) else [(-0.26, 0.58), (0.26, 0.58), (0.0, 0.78)])
    for si, (sy, sz) in enumerate(staves):
        bat.add_mesh(bat.bm_cyl_x(0.075, 0.045, 0.20, 0.96, 14), f"T_Staff{si}", trim_mat, turret, loc=(0.0, sy, sz), bevel_w=0.005)
        bat.add_mesh(bat.bm_sphere(0.13, 2), f"T_Ember{si}", P["glow_fire"], turret, loc=(1.00, sy, sz), bevel_w=0.0)

    bat.add_point_light("L_Turret", turret, (0.20, 0.0, 0.90), bat.GLOW_LIGHT_RGB["glow_fire"], energy=46.0 + level * 4.5, radius=0.25)
    return root, turret


def build_fantasy_tesla_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_fantasy_pedestal_lv(base, P, "glow_arc", level, tall=True, stone_key="fn_stone", moss=False)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    spire_mat = P["ep_gold"] if level >= 4 else (P["ep_bronze"] if level == 3 else P["fn_gold"])
    sp_h = 0.86 + (level - 2) * 0.07
    bat.add_mesh(bat.bm_frustum(8, 0.44, 0.18, 0.0, sp_h), "T_BronzeSpire", spire_mat if level < 5 else P["ep_obsidian"], turret, bevel_w=0.010)
    for ri in range(3 + level - 1):
        t = ri / (2 + level - 1)
        rz = 0.20 + t * (sp_h - 0.30)
        rr = 0.42 - t * 0.20
        bat.add_mesh(bat.bm_ring_z(rr, rr - 0.07, rz, rz + 0.055, 16), f"T_Ring{ri}", P["ep_gold"] if (level >= 4 and ri % 2 == 0) else P["sf_copper"], turret, bevel_w=0.005)

    for k in range(4 if level < 5 else 6):
        ang = k * (2.0 * math.pi / (4 if level < 5 else 6)) + math.pi / 4.0
        bat.add_mesh(bat.bm_box(0.48, 0.07, 0.30, taper=0.65), f"T_Vane{k}", P["fn_iron"] if level < 5 else P["ep_gold"], turret,
                     loc=(math.cos(ang) * 0.38, math.sin(ang) * 0.38, 0.44), rot=(0, -0.18, ang), bevel_w=0.006)
        bat.add_mesh(bat.bm_sphere(0.055, 1), f"T_VaneOrb{k}", P["glow_arc"], turret,
                     loc=(math.cos(ang) * 0.60, math.sin(ang) * 0.60, 0.56), bevel_w=0.0)

    # Forward brass storm prongs: 1 heavy at Lv.2, twin at Lv.3-4, triple crown prongs at Lv.5!
    orb_z = sp_h + 0.14
    rods = [0.0] if level == 2 else ([-0.22, 0.22] if level in (3, 4) else [-0.28, 0.0, 0.28])
    for ri, sy in enumerate(rods):
        bat.add_mesh(bat.bm_cyl_x(0.062, 0.028, 0.14, 1.00 + (level - 2) * 0.04, 12), f"T_Rod{ri}", P["ep_gold"], turret, loc=(0, sy, sp_h - 0.06), bevel_w=0.004)
        bat.add_mesh(bat.bm_sphere(0.085, 2), f"T_Tip{ri}", P["glow_arc"], turret, loc=(1.02 + (level - 2) * 0.04, sy, sp_h - 0.06), bevel_w=0.0)
        bat.add_mesh(bat.bm_lightning_bolt((0.0, 0.0, orb_z), (1.00 + (level - 2) * 0.04, sy, sp_h - 0.06), jitter=0.065, segs=4, r=0.022),
                     f"T_Arc{ri}", P["glow_arc"], turret, bevel_w=0.0)
    bat.add_mesh(bat.bm_sphere(0.26 + (level - 2) * 0.025, 3), "T_StormOrb", P["glow_arc"], turret, loc=(0.0, 0.0, orb_z), bevel_w=0.0)
    if level >= 4:
        bat.add_mesh(bat.bm_ring_z(0.42, 0.36, orb_z - 0.025, orb_z + 0.025, 22), "T_OrbHalo", P["ep_gold"], turret, rot=(0.3, 0.25, 0.0), bevel_w=0.004)

    bat.add_point_light("L_Turret", turret, (0.25, 0.0, orb_z + 0.08), bat.GLOW_LIGHT_RGB["glow_arc"], energy=44.0 + level * 5.0, radius=0.25)
    return root, turret


def build_fantasy_sniper_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_fantasy_pedestal_lv(base, P, "glow_gold", level, tall=False, stone_key="fn_stone", moss=True)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    trim_mat = P["ep_gold"] if level >= 4 else (P["ep_bronze"] if level == 3 else P["fn_gold"])
    gun_mat = P["ep_obsidian"] if level >= 5 else P["fn_iron"]
    bat.add_mesh(bat.bm_frustum(16, 0.62, 0.56, 0.0, 0.14), "T_CarriageBase", gun_mat, turret, bevel_w=0.010)
    for sy in (-0.40, 0.40):
        bat.add_mesh(bat.bm_box(0.82, 0.16, 0.48, taper=0.80), f"T_Cheek_{int(sy*10)}", P["fn_wood"] if level < 5 else P["ep_obsidian"], turret, loc=(-0.06, sy, 0.30), bevel_w=0.012)
        bat.add_mesh(bat.bm_box(0.56, 0.20, 0.14), f"T_Trim_{int(sy*10)}", trim_mat, turret, loc=(-0.06, sy, 0.48), bevel_w=0.006)
        bat.add_mesh(bat.bm_frustum(14, 0.20, 0.20, -0.055, 0.055), f"T_Wheel_{int(sy*10)}", gun_mat, turret,
                     loc=(0.14, sy * 1.24, 0.20), rot=(math.pi / 2, 0, 0), bevel_w=0.006)

    # Cannon tubes: Lv.2 giant mega bombard -> Lv.3-4 twin heavy siege cannons -> Lv.5 triple Royal Gold imperial cannons!
    bp = bat.make_empty("T_MortarPivot", turret, (0.0, 0.0, 0.42), (0.0, math.radians(-26.0), 0.0))
    tubes = [(0.0, 0.0, 0.32, 1.06)] if level == 2 else ([(-0.22, 0.0, 0.24, 1.12), (0.22, 0.0, 0.24, 1.12)] if level in (3, 4) else [(-0.24, 0.0, 0.22, 1.16), (0.24, 0.0, 0.22, 1.16), (0.0, 0.24, 0.20, 1.02)])
    for bi, (by, bz, br, blen) in enumerate(tubes):
        bat.add_mesh(bat.bm_cyl_x(br, br * 0.78, -0.38, blen, 20), f"T_Tube{bi}", gun_mat, bp, loc=(0, by, bz), bevel_w=0.014)
        bat.add_mesh(bat.bm_sphere(br * 0.80, 2), f"T_Breech{bi}", trim_mat, bp, loc=(-0.44, by, bz), bevel_w=0.0)
        for rx in (-0.18, 0.22, 0.62, blen - 0.12):
            bat.add_mesh(bat.bm_cyl_x(br * 1.08, br * 1.08, rx - 0.045, rx + 0.045, 20), f"T_Band{bi}_{int(rx*100)}", trim_mat, bp, loc=(0, by, bz), bevel_w=0.008)
        bat.add_mesh(bat.bm_cyl_x(br * 0.62, br * 0.62, blen - 0.04, blen + 0.04, 16), f"T_Glow{bi}", P["glow_gold"], bp, loc=(0, by, bz), bevel_w=0.003)

    bat.add_point_light("L_Turret", turret, (0.75, 0.0, 0.78), bat.GLOW_LIGHT_RGB["glow_gold"], energy=36.0 + level * 4.0, radius=0.22)
    return root, turret


def build_fantasy_venom_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_fantasy_pedestal_lv(base, P, "glow_lime", level, tall=False, stone_key="fn_darkstone", moss=True)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    trim_mat = P["ep_gold"] if level >= 4 else (P["ep_bronze"] if level == 3 else P["fn_gold"])
    iron_mat = P["ep_obsidian"] if level >= 5 else P["fn_iron"]
    c_scale = 1.0 + (level - 2) * 0.06
    bat.add_mesh(bat.bm_frustum(18, 0.38 * c_scale, 0.50 * c_scale, 0.04, 0.44), "T_Cauldron", iron_mat, turret, bevel_w=0.014)
    bat.add_mesh(bat.bm_ring_z(0.54 * c_scale, 0.42 * c_scale, 0.40, 0.48, 20), "T_CauldronRim", trim_mat if level >= 4 else iron_mat, turret, bevel_w=0.009)
    bat.add_mesh(bat.bm_frustum(18, 0.42 * c_scale, 0.42 * c_scale, 0.36, 0.44), "T_Brew", P["glow_lime"], turret, bevel_w=0.004)
    bat.add_mesh(bat.bm_sphere(0.16 + (level - 2) * 0.025, 2), "T_BigBubble", P["glow_lime"], turret, loc=(0.0, 0.0, 0.48), bevel_w=0.0)

    alembic = make_empty = bat.make_empty("T_Alembic", turret, (0.04, 0.0, 0.44), (0.0, -0.22, 0.0))
    nozzles = [0.0] if level == 2 else ([-0.18, 0.18] if level in (3, 4) else [-0.24, 0.0, 0.24])
    for ni, sy in enumerate(nozzles):
        bat.add_mesh(bat.bm_cyl_x(0.085, 0.060, 0.0, 0.96, 14), f"T_Pipe{ni}", P["sf_copper"] if level < 4 else trim_mat, alembic, loc=(0, sy, 0), bevel_w=0.005)
        bat.add_mesh(bat.bm_cyl_x(0.065, 0.15, 0.92, 1.14, 14), f"T_Noz{ni}", trim_mat, alembic, loc=(0, sy, 0), bevel_w=0.006)
        bat.add_mesh(bat.bm_sphere(0.10, 2), f"T_Drop{ni}", P["glow_lime"], alembic, loc=(1.16, sy, 0.0), bevel_w=0.0)

    n_flasks = 2 if level == 2 else (4 if level < 5 else 6)
    for k in range(n_flasks):
        a = k * (2.0 * math.pi / n_flasks) + 0.55
        fx, fy = math.cos(a) * 0.54, math.sin(a) * 0.54
        bat.add_mesh(bat.bm_frustum(10, 0.105, 0.05, 0.10, 0.38 + (level - 2) * 0.04), f"T_Flask{k}", P["glow_lime"], turret, loc=(fx, fy, 0.0), bevel_w=0.004)
        bat.add_mesh(bat.bm_frustum(10, 0.06, 0.06, 0.37 + (level - 2) * 0.04, 0.44 + (level - 2) * 0.04), f"T_Cork{k}", trim_mat, turret, loc=(fx, fy, 0.0), bevel_w=0.003)

    bat.add_point_light("L_Turret", turret, (0.20, 0.0, 0.72), bat.GLOW_LIGHT_RGB["glow_lime"], energy=38.0 + level * 4.0, radius=0.24)
    return root, turret


# ======================== MILITARY (2026) PEDESTAL & 6 TOWERS ========================

def add_military_pedestal_lv(base, P, accent_key, level, low=False, sandbags=True, glow_key=None):
    h = (0.72 if low else 0.84) + (level - 1) * 0.042
    off = math.pi / 8.0
    bunker_mat = P["ep_obsidian"] if level >= 5 else (P["ep_stealth"] if level >= 4 else P["ml_concrete"])
    cap_mat = P["ep_gold"] if level >= 5 else (P["ep_stealth"] if level >= 4 else P["ml_steel"])
    trim_mat = P["ep_gold"] if level >= 4 else P[accent_key]
    r_slab = 1.18 + (level - 1) * 0.032

    bat.add_mesh(bat.bm_frustum(8, r_slab, r_slab - 0.06, 0.0, 0.13, off), "B_Slab", P["ml_dark"], base, bevel_w=0.014)
    bat.add_mesh(bat.bm_frustum(8, 1.08 + (level - 2) * 0.02, 0.88 + (level - 2) * 0.02, 0.11, h - 0.04, off), "B_Bunker", bunker_mat, base, bevel_w=0.018)
    bat.add_mesh(bat.bm_frustum(8, 0.91 + (level - 2) * 0.02, 0.84 + (level - 2) * 0.02, h - 0.06, h + 0.02, off), "B_Cap", cap_mat, base, bevel_w=0.012)
    bat.add_mesh(bat.bm_ring_z(0.95 + (level - 2) * 0.02, 0.86, 0.12, 0.18, 8, off), "B_Band", trim_mat, base, bevel_w=0.005)

    if sandbags:
        for i in range(12):
            ang = i * (2.0 * math.pi / 12.0)
            if abs(ang) < 0.35:
                continue
            bat.add_mesh(bat.bm_sphere(0.125, 2, 0.85, 1.65, 0.62), f"B_Bag{i}", P["ml_tan"] if level >= 4 else P["ml_sandbag"], base,
                         loc=(math.cos(ang) * (1.06 + (level - 2) * 0.02), math.sin(ang) * (1.06 + (level - 2) * 0.02), 0.14), rot=(0, 0, ang), bevel_w=0.0)

    for i in range(4):
        ang = i * math.pi / 2.0 + math.pi / 4.0
        c, s = math.cos(ang), math.sin(ang)
        bat.add_mesh(bat.bm_box(0.22 + (level - 2) * 0.02, 0.28, h * 0.56, taper=0.86), f"B_Plate{i}", trim_mat if level >= 4 else P["ml_steel"], base,
                     loc=(c * (0.94 + (level - 2) * 0.02), s * (0.94 + (level - 2) * 0.02), 0.18 + h * 0.26), rot=(0, -0.14, ang), bevel_w=0.010)
        if glow_key or level >= 3:
            bat.add_mesh(bat.bm_box(0.06, 0.18, h * 0.32), f"B_GlowSlot{i}", P[glow_key] if glow_key else P["ml_yellow"], base,
                         loc=(c * (1.03 + (level - 2) * 0.02), s * (1.03 + (level - 2) * 0.02), 0.18 + h * 0.28), rot=(0, -0.14, ang), bevel_w=0.003)

    bat.add_mesh(bat.bm_ring_z(0.68, 0.52, h + 0.01, h + 0.10, 28), "B_Bearing", P["ep_gold"] if level >= 4 else P["ml_dark"], base, bevel_w=0.008)
    bat.add_mesh(bat.bm_frustum(24, 0.53, 0.53, h, h + 0.05), "B_InnerCap", P["ml_dark"], base, bevel_w=0.004)
    if glow_key:
        bat.add_point_light("L_BaseGlow", base, (0.0, 0.0, h + 0.10), bat.GLOW_LIGHT_RGB[glow_key], energy=12.0 + level * 2.0, radius=0.35)
    return h + 0.09


def build_military_rapid_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_military_pedestal_lv(base, P, "ml_yellow", level, low=True, sandbags=True, glow_key="glow_gold" if level >= 4 else None)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    hull_mat = P["ep_obsidian"] if level >= 5 else (P["ep_stealth"] if level >= 4 else P["ml_olive"])
    trim_mat = P["ep_gold"] if level >= 4 else P["ml_steel"]
    sc = 1.0 + (level - 1) * 0.05
    bat.add_mesh(bat.bm_sloped_hull(1.10 * sc, 1.12 * sc, 0.96 * sc), "T_Hull", hull_mat, turret, bevel_w=0.016)
    bat.add_mesh(bat.bm_box(0.60, 0.60, 0.09, taper=0.86), "T_Roof", trim_mat if level >= 4 else P["ml_olive_hi"], turret, loc=(-0.08, 0, 0.52 * sc), bevel_w=0.008)
    bat.add_mesh(bat.bm_frustum(16, 0.25, 0.22, 0.50 * sc, 0.66 * sc), "T_Cupola", trim_mat, turret, loc=(-0.14, -0.06, 0.0), bevel_w=0.008)

    for sy in (-0.50, 0.50):
        bat.add_mesh(bat.bm_box(0.54, 0.20, 0.30), f"T_AmmoBox_{int(sy*10)}", P["ml_tan"], turret, loc=(-0.06, sy * sc, 0.28), bevel_w=0.008)
        bat.add_mesh(bat.bm_box(0.56, 0.055, 0.07), f"T_Strap_{int(sy*10)}", trim_mat, turret, loc=(-0.06, sy * sc * 1.16, 0.28), bevel_w=0.003)

    if level == 2:
        barrels = [(-0.22, 0.28), (0.22, 0.28)]
    elif level == 3:
        barrels = [(-0.24, 0.26), (0.24, 0.26), (0.0, 0.44)]
    elif level == 4:
        barrels = [(-0.25, 0.24), (0.25, 0.24), (-0.25, 0.42), (0.25, 0.42)]
    else:
        barrels = [(-0.27, 0.22), (0.27, 0.22), (-0.27, 0.38), (0.27, 0.38), (-0.11, 0.48), (0.11, 0.48)]

    for bi, (sy, sz) in enumerate(barrels):
        bat.add_mesh(bat.bm_cyl_x(0.11, 0.10, 0.36, 0.72, 14), f"T_Shroud{bi}", trim_mat, turret, loc=(0, sy, sz), bevel_w=0.006)
        bat.add_mesh(bat.bm_cyl_x(0.065, 0.055, 0.68, 1.44 + (level - 2) * 0.04, 14), f"T_MG{bi}", P["ml_dark"], turret, loc=(0, sy, sz), bevel_w=0.005)
        bat.add_mesh(bat.bm_cyl_x(0.082, 0.092, 1.41 + (level - 2) * 0.04, 1.54 + (level - 2) * 0.04, 14), f"T_Hider{bi}", trim_mat, turret, loc=(0, sy, sz), bevel_w=0.005)

    return root, turret


def build_military_slow_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_military_pedestal_lv(base, P, "ml_yellow", level, low=False, sandbags=True, glow_key="glow_cyan")
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    hull_mat = P["ep_obsidian"] if level >= 5 else (P["ep_stealth"] if level >= 4 else P["ml_olive"])
    trim_mat = P["ep_gold"] if level >= 4 else P["ml_steel"]
    bat.add_mesh(bat.bm_frustum(14, 0.52, 0.38, 0.0, 0.38), "T_RadarPed", hull_mat, turret, bevel_w=0.012)
    bat.add_mesh(bat.bm_box(0.42, 0.50, 0.30), "T_GenPack", P["ml_tan"], turret, loc=(-0.46, 0.0, 0.22), bevel_w=0.008)
    for sy in (-0.30, 0.30):
        bat.add_mesh(bat.bm_box(0.24, 0.11, 0.48 + (level - 2) * 0.05, taper=0.82), f"T_Yoke_{int(sy*10)}", trim_mat, turret, loc=(-0.08, sy, 0.50), bevel_w=0.008)

    dish_p = bat.make_empty("T_DishPivot", turret, (0.04, 0.0, 0.72 + (level - 2) * 0.04), (0.0, math.radians(-16.0), 0.0))
    d_r = 0.62 + (level - 2) * 0.035
    bat.add_mesh(bat.bm_parabolic_dish(d_r, 0.26, 28, 6), "T_Dish", trim_mat if level >= 5 else P["ml_steel"], dish_p, bevel_w=0.006)
    bat.add_mesh(bat.bm_ring_z(d_r + 0.02, d_r - 0.04, -0.02, 0.05, 28), "T_DishRim", P["ep_gold"] if level >= 4 else P["ml_olive_hi"], dish_p, loc=(0.24, 0, 0), rot=(0, math.pi / 2, 0), bevel_w=0.005)
    for k in range(3):
        a = k * 2.0 * math.pi / 3.0
        bat.add_mesh(bat.bm_lightning_bolt((0.20, math.cos(a) * d_r * 0.78, math.sin(a) * d_r * 0.78), (0.62, 0.0, 0.0), jitter=0.001, segs=2, r=0.024),
                     f"T_Tripod{k}", trim_mat, dish_p, bevel_w=0.0)
    bat.add_mesh(bat.bm_sphere(0.15 + (level - 2) * 0.02, 3), "T_EMPEmitter", P["glow_cyan"], dish_p, loc=(0.62, 0.0, 0.0), bevel_w=0.0)
    if level >= 3:
        bat.add_mesh(bat.bm_ring_z(0.28, 0.22, -0.02, 0.02, 20), "T_Ring2", P["glow_cyan"], dish_p, loc=(0.50, 0, 0), rot=(0, math.pi / 2, 0), bevel_w=0.002)

    bat.add_point_light("L_Turret", turret, (0.55, 0.0, 0.85), bat.GLOW_LIGHT_RGB["glow_cyan"], energy=38.0 + level * 4.5, radius=0.25)
    return root, turret


def build_military_splash_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_military_pedestal_lv(base, P, "ml_red", level, low=False, sandbags=True)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    hull_mat = P["ep_obsidian"] if level >= 5 else (P["ep_stealth"] if level >= 4 else P["ml_olive"])
    trim_mat = P["ep_gold"] if level >= 4 else P["ml_steel"]
    bat.add_mesh(bat.bm_sloped_hull(1.02, 1.06, 0.82), "T_BaseHull", hull_mat, turret, bevel_w=0.014)
    bat.add_mesh(bat.bm_frustum(16, 0.24, 0.16, 0.36, 0.66), "T_TrackerPed", trim_mat, turret, loc=(0.06, 0, 0.0), bevel_w=0.008)
    bat.add_mesh(bat.bm_sphere(0.17, 2), "T_TrackerDome", P["glow_orange"] if level >= 4 else P["ml_tan"], turret, loc=(0.06, 0, 0.68), bevel_w=0.0)

    pod_p = bat.make_empty("T_PodPivot", turret, (0.04, 0.0, 0.50), (0.0, math.radians(-22.0), 0.0))
    pod_ys = [-0.46, 0.46] if level < 5 else [-0.50, 0.0, 0.50]
    for pi, sy in enumerate(pod_ys):
        pw = 0.44 if level < 5 else 0.36
        ph = 0.42 + (level - 2) * 0.03
        bat.add_mesh(bat.bm_box(0.96, pw, ph), f"T_Pod{pi}", hull_mat if level >= 4 else P["ml_olive_hi"], pod_p, loc=(0.04, sy, 0.06 + (0.28 if pi == 2 else 0.0)), bevel_w=0.012)
        bat.add_mesh(bat.bm_box(0.10, pw + 0.02, ph + 0.02), f"T_Rim{pi}", trim_mat, pod_p, loc=(0.50, sy, 0.06 + (0.28 if pi == 2 else 0.0)), bevel_w=0.006)
        rows_z = [-0.10, 0.10] if level == 2 else [-0.12, 0.0, 0.12]
        for dy in (-0.11, 0.0, 0.11):
            for dz in rows_z:
                bat.add_mesh(bat.bm_cyl_x(0.044, 0.014, 0.48, 0.68, 10), f"T_Msl{pi}_{int(dy*100)}_{int(dz*100)}",
                             P["ep_gold"] if (level >= 4 and dy == 0.0) else P["ml_red"], pod_p, loc=(0, sy + dy, 0.06 + (0.28 if pi == 2 else 0.0) + dz), bevel_w=0.002)

    return root, turret


def build_military_tesla_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_military_pedestal_lv(base, P, "ml_yellow", level, low=False, sandbags=True, glow_key="glow_arc")
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    hull_mat = P["ep_obsidian"] if level >= 5 else (P["ep_stealth"] if level >= 4 else P["ml_olive"])
    trim_mat = P["ep_gold"] if level >= 4 else P["sf_copper"]
    bat.add_mesh(bat.bm_sloped_hull(1.10, 1.08, 1.00), "T_ShockHull", hull_mat, turret, bevel_w=0.016)
    for sy in (-0.54, 0.54):
        bat.add_mesh(bat.bm_box(0.74, 0.24, 0.36), f"T_CapBank_{int(sy*10)}", trim_mat if level >= 4 else P["ml_steel"], turret, loc=(-0.10, sy, 0.30), bevel_w=0.010)
        bat.add_mesh(bat.bm_box(0.50, 0.055, 0.14), f"T_CapGlow_{int(sy*10)}", P["glow_arc"], turret, loc=(-0.10, sy * 1.24, 0.30), bevel_w=0.003)

    barrels = [0.0] if level == 2 else ([-0.20, 0.20] if level in (3, 4) else [-0.24, 0.0, 0.24])
    for bi, sy in enumerate(barrels):
        bat.add_mesh(bat.bm_cyl_x(0.11, 0.075, 0.32, 1.36 + (level - 2) * 0.04, 16), f"T_Core{bi}", P["ml_dark"], turret, loc=(0, sy, 0.31), bevel_w=0.006)
        for rx in (0.52, 0.74, 0.96, 1.18):
            bat.add_mesh(bat.bm_cyl_x(0.18, 0.18, rx - 0.035, rx + 0.035, 16), f"T_Coil{bi}_{int(rx*10)}", P["glow_arc"], turret, loc=(0, sy, 0.31), bevel_w=0.004)
            bat.add_mesh(bat.bm_cyl_x(0.20, 0.20, rx - 0.065, rx - 0.035, 16), f"T_Cap{bi}_{int(rx*10)}", trim_mat, turret, loc=(0, sy, 0.31), bevel_w=0.004)
        bat.add_mesh(bat.bm_sphere(0.135, 2), f"T_Orb{bi}", P["glow_arc"], turret, loc=(1.40 + (level - 2) * 0.04, sy, 0.31), bevel_w=0.0)

    bat.add_point_light("L_Turret", turret, (0.95, 0.0, 0.52), bat.GLOW_LIGHT_RGB["glow_arc"], energy=42.0 + level * 4.5, radius=0.22)
    return root, turret


def build_military_sniper_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_military_pedestal_lv(base, P, "ml_tan", level, low=True, sandbags=True)
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    hull_mat = P["ep_obsidian"] if level >= 5 else (P["ep_stealth"] if level >= 4 else P["ml_olive"])
    trim_mat = P["ep_gold"] if level >= 4 else P["ml_steel"]
    bat.add_mesh(bat.bm_sloped_hull(1.28, 1.06, 0.94), "T_SPG_Hull", hull_mat, turret, loc=(-0.10, 0, 0), bevel_w=0.016)
    bat.add_mesh(bat.bm_box(0.46, 0.78, 0.36, taper=0.90), "T_Bustle", trim_mat if level >= 4 else P["ml_olive_hi"], turret, loc=(-0.76, 0, 0.28), bevel_w=0.012)
    bat.add_mesh(bat.bm_frustum(14, 0.21, 0.19, 0.44, 0.62), "T_Cupola", trim_mat, turret, loc=(-0.22, -0.18, 0.0), bevel_w=0.008)
    bat.add_mesh(bat.bm_box(0.32, 0.56, 0.34), "T_Mantlet", trim_mat, turret, loc=(0.46, 0, 0.28), bevel_w=0.010)

    bp = bat.make_empty("T_GunPivot", turret, (0.44, 0.0, 0.29), (0.0, math.radians(-8.0), 0.0))
    guns = [0.0] if level == 2 else ([-0.18, 0.18] if level in (3, 4) else [-0.20, 0.20])
    g_len = 1.24 + (level - 2) * 0.08
    for gi, sy in enumerate(guns):
        bat.add_mesh(bat.bm_cyl_x(0.125, 0.078, -0.05, g_len, 18), f"T_Gun{gi}", trim_mat if level >= 5 else P["ml_olive_hi"], bp, loc=(0, sy, 0), bevel_w=0.006)
        bat.add_mesh(bat.bm_cyl_x(0.145, 0.145, 0.36, 0.66, 18), f"T_Fume{gi}", P["ml_dark"], bp, loc=(0, sy, 0), bevel_w=0.008)
        bat.add_mesh(bat.bm_box(0.28, 0.22, 0.16), f"T_Brake{gi}", hull_mat, bp, loc=(g_len + 0.08, sy, 0), bevel_w=0.008)
    if level >= 5:
        bat.add_mesh(bat.bm_box(0.24, 0.24, 0.18), "T_DorsalRange", P["ep_gold"], turret, loc=(0.14, 0.22, 0.54), bevel_w=0.006)
        bat.add_mesh(bat.bm_box(0.06, 0.16, 0.10), "T_RangeGlow", P["glow_gold"], turret, loc=(0.27, 0.22, 0.54), bevel_w=0.002)

    return root, turret


def build_military_venom_lv(P, level):
    root = bat.make_empty("TowerRoot")
    base = bat.make_empty("Base", root)
    pz = add_military_pedestal_lv(base, P, "ml_yellow", level, low=False, sandbags=True, glow_key="glow_lime")
    turret = bat.make_empty("Turret", root, (0, 0, pz))

    hull_mat = P["ep_obsidian"] if level >= 5 else (P["ep_stealth"] if level >= 4 else P["ml_olive"])
    trim_mat = P["ep_gold"] if level >= 4 else P["ml_yellow"]
    bat.add_mesh(bat.bm_sloped_hull(1.02, 1.02, 0.92), "T_ChemHull", hull_mat, turret, bevel_w=0.016)
    for sy in (-0.52, 0.52):
        bat.add_mesh(bat.bm_cyl_x(0.20, 0.20, -0.46, 0.24, 18), f"T_Tank_{int(sy*10)}", P["ml_tan"] if level < 5 else hull_mat, turret, loc=(0, sy, 0.32), bevel_w=0.008)
        bat.add_mesh(bat.bm_cyl_x(0.215, 0.215, -0.22, -0.02, 18), f"T_Glow_{int(sy*10)}", P["glow_lime"], turret, loc=(0, sy, 0.32), bevel_w=0.004)
        bat.add_mesh(bat.bm_cyl_x(0.22, 0.22, -0.44, -0.36, 18), f"T_BandA_{int(sy*10)}", trim_mat, turret, loc=(0, sy, 0.32), bevel_w=0.004)

    bp = bat.make_empty("T_ChemPivot", turret, (0.06, 0.0, 0.40), (0.0, math.radians(-22.0), 0.0))
    tubes = [0.0] if level == 2 else ([-0.22, 0.22] if level in (3, 4) else [-0.26, 0.0, 0.26])
    for bi, sy in enumerate(tubes):
        bat.add_mesh(bat.bm_cyl_x(0.21, 0.18, -0.18, 0.96, 18), f"T_Tube{bi}", P["ml_steel"] if level < 4 else hull_mat, bp, loc=(0, sy, 0), bevel_w=0.010)
        bat.add_mesh(bat.bm_cyl_x(0.23, 0.23, 0.34, 0.44, 18), f"T_Collar{bi}", trim_mat, bp, loc=(0, sy, 0), bevel_w=0.006)
        bat.add_mesh(bat.bm_cyl_x(0.20, 0.25, 0.92, 1.10, 18), f"T_Bell{bi}", trim_mat if level >= 5 else P["ml_dark"], bp, loc=(0, sy, 0), bevel_w=0.008)
        bat.add_mesh(bat.bm_cyl_x(0.17, 0.17, 1.06, 1.12, 16), f"T_Glow{bi}", P["glow_lime"], bp, loc=(0, sy, 0), bevel_w=0.003)

    bat.add_point_light("L_Turret", turret, (0.75, 0.0, 0.68), bat.GLOW_LIGHT_RGB["glow_lime"], energy=36.0 + level * 4.5, radius=0.22)
    return root, turret


LV_BUILDERS = {
    ("fantasy", "rapid"): build_fantasy_rapid_lv,
    ("fantasy", "slow"): build_fantasy_slow_lv,
    ("fantasy", "splash"): build_fantasy_splash_lv,
    ("fantasy", "tesla"): build_fantasy_tesla_lv,
    ("fantasy", "sniper"): build_fantasy_sniper_lv,
    ("fantasy", "venom"): build_fantasy_venom_lv,
    ("military", "rapid"): build_military_rapid_lv,
    ("military", "slow"): build_military_slow_lv,
    ("military", "splash"): build_military_splash_lv,
    ("military", "tesla"): build_military_tesla_lv,
    ("military", "sniper"): build_military_sniper_lv,
    ("military", "venom"): build_military_venom_lv,
}


def render_tower_level(theme, kind, level, P, count=32):
    out_dir = os.path.join(LV_FRAMES_ROOT, f"{theme}_{kind}_lv{level}")
    os.makedirs(out_dir, exist_ok=True)
    root, turret = LV_BUILDERS[(theme, kind)](P, level)
    scene = bpy.context.scene
    for k in range(count):
        ang = -k * (2.0 * math.pi / count)
        turret.rotation_euler = Euler((0.0, 0.0, ang), "XYZ")
        scene.render.filepath = os.path.join(out_dir, f"frame_{k:02d}.png")
        bpy.ops.render.render(write_still=True)
    bat.remove_hierarchy(root)
    print(f"DONE_LV {theme}_{kind}_lv{level} frames={count}", flush=True)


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
                t, k, lv = tok.strip().split("_", 2)
                targets.append((t, k, int(lv)))
    elif "--theme" in args:
        idx = args.index("--theme")
        if idx + 1 < len(args):
            t = args[idx + 1].strip()
            targets = [(t, k, lv) for k in KINDS for lv in LEVELS]
    else:
        targets = [(t, k, lv) for t in ("fantasy", "military") for k in KINDS for lv in LEVELS]

    P = enhance_palette(bat.setup_scene_once())
    for t, k, lv in targets:
        render_tower_level(t, k, lv, P, count=count)


if __name__ == "__main__":
    main()

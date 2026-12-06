"""
Generate 3 monumental AAA 3D Citadels and 3 AAA 3D Enemy Spawn Portals in Blender 5.3.0,
matching the v2 AAA tower art style (dramatic 3-point + rim lighting, dynamic colored
point lights, AgX Medium High Contrast, and selective emissive bloom).

Outputs:
  - z:/Game/assets/models/citadel_{scifi|fantasy|military}.glb
  - z:/Game/assets/models/portal_{scifi|fantasy|military}.glb
  - Scratch raw RGBA renders in <artifact_dir>/scratch/structures_v2/
"""

import bpy
import bmesh
import math
import os
import sys
from mathutils import Vector, Euler, Matrix

# Reuse proven v2 materials & mesh helpers from blender_all_towers.py
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import blender_all_towers as bt

MODELS_DIR = r"z:\Game\assets\models"
OUT_RAW_DIR = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\structures_v2"
)


def bm_arch_ring(r_out, r_in, half_thick, n=28, start_ang=-0.12, end_ang=math.pi + 0.12):
    """Vertical arch in YZ plane (faces +X / camera-facing diagonal when rotated)."""
    bm = bmesh.new()
    ob, of, ib, if_ = [], [], [], []
    for i in range(n + 1):
        a = start_ang + (end_ang - start_ang) * (i / n)
        ca, sa = math.cos(a), math.sin(a)
        ob.append(bm.verts.new((-half_thick, r_out * ca, r_out * sa)))
        of.append(bm.verts.new((half_thick, r_out * ca, r_out * sa)))
        ib.append(bm.verts.new((-half_thick, r_in * ca, r_in * sa)))
        if_.append(bm.verts.new((half_thick, r_in * ca, r_in * sa)))
    for i in range(n):
        bm.faces.new([ob[i], ob[i + 1], of[i + 1], of[i]])
        bm.faces.new([ib[i + 1], ib[i], if_[i], if_[i + 1]])
        bm.faces.new([of[i], of[i + 1], if_[i + 1], if_[i]])
        bm.faces.new([ob[i + 1], ob[i], ib[i], ib[i + 1]])
    bm.faces.new([ob[0], of[0], if_[0], ib[0]])
    bm.faces.new([of[-1], ob[-1], ib[-1], if_[-1]])
    return bm


def bm_disk_x(r, x0, x1, n=28):
    return bt.bm_cyl_x(r, r, x0, x1, n)


# ======================== 3 AAA CITADELS ========================

def build_citadel_scifi(P):
    """Monumental 3-tier octagonal Sci-Fi Command Bastion with 4 armored corner generator pylons,
    glowing cyan foundation & energy slits, command ramp, stepped terrace deck, and blazing core spire."""
    root = bt.make_empty("CitadelSciFi")
    off = math.pi / 8.0

    # Tier 1: Heavy armored fortress foundation + glowing cyan energy foundation seam
    bt.add_mesh(bt.bm_frustum(8, 1.56, 1.48, 0.0, 0.16, off), "C_BaseSkirt", P["sf_gun"], root, bevel_w=0.018)
    bt.add_mesh(bt.bm_ring_z(1.46, 1.32, 0.14, 0.21, 8, off), "C_BaseGlow", P["glow_cyan"], root, bevel_w=0.005)
    bt.add_mesh(bt.bm_frustum(8, 1.44, 1.24, 0.20, 0.68, off), "C_LowerWall", P["sf_stone"], root, bevel_w=0.020)
    bt.add_mesh(bt.bm_frustum(8, 1.30, 1.22, 0.64, 0.76, off), "C_LowerCornice", P["sf_mid"], root, bevel_w=0.014)

    # Tier 2: Stepped armored command deck + recessed glowing cyan vents on all 8 faces
    bt.add_mesh(bt.bm_frustum(8, 1.12, 0.90, 0.74, 1.24, off), "C_UpperBastion", P["sf_dark"], root, bevel_w=0.018)
    bt.add_mesh(bt.bm_frustum(8, 0.96, 0.88, 1.20, 1.32, off), "C_UpperCrown", P["sf_light"], root, bevel_w=0.014)
    bt.add_mesh(bt.bm_ring_z(0.84, 0.66, 1.30, 1.44, 24), "C_ReactorCollar", P["sf_dark"], root, bevel_w=0.012)
    bt.add_mesh(bt.bm_ring_z(0.68, 0.56, 1.34, 1.48, 24), "C_ReactorGlow", P["glow_cyan"], root, bevel_w=0.005)

    # 8 armored buttresses + 8 lower & upper glowing energy slits
    for i in range(8):
        a = i * math.pi / 4.0 + off
        c, s = math.cos(a), math.sin(a)
        bt.add_mesh(bt.bm_box(0.24, 0.22, 0.74, taper=0.72), f"C_Butt{i}", P["sf_dark"], root,
                    loc=(c * 1.32, s * 1.32, 0.38), rot=(0, -0.22, a), bevel_w=0.014)
        bt.add_mesh(bt.bm_box(0.30, 0.26, 0.12, taper=0.84), f"C_Foot{i}", P["sf_light"], root,
                    loc=(c * 1.48, s * 1.48, 0.08), rot=(0, 0, a), bevel_w=0.010)
    for i in range(8):
        a = i * math.pi / 4.0
        c, s = math.cos(a), math.sin(a)
        bt.add_mesh(bt.bm_box(0.12, 0.24, 0.34), f"C_LoFrame{i}", P["sf_gun"], root,
                    loc=(c * 1.26, s * 1.26, 0.44), rot=(0, -0.22, a), bevel_w=0.008)
        bt.add_mesh(bt.bm_box(0.08, 0.11, 0.26), f"C_LoGlow{i}", P["glow_cyan"], root,
                    loc=(c * 1.30, s * 1.30, 0.44), rot=(0, -0.22, a), bevel_w=0.004)
        bt.add_mesh(bt.bm_box(0.10, 0.18, 0.30), f"C_HiFrame{i}", P["sf_gun"], root,
                    loc=(c * 0.96, s * 0.96, 0.98), rot=(0, -0.22, a), bevel_w=0.006)
        bt.add_mesh(bt.bm_box(0.07, 0.08, 0.22), f"C_HiGlow{i}", P["glow_cyan"], root,
                    loc=(c * 1.00, s * 1.00, 0.98), rot=(0, -0.22, a), bevel_w=0.003)

    # 4 corner armored generator mini-towers with glowing emitter caps
    for k in range(4):
        a = k * math.pi / 2.0 + math.pi / 4.0
        px, py = math.cos(a) * 1.18, math.sin(a) * 1.18
        bt.add_mesh(bt.bm_frustum(6, 0.26, 0.20, 0.16, 1.16), f"C_Pylon{k}", P["sf_mid"], root, loc=(px, py, 0.0), bevel_w=0.010)
        bt.add_mesh(bt.bm_ring_z(0.24, 0.16, 1.06, 1.16, 12), f"C_PylonCap{k}", P["sf_light"], root, loc=(px, py, 0.0), bevel_w=0.006)
        bt.add_mesh(bt.bm_sphere(0.12, 2), f"C_PylonOrb{k}", P["glow_cyan"], root, loc=(px, py, 1.24), bevel_w=0.0)
        # Diagonal energy strut into central spire
        bt.add_mesh(bt.bm_box(0.55, 0.09, 0.12), f"C_Strut{k}", P["sf_light"], root,
                    loc=(math.cos(a) * 0.80, math.sin(a) * 0.80, 1.36), rot=(0, -0.32, a), bevel_w=0.006)

    # Front grand armored command gateway stairs (facing camera right-front)
    for s_i in range(4):
        bt.add_mesh(bt.bm_box(0.16, 0.62 - s_i * 0.06, 0.08), f"C_Step{s_i}", P["sf_light"], root,
                    loc=(1.55 - s_i * 0.09, 0.0, 0.04 + s_i * 0.08), bevel_w=0.006)

    # Central blazing sapphire-cyan reactor dome + 4 focusing emitter blades + energy crystal spire
    bt.add_mesh(bt.bm_sphere(0.46, 3, 1.0, 1.0, 0.82), "C_CoreDome", P["glow_cyan"], root, loc=(0, 0, 1.44), bevel_w=0.0)
    bt.add_mesh(bt.bm_crystal(0.24, 0.24, 0.20, 0.72, 6), "C_CoreSpire", P["glow_arc"], root, loc=(0, 0, 1.80), bevel_w=0.006)
    for k in range(4):
        a = k * math.pi / 2.0
        bt.add_mesh(bt.bm_box(0.18, 0.10, 0.62, taper=0.55), f"C_CoreFin{k}", P["sf_light"], root,
                    loc=(math.cos(a) * 0.44, math.sin(a) * 0.44, 1.62), rot=(0, -0.22, a), bevel_w=0.008)

    bt.add_point_light("L_CitCore", root, (0.0, 0.0, 1.85), (0.06, 0.80, 1.0), energy=65.0, radius=0.35)
    bt.add_point_light("L_CitRim", root, (1.1, -1.1, 0.6), (0.08, 0.72, 1.0), energy=22.0, radius=0.40)
    return root


def build_citadel_fantasy(P):
    """Grand medieval stone-and-gold Royal Castle Keep with 4 crenellated corner watchtowers,
    royal spires, arched portcullis gatehouse, dressed ashlar masonry, and arcane heart crystal."""
    root = bt.make_empty("CitadelFantasy")
    off = math.pi / 8.0

    # Stepped fortress stone plinth + dressed ashlar main curtain walls
    bt.add_mesh(bt.bm_frustum(8, 1.54, 1.44, 0.0, 0.20, off), "C_Plinth", P["fn_darkstone"], root, bevel_w=0.022)
    bt.add_mesh(bt.bm_box(2.05, 2.05, 0.88, taper=0.90), "C_OuterKeep", P["fn_stone"], root, loc=(0, 0, 0.56), bevel_w=0.022)

    # Individual dressed ashlar blocks wrapping outer castle walls
    for cz in (0.32, 0.58):
        for side in range(4):
            a = side * math.pi / 2.0
            ca, sa = math.cos(a), math.sin(a)
            px, py = -sa, ca
            for k in (-0.54, 0.0, 0.54):
                bt.add_mesh(bt.bm_box(0.14, 0.44, 0.20), f"C_Block_{int(cz*10)}_{side}_{int(k*10)}",
                            P["fn_stone_hi"] if (side + int(k * 10)) % 2 == 0 else P["fn_stone"], root,
                            loc=(ca * 0.98 + px * k, sa * 0.98 + py * k, cz), rot=(0, 0, a), bevel_w=0.014)

    # Battlement parapet along all 4 walls
    for side in range(4):
        a = side * math.pi / 2.0
        ca, sa = math.cos(a), math.sin(a)
        px, py = -sa, ca
        for k in (-0.52, -0.18, 0.18, 0.52):
            bt.add_mesh(bt.bm_box(0.20, 0.22, 0.20), f"C_Merlon_{side}_{int(k*100)}", P["fn_stone"], root,
                        loc=(ca * 0.88 + px * k, sa * 0.88 + py * k, 1.08), rot=(0, 0, a), bevel_w=0.012)
            bt.add_mesh(bt.bm_box(0.23, 0.25, 0.045), f"C_MerlonCap_{side}_{int(k*100)}", P["fn_darkstone"], root,
                        loc=(ca * 0.88 + px * k, sa * 0.88 + py * k, 1.19), rot=(0, 0, a), bevel_w=0.006)

    # 4 corner cylindrical watchtowers with gold bands & tapered dark-slate/royal cone roofs
    for k in range(4):
        sx = 1.0 if k in (0, 3) else -1.0
        sy = 1.0 if k in (0, 1) else -1.0
        tx, ty = sx * 0.96, sy * 0.96
        bt.add_mesh(bt.bm_frustum(12, 0.34, 0.30, 0.08, 1.34), f"C_Tower{k}", P["fn_stone_hi"], root, loc=(tx, ty, 0.0), bevel_w=0.014)
        bt.add_mesh(bt.bm_ring_z(0.36, 0.28, 1.24, 1.38, 12), f"C_TowerCrown{k}", P["fn_darkstone"], root, loc=(tx, ty, 0.0), bevel_w=0.008)
        bt.add_mesh(bt.bm_ring_z(0.33, 0.29, 0.72, 0.79, 12), f"C_TowerBand{k}", P["fn_gold"], root, loc=(tx, ty, 0.0), bevel_w=0.005)
        bt.add_mesh(bt.bm_frustum(12, 0.38, 0.03, 1.36, 1.98), f"C_Spire{k}", P["sf_dark"], root, loc=(tx, ty, 0.0), bevel_w=0.008)
        bt.add_mesh(bt.bm_sphere(0.065, 2), f"C_Finial{k}", P["fn_gold"], root, loc=(tx, ty, 2.00), bevel_w=0.0)
        # Glowing turret window seated flush in watchtower wall
        bt.add_mesh(bt.bm_box(0.08, 0.10, 0.24), f"C_Win{k}", P["glow_green"], root,
                    loc=(tx + sx * 0.21, ty + sy * 0.21, 0.98), rot=(0, 0, math.atan2(sy, sx)), bevel_w=0.003)

    # Grand arched golden portcullis gatehouse facing +X and -Y (both visible front faces!)
    for ga in (0.0, -math.pi / 2.0):
        ca, sa = math.cos(ga), math.sin(ga)
        bt.add_mesh(bt.bm_box(0.28, 0.62, 0.68), f"C_GateFrame_{int(ga*10)}", P["fn_darkstone"], root,
                    loc=(ca * 1.04, sa * 1.04, 0.44), rot=(0, 0, ga), bevel_w=0.012)
        bt.add_mesh(bt.bm_box(0.16, 0.38, 0.48), f"C_GateDoor_{int(ga*10)}", P["fn_wood"], root,
                    loc=(ca * 1.12, sa * 1.12, 0.36), rot=(0, 0, ga), bevel_w=0.008)
        bt.add_mesh(bt.bm_box(0.10, 0.44, 0.08), f"C_GateTrim_{int(ga*10)}", P["fn_gold"], root,
                    loc=(ca * 1.15, sa * 1.15, 0.62), rot=(0, 0, ga), bevel_w=0.005)

    # Tall central Royal Donjon Keep + gilded cradle prongs + blazing emerald-cyan Arcane Heart Crystal
    bt.add_mesh(bt.bm_frustum(8, 0.68, 0.56, 0.92, 1.72, off), "C_Donjon", P["fn_darkstone"], root, bevel_w=0.016)
    bt.add_mesh(bt.bm_ring_z(0.62, 0.48, 1.66, 1.78, 16), "C_DonjonRim", P["fn_gold"], root, bevel_w=0.008)
    for k in range(4):
        a = k * math.pi / 2.0 + math.pi / 4.0
        bt.add_mesh(bt.bm_box(0.14, 0.10, 0.56, taper=0.55), f"C_HeartProng{k}", P["fn_gold"], root,
                    loc=(math.cos(a) * 0.42, math.sin(a) * 0.42, 1.92), rot=(0, -0.22, a), bevel_w=0.006)
    bt.add_mesh(bt.bm_crystal(0.28, 0.28, 0.26, 0.72, 6), "C_HeartCrystal", P["glow_green"], root, loc=(0, 0, 2.05), bevel_w=0.006)
    bt.add_mesh(bt.bm_ring_z(0.46, 0.39, -0.035, 0.035, 22), "C_RuneHalo", P["fn_gold"], root, loc=(0, 0, 2.04), rot=(0.28, -0.22, 0.0), bevel_w=0.004)

    bt.add_point_light("L_CitCore", root, (0.0, 0.0, 2.20), (0.12, 0.96, 0.48), energy=60.0, radius=0.35)
    bt.add_point_light("L_CitWarm", root, (1.2, -1.2, 0.8), (1.0, 0.72, 0.26), energy=18.0, radius=0.40)
    return root


def build_citadel_military(P):
    """Massive Fortified Military Command HQ Bastion with double-tier sandbag perimeter,
    4 corner armored MG bunkers, concrete command fortress, radar dish, comms masts & tactical core."""
    root = bt.make_empty("CitadelMilitary")
    off = math.pi / 8.0

    # Heavy reinforced concrete bunker base + sandbag perimeter wall
    bt.add_mesh(bt.bm_frustum(8, 1.56, 1.48, 0.0, 0.15, off), "C_Slab", P["ml_dark"], root, bevel_w=0.016)
    bt.add_mesh(bt.bm_frustum(8, 1.42, 1.20, 0.14, 0.72, off), "C_BunkerLower", P["ml_concrete"], root, bevel_w=0.020)
    bt.add_mesh(bt.bm_frustum(8, 1.24, 1.16, 0.68, 0.80, off), "C_BunkerCap", P["ml_steel"], root, bevel_w=0.014)

    # Ring of sculpted sandbags around perimeter (leaving front blast gates open)
    for i in range(16):
        a = i * (2.0 * math.pi / 16.0)
        if abs(a) < 0.30 or abs(a - 1.5 * math.pi) < 0.30:
            continue
        bt.add_mesh(bt.bm_sphere(0.13, 2, 0.85, 1.7, 0.62), f"C_BagLo{i}", P["ml_sandbag"], root,
                    loc=(math.cos(a) * 1.48, math.sin(a) * 1.48, 0.16), rot=(0, 0, a), bevel_w=0.0)
        if i % 2 == 0:
            bt.add_mesh(bt.bm_sphere(0.115, 2, 0.85, 1.6, 0.58), f"C_BagHi{i}", P["ml_sandbag"], root,
                        loc=(math.cos(a + 0.10) * 1.42, math.sin(a + 0.10) * 1.42, 0.28), rot=(0, 0, a + 0.10), bevel_w=0.0)

    # 4 corner olive armored pillbox turrets with twin mini barrels
    for k in range(4):
        a = k * math.pi / 2.0 + math.pi / 4.0
        px, py = math.cos(a) * 1.08, math.sin(a) * 1.08
        bt.add_mesh(bt.bm_frustum(10, 0.30, 0.24, 0.68, 1.08), f"C_Pill{k}", P["ml_olive"], root, loc=(px, py, 0.0), bevel_w=0.010)
        bt.add_mesh(bt.bm_ring_z(0.32, 0.24, 0.78, 0.86, 12), f"C_PillRing{k}", P["ml_steel"], root, loc=(px, py, 0.0), bevel_w=0.005)
        bt.add_mesh(bt.bm_cyl_x(0.04, 0.032, 0.14, 0.52, 10), f"C_PillGun{k}", P["ml_dark"], root,
                    loc=(px, py, 0.96), rot=(0, 0, a), bevel_w=0.003)

    # Front armored blast gates with yellow-black tactical hazard lintels
    for ga in (0.0, -math.pi / 2.0):
        ca, sa = math.cos(ga), math.sin(ga)
        bt.add_mesh(bt.bm_box(0.20, 0.58, 0.54), f"C_GateF_{int(ga*10)}", P["ml_dark"], root,
                    loc=(ca * 1.28, sa * 1.28, 0.38), rot=(0, -0.18, ga), bevel_w=0.010)
        bt.add_mesh(bt.bm_box(0.14, 0.42, 0.40), f"C_GateD_{int(ga*10)}", P["ml_steel"], root,
                    loc=(ca * 1.32, sa * 1.32, 0.36), rot=(0, -0.18, ga), bevel_w=0.006)
        bt.add_mesh(bt.bm_box(0.10, 0.48, 0.07), f"C_GateHaz_{int(ga*10)}", P["ml_yellow"], root,
                    loc=(ca * 1.34, sa * 1.34, 0.58), rot=(0, -0.18, ga), bevel_w=0.003)

    # Tier 2: Armored Tactical Command Center + comms masts + radar dish + glowing cyan holo-dome
    bt.add_mesh(bt.bm_box(1.18, 1.18, 0.58, taper=0.86), "C_CmdCenter", P["ml_olive_hi"], root, loc=(0, 0, 1.06), bevel_w=0.016)
    bt.add_mesh(bt.bm_box(0.96, 0.96, 0.12, taper=0.90), "C_CmdRoof", P["ml_steel"], root, loc=(0, 0, 1.38), bevel_w=0.010)
    # Armored vision slit glowing cyan all around command bridge
    bt.add_mesh(bt.bm_box(1.12, 1.12, 0.10, taper=0.92), "C_CmdVisor", P["glow_cyan"], root, loc=(0, 0, 1.22), bevel_w=0.004)
    # Central glowing holographic tactical command dome + protective cage ring
    bt.add_mesh(bt.bm_ring_z(0.46, 0.36, 1.42, 1.54, 20), "C_HoloCollar", P["ml_dark"], root, bevel_w=0.008)
    bt.add_mesh(bt.bm_sphere(0.36, 3, 1.0, 1.0, 0.78), "C_HoloDome", P["glow_cyan"], root, loc=(0, 0, 1.54), bevel_w=0.0)
    # Tall tactical radar dish & twin comms antennas on back corner
    bt.add_mesh(bt.bm_frustum(10, 0.05, 0.025, 1.40, 2.22), "C_CommsMast", P["ml_steel"], root, loc=(-0.38, 0.38, 0.0), bevel_w=0.003)
    bt.add_mesh(bt.bm_sphere(0.06, 2), "C_Beacon", P["glow_orange"], root, loc=(-0.38, 0.38, 2.24), bevel_w=0.0)
    dish_e = bt.make_empty("C_Radar", root, (0.36, 0.36, 1.72), (0.0, -0.35, -0.6))
    bt.add_mesh(bt.bm_parabolic_dish(0.34, 0.14, 20, 5), "C_RadarDish", P["ml_tan"], dish_e, bevel_w=0.005)

    bt.add_point_light("L_CitCore", root, (0.0, 0.0, 1.85), (0.08, 0.80, 1.0), energy=52.0, radius=0.35)
    return root


# ======================== 3 AAA ENEMY SPAWN PORTALS ========================

def build_portal_scifi(P):
    """Sci-Fi Dimensional Warp Gate: armored octagonal emitter pad, heavy dark-titanium twin arch,
    flanking plasma pylons, blazing molten-orange/crimson vortex core & crackling arcs."""
    root = bt.make_empty("PortalSciFi")
    off = math.pi / 8.0

    # Armored stepped portal platform with glowing molten warning rim
    bt.add_mesh(bt.bm_frustum(8, 1.22, 1.14, 0.0, 0.14, off), "P_PadBase", P["sf_gun"], root, bevel_w=0.015)
    bt.add_mesh(bt.bm_ring_z(1.12, 0.96, 0.13, 0.19, 8, off), "P_PadGlow", P["glow_orange"], root, bevel_w=0.004)
    bt.add_mesh(bt.bm_frustum(8, 1.04, 0.96, 0.18, 0.28, off), "P_PadTop", P["sf_dark"], root, bevel_w=0.012)

    # Face straight along +X (down-right along the enemy road!) so enemies march out of the arch
    gate = bt.make_empty("P_GateAlign", root, (0.0, 0.0, 0.26), (0.0, 0.0, 0.0))

    # Massive outer dark-steel warp ring + inner glowing orange-fire accelerator ring
    bt.add_mesh(bm_arch_ring(0.96, 0.72, 0.18, 28, -0.08, math.pi + 0.08), "P_OuterArch", P["sf_dark"], gate, loc=(0, 0, 0.36), bevel_w=0.014)
    bt.add_mesh(bm_arch_ring(0.75, 0.65, 0.12, 28, -0.05, math.pi + 0.05), "P_InnerGlow", P["glow_orange"], gate, loc=(0, 0, 0.36), bevel_w=0.005)
    # 5 heavy armored clamp chevrons around the arch
    for k in range(5):
        a = 0.22 + (math.pi - 0.44) * (k / 4.0)
        bt.add_mesh(bt.bm_box(0.42, 0.18, 0.26), f"P_Clamp{k}", P["sf_light"], gate,
                    loc=(0.0, math.cos(a) * 0.88, 0.36 + math.sin(a) * 0.88), rot=(a, 0, 0), bevel_w=0.008)

    # Twin heavy flanking stabilizer pylons with glowing crimson-orange capacitor bars
    for sy in (-0.86, 0.86):
        bt.add_mesh(bt.bm_box(0.48, 0.32, 0.68, taper=0.82), f"P_Pylon_{int(sy*10)}", P["sf_mid"], gate, loc=(0, sy, 0.34), bevel_w=0.012)
        bt.add_mesh(bt.bm_box(0.52, 0.10, 0.42), f"P_PylonGlow_{int(sy*10)}", P["glow_fire"], gate, loc=(0, sy, 0.36), bevel_w=0.004)
        bt.add_mesh(bt.bm_box(0.40, 0.36, 0.08), f"P_Hazard_{int(sy*10)}", P["sf_hazard"], gate, loc=(0, sy, 0.08), bevel_w=0.004)

    # Layered concentric dimensional vortex: deep crimson abyss -> fiery orange ring -> hot golden core
    m_vortex_deep = bt.mat_glow("VortexDeepSF", (0.72, 0.04, 0.02), 1.15)
    m_vortex_mid = bt.mat_glow("VortexMidSF", (1.0, 0.24, 0.02), 1.85)
    bt.add_mesh(bm_disk_x(0.65, -0.03, 0.03, 28), "P_VortexOuter", m_vortex_deep, gate, loc=(0, 0, 0.56), bevel_w=0.0)
    bt.add_mesh(bm_disk_x(0.44, -0.045, 0.045, 24), "P_VortexMid", m_vortex_mid, gate, loc=(0, 0, 0.56), bevel_w=0.0)
    bt.add_mesh(bm_disk_x(0.21, -0.06, 0.06, 20), "P_VortexCore", P["glow_gold"], gate, loc=(0, 0, 0.56), bevel_w=0.0)
    for k in range(3):
        a = k * 2.0 * math.pi / 3.0 + 0.4
        bt.add_mesh(bt.bm_lightning_bolt((0.08, math.cos(a) * 0.64, 0.56 + math.sin(a) * 0.46),
                                         (0.10, 0.0, 0.56), jitter=0.06, segs=4, r=0.024),
                    f"P_WarpArc{k}", P["glow_gold"], gate, bevel_w=0.0)

    bt.add_point_light("L_Portal", gate, (0.45, 0.0, 0.72), (1.0, 0.36, 0.04), energy=62.0, radius=0.35)
    bt.add_point_light("L_PortalBack", gate, (-0.45, 0.0, 0.72), (1.0, 0.20, 0.04), energy=40.0, radius=0.35)
    return root


def build_portal_fantasy(P):
    """Ancient Carved Obsidian & Bronze Dark-Gate Monolith Arch with jagged horned keystone,
    glowing crimson runes, stepped stone dais, and blazing infernal vortex."""
    root = bt.make_empty("PortalFantasy")
    off = math.pi / 8.0

    # Stepped carved darkstone dais + glowing lava rune crack ring
    bt.add_mesh(bt.bm_frustum(8, 1.24, 1.12, 0.0, 0.16, off), "P_DaisLo", P["fn_darkstone"], root, bevel_w=0.020)
    bt.add_mesh(bt.bm_ring_z(1.06, 0.94, 0.14, 0.20, 8, off), "P_RuneSeam", P["glow_fire"], root, bevel_w=0.004)
    bt.add_mesh(bt.bm_frustum(8, 0.98, 0.92, 0.18, 0.28, off), "P_DaisHi", P["fn_stone"], root, bevel_w=0.016)

    gate = bt.make_empty("P_GateAlign", root, (0.0, 0.0, 0.26), (0.0, 0.0, 0.0))

    # Massive carved obsidian stone arch + bronze runic collar + jagged horned monolith spikes
    bt.add_mesh(bm_arch_ring(1.00, 0.68, 0.22, 16, -0.10, math.pi + 0.10), "P_StoneArch", P["fn_darkstone"], gate, loc=(0, 0, 0.34), bevel_w=0.020)
    bt.add_mesh(bm_arch_ring(0.73, 0.64, 0.14, 18, -0.05, math.pi + 0.05), "P_BronzeTrim", P["fn_gold"], gate, loc=(0, 0, 0.34), bevel_w=0.006)
    # Jagged gothic crown horns & keystone crystal on top of arch
    bt.add_mesh(bt.bm_crystal(0.18, 0.14, 0.12, 0.44, 5), "P_Keystone", P["glow_fire"], gate, loc=(0.0, 0.0, 1.38), bevel_w=0.004)
    for sy in (-0.42, 0.42):
        bt.add_mesh(bt.bm_crystal(0.12, 0.14, 0.08, 0.42, 5), f"P_Horn_{int(sy*10)}", P["fn_iron"], gate,
                    loc=(0.0, sy, 1.24), rot=(sy * -0.55, 0, 0), bevel_w=0.005)
    for sy in (-0.86, 0.86):
        bt.add_mesh(bt.bm_box(0.46, 0.36, 0.72, taper=0.84), f"P_Pillar_{int(sy*10)}", P["fn_darkstone"], gate, loc=(0, sy, 0.34), bevel_w=0.016)
        bt.add_mesh(bt.bm_box(0.50, 0.10, 0.42), f"P_PillarRune_{int(sy*10)}", P["glow_fire"], gate, loc=(0, sy, 0.36), bevel_w=0.004)
        # Flanking flaming brazier bowls!
        bt.add_mesh(bt.bm_frustum(8, 0.16, 0.22, 0.68, 0.84), f"P_Bowl_{int(sy*10)}", P["fn_gold"], gate, loc=(0.18, sy, 0.0), bevel_w=0.008)
        bt.add_mesh(bt.bm_crystal(0.12, 0.12, 0.06, 0.26, 5), f"P_Flame_{int(sy*10)}", P["glow_orange"], gate, loc=(0.18, sy, 0.88), bevel_w=0.002)

    # Layered infernal underworld vortex: deep violet-crimson abyss -> fiery orange swirl -> hot core
    m_vortex_deep = bt.mat_glow("VortexDeepFN", (0.58, 0.03, 0.14), 1.15)
    m_vortex_mid = bt.mat_glow("VortexMidFN", (1.0, 0.20, 0.02), 1.85)
    bt.add_mesh(bm_disk_x(0.63, -0.03, 0.03, 24), "P_VortexOuter", m_vortex_deep, gate, loc=(0, 0, 0.56), bevel_w=0.0)
    bt.add_mesh(bm_disk_x(0.42, -0.045, 0.045, 22), "P_VortexMid", m_vortex_mid, gate, loc=(0, 0, 0.56), bevel_w=0.0)
    bt.add_mesh(bm_disk_x(0.20, -0.06, 0.06, 18), "P_VortexCore", P["glow_gold"], gate, loc=(0, 0, 0.56), bevel_w=0.0)

    bt.add_point_light("L_Portal", gate, (0.45, 0.0, 0.72), (1.0, 0.26, 0.03), energy=64.0, radius=0.35)
    bt.add_point_light("L_PortalBack", gate, (-0.45, 0.0, 0.72), (1.0, 0.16, 0.03), energy=36.0, radius=0.35)
    return root


def build_portal_military(P):
    """Fortified Enemy Armored Assault Tunnel Bunker Gate with sloped reinforced concrete roof,
    sandbags, yellow-black hazard pillars, twin glowing red alert beacons & blazing deployment bay."""
    root = bt.make_empty("PortalMilitary")
    off = math.pi / 8.0

    # Heavy concrete apron pad
    bt.add_mesh(bt.bm_frustum(8, 1.24, 1.18, 0.0, 0.12, off), "P_Slab", P["ml_dark"], root, bevel_w=0.015)

    gate = bt.make_empty("P_GateAlign", root, (0.0, 0.0, 0.12), (0.0, 0.0, 0.0))

    # Massive sloped concrete-and-steel assault bunker housing
    bt.add_mesh(bt.bm_box(1.12, 1.62, 1.06, taper=0.80), "P_BunkerBody", P["ml_concrete"], gate, loc=(-0.12, 0.0, 0.52), bevel_w=0.022)
    bt.add_mesh(bt.bm_box(1.04, 1.48, 0.16, taper=0.88), "P_RoofArmor", P["ml_olive"], gate, loc=(-0.12, 0.0, 1.08), bevel_w=0.014)
    # Heavy steel entrance surround + hazard pillars + open glowing assault tunnel bay!
    bt.add_mesh(bt.bm_box(0.24, 1.38, 0.18), "P_BlastLintel", P["ml_steel"], gate, loc=(0.48, 0.0, 0.90), bevel_w=0.010)
    for sy in (-0.64, 0.64):
        bt.add_mesh(bt.bm_box(0.36, 0.18, 0.90), f"P_HazPillar_{int(sy*10)}", P["ml_yellow"], gate, loc=(0.48, sy, 0.45), bevel_w=0.008)
        for hz in (0.20, 0.44, 0.68):
            bt.add_mesh(bt.bm_box(0.38, 0.20, 0.08), f"P_HazBand_{int(sy*10)}_{int(hz*10)}", P["ml_dark"], gate, loc=(0.48, sy, hz), bevel_w=0.003)
    # Half-raised armored shutter + dark tunnel recess + fiery amber deployment glow inside bay
    m_bay_deep = bt.mat_glow("BayDeepML", (0.85, 0.18, 0.02), 1.45)
    bt.add_mesh(bt.bm_box(0.14, 1.08, 0.24), "P_RaisedDoor", P["ml_dark"], gate, loc=(0.54, 0.0, 0.72), bevel_w=0.008)
    bt.add_mesh(bt.bm_box(0.10, 1.04, 0.60), "P_BayGlow", m_bay_deep, gate, loc=(0.47, 0.0, 0.30), bevel_w=0.004)
    bt.add_mesh(bt.bm_box(0.08, 0.64, 0.38), "P_BayCore", P["glow_orange"], gate, loc=(0.50, 0.0, 0.28), bevel_w=0.003)

    # Twin glowing red/orange rotating warning beacons + antenna on bunker roof
    for sy in (-0.42, 0.42):
        bt.add_mesh(bt.bm_frustum(10, 0.12, 0.10, 1.14, 1.24), f"P_BeaconBase_{int(sy*10)}", P["ml_dark"], gate, loc=(0.24, sy, 0.0), bevel_w=0.005)
        bt.add_mesh(bt.bm_sphere(0.11, 2), f"P_BeaconOrb_{int(sy*10)}", P["glow_fire"], gate, loc=(0.24, sy, 1.32), bevel_w=0.0)
    bt.add_mesh(bt.bm_frustum(8, 0.025, 0.01, 1.14, 1.72), "P_Ant", P["ml_steel"], gate, loc=(-0.38, -0.45, 0.0), bevel_w=0.002)

    # Sandbags piled alongside bunker flanks
    for sy in (-0.88, 0.88):
        for sx in (-0.20, 0.18, 0.54):
            bt.add_mesh(bt.bm_sphere(0.13, 2, 1.5, 0.85, 0.60), f"P_Bag_{int(sy*10)}_{int(sx*10)}", P["ml_sandbag"], gate,
                        loc=(sx, sy, 0.09), bevel_w=0.0)

    bt.add_point_light("L_Portal", gate, (0.72, 0.0, 0.52), (1.0, 0.38, 0.05), energy=56.0, radius=0.32)
    bt.add_point_light("L_Beacons", gate, (0.28, 0.0, 1.48), (1.0, 0.18, 0.03), energy=32.0, radius=0.25)
    return root


def render_structure(name, builder, palette, ortho_scale, target_z, res):
    os.makedirs(MODELS_DIR, exist_ok=True)
    os.makedirs(OUT_RAW_DIR, exist_ok=True)

    scene = bpy.context.scene
    cam = scene.camera
    cam.data.ortho_scale = ortho_scale
    target = Vector((0.0, 0.0, target_z))
    d_xy = 5.4
    d_z = math.sqrt(2.0) * d_xy * math.tan(math.asin(0.48))
    cam.location = Vector((d_xy, -d_xy, target.z + d_z))
    cam.rotation_euler = (target - cam.location).to_track_quat("-Z", "Y").to_euler()
    scene.render.resolution_x = res
    scene.render.resolution_y = res

    root = builder(palette)

    bpy.ops.object.select_all(action="DESELECT")
    objs = [o for o in bt.collect_hierarchy(root) if o.type != "LIGHT"]
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = root
    glb_path = os.path.join(MODELS_DIR, f"{name}.glb")
    bpy.ops.export_scene.gltf(
        filepath=glb_path,
        export_format="GLB",
        use_selection=True,
        export_apply=True,
    )

    out_png = os.path.join(OUT_RAW_DIR, f"{name}.png")
    scene.render.filepath = out_png
    bpy.ops.render.render(write_still=True)

    bt.remove_hierarchy(root)
    print(f"DONE_STRUCT {name} glb_bytes={os.path.getsize(glb_path)}", flush=True)


def main():
    palette = bt.setup_scene_once()
    for name, fn in [
        ("citadel_scifi", build_citadel_scifi),
        ("citadel_fantasy", build_citadel_fantasy),
        ("citadel_military", build_citadel_military),
    ]:
        render_structure(name, fn, palette, ortho_scale=4.95, target_z=1.08, res=448)

    for name, fn in [
        ("portal_scifi", build_portal_scifi),
        ("portal_fantasy", build_portal_fantasy),
        ("portal_military", build_portal_military),
    ]:
        render_structure(name, fn, palette, ortho_scale=3.85, target_z=0.78, res=384)


if __name__ == "__main__":
    main()

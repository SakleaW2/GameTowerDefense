"""
Generate 15 AAA-detailed isometric 3D Farm / Economic Complex buildings
(3 epochs x 5 levels I..V) in Blender 5.3.0 matching Bastion Clash style.

Outputs:
  - Scratch raw RGBA renders: <artifact_dir>/scratch/farms_v2/farm_{theme}_lv{1..5}.png
"""

import bpy
import math
import os
import sys
from mathutils import Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import blender_all_towers as bt

OUT_RAW_DIR = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\farms_v2"
)


def extra_mats():
    return {
        "wheat_gold": bt.mat_stone("WheatGold", (0.72, 0.54, 0.14, 1.0), (0.94, 0.76, 0.22, 1.0), 0.72, 0.94, 0.42, 16.0),
        "soil_dark": bt.mat_stone("SoilDark", (0.14, 0.09, 0.04, 1.0), (0.24, 0.16, 0.08, 1.0), 0.78, 0.96, 0.36, 14.0),
        "roof_blue": bt.mat_stone("RoofBlue", (0.12, 0.24, 0.38, 1.0), (0.20, 0.36, 0.54, 1.0), 0.45, 0.72, 0.20, 12.0),
        "bio_glass": bt.mat_glow("BioGlass", (0.18, 0.85, 0.95), 0.75),
        "sail_cloth": bt.mat_flat("SailCloth", (0.86, 0.82, 0.72, 1.0), 0.10, 0.72, 0.05),
    }


def add_wheat_strip(parent, x, y, rows, P):
    bt.add_mesh(bt.bm_box(0.70, 0.54, 0.08), f"Soil_{int(x*10)}_{int(y*10)}", P["soil_dark"], parent,
                loc=(x, y, 0.10), bevel_w=0.008)
    for r in range(rows):
        ry = y - 0.18 + r * (0.36 / max(1, rows - 1))
        bt.add_mesh(bt.bm_box(0.60, 0.09, 0.14, taper=0.88), f"Crop_{int(x*10)}_{int(y*10)}_{r}",
                    P["wheat_gold"], parent, loc=(x, ry, 0.19), bevel_w=0.006)


# ======================== 1500 FANTASY FARMS (Lv 1..5) ========================

def build_farm_fantasy(lv, P, EX):
    root = bt.make_empty(f"FarmFantasy_Lv{lv}")
    off = math.pi / 8.0
    m = {**P, **EX}

    # Base terrace scaled gently with level
    base_r = 1.04 + (lv - 1) * 0.09
    bt.add_mesh(bt.bm_frustum(8, base_r, base_r * 0.94, 0.0, 0.11, off), "BaseStone", m["fn_stone"], root, bevel_w=0.014)
    if lv >= 4:
        bt.add_mesh(bt.bm_ring_z(base_r * 0.93, base_r * 0.85, 0.08, 0.13, 8, off), "GoldBaseTrim", m["fn_gold"], root, bevel_w=0.005)

    # Wheat plots grow by level
    add_wheat_strip(root, -0.34, -0.40, 3, m)
    if lv >= 2:
        add_wheat_strip(root, 0.38, -0.38, 3, m)

    # Cottage / Granary hall
    cw = 0.64 + lv * 0.05
    ch = 0.44 + lv * 0.06
    bt.add_mesh(bt.bm_box(cw, 0.56, ch, taper=0.95), "MainHall", m["fn_stone_hi"] if lv >= 2 else m["fn_wood"], root,
                loc=(-0.18 if lv >= 3 else 0.0, 0.24, ch * 0.5 + 0.10), bevel_w=0.012)
    roof_mat = m["fn_gold"] if lv == 5 else (m["roof_blue"] if lv >= 4 else m["fn_crimson"])
    bt.add_mesh(bt.bm_frustum(4, cw * 0.78, 0.10, ch + 0.08, ch + 0.44, math.pi / 4.0), "HallRoof", roof_mat, root,
                loc=(-0.18 if lv >= 3 else 0.0, 0.24, 0.0), bevel_w=0.010)
    # Warm lantern window
    bt.add_mesh(bt.bm_box(0.14, 0.10, 0.16), "WinGlow", m["glow_gold"], root,
                loc=(-0.18 if lv >= 3 else 0.0, 0.24 - 0.28, 0.28), bevel_w=0.003)

    if lv >= 2:
        # Stone silo
        silo_h = 0.66 + (lv - 2) * 0.16
        bt.add_mesh(bt.bm_frustum(10, 0.26, 0.24, 0.10, silo_h), "SiloBody", m["fn_stone"], root,
                    loc=(0.44, 0.30, 0.0), bevel_w=0.010)
        bt.add_mesh(bt.bm_frustum(10, 0.29, 0.04, silo_h - 0.02, silo_h + 0.28), "SiloCap", roof_mat, root,
                    loc=(0.44, 0.30, 0.0), bevel_w=0.008)

    if lv >= 3:
        # Iconic Windmill Tower with 4 Sails
        mill_h = 1.05 + (lv - 3) * 0.14
        bt.add_mesh(bt.bm_frustum(8, 0.36, 0.25, 0.10, mill_h), "MillTower", m["fn_stone_hi"], root,
                    loc=(0.12, -0.02, 0.0), bevel_w=0.012)
        bt.add_mesh(bt.bm_frustum(8, 0.30, 0.04, mill_h - 0.02, mill_h + 0.32), "MillCap", roof_mat, root,
                    loc=(0.12, -0.02, 0.0), bevel_w=0.010)
        hub_x, hub_y, hub_z = 0.12 + 0.24, -0.02 - 0.14, mill_h - 0.18
        bt.add_mesh(bt.bm_box(0.16, 0.10, 0.10), "MillAxle", m["fn_wood"], root, loc=(hub_x, hub_y, hub_z), bevel_w=0.005)
        for k in range(4):
            a = k * math.pi / 2.0 + 0.35
            bt.add_mesh(bt.bm_box(0.05, 0.14, 0.52), f"SailArm_{k}", m["sail_cloth"], root,
                        loc=(hub_x + 0.05, hub_y - 0.04 + math.sin(a) * 0.24, hub_z + math.cos(a) * 0.24),
                        rot=(a, 0.0, -0.78), bevel_w=0.003)

    if lv >= 4:
        # Twin auxiliary storehouse
        bt.add_mesh(bt.bm_box(0.42, 0.36, 0.48), "Annex", m["fn_stone"], root, loc=(-0.56, 0.24, 0.34), bevel_w=0.010)
        bt.add_mesh(bt.bm_frustum(4, 0.32, 0.05, 0.56, 0.84, math.pi / 4.0), "AnnexRoof", roof_mat, root, loc=(-0.56, 0.24, 0.0), bevel_w=0.008)

    if lv == 5:
        # Royal Golden Harvest Spire + radiant mana orb
        bt.add_mesh(bt.bm_frustum(8, 0.16, 0.08, 1.48, 1.72), "RoyalSpire", m["fn_gold"], root, loc=(0.12, -0.02, 0.0), bevel_w=0.006)
        bt.add_mesh(bt.bm_crystal(0.11, 0.11, 0.05, 0.24, 6), "RoyalGem", m["glow_gold"], root, loc=(0.12, -0.02, 1.82), bevel_w=0.003)
        bt.add_point_light("L_Gold", root, (0.2, -0.2, 1.9), (1.0, 0.72, 0.15), energy=50.0, radius=0.35)
    else:
        bt.add_point_light("L_Warm", root, (0.3, -0.4, 0.9), (1.0, 0.65, 0.25), energy=22.0, radius=0.25)

    return root


# ======================== 2026 MILITARY FARMS (Lv 1..5) ========================

def build_farm_military(lv, P, EX):
    root = bt.make_empty(f"FarmMilitary_Lv{lv}")
    off = math.pi / 8.0
    m = {**P, **EX}

    base_r = 1.06 + (lv - 1) * 0.09
    bt.add_mesh(bt.bm_frustum(8, base_r, base_r * 0.95, 0.0, 0.12, off), "ConcPad", m["ml_concrete"], root, bevel_w=0.014)
    if lv >= 4:
        bt.add_mesh(bt.bm_ring_z(base_r * 0.94, base_r * 0.88, 0.10, 0.14, 8, off), "HazTrim",
                    m["fn_gold"] if lv == 5 else m["ml_yellow"], root, bevel_w=0.004)

    # Supply crate bay / generator block
    body_mat = m["ml_olive"] if lv < 4 else m["ml_steel"]
    trim_mat = m["fn_gold"] if lv == 5 else m["ml_yellow"]
    bt.add_mesh(bt.bm_box(0.68, 0.56, 0.42 + lv * 0.05), "MainDepot", body_mat, root,
                loc=(-0.22, 0.20, 0.30 + lv * 0.025), bevel_w=0.012)
    bt.add_mesh(bt.bm_box(0.58, 0.46, 0.08), "DepotRoof", m["ml_dark"], root,
                loc=(-0.22, 0.20, 0.54 + lv * 0.05), bevel_w=0.008)

    # Tilted solar / battery rack
    bt.add_mesh(bt.bm_box(0.58, 0.44, 0.05), "SolarRack", m["sf_dark"], root,
                loc=(-0.30, -0.34, 0.26), rot=(0.45, 0.0, 0.0), bevel_w=0.005)
    bt.add_mesh(bt.bm_box(0.52, 0.38, 0.04), "SolarGrid", m["glow_cyan"] if lv >= 4 else m["roof_blue"], root,
                loc=(-0.30, -0.34, 0.28), rot=(0.45, 0.0, 0.0), bevel_w=0.002)

    if lv >= 2:
        # Pressurized cylindrical supply tank(s)
        t_h = 0.62 + (lv - 2) * 0.12
        for idx, sy in enumerate((0.28, -0.18)[:(1 if lv == 2 else 2)]):
            bt.add_mesh(bt.bm_frustum(14, 0.22, 0.22, 0.12, t_h), f"Tank_{idx}", m["ml_tan"] if lv < 5 else m["fn_gold"], root,
                        loc=(0.42, sy, 0.0), bevel_w=0.010)
            bt.add_mesh(bt.bm_frustum(14, 0.23, 0.23, t_h * 0.55, t_h * 0.68), f"TankBand_{idx}", trim_mat, root,
                        loc=(0.42, sy, 0.0), bevel_w=0.003)

    if lv >= 3:
        # Smokestack / Turbine Tower
        st_h = 1.05 + (lv - 3) * 0.16
        bt.add_mesh(bt.bm_frustum(10, 0.20, 0.14, 0.45, st_h), "Stack", m["ml_dark"], root,
                    loc=(-0.28, 0.30, 0.0), bevel_w=0.008)
        bt.add_mesh(bt.bm_ring_z(0.17, 0.10, st_h - 0.04, st_h + 0.05, 10), "StackGlow", m["glow_orange"], root,
                    loc=(-0.28, 0.30, 0.0), bevel_w=0.002)

    if lv >= 4:
        # Radar dish + armored vault hub
        bt.add_mesh(bt.bm_frustum(12, 0.34, 0.26, 0.56, 0.92), "VaultDome", m["ml_steel"], root, loc=(0.05, 0.04, 0.0), bevel_w=0.012)
        bt.add_mesh(bt.bm_ring_z(0.28, 0.22, 0.88, 0.96, 12), "VaultGlow", m["glow_gold"] if lv == 5 else m["glow_orange"], root,
                    loc=(0.05, 0.04, 0.0), bevel_w=0.004)

    if lv == 5:
        # Apex Strategic Gold Reactor Core
        bt.add_mesh(bt.bm_frustum(8, 0.22, 0.14, 0.95, 1.48), "GoldVaultCore", m["fn_gold"], root, loc=(0.05, 0.04, 0.0), bevel_w=0.008)
        bt.add_mesh(bt.bm_sphere(0.14, 2), "ApexBeacon", m["glow_gold"], root, loc=(0.05, 0.04, 1.56), bevel_w=0.0)
        bt.add_point_light("L_Gold", root, (0.2, -0.2, 1.65), (1.0, 0.68, 0.10), energy=52.0, radius=0.35)
    else:
        bt.add_point_light("L_Amber", root, (0.3, -0.3, 0.9), (1.0, 0.55, 0.18), energy=24.0, radius=0.25)

    return root


# ======================== 2077 SCI-FI FARMS (Lv 1..5) ========================

def build_farm_scifi(lv, P, EX):
    root = bt.make_empty(f"FarmSciFi_Lv{lv}")
    off = math.pi / 8.0
    m = {**P, **EX}

    base_r = 1.06 + (lv - 1) * 0.09
    bt.add_mesh(bt.bm_frustum(8, base_r, base_r * 0.94, 0.0, 0.12, off), "BaseHex", m["sf_gun"], root, bevel_w=0.014)
    ring_glow = m["glow_gold"] if lv == 5 else m["glow_cyan"]
    bt.add_mesh(bt.bm_ring_z(base_r * 0.93, base_r * 0.85, 0.10, 0.15, 8, off), "BaseRingGlow", ring_glow, root, bevel_w=0.004)

    # Central Bio-Dome scaled & layered by level
    dome_r = 0.42 + lv * 0.05
    hull_mat = m["fn_gold"] if lv == 5 else (m["sf_light"] if lv >= 3 else m["sf_mid"])
    bt.add_mesh(bt.bm_frustum(12, dome_r * 1.12, dome_r * 1.02, 0.12, 0.28), "DomeCollar", hull_mat, root, bevel_w=0.010)
    bt.add_mesh(bt.bm_sphere(dome_r, 2), "BioDome", m["bio_glass"], root, loc=(0.0, 0.0, 0.26), bevel_w=0.0)
    bt.add_mesh(bt.bm_sphere(dome_r * 0.46, 2), "BioCore", m["glow_green"] if lv < 4 else (m["glow_gold"] if lv == 5 else m["glow_cyan"]), root,
                loc=(0.0, 0.0, 0.34), bevel_w=0.0)

    if lv >= 2:
        # Flanking hydro pods
        pod_angles = [-0.6, 2.5] if lv == 2 else [0.0, 2.1, 4.2]
        for idx, a in enumerate(pod_angles):
            px, py = math.cos(a) * 0.62, math.sin(a) * 0.62
            bt.add_mesh(bt.bm_frustum(8, 0.22, 0.18, 0.12, 0.34), f"Pod_{idx}", m["sf_dark"], root, loc=(px, py, 0.0), bevel_w=0.008)
            bt.add_mesh(bt.bm_sphere(0.16, 2), f"PodGlow_{idx}", m["glow_cyan"], root, loc=(px, py, 0.34), bevel_w=0.0)

    if lv >= 3:
        # Floating Energy Extractor Torus + vertical spire
        spire_h = 0.98 + (lv - 3) * 0.24
        bt.add_mesh(bt.bm_frustum(8, 0.18, 0.10, 0.54, spire_h), "SciSpire", hull_mat, root, loc=(0.0, 0.0, 0.0), bevel_w=0.008)
        bt.add_mesh(bt.bm_ring_z(0.56, 0.46, 0.72, 0.80, 24), "Torus1", ring_glow, root, loc=(0.0, 0.0, 0.0), bevel_w=0.004)

    if lv >= 4:
        # 4 diagonal quantum pylons
        for k in range(4):
            a = k * math.pi / 2.0 + math.pi / 4.0
            px, py = math.cos(a) * 0.82, math.sin(a) * 0.82
            bt.add_mesh(bt.bm_box(0.14, 0.14, 0.72, taper=0.72), f"Pylon_{k}", m["sf_dark"], root,
                        loc=(px, py, 0.44), rot=(0, -0.25, a), bevel_w=0.006)
            bt.add_mesh(bt.bm_sphere(0.08, 2), f"PylonTip_{k}", ring_glow, root, loc=(px * 0.86, py * 0.86, 0.82), bevel_w=0.0)

    if lv == 5:
        # Double counter-tilted golden orbital collector rings + apex star core
        bt.add_mesh(bt.bm_ring_z(0.74, 0.64, 0.96, 1.04, 24), "ApexRingA", m["fn_gold"], root, rot=(0.24, -0.18, 0.0), bevel_w=0.004)
        bt.add_mesh(bt.bm_ring_z(0.54, 0.46, 1.18, 1.25, 24), "ApexRingB", m["glow_gold"], root, rot=(-0.22, 0.20, 0.0), bevel_w=0.003)
        bt.add_mesh(bt.bm_crystal(0.14, 0.14, 0.06, 0.34, 6), "ApexCrystal", m["glow_gold"], root, loc=(0.0, 0.0, 1.54), bevel_w=0.003)
        bt.add_point_light("L_GoldSci", root, (0.0, 0.0, 1.55), (1.0, 0.78, 0.20), energy=58.0, radius=0.40)
    else:
        bt.add_point_light("L_CyanSci", root, (0.0, 0.0, 0.95), (0.10, 0.84, 1.0), energy=36.0, radius=0.30)

    return root


def main():
    os.makedirs(OUT_RAW_DIR, exist_ok=True)
    P = bt.setup_scene_once()
    EX = extra_mats()

    scene = bpy.context.scene
    cam = scene.camera
    cam.data.ortho_scale = 3.80
    target = Vector((0.0, 0.0, 0.72))
    d_xy = 5.0
    d_z = math.sqrt(2.0) * d_xy * math.tan(math.asin(0.48))
    cam.location = Vector((d_xy, -d_xy, target.z + d_z))
    cam.rotation_euler = (target - cam.location).to_track_quat("-Z", "Y").to_euler()
    scene.render.resolution_x = 320
    scene.render.resolution_y = 320

    for theme, builder in [
        ("fantasy", build_farm_fantasy),
        ("military", build_farm_military),
        ("scifi", build_farm_scifi),
    ]:
        for lv in range(1, 6):
            root = builder(lv, P, EX)
            out_png = os.path.join(OUT_RAW_DIR, f"farm_{theme}_lv{lv}.png")
            scene.render.filepath = out_png
            bpy.ops.render.render(write_still=True)
            bt.remove_hierarchy(root)
            print(f"DONE_FARM {theme} lv{lv}", flush=True)


if __name__ == "__main__":
    main()

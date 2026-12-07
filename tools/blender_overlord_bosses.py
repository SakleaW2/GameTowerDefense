"""
Render & pack the 3 colossal Epoch Mega-Boss units (`UnitKind::Overlord`):
  - scifi_overlord    (2077: Омега-Дредноут — towering twin-cannon obsidian+cyan hover-titan)
  - fantasy_overlord  (1500: Дракон-Колосс — colossal armored Abyssal Gold+Crimson Elder Wyvern)
  - military_overlord (2026: Титан «Апокалипсис» — super-heavy twin-turret mammoth apocalypse tank)

Outputs directly to:
  z:/Game/assets/iso/unit_{scifi,fantasy,military}_overlord.png (352x176 2x1 strip, matching UNIT_ANCHOR_Y=0.72)
  <artifact_dir>/overlord_3_bosses.png
"""

import math
import os
import sys

TOOLS_DIR = os.path.dirname(os.path.abspath(__file__))
if TOOLS_DIR not in sys.path:
    sys.path.insert(0, TOOLS_DIR)

import bpy
from mathutils import Vector
import blender_all_towers as tw
import blender_all_units as un

FRAMES_DIR = os.path.join(un.FRAMES_DIR, "overlords")
ISO_DIR = r"z:\Game\assets\iso"
ARTIFACT_DIR = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee"
)


def enhance_boss_palette(pal):
    pal["obsidian"] = tw.mat_metal("OL_Obsidian", (0.030, 0.036, 0.058, 1.0), 0.94, 0.14, 0.24, 0.018, 0.44)
    pal["gold"] = tw.mat_metal("OL_Gold", (0.94, 0.68, 0.14, 1.0), 0.96, 0.12, 0.22, 0.014, 0.36)
    pal["crimson"] = tw.mat_metal("OL_Crimson", (0.48, 0.04, 0.05, 1.0), 0.72, 0.20, 0.34, 0.02, 0.32)
    return pal


def build_scifi_overlord(pal):
    """2077 Cyber-Overlord Omega Mech-Titan with twin quad-barrels, Reactor Wings & Gold Halo."""
    root = tw.make_empty("SciFi_Overlord")
    # Heavy articulated striding dreadnought legs
    for idx, (sy, fx, pitch) in enumerate([(-0.34, 0.22, -0.18), (0.34, -0.22, 0.20)]):
        un.add_box(f"OFoot_{idx}", pal["obsidian"], root, (0.44, 0.28, 0.16), loc=(fx + 0.05, sy, 0.08))
        un.add_box(f"OShin_{idx}", pal["sf_mid"], root, (0.26, 0.24, 0.46), loc=(fx * 0.75, sy, 0.38), rot=(0, pitch, 0))
        un.add_box(f"OKnee_{idx}", pal["gold"], root, (0.28, 0.26, 0.14), loc=(fx * 0.60, sy, 0.56))
        un.add_box(f"OThigh_{idx}", pal["sf_dark"], root, (0.28, 0.24, 0.40), loc=(fx * 0.30, sy, 0.78))

    # Massive obsidian & gold chest reactor chassis
    un.add_box("Pelvis", pal["obsidian"], root, (0.52, 0.68, 0.24), loc=(0.0, 0.0, 0.92))
    un.add_box("Torso", pal["obsidian"], root, (0.88, 0.92, 0.72), loc=(0.02, 0.0, 1.32), taper=0.86)
    un.add_box("ChestGold", pal["gold"], root, (0.64, 0.78, 0.18), loc=(0.14, 0.0, 1.56))
    un.add_cyl_x("CoreReactor", pal["glow_magenta"], root, 0.24, 0.24, 0.36, 0.50, loc=(0.0, 0.0, 1.28))
    un.add_cyl_x("CoreRing", pal["gold"], root, 0.28, 0.28, 0.34, 0.48, loc=(0.0, 0.0, 1.28))

    # Swept armored wing fins + shoulder plasma pods + head crown
    un.add_box("Head", pal["sf_dark"], root, (0.38, 0.36, 0.28), loc=(0.14, 0.0, 1.80))
    un.add_box("Visor", pal["glow_cyan"], root, (0.14, 0.30, 0.10), loc=(0.30, 0.0, 1.80))
    tw.add_mesh(tw.bm_ring_z(0.56, 0.48, 1.86, 1.92, 24), "OmegaHalo", pal["glow_cyan"], root, rot=(0.24, -0.18, 0.0))

    for sy in (-1.0, 1.0):
        # Giant heavy shoulder bastions + twin barrels per arm!
        un.add_box(f"Pauldron_{sy}", pal["obsidian"], root, (0.58, 0.38, 0.44), loc=(0.0, sy * 0.68, 1.52))
        un.add_box(f"PaulGold_{sy}", pal["gold"], root, (0.52, 0.40, 0.10), loc=(0.0, sy * 0.68, 1.72))
        for bz in (1.16, 1.30):
            un.add_cyl_x(f"Cannon_{sy}_{bz}", pal["sf_chrome"] if "sf_chrome" in pal else pal["sf_light"], root, 0.075, 0.065, 0.12, 1.05, loc=(0.0, sy * 0.72, bz))
            un.add_cyl_x(f"GlowTip_{sy}_{bz}", pal["glow_cyan"], root, 0.06, 0.06, 1.02, 1.08, loc=(0.0, sy * 0.72, bz))
        # Swept back energy wing fins
        un.add_box(f"BackWing_{sy}", pal["sf_dark"], root, (0.56, 0.08, 0.78), loc=(-0.44, sy * 0.36, 1.62), rot=(sy * 0.35, -0.35, sy * -0.25))
        un.add_box(f"WingTrim_{sy}", pal["glow_magenta"], root, (0.48, 0.05, 0.10), loc=(-0.48, sy * 0.42, 1.92), rot=(sy * 0.35, -0.35, sy * -0.25))

    tw.add_point_light("Light", root, (0.85, 0.0, 1.45), (0.30, 0.90, 1.0), energy=28.0, radius=0.50)
    return root


def build_fantasy_overlord(pal):
    """1500 Abyssal Dragon-Colossus with Armored Gold Chestplate, Four Horns & Magma Crown."""
    root = tw.make_empty("Fantasy_Overlord")
    for sx in (-0.34, 0.34):
        for sy in (-0.42, 0.42):
            un.add_box(f"Leg_{sx}_{sy}", pal["obsidian"], root, (0.28, 0.26, 0.48), loc=(sx, sy, 0.24))
            un.add_box(f"KneeGold_{sx}_{sy}", pal["gold"], root, (0.30, 0.28, 0.10), loc=(sx + 0.04, sy, 0.36))
    un.add_box("Body", pal["crimson"], root, (1.24, 0.80, 0.64), loc=(-0.08, 0.0, 0.68), taper=0.86, bev=0.025)
    un.add_box("ArmorPlate", pal["gold"], root, (1.02, 0.84, 0.24), loc=(0.0, 0.0, 0.86), taper=0.88)
    for i, dx in enumerate([-0.46, -0.18, 0.10, 0.32]):
        un.add_cyl_z(f"Spike_{i}", pal["glow_fire"], root, 0.09, 0.01, 0.94, 1.32, n=4, loc=(dx, 0.0, 0.0))
    un.add_box("Tail", pal["obsidian"], root, (1.04, 0.28, 0.26), loc=(-0.98, 0.0, 0.52), rot=(0, 0.32, 0), taper=0.38)
    un.add_box("Neck", pal["crimson"], root, (0.44, 0.36, 0.66), loc=(0.52, 0.0, 1.14), rot=(0, 0.44, 0))
    un.add_box("Head", pal["obsidian"], root, (0.68, 0.44, 0.36), loc=(0.86, 0.0, 1.42), rot=(0, 0.16, 0), taper=0.62)
    un.add_box("MagmaMaw", pal["glow_fire"], root, (0.22, 0.26, 0.12), loc=(1.12, 0.0, 1.35))
    un.add_box("CrownGold", pal["gold"], root, (0.34, 0.46, 0.12), loc=(0.82, 0.0, 1.60))
    for sy, rz in [(-0.18, -0.35), (0.18, 0.35)]:
        un.add_cyl_z(f"HornBig_{sy}", pal["gold"], root, 0.09, 0.015, 0.0, 0.64, loc=(0.64, sy, 1.56), rot=(rz, -0.72, 0))
    for sy_s in (-1.0, 1.0):
        un.add_box(f"WingMem_{sy_s}", pal["fn_wing"], root, (1.18, 1.24, 0.06), loc=(-0.22, sy_s * 0.78, 1.26), rot=(sy_s * 0.56, -0.06, sy_s * -0.22), taper=0.72)
        un.add_box(f"WingFrame_{sy_s}", pal["gold"], root, (0.16, 1.26, 0.12), loc=(0.20, sy_s * 0.78, 1.28), rot=(sy_s * 0.56, -0.06, sy_s * -0.22))
    tw.add_point_light("Light", root, (1.15, 0.0, 1.45), (1.0, 0.32, 0.05), energy=26.0, radius=0.50)
    return root


def build_military_overlord(pal):
    """2026 Apocalypse Super-Heavy Twin-Cannon Mammoth Dreadnought Tank with Rocket Pod."""
    root = tw.make_empty("Military_Overlord")
    for sy in (-0.64, 0.64):
        un.add_tread_track(f"MainTread_{sy}", pal["ml_dark"], pal["ml_steel"], root, length=1.82, y_pos=sy, h=0.38, w=0.34)
        un.add_box(f"Skirt_{sy}", pal["obsidian"], root, (1.68, 0.16, 0.30), loc=(0.0, sy * 1.18, 0.38))
        un.add_box(f"Trim_{sy}", pal["ml_yellow"], root, (1.20, 0.18, 0.06), loc=(0.0, sy * 1.19, 0.46))

    un.add_box("Hull", pal["ml_olive"], root, (1.68, 1.04, 0.40), loc=(0.0, 0.0, 0.52), taper=0.90)
    un.add_box("Glacis", pal["obsidian"], root, (0.56, 0.96, 0.28), loc=(0.64, 0.0, 0.46), rot=(0, 0.28, 0))
    un.add_box("Turret", pal["obsidian"], root, (1.04, 0.96, 0.48), loc=(-0.06, 0.0, 0.94), taper=0.84)
    un.add_box("TurretBrass", pal["gold"], root, (0.86, 0.98, 0.08), loc=(-0.06, 0.0, 1.16))
    # Twin mammoth artillery cannons!
    for sy in (-0.22, 0.22):
        un.add_cyl_x(f"MainGun_{sy}", pal["ml_steel"], root, 0.115, 0.082, 0.26, 1.48, loc=(0.0, sy, 0.96))
        un.add_box(f"Brake_{sy}", pal["obsidian"], root, (0.24, 0.18, 0.14), loc=(1.50, sy, 0.96))
        un.add_cyl_x(f"MuzzleGlow_{sy}", pal["glow_fire"], root, 0.065, 0.065, 1.48, 1.56, loc=(0.0, sy, 0.96))

    # Top MLRS rocket pod + glowing target radar
    un.add_box("RocketPod", pal["ml_olive_hi"], root, (0.52, 0.48, 0.28), loc=(-0.18, -0.34, 1.34), rot=(0, -0.22, 0))
    for dy in (-0.12, 0.0, 0.12):
        un.add_cyl_x(f"MslTip_{dy}", pal["ml_red"], root, 0.045, 0.015, 0.06, 0.24, loc=(0.02, -0.34 + dy, 1.38))
    un.add_cyl_z("RadarDome", pal["glow_cyan"], root, 0.16, 0.12, 1.20, 1.38, loc=(-0.14, 0.28, 0.0))

    tw.add_point_light("Light", root, (1.0, 0.0, 1.25), (1.0, 0.45, 0.12), energy=22.0, radius=0.45)
    return root


BUILDERS = {
    "scifi": build_scifi_overlord,
    "fantasy": build_fantasy_overlord,
    "military": build_military_overlord,
}


def main():
    os.makedirs(FRAMES_DIR, exist_ok=True)
    os.makedirs(ISO_DIR, exist_ok=True)
    pal = enhance_boss_palette(un.setup_unit_scene())
    bpy.context.scene.camera.data.ortho_scale = 3.85

    for theme, fn in BUILDERS.items():
        root = fn(pal)
        bpy.context.scene.render.filepath = os.path.join(FRAMES_DIR, f"{theme}_overlord_f.png")
        bpy.ops.render.render(write_still=True)
        root.rotation_euler = (0.0, 0.0, math.pi)
        bpy.context.scene.render.filepath = os.path.join(FRAMES_DIR, f"{theme}_overlord_b.png")
        bpy.ops.render.render(write_still=True)
        tw.remove_hierarchy(root)
        print(f"DONE_OVERLORD {theme}", flush=True)


if __name__ == "__main__":
    main()

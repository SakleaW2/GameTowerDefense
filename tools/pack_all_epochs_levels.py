"""
Pack ALL 48 Fantasy (1500) + Military (2026) Lv.2..Lv.5 tower sheets (8x4 1408x704) + icons (176x176)
AND the 3 Overlord Mega-Boss units (352x176 [Front +X | Back -X]).

Produces contact sheets in <artifact_dir>:
  - fantasy_1500_all_levels_6x5.png
  - military_2026_all_levels_6x5.png
  - overlord_3_bosses.png
"""

import os
import sys
from PIL import Image, ImageDraw

TOOLS_DIR = os.path.dirname(os.path.abspath(__file__))
if TOOLS_DIR not in sys.path:
    sys.path.insert(0, TOOLS_DIR)

import pack_scifi_levels as psl
import pack_all_unit_sprites as pus

ARTIFACT_DIR = psl.ARTIFACT_DIR
LV_FRAMES_ROOT = os.path.join(ARTIFACT_DIR, "scratch", "tower_frames_epochs_lv")
OL_FRAMES_DIR = os.path.join(ARTIFACT_DIR, "scratch", "unit_frames", "overlords")
ISO_DIR = r"z:\Game\assets\iso"

KINDS = ["rapid", "slow", "splash", "tesla", "sniper", "venom"]
LEVELS = [2, 3, 4, 5]


def pack_epoch_towers(theme: str):
    for kind in KINDS:
        for lv in LEVELS:
            folder = os.path.join(LV_FRAMES_ROOT, f"{theme}_{kind}_lv{lv}")
            if not os.path.isdir(folder):
                raise FileNotFoundError(f"Missing folder: {folder}")
            sheet = Image.new("RGBA", (psl.CELL * psl.COLS, psl.CELL * psl.ROWS), (0, 0, 0, 0))
            icon = None
            for k in range(32):
                fpath = os.path.join(folder, f"frame_{k:02d}.png")
                cell = psl.pack_cell(fpath)
                if k == 0:
                    icon = cell
                col = k % psl.COLS
                row = k // psl.COLS
                sheet.paste(cell, (col * psl.CELL, row * psl.CELL))
            sheet.save(os.path.join(ISO_DIR, f"tower_{theme}_{kind}_lv{lv}_sheet.png"), optimize=True)
            icon.save(os.path.join(ISO_DIR, f"tower_{theme}_{kind}_lv{lv}.png"), optimize=True)
            print(f"PACKED {theme}_{kind}_lv{lv}", flush=True)

    pad = 12
    header_h = 22
    grid = Image.new("RGBA", ((psl.CELL + pad) * 5 + pad, (psl.CELL + header_h + pad) * 6 + pad), (10, 18, 30, 255))
    draw = ImageDraw.Draw(grid)
    for row, kind in enumerate(KINDS):
        for col, lv in enumerate([1, 2, 3, 4, 5]):
            ic_path = os.path.join(
                ISO_DIR,
                f"tower_{theme}_{kind}.png" if lv == 1 else f"tower_{theme}_{kind}_lv{lv}.png",
            )
            ic = Image.open(ic_path).convert("RGBA")
            x = pad + col * (psl.CELL + pad)
            y = pad + row * (psl.CELL + header_h + pad)
            grid.alpha_composite(ic, (x, y + header_h))
            draw.text((x + 4, y + 4), f"{theme} {kind} Lv.{lv}", fill=(255, 224, 150, 255))
    epoch_num = "1500" if theme == "fantasy" else "2026"
    out_c = os.path.join(ARTIFACT_DIR, f"{theme}_{epoch_num}_all_levels_6x5.png")
    grid.save(out_c)
    print(f"SAVED_CONTACT {out_c}", flush=True)


def pack_overlords():
    strip = Image.new("RGBA", (176 * 2 * 3 + 48, 220), (12, 20, 34, 255))
    draw = ImageDraw.Draw(strip)
    for idx, theme in enumerate(["fantasy", "military", "scifi"]):
        pf = os.path.join(OL_FRAMES_DIR, f"{theme}_overlord_f.png")
        pb = os.path.join(OL_FRAMES_DIR, f"{theme}_overlord_b.png")
        bf = psl.apply_selective_emissive_bloom(Image.open(pf).convert("RGBA"))
        bb = psl.apply_selective_emissive_bloom(Image.open(pb).convert("RGBA"))
        old_ortho = pus.ORTHO_SCALE
        pus.ORTHO_SCALE = 3.85
        cbox = pus.grounded_crop_box([bf, bb], pad_frac=0.045, anchor_y=pus.UNIT_ANCHOR_Y)
        pus.ORTHO_SCALE = old_ortho
        cf = pus.render_cell(bf, cbox, 176)
        cb = pus.render_cell(bb, cbox, 176)
        out = Image.new("RGBA", (352, 176), (0, 0, 0, 0))
        out.paste(cf, (0, 0))
        out.paste(cb, (176, 0))
        out_path = os.path.join(ISO_DIR, f"unit_{theme}_overlord.png")
        out.save(out_path, optimize=True)
        strip.alpha_composite(out, (12 + idx * 364, 30))
        draw.text((16 + idx * 364, 6), f"{theme}_overlord (Front | Back)", fill=(255, 210, 120, 255))
        print(f"PACKED unit_{theme}_overlord.png", flush=True)
    strip.save(os.path.join(ARTIFACT_DIR, "overlord_3_bosses.png"))


def main():
    args = sys.argv
    if "--overlords-only" in args:
        pack_overlords()
    elif "--towers-only" in args:
        pack_epoch_towers("fantasy")
        pack_epoch_towers("military")
    else:
        pack_overlords()
        pack_epoch_towers("fantasy")
        pack_epoch_towers("military")


if __name__ == "__main__":
    main()

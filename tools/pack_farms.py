"""
Pack 15 Blender 3D Farm sprites (3 epochs x 5 levels) into 3 horizontal 5x1 sheets (800x160)
plus one contact showcase image so we can inspect all 15 levels cleanly.
"""

import math
import os
import sys
from PIL import Image, ImageDraw

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pack_all_tower_sheets import finish_cell

RAW_DIR = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\farms_v2"
)
ISO_DIR = r"z:\Game\assets\iso"
SHOWCASE = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\blender_farms_all15.png"
)
THEMES = ["fantasy", "military", "scifi"]
SRC_RES = 320
ORTHO_SCALE = 3.80
TARGET_Z = 0.72
SLOPE = 0.48
CELL_SIZE = 160


def main():
    gmin_x, gmin_y, gmax_x, gmax_y = SRC_RES, SRC_RES, 0, 0
    raws = {}
    for t in THEMES:
        for lv in range(1, 6):
            im = Image.open(os.path.join(RAW_DIR, f"farm_{t}_lv{lv}.png")).convert("RGBA")
            raws[(t, lv)] = im
            bb = im.getbbox()
            if bb:
                gmin_x = min(gmin_x, bb[0])
                gmin_y = min(gmin_y, bb[1])
                gmax_x = max(gmax_x, bb[2])
                gmax_y = max(gmax_y, bb[3])

    pad = 10
    gmin_x = max(0, gmin_x - pad)
    gmin_y = max(0, gmin_y - pad)
    gmax_x = min(SRC_RES, gmax_x + pad)
    gmax_y = min(SRC_RES, gmax_y + pad)

    half_x = max(SRC_RES // 2 - gmin_x, gmax_x - SRC_RES // 2)
    side = min(SRC_RES, max(half_x * 2, gmax_y - gmin_y))
    x0 = max(0, min(SRC_RES - side, SRC_RES // 2 - side // 2))
    y0 = max(0, min(SRC_RES - side, (gmin_y + gmax_y) // 2 - side // 2))
    crop_box = (x0, y0, x0 + side, y0 + side)

    pitch = math.asin(SLOPE)
    anchor_y_src = SRC_RES * 0.5 + (TARGET_Z * math.cos(pitch) / ORTHO_SCALE) * SRC_RES
    anchor_y_frac = (anchor_y_src - y0) / float(side)
    world_span = ORTHO_SCALE * (side / float(SRC_RES))
    print(f"FARM_CROP=({x0},{y0},{side}x{side}) FARM_ANCHOR_Y={anchor_y_frac:.4f} FARM_SHEET_SCALE={world_span * 0.72:.4f}")

    os.makedirs(ISO_DIR, exist_ok=True)
    showcase = Image.new("RGBA", (5 * (CELL_SIZE + 8) + 8, 3 * (CELL_SIZE + 22) + 8), (12, 18, 28, 255))
    draw = ImageDraw.Draw(showcase)

    for r_idx, t in enumerate(THEMES):
        sheet = Image.new("RGBA", (CELL_SIZE * 5, CELL_SIZE), (0, 0, 0, 0))
        for lv in range(1, 6):
            fin = finish_cell(raws[(t, lv)], crop_box, CELL_SIZE)
            sheet.paste(fin, ((lv - 1) * CELL_SIZE, 0))
            sx = 8 + (lv - 1) * (CELL_SIZE + 8)
            sy = 8 + r_idx * (CELL_SIZE + 22)
            draw.rectangle([sx - 1, sy - 1, sx + CELL_SIZE, sy + CELL_SIZE + 16], fill=(18, 28, 42, 255), outline=(56, 94, 130, 255))
            showcase.alpha_composite(fin, (sx, sy))
            draw.text((sx + 6, sy + CELL_SIZE + 2), f"{t} · Lv {lv}", fill=(225, 240, 255, 255))
        out_sheet = os.path.join(ISO_DIR, f"farm_{t}_sheet.png")
        sheet.save(out_sheet, optimize=True)
        print(f"SAVED {out_sheet}")

    showcase.save(SHOWCASE)
    print(f"SHOWCASE {SHOWCASE}")


if __name__ == "__main__":
    main()

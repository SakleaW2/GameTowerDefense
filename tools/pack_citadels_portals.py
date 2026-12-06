"""
Post-process and pack the 3 AAA Blender Citadels (288x288) and 3 Enemy Spawn Portals (224x224)
with selective emissive bloom, micro-sharpen, exact ground-anchor measurement, and a 3x2 showcase.
"""

import math
import os
import sys
from PIL import Image, ImageDraw

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pack_all_tower_sheets import finish_cell

RAW_DIR = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\structures_v2"
)
ISO_DIR = r"z:\Game\assets\iso"
SHOWCASE = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\blender_citadels_portals.png"
)

THEMES = ["scifi", "fantasy", "military"]
SLOPE = 0.48


def pack_group(prefix: str, src_res: int, ortho_scale: float, target_z: float, out_size: int):
    gmin_x, gmin_y, gmax_x, gmax_y = src_res, src_res, 0, 0
    raws = {}
    for t in THEMES:
        im = Image.open(os.path.join(RAW_DIR, f"{prefix}_{t}.png")).convert("RGBA")
        raws[t] = im
        bb = im.getbbox()
        if bb:
            gmin_x = min(gmin_x, bb[0])
            gmin_y = min(gmin_y, bb[1])
            gmax_x = max(gmax_x, bb[2])
            gmax_y = max(gmax_y, bb[3])

    pad = 16
    gmin_x = max(0, gmin_x - pad)
    gmin_y = max(0, gmin_y - pad)
    gmax_x = min(src_res, gmax_x + pad)
    gmax_y = min(src_res, gmax_y + pad)

    half_x = max(src_res // 2 - gmin_x, gmax_x - src_res // 2)
    side = min(src_res, max(half_x * 2, gmax_y - gmin_y))
    x0 = max(0, min(src_res - side, src_res // 2 - side // 2))
    y0 = max(0, min(src_res - side, (gmin_y + gmax_y) // 2 - side // 2))
    crop_box = (x0, y0, x0 + side, y0 + side)

    pitch = math.asin(SLOPE)
    anchor_y_src = src_res * 0.5 + (target_z * math.cos(pitch) / ortho_scale) * src_res
    anchor_y_frac = (anchor_y_src - y0) / float(side)
    world_span = ortho_scale * (side / float(src_res))
    print(f"{prefix.upper()}_CROP=({x0},{y0},{side}x{side}) anchor_y_frac={anchor_y_frac:.4f} world_span={world_span:.3f}")

    outs = {}
    for t in THEMES:
        fin = finish_cell(raws[t], crop_box, out_size)
        out_path = os.path.join(ISO_DIR, f"{prefix}_{t}.png")
        fin.save(out_path, optimize=True)
        outs[t] = fin
    return outs


def main():
    cits = pack_group("citadel", 448, 4.95, 1.08, 288)
    ports = pack_group("portal", 384, 3.85, 0.78, 224)

    cell = 260
    pad = 14
    w = 3 * (cell + pad) + pad
    h = 2 * (cell + 24 + pad) + pad
    sheet = Image.new("RGBA", (w, h), (14, 20, 30, 255))
    draw = ImageDraw.Draw(sheet)

    for row, (label, imgs) in enumerate([("Citadel", cits), ("Enemy Portal", ports)]):
        for col, t in enumerate(THEMES):
            im = imgs[t].resize((cell, cell), Image.Resampling.LANCZOS)
            x = pad + col * (cell + pad)
            y = pad + row * (cell + 24 + pad)
            draw.rectangle([x - 2, y - 2, x + cell + 1, y + cell + 20],
                           fill=(20, 29, 43, 255), outline=(62, 92, 126, 255))
            sheet.alpha_composite(im, (x, y))
            draw.text((x + 8, y + cell + 3), f"{label} · {t}", fill=(228, 240, 252, 255))

    sheet.save(SHOWCASE)
    print(f"SHOWCASE_SAVED {SHOWCASE}")


if __name__ == "__main__":
    main()

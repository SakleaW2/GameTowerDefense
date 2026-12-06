"""
Post-process & pack ALL 24 Blender 3D directional unit renders [Front +X | Back -X]
AND the 6 epoch perimeter environment props (Sci-Fi + Military) into:
  1. z:/Game/assets/iso/unit_{theme}_{kind}.png   (352x176 crisp 2x1 RGBA strip, anchored at (0.5, 0.72))
  2. z:/Game/assets/iso/prop_{scifi,military}_{1,2,3}.png (192x192 crisp RGBA props)
  3. <artifact_dir>/blender_all_24_units.png       (visual showcase showing Front + Back poses)
"""

import math
import os
import sys
from PIL import Image, ImageDraw, ImageFilter

TOOLS_DIR = os.path.dirname(os.path.abspath(__file__))
if TOOLS_DIR not in sys.path:
    sys.path.insert(0, TOOLS_DIR)

import pack_all_tower_sheets as tw_pack

FRAMES_DIR = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\unit_frames"
)
ISO_DIR = r"z:\Game\assets\iso"
ARTIFACT_DIR = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee"
)
SHOWCASE = os.path.join(ARTIFACT_DIR, "blender_all_24_units.png")

THEMES = ["military", "scifi", "fantasy"]
KINDS = ["scout", "soldier", "swarm", "runner", "tank", "healer", "specter", "boss"]
CELL = 176
SRC_RES = 320
ORTHO_SCALE = 3.20
TARGET_Z = 0.62
SLOPE = 0.48
UNIT_ANCHOR_Y = 0.72


def world_origin_y_src() -> float:
    pitch = math.asin(SLOPE)
    return SRC_RES * 0.5 + (TARGET_Z * math.cos(pitch) / ORTHO_SCALE) * SRC_RES


def grounded_crop_box(images: list[Image.Image], pad_frac: float, anchor_y: float) -> tuple[int, int, int, int]:
    """Symmetric horizontal + exact world-origin Y anchor crop shared across poses."""
    anchor_y_src = world_origin_y_src()
    cx_src = SRC_RES * 0.5

    gmin_x, gmin_y, gmax_x, gmax_y = SRC_RES, SRC_RES, 0, 0
    for im in images:
        _, _, _, a = im.split()
        alpha_thresh = a.point(lambda v: 255 if v > 8 else 0)
        bb = alpha_thresh.getbbox()
        if bb:
            gmin_x = min(gmin_x, bb[0])
            gmin_y = min(gmin_y, bb[1])
            gmax_x = max(gmax_x, bb[2])
            gmax_y = max(gmax_y, bb[3])

    if gmax_x <= gmin_x:
        return (0, 0, SRC_RES, SRC_RES)

    half_x = max(cx_src - gmin_x, gmax_x - cx_src)
    up_span = max(8.0, anchor_y_src - gmin_y)
    dn_span = max(8.0, gmax_y - anchor_y_src)

    side_w = (half_x * 2.0) / max(0.25, 1.0 - 2.0 * pad_frac)
    side_up = up_span / max(0.20, anchor_y - pad_frac)
    side_dn = dn_span / max(0.12, 1.0 - anchor_y - pad_frac * 0.6)
    side = max(48, int(math.ceil(max(side_w, side_up, side_dn))))

    sx0 = int(round(cx_src - side * 0.5))
    sy0 = int(round(anchor_y_src - anchor_y * side))
    return (sx0, sy0, sx0 + side, sy0 + side)


def render_cell(bloomed: Image.Image, crop_box: tuple[int, int, int, int], out_size: int) -> Image.Image:
    sx0, sy0, sx1, sy1 = crop_box
    side = max(1, sx1 - sx0)
    canvas = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    canvas.paste(bloomed, (-sx0, -sy0))
    out = canvas.resize((out_size, out_size), Image.Resampling.LANCZOS)
    r, g, b, a = out.split()
    rgb_sharp = Image.merge("RGB", (r, g, b)).filter(
        ImageFilter.UnsharpMask(radius=0.8, percent=40, threshold=4)
    )
    sr, sg, sb = rgb_sharp.split()
    return Image.merge("RGBA", (sr, sg, sb, a))


def process_unit(theme: str, kind: str) -> tuple[Image.Image, Image.Image]:
    path_f = os.path.join(FRAMES_DIR, f"{theme}_{kind}_f.png")
    path_b = os.path.join(FRAMES_DIR, f"{theme}_{kind}_b.png")
    bf = tw_pack.apply_selective_bloom(Image.open(path_f).convert("RGBA"))
    bb = tw_pack.apply_selective_bloom(Image.open(path_b).convert("RGBA"))

    pad_frac = 0.045 if kind == "boss" else (0.10 if kind == "swarm" else 0.075)
    cbox = grounded_crop_box([bf, bb], pad_frac=pad_frac, anchor_y=UNIT_ANCHOR_Y)
    cf = render_cell(bf, cbox, CELL)
    cb = render_cell(bb, cbox, CELL)

    strip = Image.new("RGBA", (CELL * 2, CELL), (0, 0, 0, 0))
    strip.paste(cf, (0, 0))
    strip.paste(cb, (CELL, 0))
    strip.save(os.path.join(ISO_DIR, f"unit_{theme}_{kind}.png"), optimize=True)
    return cf, cb


def process_props():
    for theme in ("scifi", "military"):
        for idx in (1, 2, 3):
            src = os.path.join(FRAMES_DIR, f"prop_{theme}_{idx}.png")
            if not os.path.exists(src):
                continue
            im = tw_pack.apply_selective_bloom(Image.open(src).convert("RGBA"))
            cbox = grounded_crop_box([im], pad_frac=0.06, anchor_y=0.78)
            out = render_cell(im, cbox, 192)
            out_path = os.path.join(ISO_DIR, f"prop_{theme}_{idx}.png")
            out.save(out_path, optimize=True)
            print(f"PACKED prop_{theme}_{idx}.png", flush=True)


def main():
    os.makedirs(ISO_DIR, exist_ok=True)
    process_props()

    card_w, card_h = 236, 174
    pad_x, pad_y = 20, 52
    sheet_w = pad_x * 2 + card_w * 8
    sheet_h = pad_y + card_h * 3 + 22
    sheet = Image.new("RGBA", (sheet_w, sheet_h), (8, 17, 30, 255))
    draw = ImageDraw.Draw(sheet)

    draw.text(
        (24, 16),
        "BASTION CLASH  •  24 DIRECTIONAL 3D ENEMY UNITS [FRONT | BACK]  (ANCHOR Y=0.72)",
        fill=(230, 245, 255),
    )

    hotkeys = ["Q", "W", "E", "R", "A", "S", "D", "F"]
    for r_idx, theme in enumerate(THEMES):
        for c_idx, kind in enumerate(KINDS):
            cf, cb = process_unit(theme, kind)
            x = pad_x + c_idx * card_w
            y = pad_y + r_idx * card_h
            draw.rectangle([x + 3, y + 3, x + card_w - 4, y + card_h - 4], fill=(13, 27, 46, 255), outline=(42, 92, 146, 255))
            sf = cf.resize((104, 104), Image.Resampling.LANCZOS)
            sb = cb.resize((104, 104), Image.Resampling.LANCZOS)
            sheet.alpha_composite(sf, (x + 10, y + 18))
            sheet.alpha_composite(sb, (x + 120, y + 18))
            draw.text((x + 12, y + card_h - 28), f"[{hotkeys[c_idx]}] {theme}/{kind}", fill=(205, 224, 244))
            print(f"PACKED unit_{theme}_{kind}.png", flush=True)

    sheet.save(SHOWCASE)
    print(f"SAVED SHOWCASE: {SHOWCASE} ({os.path.getsize(SHOWCASE)} bytes)", flush=True)


if __name__ == "__main__":
    main()

"""
Pack all 24 upgraded Sci-Fi (2077) towers (6 kinds x Lv.2..Lv.5) from
Blender 320x320 frames into 8x4 1408x704 sprite sheets + 176x176 icons
matching exact Lv.1 ground anchor (crop x0=5..315, y0=0..310 -> 176x176)
with Clash-of-Clans visual polish & selective emissive bloom.

Also writes <artifact_dir>/scifi_2077_all_levels_6x5.png showing all 6 kinds
across Lv.1..Lv.5 side-by-side after final packing + bloom.
"""

import os
import sys
from PIL import Image, ImageChops, ImageFilter, ImageDraw

ARTIFACT_DIR = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee"
)
LV_FRAMES_ROOT = os.path.join(ARTIFACT_DIR, "scratch", "tower_frames_scifi_lv")
ISO_DIR = r"z:\Game\assets\iso"

KINDS = ["rapid", "slow", "splash", "tesla", "sniper", "venom"]
LEVELS = [2, 3, 4, 5]
CELL = 176
COLS = 8
ROWS = 4
# Exact square crop matching existing Lv.1 tower_scifi_* sheets (verified by correlation)
CROP_BOX = (5, 0, 315, 310)


def apply_selective_emissive_bloom(img: Image.Image) -> Image.Image:
    """Add soft emissive neon/gold bloom without darkening base metallic albedo."""
    r, g, b, a = img.split()
    hi_r = r.point(lambda p: max(0, p - 155) * 2)
    hi_g = g.point(lambda p: max(0, p - 155) * 2)
    hi_b = b.point(lambda p: max(0, p - 155) * 2)
    glow = Image.merge("RGBA", (hi_r, hi_g, hi_b, a)).filter(ImageFilter.GaussianBlur(radius=3.4))
    glow_soft = Image.merge(
        "RGBA",
        tuple(ch.point(lambda p: int(p * 0.65)) for ch in glow.split()[:3]) + (glow.getchannel("A"),),
    )
    out_rgb = ImageChops.add(img.convert("RGB"), glow_soft.convert("RGB"), scale=1.0)
    out = out_rgb.convert("RGBA")
    out.putalpha(ImageChops.lighter(a, glow.getchannel("A").point(lambda p: int(p * 0.48))))
    return out


def pack_cell(frame_path: str) -> Image.Image:
    im = Image.open(frame_path).convert("RGBA")
    cropped = im.crop(CROP_BOX)
    bloomed = apply_selective_emissive_bloom(cropped)
    return bloomed.resize((CELL, CELL), Image.LANCZOS)


def main():
    os.makedirs(ISO_DIR, exist_ok=True)
    for kind in KINDS:
        for lv in LEVELS:
            folder = os.path.join(LV_FRAMES_ROOT, f"scifi_{kind}_lv{lv}")
            if not os.path.isdir(folder):
                raise FileNotFoundError(f"Missing folder: {folder}")
            sheet = Image.new("RGBA", (CELL * COLS, CELL * ROWS), (0, 0, 0, 0))
            icon = None
            for k in range(32):
                fpath = os.path.join(folder, f"frame_{k:02d}.png")
                cell = pack_cell(fpath)
                if k == 0:
                    icon = cell
                col = k % COLS
                row = k // COLS
                sheet.paste(cell, (col * CELL, row * CELL))
            sheet_out = os.path.join(ISO_DIR, f"tower_scifi_{kind}_lv{lv}_sheet.png")
            icon_out = os.path.join(ISO_DIR, f"tower_scifi_{kind}_lv{lv}.png")
            sheet.save(sheet_out, optimize=True)
            icon.save(icon_out, optimize=True)
            print(f"PACKED scifi_{kind}_lv{lv}: sheet={os.path.getsize(sheet_out)//1024}KB icon={os.path.getsize(icon_out)//1024}KB", flush=True)

    # Save crisp 6x5 packed contact sheet for visual verification
    pad = 12
    header_h = 22
    grid = Image.new("RGBA", ((CELL + pad) * 5 + pad, (CELL + header_h + pad) * 6 + pad), (10, 18, 30, 255))
    draw = ImageDraw.Draw(grid)
    for row, kind in enumerate(KINDS):
        for col, lv in enumerate([1, 2, 3, 4, 5]):
            ic_path = os.path.join(
                ISO_DIR,
                f"tower_scifi_{kind}.png" if lv == 1 else f"tower_scifi_{kind}_lv{lv}.png",
            )
            ic = Image.open(ic_path).convert("RGBA")
            x = pad + col * (CELL + pad)
            y = pad + row * (CELL + header_h + pad)
            grid.alpha_composite(ic, (x, y + header_h))
            draw.text((x + 4, y + 4), f"{kind} Lv.{lv}", fill=(125, 224, 255, 255))
    out_contact = os.path.join(ARTIFACT_DIR, "scifi_2077_all_levels_6x5.png")
    grid.save(out_contact)
    print(f"SAVED_CONTACT_SHEET {out_contact}")


if __name__ == "__main__":
    main()

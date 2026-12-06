"""
Pack ALL 18 upgraded v2 Blender 32-angle renders into:
  1. z:/Game/assets/iso/tower_{theme}_{kind}_sheet.png  (8x4 grid, 176x176 cells = 1408x704)
  2. z:/Game/assets/iso/tower_{theme}_{kind}.png        (frame 0 crisp 176x176 HUD icon)
  3. <artifact_dir>/blender_all_18_towers.png           (6x3 visual contact sheet)

Features:
  - Alpha-preserving selective emissive bloom (only triggers on bright saturated glows:
    cyan/ice/orange/fire/magenta/green/lime — never muddies armor or stone!)
  - Subtle edge-crisp unsharp mask after LANCZOS downsampling from 320x320 -> 176x176
  - Global union bounding box across all 18x32 frames -> identical world scale & anchor_y_frac

CLI flags:
  --preview scifi_rapid,fantasy_splash,military_splash   Render a quick 3-up preview PNG
"""

import math
import os
import sys
from PIL import Image, ImageChops, ImageDraw, ImageFilter

FRAMES_ROOT = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\tower_frames_v2"
)
ISO_DIR = r"z:\Game\assets\iso"
ARTIFACT_DIR = (
    r"C:\Users\mayko\.gemini\antigravity\brain"
    r"\aff09011-7344-4265-834d-874ac3d9d5ee"
)
SHOWCASE = os.path.join(ARTIFACT_DIR, "blender_all_18_towers.png")
PREVIEW_OUT = os.path.join(ARTIFACT_DIR, "blender_v2_preview.png")

THEMES = ["scifi", "fantasy", "military"]
KINDS = ["rapid", "slow", "splash", "tesla", "sniper", "venom"]

CELL = 176
COLS, ROWS = 8, 4
SRC_RES = 320
ORTHO_SCALE = 4.15
TARGET_Z = 0.84
SLOPE = 0.48


def apply_selective_bloom(im: Image.Image) -> Image.Image:
    """Add soft AAA glow halo around bright saturated emissive elements using pure Pillow (fast C ops)."""
    r, g, b, a = im.split()
    mx = ImageChops.lighter(ImageChops.lighter(r, g), b)
    mn = ImageChops.darker(ImageChops.darker(r, g), b)
    sat = ImageChops.subtract(mx, mn)

    # Mask bright & saturated pixels only (cyan, ice, orange, fire, magenta, lime, gold)
    bright_mask = mx.point(lambda v: 0 if v < 168 else min(255, int((v - 168) * 3.6)))
    sat_mask = sat.point(lambda v: 0 if v < 40 else min(255, int((v - 40) * 4.5)))
    emissive_mask = ImageChops.multiply(ImageChops.multiply(bright_mask, sat_mask), a)

    # Extract emissive-only RGB image
    er = ImageChops.multiply(r, emissive_mask)
    eg = ImageChops.multiply(g, emissive_mask)
    eb = ImageChops.multiply(b, emissive_mask)
    glow_src = Image.merge("RGB", (er, eg, eb))

    # Two-scale bloom: tight crisp inner glow + soft outer atmospheric halo
    tight = glow_src.filter(ImageFilter.GaussianBlur(radius=3.2))
    wide = glow_src.filter(ImageFilter.GaussianBlur(radius=10.5))

    def blend_channel(c_orig, c_t, c_w):
        t_scaled = c_t.point(lambda v: min(255, int(v * 0.56)))
        w_scaled = c_w.point(lambda v: min(255, int(v * 0.36)))
        halo_c = ImageChops.add(t_scaled, w_scaled)
        return ImageChops.add(c_orig, halo_c), halo_c

    tr, tg, tb = tight.split()
    wr, wg, wb = wide.split()

    out_r, hr = blend_channel(r, tr, wr)
    out_g, hg = blend_channel(g, tg, wg)
    out_b, hb = blend_channel(b, tb, wb)

    # Softly extend alpha where bloom halo radiates around glowing edges
    halo_max = ImageChops.lighter(ImageChops.lighter(hr, hg), hb)
    halo_alpha = halo_max.point(lambda v: min(255, int(v * 0.85)))
    out_a = ImageChops.lighter(a, halo_alpha)

    # For newly halo-lit transparent pixels, color them purely by the halo color so there is no dark fringe
    halo_only_mask = a.point(lambda v: 255 if v < 16 else 0)
    final_r = Image.composite(hr.point(lambda v: min(255, int(v * 1.45))), out_r, halo_only_mask)
    final_g = Image.composite(hg.point(lambda v: min(255, int(v * 1.45))), out_g, halo_only_mask)
    final_b = Image.composite(hb.point(lambda v: min(255, int(v * 1.45))), out_b, halo_only_mask)
    return Image.merge("RGBA", (final_r, final_g, final_b, out_a))


def finish_cell(im: Image.Image, crop_box: tuple[int, int, int, int], size: int) -> Image.Image:
    bloomed = apply_selective_bloom(im)
    cropped = bloomed.crop(crop_box).resize((size, size), Image.Resampling.LANCZOS)
    # Subtle micro-sharpen on RGB only so beveled edges & masonry stay crisp
    r, g, b, a = cropped.split()
    rgb_sharp = Image.merge("RGB", (r, g, b)).filter(
        ImageFilter.UnsharpMask(radius=0.8, percent=42, threshold=4)
    )
    rs, gs, bs = rgb_sharp.split()
    return Image.merge("RGBA", (rs, gs, bs, a))


def compute_anchor(y0: int, side: int) -> tuple[float, float]:
    # World (0,0,0) projects below screen center (SRC_RES/2) by TARGET_Z * cos(pitch)
    pitch = math.asin(SLOPE)
    anchor_y_src = SRC_RES * 0.5 + (TARGET_Z * math.cos(pitch) / ORTHO_SCALE) * SRC_RES
    anchor_y_frac = (anchor_y_src - y0) / float(side)
    world_span = ORTHO_SCALE * (side / float(SRC_RES))
    return anchor_y_frac, world_span


def run_preview(tokens: list[str]):
    cell_sz = 280
    pad = 16
    w = len(tokens) * (cell_sz + pad) + pad
    h = cell_sz + pad * 2 + 24
    sheet = Image.new("RGBA", (w, h), (14, 20, 30, 255))
    draw = ImageDraw.Draw(sheet)

    for idx, tok in enumerate(tokens):
        p = os.path.join(FRAMES_ROOT, tok, "frame_00.png")
        im = Image.open(p).convert("RGBA")
        # Crop tightly around center with generous margin for bloom
        cbox = (16, 12, SRC_RES - 16, SRC_RES - 20)
        tile = finish_cell(im, cbox, cell_sz)
        x = pad + idx * (cell_sz + pad)
        y = pad
        draw.rectangle([x - 2, y - 2, x + cell_sz + 1, y + cell_sz + 20], fill=(22, 30, 44, 255), outline=(66, 94, 126, 255))
        sheet.alpha_composite(tile, (x, y))
        draw.text((x + 8, y + cell_sz + 3), f"v2 AAA · {tok.replace('_', ' · ')}", fill=(225, 238, 252, 255))

    sheet.save(PREVIEW_OUT)
    print(f"PREVIEW_SAVED {PREVIEW_OUT}")


def main():
    if "--preview" in sys.argv:
        idx = sys.argv.index("--preview")
        toks = [t.strip() for t in sys.argv[idx + 1].split(",") if t.strip()]
        run_preview(toks)
        return

    # 1. Measure global union alpha bbox across all 18 x 32 frames so every tower shares scale & anchor
    gmin_x, gmin_y, gmax_x, gmax_y = SRC_RES, SRC_RES, 0, 0
    for theme in THEMES:
        for kind in KINDS:
            d = os.path.join(FRAMES_ROOT, f"{theme}_{kind}")
            for k in range(32):
                im = Image.open(os.path.join(d, f"frame_{k:02d}.png")).convert("RGBA")
                bb = im.getbbox()
                if bb:
                    gmin_x = min(gmin_x, bb[0])
                    gmin_y = min(gmin_y, bb[1])
                    gmax_x = max(gmax_x, bb[2])
                    gmax_y = max(gmax_y, bb[3])

    # Add generous bloom padding (12 px at 320px source resolution)
    pad_px = 12
    gmin_x = max(0, gmin_x - pad_px)
    gmin_y = max(0, gmin_y - pad_px)
    gmax_x = min(SRC_RES, gmax_x + pad_px)
    gmax_y = min(SRC_RES, gmax_y + pad_px)

    half_x = max(SRC_RES // 2 - gmin_x, gmax_x - SRC_RES // 2)
    h_span = gmax_y - gmin_y
    side = max(half_x * 2, h_span)
    side = min(SRC_RES, side)
    x0 = max(0, min(SRC_RES - side, SRC_RES // 2 - side // 2))
    y0 = max(0, min(SRC_RES - side, (gmin_y + gmax_y) // 2 - side // 2))
    crop_box = (x0, y0, x0 + side, y0 + side)

    anchor_y_frac, world_span = compute_anchor(y0, side)
    print(f"GLOBAL_CROP=({x0},{y0},{side}x{side}) anchor_y_frac={anchor_y_frac:.4f} world_span={world_span:.3f}")

    # 2. Pack all 18 8x4 sprite sheets + frame-0 HUD icons + 6x3 visual contact sheet
    sc_cell = 200
    sc_pad = 12
    showcase = Image.new(
        "RGBA",
        (6 * sc_cell + 7 * sc_pad, 3 * (sc_cell + 22) + 4 * sc_pad),
        (14, 20, 30, 255),
    )
    draw = ImageDraw.Draw(showcase)

    total_bytes = 0
    for ti, theme in enumerate(THEMES):
        for ki, kind in enumerate(KINDS):
            d = os.path.join(FRAMES_ROOT, f"{theme}_{kind}")
            sheet = Image.new("RGBA", (COLS * CELL, ROWS * CELL), (0, 0, 0, 0))
            icon_img = None
            sc_img = None
            for k in range(32):
                raw = Image.open(os.path.join(d, f"frame_{k:02d}.png")).convert("RGBA")
                cell_im = finish_cell(raw, crop_box, CELL)
                sheet.paste(cell_im, ((k % COLS) * CELL, (k // COLS) * CELL))
                if k == 0:
                    icon_img = cell_im
                    sc_img = finish_cell(raw, crop_box, sc_cell)

            sheet_path = os.path.join(ISO_DIR, f"tower_{theme}_{kind}_sheet.png")
            sheet.save(sheet_path, optimize=True)
            total_bytes += os.path.getsize(sheet_path)

            icon_path = os.path.join(ISO_DIR, f"tower_{theme}_{kind}.png")
            icon_img.save(icon_path, optimize=True)

            sx = sc_pad + ki * (sc_cell + sc_pad)
            sy = sc_pad + ti * (sc_cell + 22 + sc_pad)
            draw.rectangle(
                [sx - 2, sy - 2, sx + sc_cell + 1, sy + sc_cell + 18],
                fill=(20, 29, 43, 255),
                outline=(58, 84, 114, 255),
            )
            showcase.alpha_composite(sc_img, (sx, sy))
            draw.text((sx + 6, sy + sc_cell + 2), f"{theme} · {kind}", fill=(224, 236, 250, 255))

    showcase.save(SHOWCASE)
    print(f"PACKED_ALL_18 total_sheet_mb={total_bytes / (1024 * 1024):.2f}MB showcase={SHOWCASE}")


if __name__ == "__main__":
    main()

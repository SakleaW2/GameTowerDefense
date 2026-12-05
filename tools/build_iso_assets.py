"""Build the complete isometric asset set in assets/iso/ and generate a contact sheet."""
from __future__ import annotations

import math
from pathlib import Path
from PIL import Image, ImageDraw, ImageEnhance, ImageFilter, ImageFont

from chroma_key import chroma_key_image, resize_exact

ARTIFACT_DIR = Path(r"C:\Users\mayko\.gemini\antigravity\brain\aff09011-7344-4265-834d-874ac3d9d5ee")
ROOT = Path(r"z:\Game")
ISO_DIR = ROOT / "assets" / "iso"
SPRITES_DIR = ROOT / "assets" / "sprites"

GENERATED_KEYED = [
    ("tower_scifi_rapid", 256),
    ("tower_scifi_tesla", 256),
    ("tower_fantasy_rapid", 256),
    ("tower_fantasy_splash", 256),
    ("tower_military_rapid", 256),
    ("tower_military_slow", 256),
    ("citadel_scifi", 384),
    ("citadel_fantasy", 384),
    ("citadel_military", 384),
    ("prop_pine_1", 192),
    ("prop_pine_2", 192),
]

TEXTURES = ["tex_grass", "tex_road", "tex_cliff"]

THEMES = ["scifi", "fantasy", "military"]
TOWERS = ["rapid", "slow", "splash", "tesla", "sniper", "venom"]
UNITS = ["scout", "soldier", "swarm", "runner", "tank", "healer", "specter", "boss"]

TOWER_COLORS = {
    ("scifi", "rapid"): (56, 189, 248),
    ("scifi", "slow"): (129, 140, 248),
    ("scifi", "splash"): (249, 115, 22),
    ("scifi", "tesla"): (34, 211, 238),
    ("scifi", "sniper"): (236, 72, 153),
    ("scifi", "venom"): (74, 222, 128),
    ("fantasy", "rapid"): (74, 222, 128),
    ("fantasy", "slow"): (96, 165, 250),
    ("fantasy", "splash"): (239, 68, 68),
    ("fantasy", "tesla"): (147, 197, 253),
    ("fantasy", "sniper"): (245, 158, 11),
    ("fantasy", "venom"): (163, 230, 53),
    ("military", "rapid"): (148, 163, 184),
    ("military", "slow"): (56, 189, 248),
    ("military", "splash"): (249, 115, 22),
    ("military", "tesla"): (14, 165, 233),
    ("military", "sniper"): (234, 179, 8),
    ("military", "venom"): (132, 204, 22),
}

PEDESTAL_PALETTE = {
    "scifi": {
        "top": (92, 108, 130),
        "top_inner": (62, 76, 94),
        "left": (58, 70, 86),
        "front": (46, 56, 70),
        "right": (36, 44, 56),
        "rim": (165, 190, 215),
        "dark": (22, 27, 34),
    },
    "fantasy": {
        "top": (118, 110, 96),
        "top_inner": (84, 78, 68),
        "left": (88, 81, 70),
        "front": (70, 64, 56),
        "right": (54, 49, 43),
        "rim": (182, 170, 148),
        "dark": (34, 30, 26),
    },
    "military": {
        "top": (96, 104, 92),
        "top_inner": (68, 75, 65),
        "left": (74, 82, 70),
        "front": (58, 64, 55),
        "right": (44, 49, 42),
        "rim": (158, 170, 146),
        "dark": (26, 30, 25),
    },
}


def find_raw_jpg(prefix: str) -> Path:
    matches = sorted(ARTIFACT_DIR.glob(f"{prefix}_*.jpg"))
    if not matches:
        raise FileNotFoundError(f"Missing generated JPG for prefix: {prefix}")
    return matches[-1]


def iso_hex_points(cx: float, cy: float, rx: float, ry: float, rot: float = 0.0) -> list[tuple[float, float]]:
    pts = []
    for k in range(6):
        a = rot + k * math.pi / 3.0
        pts.append((cx + math.cos(a) * rx, cy + math.sin(a) * ry))
    return pts


def make_fallback_tower(theme: str, kind: str, dst: Path) -> None:
    w, h = 256, 256
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    pal = PEDESTAL_PALETTE[theme]
    accent = TOWER_COLORS[(theme, kind)]

    # Draw stepped hexagonal pedestal matching the visual proportions of the generated towers
    cx = w / 2.0
    # Lower plinth slab
    draw = ImageDraw.Draw(canvas, "RGBA")
    bot_cy = 186.0
    bot_rx, bot_ry = 98.0, 50.0
    top_lower_cy = 166.0
    pts_bot = iso_hex_points(cx, bot_cy, bot_rx, bot_ry, rot=math.pi / 6.0)
    pts_tl = iso_hex_points(cx, top_lower_cy, bot_rx * 0.96, bot_ry * 0.96, rot=math.pi / 6.0)

    # Side faces visible from front (indices 0->1, 1->2, 2->3 in screen angle where pi/6..7pi/6 are lower half)
    face_cols_lower = [pal["right"], pal["front"], pal["left"]]
    for idx, col in zip([0, 1, 2], face_cols_lower):
        p0, p1 = pts_tl[idx], pts_tl[(idx + 1) % 6]
        p2, p3 = pts_bot[(idx + 1) % 6], pts_bot[idx]
        draw.polygon([p0, p1, p2, p3], fill=col + (255,), outline=pal["dark"] + (255,))
    draw.polygon(pts_tl, fill=pal["top"] + (255,), outline=pal["rim"] + (210,))

    # Upper tapered tower block
    mid_bot_cy = 164.0
    mid_top_cy = 122.0
    mid_bot_rx, mid_bot_ry = 80.0, 41.0
    mid_top_rx, mid_top_ry = 68.0, 35.0
    pts_mb = iso_hex_points(cx, mid_bot_cy, mid_bot_rx, mid_bot_ry, rot=math.pi / 6.0)
    pts_mt = iso_hex_points(cx, mid_top_cy, mid_top_rx, mid_top_ry, rot=math.pi / 6.0)

    for idx, col in zip([0, 1, 2], [pal["right"], pal["front"], pal["left"]]):
        p0, p1 = pts_mt[idx], pts_mt[(idx + 1) % 6]
        p2, p3 = pts_mb[(idx + 1) % 6], pts_mb[idx]
        draw.polygon([p0, p1, p2, p3], fill=col + (255,), outline=pal["dark"] + (255,))
        # Vertical armor rib + glowing accent slit
        mx0 = (p0[0] + p1[0]) * 0.5
        my0 = (p0[1] + p1[1]) * 0.5
        mx1 = (p2[0] + p3[0]) * 0.5
        my1 = (p2[1] + p3[1]) * 0.5
        slit_top = (mx0 + (mx1 - mx0) * 0.25, my0 + (my1 - my0) * 0.25)
        slit_bot = (mx0 + (mx1 - mx0) * 0.72, my0 + (my1 - my0) * 0.72)
        draw.line([slit_top, slit_bot], fill=accent + (235,), width=4)

    # Upper deck top + recessed ring
    draw.polygon(pts_mt, fill=pal["top"] + (255,), outline=pal["rim"] + (230,))
    pts_inner = iso_hex_points(cx, mid_top_cy, mid_top_rx * 0.78, mid_top_ry * 0.78, rot=math.pi / 6.0)
    draw.polygon(pts_inner, fill=pal["top_inner"] + (255,), outline=accent + (170,))

    # Ambient accent glow on pedestal deck
    glow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    gdraw = ImageDraw.Draw(glow, "RGBA")
    gdraw.ellipse((cx - 54, mid_top_cy - 30, cx + 54, mid_top_cy + 26), fill=accent + (85,))
    glow = glow.filter(ImageFilter.GaussianBlur(10))
    canvas = Image.alpha_composite(canvas, glow)

    # Composite existing top-down base + turret squashed with vertical 2.5D extrusion onto the isometric deck
    base_sp = Image.open(SPRITES_DIR / f"tower_{theme}_{kind}_base.png").convert("RGBA")
    turret_sp = Image.open(SPRITES_DIR / f"tower_{theme}_{kind}_turret.png").convert("RGBA")
    turret_rot = turret_sp.rotate(-30, resample=Image.Resampling.BICUBIC, expand=False)

    target_w = 134
    target_h = int(round(target_w * 0.64))
    base_iso = base_sp.resize((target_w, target_h), Image.Resampling.LANCZOS)
    turret_iso = turret_rot.resize((target_w, target_h), Image.Resampling.LANCZOS)

    px = int(cx - target_w / 2)
    py_base = int(mid_top_cy - target_h * 0.56)

    # Dark ambient base shadow on deck
    shadow_alpha = base_iso.getchannel("A").point(lambda v: int(v * 0.50))
    shadow_img = Image.new("RGBA", base_iso.size, (8, 10, 16, 255))
    shadow_img.putalpha(shadow_alpha)
    shadow_img = shadow_img.filter(ImageFilter.GaussianBlur(3))
    canvas.alpha_composite(shadow_img, (px + 2, py_base + 5))

    # Extrude base upward by 8px to give concrete thickness
    base_dark = ImageEnhance.Brightness(base_iso).enhance(0.55)
    for dy in range(8, 0, -2):
        canvas.alpha_composite(base_dark, (px, py_base - (8 - dy)))
    canvas.alpha_composite(base_iso, (px, py_base - 8))

    # Extrude rotating turret/weapon upward by 12px above the base for crisp 3D volume
    turret_dark = ImageEnhance.Brightness(turret_iso).enhance(0.50)
    py_tur = py_base - 10
    for dy in range(12, 0, -2):
        canvas.alpha_composite(turret_dark, (px, py_tur - (12 - dy)))
    canvas.alpha_composite(turret_iso, (px, py_tur - 12))

    # Crisp subtle specular rim on pedestal edge
    draw2 = ImageDraw.Draw(canvas, "RGBA")
    draw2.line([pts_mt[3], pts_mt[4], pts_mt[5], pts_mt[0]], fill=pal["rim"] + (200,), width=2)

    bbox = canvas.getbbox()
    if bbox:
        l, t, r, b = bbox
        canvas = canvas.crop((max(0, l - 4), max(0, t - 4), min(w, r + 4), min(h, b + 4)))
    cw, ch = canvas.size
    scale = 256.0 / float(max(cw, ch))
    canvas = canvas.resize((max(1, int(round(cw * scale))), max(1, int(round(ch * scale)))), Image.Resampling.LANCZOS)
    canvas.save(dst, "PNG")


def make_fallback_unit(theme: str, kind: str, dst: Path) -> None:
    im = Image.open(SPRITES_DIR / f"unit_{theme}_{kind}.png").convert("RGBA")
    cw, ch = im.size
    scale = 148.0 / float(max(cw, ch))
    nw, nh = max(1, int(round(cw * scale))), max(1, int(round(ch * scale)))
    im = im.resize((nw, nh), Image.Resampling.LANCZOS)

    # Threshold soft outer glow before creating silhouette outline so there is no black disc halo
    pad = 8
    padded = Image.new("RGBA", (nw + pad * 2, nh + pad * 2), (0, 0, 0, 0))
    padded.paste(im, (pad, pad))
    solid_alpha = padded.getchannel("A").point(lambda a: 255 if a >= 215 else 0)
    outline_mask = solid_alpha.filter(ImageFilter.MaxFilter(3))
    outline = Image.new("RGBA", padded.size, (10, 14, 22, 185))
    outline.putalpha(outline_mask)
    res = Image.alpha_composite(outline, padded)

    bbox = res.getbbox()
    if bbox:
        l, t, r, b = bbox
        res = res.crop((max(0, l - 2), max(0, t - 2), min(res.width, r + 2), min(res.height, b + 2)))
    scale2 = 160.0 / float(max(res.width, res.height))
    res = res.resize((max(1, int(round(res.width * scale2))), max(1, int(round(res.height * scale2)))), Image.Resampling.LANCZOS)
    res.save(dst, "PNG")


def make_backgrounds() -> None:
    banner = Image.open(ROOT / "assets" / "menu_banner.png").convert("RGBA")
    # bg_main: cover crop to 1600x900 + dark vignette gradient on left 42% for menu legibility
    bg_main_path = ISO_DIR / "bg_main.png"
    bw, bh = banner.size
    target_ratio = 1600.0 / 900.0
    src_ratio = bw / bh
    if src_ratio > target_ratio:
        nw = int(round(bh * target_ratio))
        left = (bw - nw) // 2
        cropped = banner.crop((left, 0, left + nw, bh))
    else:
        nh = int(round(bw / target_ratio))
        top = (bh - nh) // 2
        cropped = banner.crop((0, top, bw, top + nh))
    bg_main = cropped.resize((1600, 900), Image.Resampling.LANCZOS)

    overlay = Image.new("RGBA", (1600, 900), (0, 0, 0, 0))
    odraw = ImageDraw.Draw(overlay, "RGBA")
    fade_end = int(1600 * 0.44)
    for x in range(fade_end):
        t = x / float(fade_end)
        alpha = int(round(205 * ((1.0 - t) ** 1.25) + 20))
        odraw.line([(x, 0), (x, 899)], fill=(5, 11, 22, alpha))
    bg_main = Image.alpha_composite(bg_main, overlay)
    bg_main.save(bg_main_path, "PNG")

    # bg_sub: blurred dark version for setup/LAN/lobby screens
    bg_sub = cropped.resize((1600, 900), Image.Resampling.LANCZOS).filter(ImageFilter.GaussianBlur(8))
    bg_sub = ImageEnhance.Brightness(bg_sub).enhance(0.42)
    bg_sub.save(ISO_DIR / "bg_sub.png", "PNG")


def make_contact_sheet() -> None:
    items: list[tuple[str, Image.Image]] = []
    for theme in THEMES:
        items.append((f"citadel_{theme}", Image.open(ISO_DIR / f"citadel_{theme}.png").convert("RGBA")))
    for theme in THEMES:
        for kind in TOWERS:
            items.append((f"tw_{theme}_{kind}", Image.open(ISO_DIR / f"tower_{theme}_{kind}.png").convert("RGBA")))
    for theme in THEMES:
        for kind in UNITS:
            items.append((f"un_{theme}_{kind}", Image.open(ISO_DIR / f"unit_{theme}_{kind}.png").convert("RGBA")))
    for k in range(1, 4):
        items.append((f"prop_pine_{k}", Image.open(ISO_DIR / f"prop_pine_{k}.png").convert("RGBA")))
    for tname in TEXTURES:
        items.append((tname, Image.open(ISO_DIR / f"{tname}.png").convert("RGBA")))
    items.append(("bg_main", Image.open(ISO_DIR / "bg_main.png").convert("RGBA")))
    items.append(("bg_sub", Image.open(ISO_DIR / "bg_sub.png").convert("RGBA")))

    cols = 8
    cell_w, cell_h = 180, 170
    rows = (len(items) + cols - 1) // cols
    sheet = Image.new("RGBA", (cols * cell_w, rows * cell_h), (36, 40, 48, 255))
    draw = ImageDraw.Draw(sheet)
    font = ImageFont.load_default()

    for idx, (label, img) in enumerate(items):
        r = idx // cols
        c = idx % cols
        x0 = c * cell_w
        y0 = r * cell_h
        draw.rectangle([x0 + 4, y0 + 4, x0 + cell_w - 4, y0 + cell_h - 4], fill=(48, 54, 66, 255), outline=(72, 82, 98, 255))
        thumb = img.copy()
        thumb.thumbnail((cell_w - 20, cell_h - 34), Image.Resampling.LANCZOS)
        tx = x0 + (cell_w - thumb.width) // 2
        ty = y0 + 8 + (cell_h - 32 - thumb.height) // 2
        sheet.alpha_composite(thumb, (tx, ty))
        draw.text((x0 + 8, y0 + cell_h - 20), label, fill=(225, 232, 240, 255), font=font)

    sheet.save(ARTIFACT_DIR / "iso_contact_sheet.png", "PNG")
    print(f"Contact sheet written with {len(items)} items")


def main() -> None:
    ISO_DIR.mkdir(parents=True, exist_ok=True)
    for prefix, size in GENERATED_KEYED:
        src = find_raw_jpg(prefix)
        out_size = chroma_key_image(src, ISO_DIR / f"{prefix}.png", size)
        print(f"Keyed {prefix}.png -> {out_size}")

    # Pine 3 derived from pine 1
    p1 = Image.open(ISO_DIR / "prop_pine_1.png").convert("RGBA").transpose(Image.Transpose.FLIP_LEFT_RIGHT)
    scale = 154.0 / float(max(p1.size))
    p3 = p1.resize((max(1, int(round(p1.width * scale))), max(1, int(round(p1.height * scale)))), Image.Resampling.LANCZOS)
    p3.save(ISO_DIR / "prop_pine_3.png", "PNG")

    for tname in TEXTURES:
        src = find_raw_jpg(tname)
        print(f"Resized {tname}.png -> {resize_exact(src, ISO_DIR / f'{tname}.png', 512, 512)}")

    generated_set = {prefix for prefix, _ in GENERATED_KEYED}
    for theme in THEMES:
        for kind in TOWERS:
            name = f"tower_{theme}_{kind}"
            if name not in generated_set:
                make_fallback_tower(theme, kind, ISO_DIR / f"{name}.png")
                print(f"Fallback {name}.png")
        for kind in UNITS:
            name = f"unit_{theme}_{kind}"
            make_fallback_unit(theme, kind, ISO_DIR / f"{name}.png")

    make_backgrounds()
    make_contact_sheet()


if __name__ == "__main__":
    main()

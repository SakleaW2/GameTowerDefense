"""
Generate epoch-specific tileable isometric terrain, road & cliff textures (512x512)
for Sci-Fi (2077) and Military (2026) so every Epoch looks unmistakably unique.
(1500 Fantasy continues using lush green tex_grass / tex_road / tex_cliff.)
"""

import os
import random
from PIL import Image, ImageDraw, ImageFilter

ISO_DIR = r"z:\Game\assets\iso"
SIZE = 512


def make_scifi_textures():
    rng = random.Random(2077)

    # 1. tex_ground_scifi.png: Dark brushed titanium & carbon-hex cyber-deck with subtle cyan conduit lines
    ground = Image.new("RGB", (SIZE, SIZE), (24, 34, 52))
    draw = ImageDraw.Draw(ground)
    cell = 64
    for gy in range(0, SIZE, cell):
        for gx in range(0, SIZE, cell):
            v = rng.randint(-4, 6)
            col = (26 + v, 37 + v, 56 + v)
            draw.rectangle([gx + 2, gy + 2, gx + cell - 2, gy + cell - 2], fill=col)
            # Etched beveled tech plate seams
            draw.rectangle([gx + 1, gy + 1, gx + cell - 2, gy + cell - 2], outline=(15, 22, 34))
            draw.line([(gx + 3, gy + 3), (gx + cell - 4, gy + 3)], fill=(42, 62, 92))
            draw.line([(gx + 3, gy + 3), (gx + 3, gy + cell - 4)], fill=(38, 56, 84))
            # Corner bolts / circuit junctions
            if (gx // cell + gy // cell) % 2 == 0:
                draw.ellipse([gx + 7, gy + 7, gx + 11, gy + 11], fill=(42, 132, 178))
            if rng.random() < 0.35:
                # Subtle cyber conduit trace
                draw.line([(gx + 16, gy + cell // 2), (gx + cell - 16, gy + cell // 2)], fill=(34, 96, 138), width=2)
    # Fine carbon noise
    px = ground.load()
    for y in range(SIZE):
        for x in range(SIZE):
            r, g, b = px[x, y]
            n = ((x * 73856093 ^ y * 19349663) & 7) - 3
            px[x, y] = (max(0, min(255, r + n)), max(0, min(255, g + n)), max(0, min(255, b + n)))
    ground.save(os.path.join(ISO_DIR, "tex_ground_scifi.png"))

    # 2. tex_road_scifi.png: Graphene dark titanium cyber-corridor with illuminated cyan lane stripes
    road = Image.new("RGB", (SIZE, SIZE), (34, 48, 70))
    dr = ImageDraw.Draw(road)
    for seg in range(0, SIZE, 64):
        dr.line([(seg, 0), (seg, SIZE)], fill=(20, 28, 42), width=3)
        dr.line([(seg + 3, 0), (seg + 3, SIZE)], fill=(54, 78, 112), width=1)
    # Glowing side guide rails along top/bottom of road UV (v=0..1)
    dr.rectangle([0, 6, SIZE, 20], fill=(38, 166, 232))
    dr.rectangle([0, SIZE - 20, SIZE, SIZE - 6], fill=(38, 166, 232))
    dr.rectangle([0, 22, SIZE, 28], fill=(18, 28, 44))
    dr.rectangle([0, SIZE - 28, SIZE, SIZE - 22], fill=(18, 28, 44))
    # Subtle center energy spine
    dr.rectangle([0, SIZE // 2 - 4, SIZE, SIZE // 2 + 4], fill=(48, 86, 128))
    road.save(os.path.join(ISO_DIR, "tex_road_scifi.png"))

    # 3. tex_cliff_scifi.png: Dark ribbed alloy bulkhead retaining wall with recessed cyan vents
    cliff = Image.new("RGB", (SIZE, SIZE), (20, 28, 42))
    dc = ImageDraw.Draw(cliff)
    for bx in range(0, SIZE, 128):
        dc.rectangle([bx + 4, 8, bx + 124, SIZE - 8], fill=(30, 42, 62), outline=(14, 20, 32), width=3)
        dc.rectangle([bx + 18, 36, bx + 110, 56], fill=(42, 148, 204))
        for ry in range(96, SIZE - 48, 56):
            dc.rectangle([bx + 16, ry, bx + 112, ry + 26], fill=(18, 26, 38), outline=(52, 74, 108))
    cliff.save(os.path.join(ISO_DIR, "tex_cliff_scifi.png"))


def make_military_textures():
    rng = random.Random(2026)

    # 1. tex_ground_military.png: Tactical dry scrub, olive-drab earth & concrete airfield apron plates
    ground = Image.new("RGB", (SIZE, SIZE), (84, 92, 66))
    dg = ImageDraw.Draw(ground)
    for _ in range(900):
        x = rng.randint(0, SIZE)
        y = rng.randint(0, SIZE)
        r = rng.randint(6, 26)
        tone = rng.choice([(74, 82, 58), (94, 102, 72), (68, 72, 54), (104, 106, 82)])
        for ox in (-SIZE, 0, SIZE):
            for oy in (-SIZE, 0, SIZE):
                if -r <= x + ox <= SIZE + r and -r <= y + oy <= SIZE + r:
                    dg.ellipse([x + ox - r, y + oy - r, x + ox + r, y + oy + r], fill=tone)
    ground = ground.filter(ImageFilter.GaussianBlur(radius=3.0))
    dg = ImageDraw.Draw(ground)
    # Subtle airfield concrete slab seams across the tactical terrain
    for p in range(0, SIZE, 128):
        dg.line([(p, 0), (p, SIZE)], fill=(60, 66, 52), width=2)
        dg.line([(0, p), (SIZE, p)], fill=(60, 66, 52), width=2)
    px = ground.load()
    for y in range(SIZE):
        for x in range(SIZE):
            r, g, b = px[x, y]
            n = ((x * 97319 ^ y * 48611) & 15) - 7
            px[x, y] = (max(0, min(255, r + n)), max(0, min(255, g + n)), max(0, min(255, b + n)))
    ground.save(os.path.join(ISO_DIR, "tex_ground_military.png"))

    # 2. tex_road_military.png: Weathered warzone asphalt convoy highway with amber edge markings & dashed center
    road = Image.new("RGB", (SIZE, SIZE), (58, 62, 66))
    dr = ImageDraw.Draw(road)
    for _ in range(600):
        x, y = rng.randint(0, SIZE), rng.randint(0, SIZE)
        w = rng.randint(4, 14)
        c = rng.randint(48, 72)
        dr.ellipse([x, y, x + w, y + w // 2 + 1], fill=(c, c + 2, c + 4))
    # Subtle tire rut darkening
    dr.rectangle([0, SIZE // 3 - 26, SIZE, SIZE // 3 + 26], fill=(46, 50, 54))
    dr.rectangle([0, 2 * SIZE // 3 - 26, SIZE, 2 * SIZE // 3 + 26], fill=(46, 50, 54))
    # Tactical olive-amber curb edges
    dr.rectangle([0, 8, SIZE, 22], fill=(176, 138, 48))
    dr.rectangle([0, SIZE - 22, SIZE, SIZE - 8], fill=(176, 138, 48))
    # Dashed yellow tactical center line
    for dx in range(16, SIZE, 80):
        dr.rectangle([dx, SIZE // 2 - 5, dx + 44, SIZE // 2 + 5], fill=(198, 166, 74))
    road.save(os.path.join(ISO_DIR, "tex_road_military.png"))

    # 3. tex_cliff_military.png: Reinforced concrete fortification embankment / rocky warzone bluff
    cliff = Image.new("RGB", (SIZE, SIZE), (58, 62, 58))
    dc = ImageDraw.Draw(cliff)
    for row in range(0, SIZE, 128):
        offset = 64 if (row // 128) % 2 else 0
        for col in range(-128, SIZE + 128, 128):
            x = col + offset
            shade = rng.randint(-8, 8)
            dc.rectangle(
                [x + 3, row + 3, x + 125, row + 125],
                fill=(76 + shade, 80 + shade, 72 + shade),
                outline=(38, 40, 36),
                width=4,
            )
    cliff.save(os.path.join(ISO_DIR, "tex_cliff_military.png"))


if __name__ == "__main__":
    os.makedirs(ISO_DIR, exist_ok=True)
    make_scifi_textures()
    make_military_textures()
    print("GENERATED_EPOCH_TEXTURES_OK")

"""Chroma-key (#FF00FF magenta) and post-process isometric sprites & textures."""
from __future__ import annotations

import argparse
from collections import deque
from pathlib import Path
from PIL import Image


def is_magenta_bg(r: int, g: int, b: int, strict: bool = False) -> bool:
    mag = min(r, b) - g
    diff_rb = abs(r - b)
    if strict:
        return mag > 135 and diff_rb < 45 and r > 150 and b > 150
    return mag > 42 and diff_rb < 95 and r > 85 and b > 85


def chroma_key_image(src: Path, dst: Path, target_size: int, pad: int = 4) -> tuple[int, int]:
    im = Image.open(src).convert("RGBA")
    w, h = im.size
    raw = list(im.getdata())

    # 1. Border flood-fill to mark exterior magenta background cleanly without harming interior purple accents.
    visited = bytearray(w * h)
    bg = bytearray(w * h)
    q: deque[int] = deque()

    def try_seed(idx: int) -> None:
        if visited[idx]:
            return
        visited[idx] = 1
        r, g, b, _ = raw[idx]
        if is_magenta_bg(r, g, b, strict=False):
            bg[idx] = 1
            q.append(idx)

    for x in range(w):
        try_seed(x)
        try_seed((h - 1) * w + x)
    for y in range(h):
        try_seed(y * w)
        try_seed(y * w + (w - 1))

    while q:
        idx = q.popleft()
        x = idx % w
        y = idx // w
        if x > 0:
            try_seed(idx - 1)
        if x + 1 < w:
            try_seed(idx + 1)
        if y > 0:
            try_seed(idx - w)
        if y + 1 < h:
            try_seed(idx + w)

    # 2. Catch any enclosed bright pure-magenta pockets (e.g. gaps between legs).
    for idx, (r, g, b, _) in enumerate(raw):
        if not bg[idx] and is_magenta_bg(r, g, b, strict=True):
            bg[idx] = 1

    # 3. Build output RGBA with 1-px soft edge feather + magenta despill on boundary pixels.
    out = []
    for idx, (r, g, b, a) in enumerate(raw):
        if bg[idx]:
            out.append((0, 0, 0, 0))
            continue

        x = idx % w
        y = idx // w
        near_bg = 0
        for dx, dy in ((-1, 0), (1, 0), (0, -1), (0, 1)):
            nx, ny = x + dx, y + dy
            if 0 <= nx < w and 0 <= ny < h and bg[ny * w + nx]:
                near_bg += 1

        if near_bg == 0:
            # Also check diagonal neighbors for subtle despill
            diag_bg = False
            for dx, dy in ((-1, -1), (1, -1), (-1, 1), (1, 1)):
                nx, ny = x + dx, y + dy
                if 0 <= nx < w and 0 <= ny < h and bg[ny * w + nx]:
                    diag_bg = True
                    break
            if diag_bg:
                mag = min(r, b) - g
                if mag > 20 and abs(r - b) < 85:
                    nr = max(0, r - int(mag * 0.7))
                    nb = max(0, b - int(mag * 0.5))
                    out.append((nr, g, nb, a))
                    continue
            out.append((r, g, b, a))
            continue

        mag = min(r, b) - g
        # Feather edge pixels proportional to how magenta-tinted they are and bg neighbors
        if mag > 15 and abs(r - b) < 95:
            spill = min(1.0, mag / 120.0)
            alpha_scale = max(0.18, 1.0 - 0.55 * spill - 0.08 * near_bg)
            na = int(a * alpha_scale)
            nr = max(0, r - int(mag * 0.85))
            nb = max(0, b - int(mag * 0.65))
            out.append((nr, g, nb, na))
        else:
            na = int(a * (0.90 if near_bg == 1 else 0.78))
            out.append((r, g, b, na))

    res = Image.new("RGBA", (w, h))
    res.putdata(out)

    # 4. Crop to non-zero alpha bounding box + padding.
    bbox = res.getbbox()
    if bbox:
        l, t, r_x, b_y = bbox
        l = max(0, l - pad)
        t = max(0, t - pad)
        r_x = min(w, r_x + pad)
        b_y = min(h, b_y + pad)
        res = res.crop((l, t, r_x, b_y))

    # 5. Resize longest side to target_size using LANCZOS.
    cw, ch = res.size
    if max(cw, ch) > 0:
        scale = target_size / float(max(cw, ch))
        nw = max(1, int(round(cw * scale)))
        nh = max(1, int(round(ch * scale)))
        res = res.resize((nw, nh), Image.Resampling.LANCZOS)

    dst.parent.mkdir(parents=True, exist_ok=True)
    res.save(dst, "PNG")
    return res.size


def resize_exact(src: Path, dst: Path, w: int, h: int) -> tuple[int, int]:
    im = Image.open(src).convert("RGBA")
    sw, sh = im.size
    # Cover crop to preserve aspect ratio without squishing
    target_ratio = w / h
    src_ratio = sw / sh
    if src_ratio > target_ratio:
        new_w = int(round(sh * target_ratio))
        left = (sw - new_w) // 2
        im = im.crop((left, 0, left + new_w, sh))
    elif src_ratio < target_ratio:
        new_h = int(round(sw / target_ratio))
        top = (sh - new_h) // 2
        im = im.crop((0, top, sw, top + new_h))
    im = im.resize((w, h), Image.Resampling.LANCZOS)
    dst.parent.mkdir(parents=True, exist_ok=True)
    im.save(dst, "PNG")
    return im.size


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("mode", choices=["key", "resize"])
    p.add_argument("src", type=Path)
    p.add_argument("dst", type=Path)
    p.add_argument("size", type=int)
    p.add_argument("height", type=int, nargs="?", default=0)
    args = p.parse_args()
    if args.mode == "key":
        print(chroma_key_image(args.src, args.dst, args.size))
    else:
        h = args.height if args.height > 0 else args.size
        print(resize_exact(args.src, args.dst, args.size, h))

"""Pack 32 Blender-rendered turret frames into an 8x4 sprite sheet + frame-0 HUD icon."""
from pathlib import Path
from PIL import Image

FRAMES_DIR = Path(r"C:\Users\mayko\.gemini\antigravity\brain\aff09011-7344-4265-834d-874ac3d9d5ee\scratch\rapid_frames")
ISO_DIR = Path(r"z:\Game\assets\iso")

COLS, ROWS = 8, 4
CELL = 192


def main() -> None:
    frames = [Image.open(FRAMES_DIR / f"frame_{k:02d}.png").convert("RGBA") for k in range(COLS * ROWS)]
    w, h = frames[0].size

    # Compute union alpha bbox across all 32 frames so the base stays pixel-locked!
    min_x, min_y, max_x, max_y = w, h, 0, 0
    for im in frames:
        bb = im.getbbox()
        if bb:
            min_x = min(min_x, bb[0])
            min_y = min(min_y, bb[1])
            max_x = max(max_x, bb[2])
            max_y = max(max_y, bb[3])

    pad = 4
    cx = w / 2.0
    # Symmetrical horizontal half-width around image center x=128 keeps base centered horizontally
    half_x = max(cx - (min_x - pad), (max_x + pad) - cx)
    crop_h = (max_y + pad) - (min_y - pad)
    side = int(round(max(half_x * 2.0, crop_h)))
    # Center vertically around the union bbox middle
    cy = (min_y + max_y) * 0.5
    left = int(round(cx - side * 0.5))
    top = int(round(cy - side * 0.5))

    # Project world (0,0,0) base center on the original 256x256 render:
    # Camera target is (0, 0, 0.78), ortho_scale = 3.75, pitch = asin(0.48), cos(pitch) = sqrt(1 - 0.48^2) = 0.87727
    # World Z offset -0.78 projects downward in camera Y by 0.78 * cos(pitch) = 0.6843 world units
    # In 256px ortho_scale=3.75: dy_px = 0.6843 * (256 / 3.75) = 46.71 px below image center (128)
    base_y_orig = (h * 0.5) + 0.78 * (1.0 - 0.48 * 0.48) ** 0.5 * (h / 3.75)
    anchor_y_frac = (base_y_orig - top) / float(side)

    sheet = Image.new("RGBA", (COLS * CELL, ROWS * CELL), (0, 0, 0, 0))
    for idx, im in enumerate(frames):
        # Safe crop with transparent padding if box slightly exceeds 0..w
        cropped = Image.new("RGBA", (side, side), (0, 0, 0, 0))
        cropped.paste(im, (-left, -top))
        resized = cropped.resize((CELL, CELL), Image.Resampling.LANCZOS)
        c = idx % COLS
        r = idx // COLS
        sheet.paste(resized, (c * CELL, r * CELL))

    sheet_path = ISO_DIR / "tower_scifi_rapid_sheet.png"
    sheet.save(sheet_path, "PNG")

    # Also update frame-0 icon for HUD build card so icon matches the exact Blender model
    f0 = frames[0]
    bb0 = f0.getbbox()
    if bb0:
        l0, t0, r0, b0 = max(0, bb0[0] - 4), max(0, bb0[1] - 4), min(w, bb0[2] + 4), min(h, bb0[3] + 4)
        ic = f0.crop((l0, t0, r0, b0))
        sc = 256.0 / float(max(ic.size))
        ic = ic.resize((max(1, int(round(ic.width * sc))), max(1, int(round(ic.height * sc)))), Image.Resampling.LANCZOS)
        ic.save(ISO_DIR / "tower_scifi_rapid.png", "PNG")

    print(
        f"PACKED {sheet_path} size={sheet.size} bytes={sheet_path.stat().st_size} "
        f"crop=({left},{top},{side}x{side}) anchor_y_frac={anchor_y_frac:.4f}"
    )


if __name__ == "__main__":
    main()

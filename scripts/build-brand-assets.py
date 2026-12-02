#!/usr/bin/env python3
"""Generate Framely brand assets from frontend/public/brand/logo-source.png."""
from pathlib import Path
from PIL import Image, ImageDraw

BRAND_DIR = Path(__file__).resolve().parent.parent / "frontend" / "public" / "brand"
SRC = BRAND_DIR / "logo-source.png"

CREAM = (251, 243, 228, 255)  # #FBF3E4
BLACK = (11, 13, 11, 255)     # #0B0D0B
PINK = (235, 100, 182, 255)   # #EB64B6


def remove_cream_bg(im: Image.Image) -> Image.Image:
    rgba = im.convert("RGBA")
    bg_r, bg_g, bg_b = rgba.getpixel((12, 12))[:3]
    pixels = rgba.load()
    w, h = rgba.size
    for y in range(h):
        for x in range(w):
            r, g, b, a = pixels[x, y]
            # Distance from cream background
            dist = ((r - bg_r) ** 2 + (g - bg_g) ** 2 + (b - bg_b) ** 2) ** 0.5
            if dist < 24:
                pixels[x, y] = (r, g, b, 0)
            elif dist < 52:
                alpha = int(255 * (dist - 24) / (52 - 24))
                pixels[x, y] = (r, g, b, alpha)
    return rgba


def main() -> None:
    im = Image.open(SRC)
    transparent = remove_cream_bg(im)
    bbox = transparent.getbbox()
    if bbox:
        cropped = transparent.crop(bbox)
    else:
        cropped = transparent

    # 1. logo-full.png (transparent bg, tight crop + 24px breathing room)
    pad = 24
    full = Image.new("RGBA", (cropped.width + pad * 2, cropped.height + pad * 2), (0, 0, 0, 0))
    full.paste(cropped, (pad, pad), cropped)
    full.save(BRAND_DIR / "logo-full.png", "PNG")

    # Extract the upper icon mark (roughly top 54% of cropped logo) for square icons
    mark_h = int(cropped.height * 0.54)
    mark_crop = cropped.crop((0, 0, cropped.width, mark_h))
    mark_bbox = mark_crop.getbbox()
    if mark_bbox:
        mark_crop = mark_crop.crop(mark_bbox)

    # 2. apple-touch-icon.png (180x180 cream bg + centered mark)
    apple = Image.new("RGBA", (180, 180), CREAM)
    m_scale = min(132 / mark_crop.width, 132 / mark_crop.height)
    m_res = mark_crop.resize(
        (max(1, int(mark_crop.width * m_scale)), max(1, int(mark_crop.height * m_scale))),
        Image.Resampling.LANCZOS,
    )
    apple.paste(m_res, ((180 - m_res.width) // 2, (180 - m_res.height) // 2), m_res)
    apple.convert("RGB").save(BRAND_DIR / "apple-touch-icon.png", "PNG")

    # 3. favicon.ico (multi-size 16, 32, 48 with cream rounded-square/square card + mark)
    fav_base = Image.new("RGBA", (128, 128), CREAM)
    draw_f = ImageDraw.Draw(fav_base)
    draw_f.rectangle([0, 0, 127, 127], outline=BLACK, width=8)
    f_scale = min(88 / mark_crop.width, 88 / mark_crop.height)
    f_res = mark_crop.resize(
        (max(1, int(mark_crop.width * f_scale)), max(1, int(mark_crop.height * f_scale))),
        Image.Resampling.LANCZOS,
    )
    fav_base.paste(f_res, ((128 - f_res.width) // 2, (128 - f_res.height) // 2), f_res)
    fav_base.save(
        BRAND_DIR / "favicon.ico",
        format="ICO",
        sizes=[(16, 16), (32, 32), (48, 48)],
    )

    # 4. og-image.png (1200x630 cream brutalist card + centered full logo)
    og = Image.new("RGBA", (1200, 630), CREAM)
    draw = ImageDraw.Draw(og)
    # Hard offset shadow & outer frame
    draw.rectangle([48, 48, 1164, 594], fill=BLACK)
    draw.rectangle([36, 36, 1152, 582], fill=CREAM, outline=BLACK, width=6)
    # Pink top-left accent strip
    draw.rectangle([36, 36, 1152, 54], fill=PINK)
    draw.line([(36, 54), (1152, 54)], fill=BLACK, width=4)

    og_scale = min(760 / full.width, 410 / full.height)
    og_logo = full.resize(
        (max(1, int(full.width * og_scale)), max(1, int(full.height * og_scale))),
        Image.Resampling.LANCZOS,
    )
    og.paste(og_logo, ((1200 - og_logo.width) // 2, (630 - og_logo.height) // 2 + 8), og_logo)
    og.convert("RGB").save(BRAND_DIR / "og-image.png", "PNG")

    print("Generated brand assets in", BRAND_DIR)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""
Vector-trace Framely's real halftone/pixel-stepped logo (`frontend/public/brand/logo-full.png`)
into pure crisp-edge SVG assets under `assets/branding/` (black #0B0D0B, pink #EB64B6, cream #FBF3E4),
preserving halftone dots and stepped pixel corners with ZERO external fonts, scripts, or embedded images.
"""
from __future__ import annotations

import os
from collections import deque
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
import numpy as np

ROOT = Path(__file__).resolve().parent.parent
SRC_PNG = ROOT / "frontend" / "public" / "brand" / "logo-full.png"
OUT_DIR = ROOT / "assets" / "branding"

CREAM = "#FBF3E4"
BLACK = "#0B0D0B"
PINK = "#EB64B6"
CREAM_RGBA = (251, 243, 228, 255)
BLACK_RGBA = (11, 13, 11, 255)
PINK_RGBA = (235, 100, 182, 255)

# Step pitch 3px maps 1048x693 -> 350x231 virtual grid (crisp halftone dots & well under 80 KB animated SVG)
STEP = 3


def merge_mask_to_svg_path(mask: np.ndarray, ox: int = 0, oy: int = 0) -> str:
    """Merge horizontal & identical-width vertical adjacent cells into compact SVG rect sub-paths."""
    h, w = mask.shape
    runs_by_row: list[list[tuple[int, int]]] = []
    for y in range(h):
        row = mask[y]
        runs: list[tuple[int, int]] = []
        x = 0
        while x < w:
            if row[x]:
                sx = x
                while x < w and row[x]:
                    x += 1
                runs.append((sx, x - sx))
            else:
                x += 1
        runs_by_row.append(runs)

    # Collapse identical horizontal runs across consecutive rows into vertical rects
    active: dict[tuple[int, int], int] = {}
    rects: list[tuple[int, int, int, int]] = []
    for y, runs in enumerate(runs_by_row):
        cur = set(runs)
        next_active: dict[tuple[int, int], int] = {}
        for span, start_y in active.items():
            if span in cur:
                next_active[span] = start_y
            else:
                rects.append((span[0], start_y, span[1], y - start_y))
        for span in runs:
            if span not in next_active:
                next_active[span] = y
        active = next_active
    for span, start_y in active.items():
        rects.append((span[0], start_y, span[1], h - start_y))

    parts = [f"M{x + ox} {y + oy}h{rw}v{rh}h-{rw}z" for x, y, rw, rh in rects]
    return "".join(parts)


def classify_masks(arr: np.ndarray):
    """Quantize RGBA PNG into crisp bool grids for black (#0B0D0B) & pink (#EB64B6) shapes."""
    h, w, _ = arr.shape
    gh = (h + STEP - 1) // STEP
    gw = (w + STEP - 1) // STEP
    black_g = np.zeros((gh, gw), dtype=bool)
    pink_g = np.zeros((gh, gw), dtype=bool)

    for gy in range(gh):
        y0, y1 = gy * STEP, min(h, (gy + 1) * STEP)
        for gx in range(gw):
            x0, x1 = gx * STEP, min(w, (gx + 1) * STEP)
            patch = arr[y0:y1, x0:x1]
            alpha = patch[:, :, 3] > 96
            if alpha.mean() < 0.38:
                continue
            rgb = patch[:, :, :3][alpha].astype(float)
            mean_rgb = rgb.mean(axis=0)
            # Detect pink interior pixels vs black outline/fill
            if mean_rgb[0] > 165 and mean_rgb[2] > 115 and mean_rgb[1] < 155:
                pink_g[gy, gx] = True
            elif mean_rgb.mean() < 120:
                black_g[gy, gx] = True

    return black_g, pink_g, gw, gh


def split_components_upper(black_g: np.ndarray, pink_g: np.ndarray, gw: int, gh: int):
    """Separate upper mark into swoosh, block, play, spark1, spark2 cleanly."""
    word_split_gy = int(gh * 0.56)
    upper_all = (black_g[:word_split_gy, :] | pink_g[:word_split_gy, :]).copy()

    # Connected components (8-neighbor) in upper mark
    visited = np.zeros_like(upper_all, dtype=bool)
    comps = []
    for y in range(word_split_gy):
        for x in range(gw):
            if upper_all[y, x] and not visited[y, x]:
                q = deque([(y, x)])
                visited[y, x] = True
                pts = []
                while q:
                    cy, cx = q.popleft()
                    pts.append((cy, cx))
                    for dy in (-1, 0, 1):
                        for dx in (-1, 0, 1):
                            ny, nx = cy + dy, cx + dx
                            if 0 <= ny < word_split_gy and 0 <= nx < gw and upper_all[ny, nx] and not visited[ny, nx]:
                                visited[ny, nx] = True
                                q.append((ny, nx))
                ys = [p[0] for p in pts]
                xs = [p[1] for p in pts]
                comps.append({
                    "pts": pts,
                    "area": len(pts),
                    "cy": float(np.mean(ys)),
                    "cx": float(np.mean(xs)),
                    "has_pink": any(pink_g[py, px] for py, px in pts),
                })

    # Assign components cleanly by position & pink/black fill
    swoosh_b = np.zeros((gh, gw), dtype=bool)
    block_b = np.zeros((gh, gw), dtype=bool)
    play_b = np.zeros((gh, gw), dtype=bool)
    play_p = np.zeros((gh, gw), dtype=bool)
    spark1_b = np.zeros((gh, gw), dtype=bool)
    spark1_p = np.zeros((gh, gw), dtype=bool)
    spark2_b = np.zeros((gh, gw), dtype=bool)
    spark2_p = np.zeros((gh, gw), dtype=bool)

    play_split_gx = 502 // STEP
    sparks_split_gx = 713 // STEP

    for c in comps:
        if c["area"] < 4:
            # Tiny stray halftone dot near swoosh/block attaches cleanly by centroid
            target_b = swoosh_b if c["cy"] < (220 // STEP) and c["cx"] < sparks_split_gx else (block_b if c["cx"] < play_split_gx else play_b)
            for py, px in c["pts"]:
                if black_g[py, px]:
                    target_b[py, px] = True
            continue
        if c["cx"] >= sparks_split_gx:
            # Upper spark vs lower spark
            is_top = c["cy"] < (190 // STEP)
            tb = spark1_b if is_top else spark2_b
            tp = spark1_p if is_top else spark2_p
            for py, px in c["pts"]:
                if pink_g[py, px]:
                    tp[py, px] = True
                elif black_g[py, px]:
                    tb[py, px] = True
        elif c["has_pink"] or c["cx"] >= play_split_gx:
            for py, px in c["pts"]:
                if pink_g[py, px]:
                    play_p[py, px] = True
                elif black_g[py, px]:
                    play_b[py, px] = True
        elif c["cy"] < (230 // STEP) and len([p for p in c["pts"] if p[0] < (175 // STEP)]) > len(c["pts"]) * 0.4:
            for py, px in c["pts"]:
                if black_g[py, px]:
                    swoosh_b[py, px] = True
        else:
            for py, px in c["pts"]:
                if black_g[py, px]:
                    block_b[py, px] = True

    return {
        "word_split_gy": word_split_gy,
        "swoosh": (swoosh_b, None),
        "block": (block_b, None),
        "play": (play_b, play_p),
        "spark1": (spark1_b, spark1_p),
        "spark2": (spark2_b, spark2_p),
    }


def split_wordmark_letters(black_g: np.ndarray, pink_g: np.ndarray, word_split_gy: int, gw: int, gh: int):
    """Split lower wordmark row band into F, r, a, m, e, l, y by exact column minima & color."""
    bounds = [
        ("F", 0, 185 // STEP, False),
        ("r", 185 // STEP, 291 // STEP, False),
        ("a", 291 // STEP, 436 // STEP, False),
        ("m", 436 // STEP, 652 // STEP, False),
        ("e", 652 // STEP, 796 // STEP, False),
        ("l", 796 // STEP, 866 // STEP, True),
        ("y", 866 // STEP, gw, True),
    ]
    out = []
    for ch, gx0, gx1, has_pink in bounds:
        mb = np.zeros((gh, gw), dtype=bool)
        mp = np.zeros((gh, gw), dtype=bool)
        mb[word_split_gy:, gx0:gx1] = black_g[word_split_gy:, gx0:gx1]
        if has_pink:
            mp[word_split_gy:, gx0:gx1] = pink_g[word_split_gy:, gx0:gx1]
            # Preserve clean pink-vs-black letter split if touching at x=866
            if ch == "l":
                mb[word_split_gy:, gx0:gx1] &= ~pink_g[word_split_gy:, gx0:gx1]
        out.append((ch, mb, mp if has_pink else None))
    return out


def svg_path_el(mask: np.ndarray | None, fill: str, ox: int = 0, oy: int = 0) -> str:
    if mask is None or not mask.any():
        return ""
    d = merge_mask_to_svg_path(mask, ox=ox, oy=oy)
    return f'<path fill="{fill}" d="{d}"/>'


def build_group_xml(gid: str, black_m: np.ndarray | None, pink_m: np.ndarray | None, ox: int = 0, oy: int = 0, cls: str = "") -> str:
    cls_attr = f' class="{cls}"' if cls else ""
    inner = svg_path_el(black_m, BLACK, ox, oy) + svg_path_el(pink_m, PINK, ox, oy)
    return f'<g id="{gid}"{cls_attr}>{inner}</g>'


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    im = Image.open(SRC_PNG).convert("RGBA")
    arr = np.array(im)
    black_g, pink_g, gw, gh = classify_masks(arr)
    upper = split_components_upper(black_g, pink_g, gw, gh)
    letters = split_wordmark_letters(black_g, pink_g, upper["word_split_gy"], gw, gh)

    # Exact bounding box of upper mark alone for framely-mark.svg
    mark_all = upper["swoosh"][0] | upper["block"][0] | upper["play"][0] | upper["play"][1] | upper["spark1"][0] | upper["spark1"][1] | upper["spark2"][0] | upper["spark2"][1]
    mys, mxs = np.where(mark_all)
    mx0, my0, mx1, my1 = int(mxs.min()), int(mys.min()), int(mxs.max()) + 1, int(mys.max()) + 1

    # Bounding box of wordmark alone
    word_all = black_g[upper["word_split_gy"]:, :] | pink_g[upper["word_split_gy"]:, :]
    wys, wxs = np.where(word_all)
    wx0, wy0 = int(wxs.min()), int(wys.min()) + upper["word_split_gy"]
    wx1, wy1 = int(wxs.max()) + 1, int(wys.max()) + 1 + upper["word_split_gy"]

    # 1. Static framely-mark.svg
    mark_groups = (
        build_group_xml("swoosh", upper["swoosh"][0][my0:my1, mx0:mx1], None)
        + build_group_xml("block", upper["block"][0][my0:my1, mx0:mx1], None)
        + build_group_xml("play", upper["play"][0][my0:my1, mx0:mx1], upper["play"][1][my0:my1, mx0:mx1])
        + build_group_xml("sparks", upper["spark1"][0][my0:my1, mx0:mx1] | upper["spark2"][0][my0:my1, mx0:mx1], upper["spark1"][1][my0:my1, mx0:mx1] | upper["spark2"][1][my0:my1, mx0:mx1])
    )
    mark_svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {mx1 - mx0} {my1 - my0}" shape-rendering="crispEdges">'
        f"{mark_groups}</svg>"
    )
    (OUT_DIR / "framely-mark.svg").write_text(mark_svg, encoding="utf-8")

    # 2. Static framely-wordmark.svg
    word_groups = "".join(
        build_group_xml(
            f"letter-{ch}",
            mb[wy0:wy1, wx0:wx1],
            mp[wy0:wy1, wx0:wx1] if mp is not None else None,
        )
        for ch, mb, mp in letters
    )
    word_svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wx1 - wx0} {wy1 - wy0}" shape-rendering="crispEdges">'
        f"{word_groups}</svg>"
    )
    (OUT_DIR / "framely-wordmark.svg").write_text(word_svg, encoding="utf-8")

    # 3. Static framely-logo.svg (exact grid matching logo-full.png aspect ratio)
    full_groups = (
        build_group_xml("swoosh", upper["swoosh"][0], None)
        + build_group_xml("block", upper["block"][0], None)
        + build_group_xml("play", upper["play"][0], upper["play"][1])
        + build_group_xml("spark1", upper["spark1"][0], upper["spark1"][1])
        + build_group_xml("spark2", upper["spark2"][0], upper["spark2"][1])
        + "".join(build_group_xml(f"letter-{ch}", mb, mp) for ch, mb, mp in letters)
    )
    logo_svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {gw} {gh}" shape-rendering="crispEdges">'
        f"{full_groups}</svg>"
    )
    (OUT_DIR / "framely-logo.svg").write_text(logo_svg, encoding="utf-8")

    # 4. Animated README hero banner: assets/branding/framely-banner-animated.svg (1280x360, <= 80 KB)
    # Center logo nicely inside 1280x360: height ~300 -> scale = 300 / gh (~1.724), width ~451 -> centered x = (1280 - 451)/2
    banner_w, banner_h = 1280, 360
    scale = 308.0 / gh
    draw_w = gw * scale
    tx = (banner_w - draw_w) / 2.0
    ty = (banner_h - gh * scale) / 2.0

    # Halftone dot shimmer overlay clipped softly to upper black region via tiny cream/pink dots?
    # Note Section 4 rule: ONLY transform and opacity animate! Pure CSS @keyframes, NO <script>, NO external URLs.
    style_css = """
    <style>
      .swoosh { transform-origin: 90px 25px; animation: fr-swoosh 9s cubic-bezier(.2,1,.3,1) infinite; }
      .block { transform-origin: 95px 75px; animation: fr-block 9s cubic-bezier(.2,1,.3,1) infinite; }
      .play { transform-origin: 152px 72px; animation: fr-play 9s cubic-bezier(.2,1,.3,1) infinite; }
      .sparks { transform-origin: 190px 44px; animation: fr-sparks 9s steps(4, end) infinite; }
      .wipe { animation: fr-wipe 9s cubic-bezier(.2,1,.3,1) infinite; }
      .lt { animation-duration: 9s; animation-timing-function: steps(3, end); animation-iteration-count: infinite; }
      .lt-0 { animation-name: fr-l0; }
      .lt-1 { animation-name: fr-l1; }
      .lt-2 { animation-name: fr-l2; }
      .lt-3 { animation-name: fr-l3; }
      .lt-4 { animation-name: fr-l4; }
      .lt-5 { animation-name: fr-l5; }
      .lt-6 { animation-name: fr-l6; }

      /* 0.0-0.8s swoosh slides from left, holds 2.2-8.2s, resets 8.2-9.0s */
      @keyframes fr-swoosh {
        0% { opacity: 0; transform: translateX(-36px); }
        8.9% { opacity: 1; transform: translateX(0); }
        91.1% { opacity: 1; transform: translateX(0); }
        96%, 100% { opacity: 0; transform: translateX(-12px); }
      }
      /* 0.0-0.8s block rises from below */
      @keyframes fr-block {
        0% { opacity: 0; transform: translateY(24px); }
        8.9% { opacity: 1; transform: translateY(0); }
        91.1% { opacity: 1; transform: translateY(0); }
        96%, 100% { opacity: 0; transform: translateY(10px); }
      }
      /* 0.6-1.1s play stamps in (scale 0.6 -> 1.08 -> 1.0), subtle single press at 5.0s (55.5%) */
      @keyframes fr-play {
        0%, 6.5% { opacity: 0; transform: scale(0.6); }
        10.5% { opacity: 1; transform: scale(1.08); }
        12.5% { opacity: 1; transform: scale(1); }
        54.5% { opacity: 1; transform: scale(1); }
        56.0% { opacity: 1; transform: scale(0.92); }
        58.0% { opacity: 1; transform: scale(1); }
        91.1% { opacity: 1; transform: scale(1); }
        96%, 100% { opacity: 0; transform: scale(0.8); }
      }
      /* 0.6-1.1s two sparks flick in */
      @keyframes fr-sparks {
        0%, 7.2% { opacity: 0; transform: translate(-8px, 6px) scale(0.7); }
        12.2%, 91.1% { opacity: 1; transform: translate(0, 0) scale(1); }
        96%, 100% { opacity: 0; transform: translate(0, 0) scale(0.8); }
      }
      /* 1.0-1.6s cream halftone reveal strip wipes left-to-right across left edge */
      @keyframes fr-wipe {
        0%, 11.0% { opacity: 0.92; transform: translateX(0); }
        17.8% { opacity: 0; transform: translateX(130px); }
        91.1%, 100% { opacity: 0; transform: translateX(130px); }
      }
      /* 1.4-2.2s letters stamp in sequentially (50ms stagger), "ly" last in pink */
      @keyframes fr-l0 { 0%,15.5%{opacity:0;transform:translateY(8px)} 17.5%,91.1%{opacity:1;transform:none} 96%,100%{opacity:0} }
      @keyframes fr-l1 { 0%,16.1%{opacity:0;transform:translateY(8px)} 18.1%,91.1%{opacity:1;transform:none} 96%,100%{opacity:0} }
      @keyframes fr-l2 { 0%,16.7%{opacity:0;transform:translateY(8px)} 18.7%,91.1%{opacity:1;transform:none} 96%,100%{opacity:0} }
      @keyframes fr-l3 { 0%,17.2%{opacity:0;transform:translateY(8px)} 19.2%,91.1%{opacity:1;transform:none} 96%,100%{opacity:0} }
      @keyframes fr-l4 { 0%,17.8%{opacity:0;transform:translateY(8px)} 19.8%,91.1%{opacity:1;transform:none} 96%,100%{opacity:0} }
      @keyframes fr-l5 { 0%,19.0%{opacity:0;transform:translateY(10px) scale(0.9)} 21.5%,91.1%{opacity:1;transform:none} 96%,100%{opacity:0} }
      @keyframes fr-l6 { 0%,20.0%{opacity:0;transform:translateY(10px) scale(0.9)} 24.4%,91.1%{opacity:1;transform:none} 96%,100%{opacity:0} }

      @media (prefers-reduced-motion: reduce) {
        .swoosh, .block, .play, .sparks, .lt { animation: none !important; opacity: 1 !important; transform: none !important; }
        .wipe { animation: none !important; opacity: 0 !important; }
      }
    </style>"""

    anim_groups = (
        build_group_xml("swoosh", upper["swoosh"][0], None, cls="swoosh")
        + build_group_xml("block", upper["block"][0], None, cls="block")
        + '<rect class="wipe" x="52" y="2" width="58" height="56" fill="#FBF3E4" opacity="0"/>'
        + build_group_xml("play", upper["play"][0], upper["play"][1], cls="play")
        + build_group_xml("sparks", upper["spark1"][0] | upper["spark2"][0], upper["spark1"][1] | upper["spark2"][1], cls="sparks")
        + "".join(
            build_group_xml(f"letter-{ch}", mb, mp, cls=f"lt lt-{idx}")
            for idx, (ch, mb, mp) in enumerate(letters)
        )
    )
    banner_anim_svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{banner_w}" height="{banner_h}" viewBox="0 0 {banner_w} {banner_h}" shape-rendering="crispEdges">'
        f"{style_css}"
        f'<rect width="{banner_w}" height="{banner_h}" fill="{CREAM}"/>'
        f'<g transform="translate({tx:.2f} {ty:.2f}) scale({scale:.5f})">{anim_groups}</g>'
        f"</svg>"
    )
    (OUT_DIR / "framely-banner-animated.svg").write_text(banner_anim_svg, encoding="utf-8")

    # 5. Rasterized brand assets in assets/branding/: framely-banner.png, social-preview.png, favicon.svg/.ico, apple-touch-icon.png, og-image.png
    # Render clean high-res PIL image directly from the traced grid (exact same pixels!)
    traced_img = Image.new("RGBA", (gw * STEP, gh * STEP), (0, 0, 0, 0))
    td = ImageDraw.Draw(traced_img)
    for gy in range(gh):
        for gx in range(gw):
            if black_g[gy, gx]:
                td.rectangle([gx * STEP, gy * STEP, (gx + 1) * STEP - 1, (gy + 1) * STEP - 1], fill=BLACK_RGBA)
            elif pink_g[gy, gx]:
                td.rectangle([gx * STEP, gy * STEP, (gx + 1) * STEP - 1, (gy + 1) * STEP - 1], fill=PINK_RGBA)

    # Compute pixel similarity & IoU against original logo-full.png
    orig_resized = im.resize(traced_img.size, Image.Resampling.NEAREST)
    orig_arr = np.array(orig_resized).astype(float)
    traced_arr = np.array(traced_img).astype(float)
    # Foreground mask similarity (IoU) & RGB MAE on alpha union
    orig_fg = orig_arr[:, :, 3] > 96
    traced_fg = traced_arr[:, :, 3] > 96
    iou = float((orig_fg & traced_fg).sum()) / float((orig_fg | traced_fg).sum())
    # Normalized RGBA cosine / pixel similarity over cream background
    bg = np.array([251.0, 243.0, 228.0])
    orig_flat = orig_arr[:, :, :3] * (orig_arr[:, :, 3:4] / 255.0) + bg * (1.0 - orig_arr[:, :, 3:4] / 255.0)
    traced_flat = traced_arr[:, :, :3] * (traced_arr[:, :, 3:4] / 255.0) + bg * (1.0 - traced_arr[:, :, 3:4] / 255.0)
    pixel_sim = 1.0 - float(np.abs(orig_flat - traced_flat).mean() / 255.0)

    # Save static framely-banner.png (1280x360)
    b_im = Image.new("RGB", (1280, 360), CREAM_RGBA[:3])
    b_logo = traced_img.resize((int(traced_img.width * (308.0 / traced_img.height)), 308), Image.Resampling.NEAREST)
    b_im.paste(b_logo, ((1280 - b_logo.width) // 2, (360 - b_logo.height) // 2), b_logo)
    b_im.save(OUT_DIR / "framely-banner.png", "PNG", optimize=True)

    # Save social-preview.png (1280x640, cream, logo + tagline, < 1 MB)
    sp = Image.new("RGB", (1280, 640), CREAM_RGBA[:3])
    sd = ImageDraw.Draw(sp)
    sd.rectangle([28, 28, 1252, 612], outline=BLACK_RGBA[:3], width=6)
    sd.rectangle([28, 28, 1252, 46], fill=PINK_RGBA[:3], outline=BLACK_RGBA[:3], width=4)
    sp_logo = traced_img.resize((int(traced_img.width * (340.0 / traced_img.height)), 340), Image.Resampling.NEAREST)
    sp.paste(sp_logo, ((1280 - sp_logo.width) // 2, 108), sp_logo)
    try:
        font_tag = ImageFont.truetype("C:/Windows/Fonts/arialbd.ttf", 34)
    except Exception:
        font_tag = ImageFont.load_default()
    tagline = "Turn long videos into Shorts worth posting."
    tb = sd.textbbox((0, 0), tagline, font=font_tag)
    sd.text(((1280 - (tb[2] - tb[0])) // 2, 490), tagline, fill=BLACK_RGBA[:3], font=font_tag)
    sp.save(OUT_DIR / "social-preview.png", "PNG", optimize=True)

    # Save favicon.svg (vector mark inside cream square with black frame)
    ms = max(mx1 - mx0, my1 - my0)
    mpad = 8
    fdim = ms + mpad * 2
    fox = (fdim - (mx1 - mx0)) // 2 - mx0
    foy = (fdim - (my1 - my0)) // 2 - my0
    fav_groups = (
        build_group_xml("swoosh", upper["swoosh"][0], None, ox=fox, oy=foy)
        + build_group_xml("block", upper["block"][0], None, ox=fox, oy=foy)
        + build_group_xml("play", upper["play"][0], upper["play"][1], ox=fox, oy=foy)
        + build_group_xml("sparks", upper["spark1"][0] | upper["spark2"][0], upper["spark1"][1] | upper["spark2"][1], ox=fox, oy=foy)
    )
    fav_svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {fdim} {fdim}" shape-rendering="crispEdges">'
        f'<rect width="{fdim}" height="{fdim}" fill="{CREAM}"/>'
        f'<rect x="2" y="2" width="{fdim - 4}" height="{fdim - 4}" fill="none" stroke="{BLACK}" stroke-width="4"/>'
        f"{fav_groups}</svg>"
    )
    (OUT_DIR / "favicon.svg").write_text(fav_svg, encoding="utf-8")

    # Raster icons in assets/branding/: favicon.ico, apple-touch-icon.png, og-image.png
    mark_rgba = traced_img.crop((mx0 * STEP, my0 * STEP, mx1 * STEP, my1 * STEP))
    fav_png = Image.new("RGBA", (128, 128), CREAM_RGBA)
    ImageDraw.Draw(fav_png).rectangle([0, 0, 127, 127], outline=BLACK_RGBA, width=8)
    m_scale = min(88 / mark_rgba.width, 88 / mark_rgba.height)
    m_res = mark_rgba.resize((int(mark_rgba.width * m_scale), int(mark_rgba.height * m_scale)), Image.Resampling.NEAREST)
    fav_png.paste(m_res, ((128 - m_res.width) // 2, (128 - m_res.height) // 2), m_res)
    fav_png.save(OUT_DIR / "favicon.ico", format="ICO", sizes=[(16, 16), (32, 32), (48, 48)])

    apple = Image.new("RGBA", (180, 180), CREAM_RGBA)
    a_scale = min(132 / mark_rgba.width, 132 / mark_rgba.height)
    a_res = mark_rgba.resize((int(mark_rgba.width * a_scale), int(mark_rgba.height * a_scale)), Image.Resampling.NEAREST)
    apple.paste(a_res, ((180 - a_res.width) // 2, (180 - a_res.height) // 2), a_res)
    apple.convert("RGB").save(OUT_DIR / "apple-touch-icon.png", "PNG", optimize=True)

    og = Image.new("RGB", (1200, 630), CREAM_RGBA[:3])
    od = ImageDraw.Draw(og)
    od.rectangle([36, 36, 1164, 594], outline=BLACK_RGBA[:3], width=6)
    od.rectangle([36, 36, 1164, 54], fill=PINK_RGBA[:3], outline=BLACK_RGBA[:3], width=4)
    o_scale = min(760 / traced_img.width, 410 / traced_img.height)
    o_res = traced_img.resize((int(traced_img.width * o_scale), int(traced_img.height * o_scale)), Image.Resampling.NEAREST)
    og.paste(o_res, ((1200 - o_res.width) // 2, (630 - o_res.height) // 2 + 8), o_res)
    og.save(OUT_DIR / "og-image.png", "PNG", optimize=True)

    # Save side-by-side trace-vs-original comparison into local docs/branding-check/
    check_dir = ROOT / "docs" / "branding-check"
    check_dir.mkdir(parents=True, exist_ok=True)
    comp_w = orig_resized.width * 2 + 60
    comp_h = orig_resized.height + 100
    comp = Image.new("RGB", (comp_w, comp_h), CREAM_RGBA[:3])
    cd = ImageDraw.Draw(comp)
    cd.text((24, 18), "ORIGINAL: frontend/public/brand/logo-full.png", fill=BLACK_RGBA[:3], font=font_tag)
    cd.text((orig_resized.width + 44, 18), f"TRACED SVG GRID (IoU={iou:.3f}, PixelSim={pixel_sim*100:.2f}%)", fill=BLACK_RGBA[:3], font=font_tag)
    comp.paste(orig_resized, (20, 70), orig_resized)
    comp.paste(traced_img, (orig_resized.width + 40, 70), traced_img)
    comp.save(check_dir / "trace-vs-original.png", "PNG")

    print(f"Trace similarity: IoU={iou:.4f}, PixelSim={pixel_sim*100:.2f}%")
    for p in sorted(OUT_DIR.iterdir()):
        print(f"  {p.name}: {p.stat().st_size} bytes ({p.stat().st_size/1024:.1f} KB)")


if __name__ == "__main__":
    main()

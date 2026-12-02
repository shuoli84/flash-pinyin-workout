#!/usr/bin/env python3
"""
Bake Flash Pinyin Workout 4-Pose 2.5D Chibi Mega-Atlases (512x384 premultiplied RGBA + FMR1 u32-RLE).

Each pose atlas (512 x 384 = 0.75 MiB uncompressed, so all 4 poses = 3.0 MiB < 4.0 MiB host cap):
  - (0..384,   0..384): Main full-body chibi pose (384 x 384), clean matted premul RGBA,
                        unified character scale & unified ground contact baseline (GROUND_V).
  - (384..512, 0..128): 4-channel Weight Mask (128 x 128, straight RGBA bytes):
        R = Active arms / dumbbells / upper-body workout motion weight (0..255)
        G = Chest & core breathing / muscle pump weight (0..255)
        B = Head & spiky hair nod / sway weight (0..255)
        A = Headband / sparkle / shoulder highlight glow weight (0..255)
  - (384..512, 128..256): Expression Patch 0 — Natural cute blink eyes (128 x 128 premul RGBA)
  - (384..512, 256..384): Expression Patch 1 — Pumped happy/exertion eyes (128 x 128 premul RGBA)

Outputs:
  - assets/pose_{curl,press,pushup,flex}.rle
  - src/atlas_meta.rs (single Rust module with all 4 pose metadata constants)
  - dist/debug_inspect.png (visual QA sheet on dark & light checkerboards)
"""

from __future__ import annotations

import argparse
import collections
import math
import struct
from pathlib import Path
from typing import Dict, List, Tuple

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ATLAS_W = 512
ATLAS_H = 384
MAIN_SIZE = 384
PATCH_SIZE = 128
MASK_SIZE = 128

# Animated 3x3 sprite-sheet atlas (9 unique frames -> 16-step ping-pong loop)
ANIM_ATLAS_W = 512
ANIM_ATLAS_H = 512
ANIM_GRID_COLS = 3
ANIM_GRID_ROWS = 3
ANIM_TILE_SIZE = 170  # 3 * 170 = 510 <= 512
ANIM_FRAME_COUNT = 9

# Shared virtual crop square in source pixels so all 4 poses have identical chibi head/body scale.
UNIFIED_CROP_PX = 468
# Per-pose crop window calibrated by measured character body height (hair crown -> sole)
# & headband width so the MAIN CHARACTER'S BODY SIZE stays 100% identical across all 4 poses
# (standing body = 124px inside every 170px tile; extra headroom absorbs overhead press weights!).
ANIM_GIF_CROP_PX = {
    "curl": 563,    # body_h=411 -> 411/563*170 = 124.1px, band_w=139 -> 42.0px
    "press": 436,   # body_h=318 -> 318/436*170 = 124.0px, full_h=418 -> 163.0px (zero top clip!)
    "pushup": 571,  # band_w=141 -> 141/571*170 = 42.0px (matches standing head size 1:1!)
    "flex": 555,    # body_h=405 -> 405/555*170 = 124.1px, band_w=133 -> 40.7px
}
BOTTOM_MARGIN_MAIN = 8  # pixels above bottom of 384x384 slot
GROUND_V = (MAIN_SIZE - BOTTOM_MARGIN_MAIN) / float(MAIN_SIZE)

POSES = ["curl", "press", "pushup", "flex"]


def matte_rgb_array(
    rgb: np.ndarray, pose: str = "", bg_threshold: float = 236.0
) -> Tuple[np.ndarray, np.ndarray]:
    """
    Flood-fill matte pure white studio background plus enclosed white studio pockets
    (e.g., between bent arms/dumbbells and torso), while preserving interior white socks,
    sneaker toes, eye catchlights, and teeth, with soft fringe decontamination.
    """
    h, w, _ = rgb.shape

    corners = np.concatenate(
        [
            rgb[0:8, 0:8].reshape(-1, 3),
            rgb[0:8, w - 8 : w].reshape(-1, 3),
            rgb[h - 8 : h, 0:8].reshape(-1, 3),
            rgb[h - 8 : h, w - 8 : w].reshape(-1, 3),
        ],
        axis=0,
    )
    bg_color = np.median(corners, axis=0)

    diff = np.abs(rgb - bg_color[None, None, :])
    max_diff = np.max(diff, axis=2)
    l2_diff = np.sqrt(np.mean(diff * diff, axis=2))

    tol = max(10.0, 255.0 - bg_threshold)
    is_bg_cand = (max_diff <= tol) & (l2_diff <= tol * 0.78)

    bg_mask = np.zeros((h, w), dtype=bool)
    queue: collections.deque[Tuple[int, int]] = collections.deque()

    def try_push(y: int, x: int) -> None:
        if is_bg_cand[y, x] and not bg_mask[y, x]:
            bg_mask[y, x] = True
            queue.append((y, x))

    for x in range(w):
        try_push(0, x)
        try_push(h - 1, x)
    for y in range(h):
        try_push(y, 0)
        try_push(y, w - 1)

    while queue:
        cy, cx = queue.popleft()
        if cy > 0 and is_bg_cand[cy - 1, cx] and not bg_mask[cy - 1, cx]:
            bg_mask[cy - 1, cx] = True
            queue.append((cy - 1, cx))
        if cy + 1 < h and is_bg_cand[cy + 1, cx] and not bg_mask[cy + 1, cx]:
            bg_mask[cy + 1, cx] = True
            queue.append((cy + 1, cx))
        if cx > 0 and is_bg_cand[cy, cx - 1] and not bg_mask[cy, cx - 1]:
            bg_mask[cy, cx - 1] = True
            queue.append((cy, cx - 1))
        if cx + 1 < w and is_bg_cand[cy, cx + 1] and not bg_mask[cy, cx + 1]:
            bg_mask[cy, cx + 1] = True
            queue.append((cy, cx + 1))

    # Also detect enclosed pure-white studio background pockets (e.g. between bent arms/dumbbells & torso)
    # while keeping interior white socks/sneakers (bottom band), tiny eye catchlights, and teeth!
    strict_white = (max_diff <= 10.0) & (~bg_mask)
    ys_fg, xs_fg = np.nonzero(~bg_mask)
    if len(xs_fg) > 0:
        fy0, fy1 = int(ys_fg.min()), int(ys_fg.max())
        fx0, fx1 = int(xs_fg.min()), int(xs_fg.max())
        fh = max(1, fy1 - fy0)
        fw = max(1, fx1 - fx0)
        vis = np.zeros((h, w), dtype=bool)
        sw_ys, sw_xs = np.nonzero(strict_white)
        for sy, sx in zip(sw_ys, sw_xs):
            if vis[sy, sx]:
                continue
            q2 = collections.deque([(int(sy), int(sx))])
            vis[sy, sx] = True
            pts = []
            while q2:
                cy, cx = q2.popleft()
                pts.append((cy, cx))
                for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                    ny, nx = cy + dy, cx + dx
                    if 0 <= ny < h and 0 <= nx < w and strict_white[ny, nx] and not vis[ny, nx]:
                        vis[ny, nx] = True
                        q2.append((ny, nx))
            area = len(pts)
            if area < 45:
                continue
            cy_mean = sum(p[0] for p in pts) / area
            cx_mean = sum(p[1] for p in pts) / area
            rel_y = (cy_mean - fy0) / fh
            rel_x = (cx_mean - fx0) / fw
            if pose == "pushup" and rel_x < 0.42 and rel_y > 0.58:
                continue
            if pose != "pushup" and rel_y > 0.78:
                continue
            # Protect eyes catchlights & white grinning teeth inside the centered face oval
            if pose != "pushup" and 0.36 <= rel_x <= 0.64 and 0.20 <= rel_y <= 0.52:
                continue
            if pose == "pushup" and rel_x > 0.55 and rel_y < 0.65 and area < 120:
                continue
            for py, px in pts:
                bg_mask[py, px] = True
            pq = collections.deque(pts)
            while pq:
                cy, cx = pq.popleft()
                for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                    ny, nx = cy + dy, cx + dx
                    if 0 <= ny < h and 0 <= nx < w and is_bg_cand[ny, nx] and not bg_mask[ny, nx]:
                        bg_mask[ny, nx] = True
                        pq.append((ny, nx))

    fg_hard = ~bg_mask

    # Soft 2px boundary fringe anti-aliasing & white-halo decontamination
    bg_d1 = np.zeros_like(bg_mask)
    bg_d1[1:, :] |= bg_mask[:-1, :]
    bg_d1[:-1, :] |= bg_mask[1:, :]
    bg_d1[:, 1:] |= bg_mask[:, :-1]
    bg_d1[:, :-1] |= bg_mask[:, 1:]

    bg_d2 = bg_d1.copy()
    bg_d2[1:, :] |= bg_d1[:-1, :]
    bg_d2[:-1, :] |= bg_d1[1:, :]
    bg_d2[:, 1:] |= bg_d1[:, :-1]
    bg_d2[:, :-1] |= bg_d1[:, 1:]

    fringe = fg_hard & bg_d2
    alpha = fg_hard.astype(np.float32)

    lo = tol * 0.45
    hi = max(tol * 2.8, 56.0)
    soft_a = np.clip((max_diff - lo) / max(hi - lo, 1.0), 0.0, 1.0)
    ring1 = fg_hard & bg_d1
    ring2 = fringe & (~ring1)
    alpha[ring1] = np.minimum(alpha[ring1], soft_a[ring1])
    alpha[ring2] = np.minimum(alpha[ring2], np.clip(soft_a[ring2] * 1.45 + 0.15, 0.0, 1.0))

    clean_rgb = rgb.copy()
    semi = (alpha > 0.02) & (alpha < 0.995) & fringe
    if np.any(semi):
        a_semi = alpha[semi, None]
        decontam = (rgb[semi] - (1.0 - a_semi) * bg_color[None, :]) / np.maximum(a_semi, 0.12)
        clean_rgb[semi] = np.clip(decontam, 0.0, 255.0)

    clean_rgb[alpha <= 0.01] = 0.0
    alpha[alpha <= 0.01] = 0.0

    a_img = Image.fromarray(np.round(alpha * 255.0).astype(np.uint8), mode="L")
    a_smooth = np.asarray(a_img.filter(ImageFilter.GaussianBlur(radius=0.4)), dtype=np.float32) / 255.0
    alpha = np.where(fg_hard & (~fringe), 1.0, np.where(bg_mask, 0.0, a_smooth))

    return clean_rgb, np.clip(alpha, 0.0, 1.0)


def load_rgba_or_matte(
    path: Path, pose: str = "", bg_threshold: float = 236.0
) -> Tuple[np.ndarray, np.ndarray]:
    img = Image.open(path)
    if img.mode == "RGBA":
        arr = np.asarray(img, dtype=np.float32)
        a = arr[:, :, 3] / 255.0
        if np.mean(a < 0.05) > 0.03:
            return arr[:, :, :3], np.clip(a, 0.0, 1.0)
    rgb = np.asarray(img.convert("RGB"), dtype=np.float32)
    return matte_rgb_array(rgb, pose=pose, bg_threshold=bg_threshold)


def premul_rgba_u8(rgb: np.ndarray, alpha: np.ndarray) -> np.ndarray:
    a = np.clip(alpha, 0.0, 1.0)
    pm = np.empty((rgb.shape[0], rgb.shape[1], 4), dtype=np.uint8)
    pm[:, :, :3] = np.clip(np.round(rgb * a[:, :, None]), 0, 255).astype(np.uint8)
    pm[:, :, 3] = np.clip(np.round(a * 255.0), 0, 255).astype(np.uint8)
    return pm


def resize_premul(rgba_u8: np.ndarray, target_w: int, target_h: int) -> np.ndarray:
    img = Image.fromarray(rgba_u8, mode="RGBA")
    resized = img.resize((target_w, target_h), Image.Resampling.LANCZOS)
    arr = np.asarray(resized, dtype=np.uint8).copy()
    a = arr[:, :, 3:4]
    arr[:, :, :3] = np.minimum(arr[:, :, :3], a)
    return arr


def place_unified_square(
    rgb: np.ndarray,
    alpha: np.ndarray,
    crop_size: int = UNIFIED_CROP_PX,
    bottom_margin_main: int = BOTTOM_MARGIN_MAIN,
) -> np.ndarray:
    """
    Centers the character horizontally inside a `crop_size x crop_size` transparent square,
    anchors its feet/hands cleanly at `GROUND_V`, and resizes to `MAIN_SIZE x MAIN_SIZE` premul RGBA.
    """
    h, w = alpha.shape
    ys, xs = np.nonzero(alpha > 0.12)
    if len(xs) == 0:
        return np.zeros((MAIN_SIZE, MAIN_SIZE, 4), dtype=np.uint8)

    # Use core body center (weight pixels more strongly in central band) so stray sparkles don't shift center
    x0, x1 = int(xs.min()), int(xs.max()) + 1
    y1 = int(ys.max()) + 1
    cx = 0.5 * (x0 + x1)

    bottom_margin_src = int(round(bottom_margin_main * (crop_size / float(MAIN_SIZE))))
    dst_y1 = crop_size - bottom_margin_src
    src_y0 = y1 - dst_y1
    src_x0 = int(round(cx - crop_size * 0.5))

    pm_src = premul_rgba_u8(rgb, alpha)
    canvas = np.zeros((crop_size, crop_size, 4), dtype=np.uint8)

    # Copy overlapping rectangle safely
    sx0 = max(0, src_x0)
    sy0 = max(0, src_y0)
    sx1 = min(w, src_x0 + crop_size)
    sy1 = min(h, src_y0 + crop_size)

    dx0 = sx0 - src_x0
    dy0 = sy0 - src_y0
    dx1 = dx0 + (sx1 - sx0)
    dy1 = dy0 + (sy1 - sy0)

    if sx1 > sx0 and sy1 > sy0:
        canvas[dy0:dy1, dx0:dx1] = pm_src[sy0:sy1, sx0:sx1]

    return resize_premul(canvas, MAIN_SIZE, MAIN_SIZE)


def detect_headband_and_face(main_pm: np.ndarray, pose: str) -> Tuple[float, float, float, float, float, float]:
    """
    Detects the largest vivid orange-red headband connected component in normalized [0..1]
    main UV space, then derives the exact face patch rect (u0, v0, uw, vh) & eye center.
    """
    a = main_pm[:, :, 3].astype(np.float32) / 255.0
    safe_a = np.maximum(a, 1e-4)
    rgb = np.clip(main_pm[:, :, :3].astype(np.float32) / safe_a[:, :, None], 0.0, 255.0)
    r, g, b = rgb[:, :, 0], rgb[:, :, 1], rgb[:, :, 2]

    # Headband is vivid saturated orange-red (exclude warm peach skin & bottom sneakers)
    yy, _ = np.mgrid[0:MAIN_SIZE, 0:MAIN_SIZE]
    upper_limit = int(MAIN_SIZE * (0.58 if pose == "pushup" else 0.36))
    is_band = (
        (a > 0.8)
        & (yy < upper_limit)
        & (r > 200)
        & (g < 115)
        & (b < 75)
        & ((r - g) > 105)
    )

    # Keep only the largest connected component (the headband itself)
    visited = np.zeros((MAIN_SIZE, MAIN_SIZE), dtype=bool)
    bys, bxs = np.nonzero(is_band)
    best_pts: List[Tuple[int, int]] = []
    for y0, x0 in zip(bys, bxs):
        if visited[y0, x0]:
            continue
        q = collections.deque([(int(y0), int(x0))])
        visited[y0, x0] = True
        pts = []
        while q:
            cy, cx = q.popleft()
            pts.append((cy, cx))
            for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                ny, nx = cy + dy, cx + dx
                if 0 <= ny < MAIN_SIZE and 0 <= nx < MAIN_SIZE and is_band[ny, nx] and not visited[ny, nx]:
                    visited[ny, nx] = True
                    q.append((ny, nx))
        if len(pts) > len(best_pts):
            best_pts = pts

    if len(best_pts) < 40:
        return (0.34, 0.24, 0.32, 0.26, 0.50, 0.34)

    pxs = [p[1] for p in best_pts]
    pys = [p[0] for p in best_pts]
    bx0, bx1 = min(pxs) / float(MAIN_SIZE), max(pxs) / float(MAIN_SIZE)
    by0, by1 = min(pys) / float(MAIN_SIZE), max(pys) / float(MAIN_SIZE)
    bcx = 0.5 * (bx0 + bx1)
    bw = bx1 - bx0

    # Face patch starts right at bottom of headband and covers eyebrows, eyes, cheeks, and mouth
    if pose == "pushup":
        eye_cx = bcx + 0.014
        eye_cy = by1 + 0.036
        fw = max(bw * 1.04, 0.25)
        fh = fw * 0.78
        u0 = np.clip(eye_cx - fw * 0.50, 0.02, 0.98 - fw)
        v0 = np.clip(eye_cy - fh * 0.42, 0.02, 0.98 - fh)
    else:
        eye_cx = bcx
        eye_cy = by1 + 0.055
        fw = max(bw * 1.02, 0.25)
        fh = fw * 0.78
        u0 = np.clip(eye_cx - fw * 0.50, 0.02, 0.98 - fw)
        v0 = np.clip(eye_cy - fh * 0.44, 0.02, 0.98 - fh)

    return (float(u0), float(v0), float(fw), float(fh), float(eye_cx), float(eye_cy))


def build_weight_mask(
    main_pm: np.ndarray,
    pose: str,
    eye_cx: float,
    eye_cy: float,
) -> np.ndarray:
    """
    Builds a smooth 128x128 4-channel weight mask (straight RGBA u8):
      R = active workout limbs/dumbbells (or upper-body push-up lift)
      G = chest / core breathing & pump swell
      B = head & spiky hair sway/nod
      A = headband / sparkle / shoulder highlight emissive glow
    """
    small_pm = resize_premul(main_pm, MASK_SIZE, MASK_SIZE)
    a = small_pm[:, :, 3].astype(np.float32) / 255.0
    safe_a = np.maximum(a, 1e-4)
    rgb = np.clip(small_pm[:, :, :3].astype(np.float32) / safe_a[:, :, None], 0.0, 255.0)
    r, g, b = rgb[:, :, 0], rgb[:, :, 1], rgb[:, :, 2]

    yy, xx = np.mgrid[0:MASK_SIZE, 0:MASK_SIZE]
    u = (xx + 0.5) / MASK_SIZE
    v = (yy + 0.5) / MASK_SIZE

    def gauss2d(cx: float, cy: float, sx: float, sy: float) -> np.ndarray:
        return np.exp(-0.5 * (((u - cx) / sx) ** 2 + ((v - cy) / sy) ** 2))

    def smoothstep(edge0: float, edge1: float, x: np.ndarray) -> np.ndarray:
        if edge0 > edge1:
            t = np.clip((edge0 - x) / max(edge0 - edge1, 1e-5), 0.0, 1.0)
        else:
            t = np.clip((x - edge0) / max(edge1 - edge0, 1e-5), 0.0, 1.0)
        return t * t * (3.0 - 2.0 * t)

    # Keep feet anchored strictly to ground baseline
    foot_anchor = smoothstep(0.95, 0.78, v)

    if pose == "curl":
        # Both arms + dumbbells outside central torso column
        w_arm_l = smoothstep(0.41, 0.28, u) * smoothstep(0.42, 0.54, v) * smoothstep(0.90, 0.78, v)
        w_arm_r = smoothstep(0.57, 0.68, u) * smoothstep(0.32, 0.44, v) * smoothstep(0.80, 0.66, v)
        w_r = np.clip(np.maximum(w_arm_l, w_arm_r), 0.0, 1.0)
        w_g = gauss2d(0.50, 0.60, 0.14, 0.13) * foot_anchor
        w_b = gauss2d(eye_cx, eye_cy - 0.05, 0.18, 0.17) * smoothstep(0.52, 0.38, v)
    elif pose == "press":
        # Raised arms + overhead dumbbells in upper side wings
        w_arms = smoothstep(0.14, 0.24, np.abs(u - 0.50)) * smoothstep(0.62, 0.44, v)
        w_r = np.clip(w_arms, 0.0, 1.0)
        w_g = gauss2d(0.50, 0.60, 0.15, 0.13) * foot_anchor
        w_b = gauss2d(eye_cx, eye_cy - 0.05, 0.17, 0.16) * smoothstep(0.52, 0.38, v)
    elif pose == "pushup":
        # Smooth push-up lever: anchored at back toes (u ~ 0.18) and palms (v > 0.88),
        # strongest vertical dip/press on shoulders, chest, torso, and head!
        from_toes = smoothstep(0.16, 0.58, u)
        above_palms = smoothstep(0.94, 0.76, v)
        w_r = np.clip(from_toes * above_palms, 0.0, 1.0)
        w_g = gauss2d(0.54, 0.66, 0.16, 0.14) * above_palms
        w_b = gauss2d(eye_cx, eye_cy - 0.04, 0.18, 0.16) * smoothstep(0.70, 0.52, v)
    else:  # flex
        # Flexing biceps & fists on left/right sides + proud chest swell
        w_arms = smoothstep(0.14, 0.25, np.abs(u - 0.50)) * smoothstep(0.24, 0.36, v) * smoothstep(0.72, 0.58, v)
        w_r = np.clip(w_arms, 0.0, 1.0)
        w_g = gauss2d(0.50, 0.58, 0.18, 0.15) * foot_anchor
        w_b = gauss2d(eye_cx, eye_cy - 0.05, 0.18, 0.17) * smoothstep(0.52, 0.38, v)

    # Channel A: vivid orange headband + golden sparkles + bright bicep highlights
    is_band = (a > 0.5) & (v < 0.60) & (r > 180) & (g < 130) & (b < 90) & ((r - g) > 70)
    is_sparkle = (a > 0.3) & (r > 210) & (g > 175) & (b < 135) & ((r - b) > 90)
    is_sweat = (a > 0.3) & (b > 190) & (g > 180) & (r < 175)
    is_skin_hi = (a > 0.7) & (v > 0.42) & (v < 0.78) & (r > 235) & (g > 195) & (b > 155)
    w_a = np.clip(
        is_band.astype(np.float32) * 0.75
        + is_sparkle.astype(np.float32) * 1.0
        + is_sweat.astype(np.float32) * 0.65
        + is_skin_hi.astype(np.float32) * 0.55,
        0.0,
        1.0,
    )

    def blur_ch(ch: np.ndarray, radius: float) -> np.ndarray:
        im = Image.fromarray(np.clip(np.round(ch * 255.0), 0, 255).astype(np.uint8), mode="L")
        return np.asarray(im.filter(ImageFilter.GaussianBlur(radius=radius)), dtype=np.uint8)

    mask = np.zeros((MASK_SIZE, MASK_SIZE, 4), dtype=np.uint8)
    mask[:, :, 0] = blur_ch(w_r, 3.0)
    mask[:, :, 1] = blur_ch(w_g, 3.5)
    mask[:, :, 2] = blur_ch(w_b, 3.0)
    mask[:, :, 3] = blur_ch(w_a, 1.5)
    return mask


def synthesize_expression_patches(
    main_pm: np.ndarray,
    face_rect: Tuple[float, float, float, float],
    pose: str,
) -> Tuple[np.ndarray, np.ndarray]:
    """
    Extracts the face region (128x128) and synthesizes two ultra-clean pixel-aligned cartoon
    expression patches using the exact sampled skin & ink colors from the character's face:
      - Patch 0: Cute natural blink (closed curved eyelashes ⌒ ⌒)
      - Patch 1: Pumped happy smile eyes (^ ^) for commits / flex / cheer
    """
    u0, v0, uw, vh = face_rect
    x0 = int(round(u0 * MAIN_SIZE))
    y0 = int(round(v0 * MAIN_SIZE))
    x1 = int(round((u0 + uw) * MAIN_SIZE))
    y1 = int(round((v0 + vh) * MAIN_SIZE))
    x0, y0 = max(0, x0), max(0, y0)
    x1, y1 = min(MAIN_SIZE, max(x0 + 8, x1)), min(MAIN_SIZE, max(y0 + 8, y1))

    crop = main_pm[y0:y1, x0:x1]
    base_patch = resize_premul(crop, PATCH_SIZE, PATCH_SIZE)

    # Un-premultiply for clean editing
    pa = base_patch[:, :, 3].astype(np.float32) / 255.0
    safe_a = np.maximum(pa, 1e-4)
    prgb = np.clip(base_patch[:, :, :3].astype(np.float32) / safe_a[:, :, None], 0.0, 255.0)

    # Detect skin color (median warm peach pixels in center of patch)
    is_skin = (
        (pa > 0.9)
        & (prgb[:, :, 0] > 205)
        & (prgb[:, :, 1] > 140)
        & (prgb[:, :, 1] < 210)
        & (prgb[:, :, 2] > 95)
        & (prgb[:, :, 2] < 175)
        & ((prgb[:, :, 0] - prgb[:, :, 2]) > 55)
    )
    if np.sum(is_skin) > 40:
        skin_col = tuple(int(round(c)) for c in np.median(prgb[is_skin], axis=0))
    else:
        skin_col = (248, 192, 138)

    # Locate the two dark oval eyes inside the central eye band of the face patch
    is_dark_eye = (
        (pa > 0.85)
        & (prgb[:, :, 0] < 65)
        & (prgb[:, :, 1] < 60)
        & (prgb[:, :, 2] < 65)
    )
    yy, xx = np.mgrid[0:PATCH_SIZE, 0:PATCH_SIZE]

    # Search left eye & right eye in middle horizontal band (below eyebrows, above blush/mouth)
    if pose == "pushup":
        # Push-up head is tilted slightly clockwise (~14 deg)
        l_zone = is_dark_eye & (xx >= 22) & (xx <= 62) & (yy >= 30) & (yy <= 78)
        r_zone = is_dark_eye & (xx >= 66) & (xx <= 112) & (yy >= 40) & (yy <= 90)
    else:
        l_zone = is_dark_eye & (xx >= 18) & (xx <= 58) & (yy >= 32) & (yy <= 76)
        r_zone = is_dark_eye & (xx >= 70) & (xx <= 110) & (yy >= 32) & (yy <= 76)

    def eye_bbox(mask: np.ndarray, default: Tuple[int, int, int, int]) -> Tuple[int, int, int, int]:
        ys, xs = np.nonzero(mask)
        if len(xs) < 16:
            return default
        # Keep the largest connected component inside the zone so eyebrows are excluded
        h, w = mask.shape
        visited = np.zeros((h, w), dtype=bool)
        best = None
        for y, x in zip(ys, xs):
            if visited[y, x]:
                continue
            q = collections.deque([(int(y), int(x))])
            visited[y, x] = True
            pts = []
            while q:
                cy, cx = q.popleft()
                pts.append((cy, cx))
                for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                    ny, nx = cy + dy, cx + dx
                    if 0 <= ny < h and 0 <= nx < w and mask[ny, nx] and not visited[ny, nx]:
                        visited[ny, nx] = True
                        q.append((ny, nx))
            # Prefer components taller than wide (oval chibi eyes) rather than flat tilted eyebrows
            pys = [p[0] for p in pts]
            pxs = [p[1] for p in pts]
            eh = max(pys) - min(pys) + 1
            ew = max(pxs) - min(pxs) + 1
            score = len(pts) * (1.4 if eh >= ew * 0.85 else 0.45)
            if best is None or score > best[0]:
                best = (score, min(pxs), min(pys), max(pxs), max(pys))
        if best is None:
            return default
        return (best[1], best[2], best[3], best[4])

    le = eye_bbox(l_zone, (30, 40, 48, 64))
    re = eye_bbox(r_zone, (80, 40, 98, 64))

    ink_col = (34, 24, 22)

    def make_patch(mode: str) -> np.ndarray:
        img = Image.fromarray(np.round(prgb).astype(np.uint8), mode="RGB")
        draw = ImageDraw.Draw(img)
        for ex0, ey0, ex1, ey1 in (le, re):
            # Cover original oval eye cleanly with sampled skin color
            draw.ellipse((ex0 - 2, ey0 - 2, ex1 + 2, ey1 + 2), fill=skin_col)
            ecx = 0.5 * (ex0 + ex1)
            ecy = 0.5 * (ey0 + ey1)
            ew = max(12.0, ex1 - ex0)
            if mode == "blink":
                # Gentle downward closed eyelid curve (u-shape relaxed blink)
                pts = []
                for k in range(13):
                    t = k / 12.0
                    px = ecx + (t - 0.5) * ew * 1.15
                    py = ecy + 2.5 + math.sin(t * math.pi) * 4.5
                    pts.append((px, py))
                draw.line(pts, fill=ink_col, width=5, joint="curve")
            else:
                # Energetic happy curved smile eyes (^ ^)
                pts = []
                for k in range(13):
                    t = k / 12.0
                    px = ecx + (t - 0.5) * ew * 1.25
                    py = ecy + 4.5 - math.sin(t * math.pi) * 8.5
                    pts.append((px, py))
                draw.line(pts, fill=ink_col, width=5, joint="curve")

        out_rgb = np.asarray(img, dtype=np.float32)
        return premul_rgba_u8(out_rgb, pa)

    return make_patch("blink"), make_patch("happy")


def encode_fmr1_rle(atlas_rgba: np.ndarray) -> bytes:
    """Encodes a premultiplied RGBA array into FMR1 u32-RLE stream (exact flash-mascot format)."""
    h, w, c = atlas_rgba.shape
    assert c == 4
    pixels = np.ascontiguousarray(atlas_rgba).reshape(-1, 4)
    u32 = pixels.view(np.uint32).reshape(-1)
    n = len(u32)

    out = bytearray()
    out.extend(b"FMR1")
    out.extend(struct.pack("<HH", w, h))

    i = 0
    while i < n:
        # Check repeat run of >= 2 identical pixels
        if i + 1 < n and u32[i] == u32[i + 1]:
            val = u32[i]
            j = i + 2
            limit = min(n, i + 128)
            while j < limit and u32[j] == val:
                j += 1
            count = j - i
            out.append(0x80 | (count - 1))
            out.extend(pixels[i].tobytes())
            i = j
        else:
            # Literal run up to 128 pixels, stopping before a repeat run of >= 3
            j = i + 1
            limit = min(n, i + 128)
            while j < limit:
                if j + 2 < n and u32[j] == u32[j + 1] == u32[j + 2]:
                    break
                j += 1
            count = j - i
            out.append(count - 1)
            out.extend(pixels[i:j].tobytes())
            i = j

    return bytes(out)


def composite_on_checker(pm: np.ndarray, dark: bool) -> Image.Image:
    h, w, _ = pm.shape
    yy, xx = np.mgrid[0:h, 0:w]
    tile = ((xx // 16) + (yy // 16)) % 2
    bg = np.empty((h, w, 3), dtype=np.float32)
    if dark:
        bg[tile == 0] = (24, 29, 40)
        bg[tile == 1] = (34, 41, 56)
    else:
        bg[tile == 0] = (244, 246, 250)
        bg[tile == 1] = (226, 232, 240)
    a = pm[:, :, 3:4].astype(np.float32) / 255.0
    out = pm[:, :, :3].astype(np.float32) + bg * (1.0 - a)
    return Image.fromarray(np.clip(np.round(out), 0, 255).astype(np.uint8), mode="RGB")


def bake_animated_gif_atlas(
    pose: str,
    gif_path: Path,
    out_rle: Path,
    debug_sheet_path: Path | None,
) -> Tuple[int, Tuple[float, float, float, float, float, float]]:
    """
    Extracts the 9 unique keyframes (frames 0..8) from a Codex-generated looping
    `<pose>_anim.gif`, mattes each cleanly, aligns EVERY frame using a single shared
    (cx, y_ground) anchor onto the exact same unified chibi scale & `GROUND_V` baseline,
    and packs them into a 512x512 3x3 sprite-sheet atlas (each tile 170x170 premul RGBA).
    """
    gif = Image.open(gif_path)
    n_frames = getattr(gif, "n_frames", 1)
    if n_frames < ANIM_FRAME_COUNT:
        raise SystemExit(f"Expected >= {ANIM_FRAME_COUNT} frames in {gif_path}, got {n_frames}")

    matted_frames: List[Tuple[np.ndarray, np.ndarray]] = []
    # Compute shared horizontal center and ground baseline from frame 0 so ALL 9 frames
    # remain 100% pixel-locked on sneakers/hands with ZERO jitter!
    shared_cx: float | None = None
    shared_y1: int | None = None

    for idx in range(ANIM_FRAME_COUNT):
        gif.seek(idx)
        rgb = np.asarray(gif.convert("RGB"), dtype=np.float32)
        clean_rgb, alpha = matte_rgb_array(rgb, pose=pose)
        matted_frames.append((clean_rgb, alpha))
        if idx == 0:
            ys, xs = np.nonzero(alpha > 0.12)
            shared_y1 = int(ys.max()) + 1
            if pose != "pushup":
                # Anchor horizontal center on the midpoint of both sneakers (bottom 15%)
                # so asymmetric dumbbells/arms NEVER shift the character left/right on pose switch!
                shoe_band = (alpha > 0.12) & (np.arange(alpha.shape[0])[:, None] >= shared_y1 - 55)
                _, sxs = np.nonzero(shoe_band)
                shared_cx = 0.5 * (float(sxs.min()) + float(sxs.max()) + 1.0)
            else:
                shared_cx = 0.5 * (float(xs.min()) + float(xs.max()) + 1.0)

    assert shared_cx is not None and shared_y1 is not None
    gif_crop_px = ANIM_GIF_CROP_PX.get(pose, UNIFIED_CROP_PX)
    bottom_margin_src = int(round((1.0 - GROUND_V) * gif_crop_px))
    dst_y1 = gif_crop_px - bottom_margin_src
    src_y0 = shared_y1 - dst_y1
    src_x0 = int(round(shared_cx - gif_crop_px * 0.5))

    atlas = np.zeros((ANIM_ATLAS_H, ANIM_ATLAS_W, 4), dtype=np.uint8)
    first_main_384 = None

    for idx, (clean_rgb, alpha) in enumerate(matted_frames):
        h, w = alpha.shape
        pm_src = premul_rgba_u8(clean_rgb, alpha)
        canvas = np.zeros((gif_crop_px, gif_crop_px, 4), dtype=np.uint8)

        sx0 = max(0, src_x0)
        sy0 = max(0, src_y0)
        sx1 = min(w, src_x0 + gif_crop_px)
        sy1 = min(h, src_y0 + gif_crop_px)

        dx0 = sx0 - src_x0
        dy0 = sy0 - src_y0
        dx1 = dx0 + (sx1 - sx0)
        dy1 = dy0 + (sy1 - sy0)
        if sx1 > sx0 and sy1 > sy0:
            canvas[dy0:dy1, dx0:dx1] = pm_src[sy0:sy1, sx0:sx1]

        if idx == 0:
            first_main_384 = resize_premul(canvas, MAIN_SIZE, MAIN_SIZE)

        tile = resize_premul(canvas, ANIM_TILE_SIZE, ANIM_TILE_SIZE)
        col = idx % ANIM_GRID_COLS
        row = idx // ANIM_GRID_COLS
        tx = col * ANIM_TILE_SIZE
        ty = row * ANIM_TILE_SIZE
        atlas[ty : ty + ANIM_TILE_SIZE, tx : tx + ANIM_TILE_SIZE] = tile

    rle_bytes = encode_fmr1_rle(atlas)
    out_rle.write_bytes(rle_bytes)
    assert first_main_384 is not None
    face_meta = detect_headband_and_face(first_main_384, pose)

    if debug_sheet_path is not None:
        debug_sheet_path.parent.mkdir(parents=True, exist_ok=True)
        dark_img = composite_on_checker(atlas, dark=True)
        draw = ImageDraw.Draw(dark_img)
        for r in range(ANIM_GRID_ROWS):
            gy = r * ANIM_TILE_SIZE + int(round(GROUND_V * ANIM_TILE_SIZE))
            draw.line([(0, gy), (ANIM_ATLAS_W, gy)], fill=(249, 115, 22), width=1)
        dark_img.save(debug_sheet_path)
        print(f"Wrote {pose} 3x3 animated sheet QA -> {debug_sheet_path}")

    return len(rle_bytes), face_meta


def main() -> None:
    parser = argparse.ArgumentParser(description="Bake 4-pose Flash Pinyin Workout Mega-Atlases")
    parser.add_argument("--art-dir", type=Path, default=Path("art"))
    parser.add_argument("--out-dir", type=Path, default=Path("assets"))
    parser.add_argument("--meta-rs", type=Path, default=Path("src/atlas_meta.rs"))
    parser.add_argument("--debug-preview", type=Path, default=Path("dist/debug_inspect.png"))
    args = parser.parse_args()

    args.out_dir.mkdir(parents=True, exist_ok=True)
    args.meta_rs.parent.mkdir(parents=True, exist_ok=True)

    meta_entries: Dict[str, Tuple[float, float, float, float, float, float, bool]] = {}
    qa_rows: List[Image.Image] = []
    total_rle_bytes = 0
    total_gpu_bytes = 0

    for pose in POSES:
        gif_path = args.art_dir / f"{pose}_anim.gif"
        if gif_path.exists():
            rle_path = args.out_dir / f"pose_{pose}.rle"
            debug_sheet = (
                args.debug_preview.parent / f"debug_inspect_{pose}_sheet.png"
                if args.debug_preview
                else None
            )
            rle_len, fmeta = bake_animated_gif_atlas(pose, gif_path, rle_path, debug_sheet)
            total_rle_bytes += rle_len
            total_gpu_bytes += ANIM_ATLAS_W * ANIM_ATLAS_H * 4
            meta_entries[pose] = (*fmeta, True)
            print(
                f"[{pose:6s}] baked 9-frame 512x512 animated sheet {rle_path} ({rle_len / 1024:.1f} KiB) "
                f"from {gif_path}"
            )
            continue

        src_path = args.art_dir / f"pose_{pose}.png"
        if not src_path.exists():
            raise SystemExit(f"Missing artwork: {src_path}")

        rgb, alpha = load_rgba_or_matte(src_path, pose=pose)
        main_pm = place_unified_square(rgb, alpha)
        u0, v0, uw, vh, eye_cx, eye_cy = detect_headband_and_face(main_pm, pose)
        meta_entries[pose] = (u0, v0, uw, vh, eye_cx, eye_cy, False)

        weight_mask = build_weight_mask(main_pm, pose, eye_cx, eye_cy)
        blink_pm, happy_pm = synthesize_expression_patches(main_pm, (u0, v0, uw, vh), pose)

        # Pack 512 x 384 Mega-Atlas
        atlas = np.zeros((ATLAS_H, ATLAS_W, 4), dtype=np.uint8)
        atlas[0:MAIN_SIZE, 0:MAIN_SIZE] = main_pm
        atlas[0:MASK_SIZE, MAIN_SIZE:ATLAS_W] = weight_mask
        atlas[MASK_SIZE : MASK_SIZE + PATCH_SIZE, MAIN_SIZE:ATLAS_W] = blink_pm
        atlas[MASK_SIZE + PATCH_SIZE : ATLAS_H, MAIN_SIZE:ATLAS_W] = happy_pm

        rle_bytes = encode_fmr1_rle(atlas)
        total_rle_bytes += len(rle_bytes)
        total_gpu_bytes += ATLAS_W * ATLAS_H * 4
        rle_path = args.out_dir / f"pose_{pose}.rle"
        rle_path.write_bytes(rle_bytes)
        print(
            f"[{pose:6s}] baked {rle_path} ({len(rle_bytes) / 1024:.1f} KiB) "
            f"face=({u0:.3f},{v0:.3f},{uw:.3f},{vh:.3f}) eye=({eye_cx:.3f},{eye_cy:.3f})"
        )

        row = Image.new("RGB", (MAIN_SIZE * 2 + 256, MAIN_SIZE), (18, 22, 30))
        row.paste(composite_on_checker(main_pm, dark=True), (0, 0))
        row.paste(composite_on_checker(main_pm, dark=False), (MAIN_SIZE, 0))
        mask_rgb = Image.fromarray(weight_mask[:, :, :3], mode="RGB").resize((128, 128))
        glow_vis = Image.fromarray(np.repeat(weight_mask[:, :, 3:4], 3, axis=2), mode="RGB")
        row.paste(mask_rgb, (MAIN_SIZE * 2, 0))
        row.paste(glow_vis, (MAIN_SIZE * 2 + 128, 0))
        row.paste(composite_on_checker(blink_pm, dark=True), (MAIN_SIZE * 2, 128))
        row.paste(composite_on_checker(happy_pm, dark=True), (MAIN_SIZE * 2 + 128, 128))
        draw = ImageDraw.Draw(row)
        gy = int(round(GROUND_V * MAIN_SIZE))
        draw.line([(0, gy), (MAIN_SIZE * 2, gy)], fill=(249, 115, 22), width=2)
        qa_rows.append(row)

    gpu_mib = total_gpu_bytes / (1024 * 1024)
    print(
        f"Total RLE size across 4 poses: {total_rle_bytes / 1024:.1f} KiB "
        f"(uncompressed GPU budget: {gpu_mib:.2f} MiB / 4.00 MiB)"
    )

    # Write Rust metadata constants
    lines = [
        "// Auto-generated by scripts/bake-workout-atlas.py — DO NOT EDIT BY HAND.",
        f"pub const ATLAS_W: u32 = {ATLAS_W};",
        f"pub const ATLAS_H: u32 = {ATLAS_H};",
        f"pub const MAIN_SIZE: u32 = {MAIN_SIZE};",
        f"pub const GROUND_V: f32 = {GROUND_V:.5};",
        f"pub const ANIM_ATLAS_W: u32 = {ANIM_ATLAS_W};",
        f"pub const ANIM_ATLAS_H: u32 = {ANIM_ATLAS_H};",
        f"pub const ANIM_GRID_COLS: u32 = {ANIM_GRID_COLS};",
        f"pub const ANIM_GRID_ROWS: u32 = {ANIM_GRID_ROWS};",
        f"pub const ANIM_TILE_SIZE: u32 = {ANIM_TILE_SIZE};",
        f"pub const ANIM_FRAME_COUNT: u32 = {ANIM_FRAME_COUNT};",
        "",
        "#[derive(Clone, Copy, Debug)]",
        "pub struct PoseMeta {",
        "    pub face_u0: f32,",
        "    pub face_v0: f32,",
        "    pub face_uw: f32,",
        "    pub face_vh: f32,",
        "    pub eye_cx: f32,",
        "    pub eye_cy: f32,",
        "    pub is_animated: bool,",
        "}",
        "",
    ]
    for pose in POSES:
        u0, v0, uw, vh, ecx, ecy, is_anim = meta_entries[pose]
        const_name = f"META_{pose.upper()}"
        lines.extend(
            [
                f"pub const {const_name}: PoseMeta = PoseMeta {{",
                f"    face_u0: {u0:.5},",
                f"    face_v0: {v0:.5},",
                f"    face_uw: {uw:.5},",
                f"    face_vh: {vh:.5},",
                f"    eye_cx: {ecx:.5},",
                f"    eye_cy: {ecy:.5},",
                f"    is_animated: {'true' if is_anim else 'false'},",
                "};",
                "",
            ]
        )
    args.meta_rs.write_text("\n".join(lines), encoding="utf-8")
    print(f"Wrote metadata -> {args.meta_rs}")

    if args.debug_preview and qa_rows:
        args.debug_preview.parent.mkdir(parents=True, exist_ok=True)
        sheet = Image.new("RGB", (qa_rows[0].width, MAIN_SIZE * len(qa_rows)), (18, 22, 30))
        for idx, r in enumerate(qa_rows):
            sheet.paste(r, (0, idx * MAIN_SIZE))
        sheet.save(args.debug_preview)
        print(f"Wrote QA inspect sheet -> {args.debug_preview}")


if __name__ == "__main__":
    main()

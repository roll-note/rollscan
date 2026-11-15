"""Find the frame in a backlit preview of the film strip.

The film runs along the image x axis. Between two frames the film is unexposed:
bare base, which on a negative is the most transparent (brightest) part of the
strip, and on a slide the darkest. A real gap is that bright from top to bottom;
a thin shadow inside a picture is not, which is how the two are told apart.
"""
from dataclasses import dataclass, field
from pathlib import Path
from typing import Literal

import numpy as np
from PIL import Image

Status = Literal["ok", "partial", "none", "empty"]

BASE_MARGIN = 0.04       # a gap column is within this of the bare-base level (sky: 0.05+ below)...
GAP_MAX_STD = 0.02       # ...and this uniform along the column (bare base: ~0.01, picture: 0.03+)
MIN_FRAME_FRACTION = 0.3  # a frame is at least this share of the image width
EMPTY_FRACTION = 0.9     # this share of gap columns = no film in view
WIDTH_TOLERANCE = 0.1    # a frame is within this of the calibrated width
MASK_LEVEL = 0.04        # columns darker than this get no light: the pressure frame's mask


@dataclass
class Detection:
    status: Status
    offset_px: float | None = None        # frame center - image center; + = frame right of center
    frame_width_px: float | None = None
    gaps: list[tuple[int, int]] = field(default_factory=list)  # (start, end) end-exclusive


def load_gray(path: str | Path) -> np.ndarray:
    with Image.open(path) as im:
        return np.asarray(im.convert("L"), dtype=np.float32) / 255.0


def _profiles(img: np.ndarray, polarity: str) -> tuple[np.ndarray, np.ndarray]:
    h = img.shape[0]
    band = img[h // 4: 3 * h // 4]            # central rows: away from sprocket holes and film edges
    if polarity == "positive":
        band = 1.0 - band
    return band.mean(axis=0), band.std(axis=0)


def _runs(mask: np.ndarray, min_width: int, merge: int = 3) -> list[tuple[int, int]]:
    edges = np.flatnonzero(np.diff(np.concatenate(([0], mask.astype(np.int8), [0]))))
    runs = list(zip(edges[::2].tolist(), edges[1::2].tolist()))
    merged: list[tuple[int, int]] = []
    for s, e in runs:
        if merged and s - merged[-1][1] < merge:
            merged[-1] = (merged[-1][0], e)
        else:
            merged.append((s, e))
    return [(s, e) for s, e in merged if e - s >= min_width]


def detect_frame(img: np.ndarray, polarity: Literal["negative", "positive"] = "negative",
                 expected_width_px: float | None = None) -> Detection:
    w = img.shape[1]
    mean, std = _profiles(img, polarity)
    base = np.percentile(mean, 99)
    gap_cols = (mean > base - BASE_MARGIN) & (std < GAP_MAX_STD)
    if gap_cols.mean() >= EMPTY_FRACTION:
        return Detection("empty")

    gaps = _runs(gap_cols, min_width=max(4, int(0.01 * w)))
    center = w / 2

    if expected_width_px:
        # Any two gaps the right distance apart: a false gap inside the picture is skipped over.
        frames = [(a[1], b[0]) for i, a in enumerate(gaps) for b in gaps[i + 1:]
                  if abs((b[0] - a[1]) - expected_width_px) <= WIDTH_TOLERANCE * expected_width_px]
    else:
        frames = [(a_end, b_start) for (_, a_end), (b_start, _) in zip(gaps, gaps[1:])
                  if b_start - a_end >= MIN_FRAME_FRACTION * w]
    if frames:
        x0, x1 = min(frames, key=lambda f: abs((f[0] + f[1]) / 2 - center))
        return Detection("ok", (x0 + x1) / 2 - center, float(x1 - x0), gaps)

    if gaps and expected_width_px:
        # One edge to go on: the frame starts at the gap edge facing the middle of the image.
        edges = [g[1] if (g[0] + g[1]) / 2 < center else g[0] for g in gaps]
        edge = min(edges, key=lambda x: abs(x - center))
        is_left_gap = any(g[1] == edge for g in gaps)
        frame_center = edge + expected_width_px / 2 if is_left_gap else edge - expected_width_px / 2
        return Detection("partial", frame_center - center, float(expected_width_px), gaps)

    return Detection("none", gaps=gaps)


def _lit_columns(a: np.ndarray, b: np.ndarray) -> slice:
    """The columns the light reaches in both previews, a little inside the edges. Outside
    them is the pressure frame's window (the mask), which doesn't move with the film."""
    w = a.shape[1]
    lo, hi = 0, w
    for img in (a, b):
        cols = img.mean(axis=0)
        lit = np.flatnonzero(cols > max(MASK_LEVEL, 0.15 * np.percentile(cols, 95)))
        if lit.size:
            lo, hi = max(lo, int(lit[0])), min(hi, int(lit[-1]) + 1)
    margin = int(0.01 * w)
    if hi - lo - 2 * margin < w // 4:      # too little left to compare: use everything
        return slice(0, w)
    return slice(lo + margin, hi - margin)


def measure_shift(a: np.ndarray, b: np.ndarray) -> float:
    """How many pixels the strip moved along x from preview a to preview b (+ = right)."""
    cols = _lit_columns(a, b)
    a, b = a[:, cols], b[:, cols]
    pa = a.mean(axis=0) - a.mean()
    pb = b.mean(axis=0) - b.mean()
    corr = np.correlate(pb, pa, mode="full")
    k = int(np.argmax(corr))
    lag = float(k - (len(pa) - 1))
    if 0 < k < len(corr) - 1:                 # parabolic sub-pixel refinement
        y0, y1, y2 = corr[k - 1], corr[k], corr[k + 1]
        denom = y0 - 2 * y1 + y2
        if denom != 0:
            lag += 0.5 * (y0 - y2) / denom
    return lag

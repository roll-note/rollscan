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
WIDTH_TOLERANCE = 0.05   # a frame is within this of the calibrated width (cameras: ~1 mm of 36)
MASK_LEVEL = 0.04        # columns darker than this get no light: the pressure frame's mask
MAX_GAP_FRACTION = 0.15  # a gap is at most this share of the frame width (35mm: 2 of 36 mm, 6x6: 6 of 56)
LONE_GAP_RANGE = 0.15    # one gap alone is trusted only if it puts the frame this close to center
LONE_GAP_AGREEMENT = 0.02  # ...and other lone gaps agree with it to this share of the frame width
WIDE_RUN = 1.5           # a bright run wider than this many gap widths is a gap merged with clear picture
EDGE_PROBE = 4           # columns looked at just outside a run, to see what borders it
DENSE_SHARE = 0.5        # a run borders a picture's edge if the picture is dense there in this share of
                         # the rows (measured on real thin negatives: a frame's edge 0.6-1.0, the fading
                         # edge of a clear area inside a picture 0.35 or less)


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


def detect_frame(img: np.ndarray, polarity: Literal["negative", "positive"] = "negative",
                 expected_width_px: float | None = None, gap_px: float | None = None) -> Detection:
    """`expected_width_px` and `gap_px` come from the calibration: how wide a frame is in
    the picture, and how wide the gap between two frames."""
    h, w = img.shape
    mean, std = _profiles(img, polarity)
    base = np.percentile(mean, 99)
    gap_cols = (mean > base - BASE_MARGIN) & (std < GAP_MAX_STD)
    if gap_cols.mean() >= EMPTY_FRACTION:
        return Detection("empty")

    gaps = _runs(gap_cols, min_width=max(4, int(0.01 * w)))
    center = w / 2

    if not expected_width_px:
        # Not calibrated yet: two gaps in a row far enough apart to hold a frame.
        frames = [(a_end, b_start) for (_, a_end), (b_start, _) in zip(gaps, gaps[1:])
                  if b_start - a_end >= MIN_FRAME_FRACTION * w]
        if frames:
            x0, x1 = min(frames, key=lambda f: abs((f[0] + f[1]) / 2 - center))
            return Detection("ok", (x0 + x1) / 2 - center, float(x1 - x0), gaps)
        return Detection("none", gaps=gaps)

    # A bright run only says where a frame's edge is on a side where dense picture borders
    # it: on a thin negative the clear parts of a picture look like the gap, and a run fades
    # out where the picture slowly gets denser, not at an edge.
    band = img[h // 4: 3 * h // 4]
    if polarity == "positive":
        band = 1.0 - band
    lit = _lit_columns(img, img)

    def dense(x0: int, x1: int) -> bool:
        if x0 < lit.start or x1 > lit.stop:
            return False                  # the window's edge or the picture's: no frame there
        return float((band[:, x0:x1].mean(axis=1) < base - BASE_MARGIN).mean()) >= DENSE_SHARE

    lefts, rights = [], []                # where this frame may start, and end
    for s, e in gaps:
        # Where dense picture borders a run, a frame ends or starts: this one. Or, if the
        # run is wider than any real gap (a gap merged with picture as clear as the base, or
        # with blank film), maybe its neighbour, and this one is a gap's width further.
        wide = e - s > (WIDE_RUN * gap_px if gap_px else MAX_GAP_FRACTION * expected_width_px)
        if dense(s - EDGE_PROBE, s):      # a picture ends where the run starts
            rights.append(float(s))
            if wide and gap_px:
                lefts.append(s + gap_px)
        if dense(e, e + EDGE_PROBE):      # a picture starts where the run ends
            lefts.append(float(e))
            if wide and gap_px:
                rights.append(e - gap_px)

    # Both edges, the right distance apart: a false edge inside the picture is skipped over.
    frames = [(x0, x1) for x0 in lefts for x1 in rights
              if abs((x1 - x0) - expected_width_px) <= WIDTH_TOLERANCE * expected_width_px]
    if frames:
        x0, x1 = min(frames, key=lambda f: abs((f[0] + f[1]) / 2 - center))
        return Detection("ok", (x0 + x1) / 2 - center, float(x1 - x0), gaps)

    # One edge to go on. Only a reading that puts the frame near the center is believable
    # (the film was just moved by a frame, or lined up by hand). Several that disagree: no
    # telling.
    half, near = expected_width_px / 2, LONE_GAP_RANGE * expected_width_px
    readings = [x0 + half - center for x0 in lefts] + [x1 - half - center for x1 in rights]
    readings = [r for r in readings if abs(r) <= near]
    if readings and max(readings) - min(readings) <= LONE_GAP_AGREEMENT * expected_width_px:
        return Detection("partial", float(np.mean(readings)), float(expected_width_px), gaps)

    return Detection("none", gaps=gaps)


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
    return float(lag)                         # not np.float32: it ends up in JSON

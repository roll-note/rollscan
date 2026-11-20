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
NEARLY_EVEN_STD = 0.04   # a break in a gap is bridged when its columns are as bright as the base and
MAX_BREAK = 6            # at most this uneven, and the break at most this many columns wide (grain, dust)
GAP_TOLERANCE = 0.25     # a run this close to the gap's width, with a frame's dense edge on one side, is the gap
EDGE_PROBE = 4           # columns looked at just outside a run, to see what borders it
EDGE_REACH = 8           # ...or up to this many columns further out, past a soft fringe
FRINGE = 9               # lines thinner than this are not the bare base: a camera's sharpening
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


def _base_level(mean: np.ndarray) -> np.floating:
    """The bare base's level: that of the brightest columns, once the picture's thinnest
    bright lines are taken out (a camera's sharpening leaves a column or two brighter than
    anything on the film beside every sharp dark edge)."""
    half = FRINGE // 2
    smooth = np.array([np.percentile(mean[max(0, x - half): x + half + 1], 50)
                       for x in range(len(mean))], dtype=np.float32)
    return np.percentile(smooth, 99)


def _bridge(runs: list[tuple[int, int]], nearly: np.ndarray) -> list[tuple[int, int]]:
    """Runs a few columns apart are one run when every column between them is as bright as
    the base and only a little too uneven: grain and noise, not picture."""
    bridged: list[tuple[int, int]] = []
    for s, e in runs:
        if bridged and s - bridged[-1][1] <= MAX_BREAK and nearly[bridged[-1][1]:s].all():
            bridged[-1] = (bridged[-1][0], e)
        else:
            bridged.append((s, e))
    return bridged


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
    base = _base_level(mean)
    bright = mean > base - BASE_MARGIN
    gap_cols = bright & (std < GAP_MAX_STD)
    if gap_cols.mean() >= EMPTY_FRACTION:
        return Detection("empty")

    gaps = _bridge(_runs(gap_cols, min_width=1), bright & (std < NEARLY_EVEN_STD))
    gaps = [(s, e) for s, e in gaps if e - s >= max(4, int(0.01 * w))]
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

    def is_gap(a: int, b: int) -> bool:
        return bool(gap_px) and abs((b - a) - gap_px) <= GAP_TOLERANCE * gap_px

    lefts, rights = [], []                # where this frame may start, and end
    unseen_lefts, unseen_rights = [], []  # the same, worked out from the other side of a gap
    sure_lefts, sure_rights = [], []      # the two edges of a gap seen from both sides
    for s, e in gaps:
        # Where dense picture borders a run, a frame ends or starts: this one. Or, if the
        # run is wider than any real gap (a gap merged with picture as clear as the base, or
        # with blank film), maybe its neighbour, and this one is a gap's width further.
        wide = e - s > (WIDE_RUN * gap_px if gap_px else MAX_GAP_FRACTION * expected_width_px)
        # The picture's edge is where it gets dense: at the run's end, or a fringe further.
        # (A probe is dense as soon as part of it is: its first dense column is the edge.)
        before = next((s - d for d in range(EDGE_REACH + 1) if dense(s - d - EDGE_PROBE, s - d)), None)
        if before is not None:
            before = next((before - i for i in range(EDGE_PROBE) if dense(before - i - 1, before - i)), before)
        after = next((e + d for d in range(EDGE_REACH + 1) if dense(e + d, e + d + EDGE_PROBE)), None)
        if after is not None:
            after = next((after + i for i in range(EDGE_PROBE) if dense(after + i, after + i + 1)), after)
        if before is not None:            # a picture ends where the run starts
            rights.append(float(before))
            if wide and gap_px:
                lefts.append(before + gap_px)
        if after is not None:             # a picture starts where the run ends
            lefts.append(float(after))
            if wide and gap_px:
                rights.append(after - gap_px)
        # A frame's edge on both sides, a gap's width apart: a gap seen from both sides.
        # On one side only, and from it to the run's other end is a gap's width: the run is
        # the gap, and the other frame's edge is at its other end, in picture too clear to
        # show it.
        if before is not None and after is not None:
            if is_gap(before, after):
                sure_rights.append(float(before))
                sure_lefts.append(float(after))
        elif before is not None and is_gap(before, e):
            unseen_lefts.append(float(e))
        elif after is not None and is_gap(s, after):
            unseen_rights.append(float(s))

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
    def near_center(lefts: list[float], rights: list[float]) -> list[float]:
        readings = [x0 + half - center for x0 in lefts] + [x1 - half - center for x1 in rights]
        return [r for r in readings if abs(r) <= near]

    # a gap seen from both sides outweighs the other lone readings
    readings = near_center(sure_lefts, sure_rights)
    if not readings:
        readings = near_center(lefts + unseen_lefts, rights + unseen_rights)
    if readings and max(readings) - min(readings) <= LONE_GAP_AGREEMENT * expected_width_px:
        return Detection("partial", float(np.mean(readings)), float(expected_width_px), gaps)

    return Detection("none", gaps=gaps)


def measure_shift(a: np.ndarray, b: np.ndarray) -> float:
    """How many pixels the strip moved along x from preview a to preview b (+ = right): the
    lag at which the two column profiles are most correlated over the columns they share, at
    lags where they share at least half."""
    cols = _lit_columns(a, b)
    pa = a[:, cols].mean(axis=0, dtype=np.float64)
    pb = b[:, cols].mean(axis=0, dtype=np.float64)
    n = len(pa)
    reach = n // 2
    corr = [_correlation(pa[max(0, -lag):min(n, n - lag)], pb[max(0, lag):min(n, n + lag)])
            for lag in range(-reach, reach + 1)]
    k = int(np.argmax(corr))
    lag = float(k - reach)
    if 0 < k < len(corr) - 1:                 # parabolic sub-pixel refinement
        y0, y1, y2 = corr[k - 1], corr[k], corr[k + 1]
        denom = y0 - 2 * y1 + y2
        if denom != 0:
            lag += 0.5 * (y0 - y2) / denom
    return float(lag)                         # not np.float32: it ends up in JSON


def _correlation(x: np.ndarray, y: np.ndarray) -> float:
    """Pearson's correlation of two series as long as each other; 0 when either is flat."""
    dx, dy = x - x.mean(), y - y.mean()
    spread = np.sqrt((dx * dx).sum() * (dy * dy).sum())
    return float((dx * dy).sum() / spread) if spread > 0 else 0.0

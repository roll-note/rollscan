"""Draw the figures for docs/frame-detection.md.

    uv run --no-project --with matplotlib --with numpy --with pillow --with pyserial \
        python docs/images/frame-detection/make_figures.py

The plots run the Python detector kept in reference/ (the one the app's Rust was ported
from, and is checked against by tools/parity.py) on synthetic shots from
reference/tests/synth.py.
"""
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from matplotlib.patches import FancyArrowPatch, FancyBboxPatch, Polygon, Rectangle

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path[:0] = [str(ROOT / "reference"), str(ROOT / "reference" / "tests")]
from synth import strip

from film_scanner import detect as D
from film_scanner.centering import PitchTracker
from film_scanner.operations import annotate

RED, GREEN, BLUE, ORANGE, GRAY, INK, GOLD = (
    "#dc2626", "#16a34a", "#2563eb", "#ea580c", "#6b7280", "#111827", "#ca8a04")
TINT = {"red": "#fee2e2", "green": "#dcfce7", "blue": "#dbeafe", "orange": "#ffedd5",
        "gray": "#f3f4f6", "yellow": "#fef9c3"}
WHITE_BOX = {"fc": "white", "ec": "none", "alpha": 0.85, "pad": 2}

plt.rcParams.update({
    "font.size": 10, "font.family": "DejaVu Sans",
    "axes.spines.top": False, "axes.spines.right": False,
    "figure.facecolor": "white", "savefig.facecolor": "white",
})

W, H, FRAME_W = 1024, 768, 700
GAPS = [(90, 130), (830, 870)]


# --- helpers -----------------------------------------------------------------------------

def save(fig, name):
    fig.savefig(HERE / name, dpi=130, bbox_inches="tight", pad_inches=0.15)
    plt.close(fig)
    print("wrote", name)


def canvas(w, h):
    fig, ax = plt.subplots(figsize=(w, h))
    ax.axis("off")
    return fig, ax


def finish(ax, w, h):
    ax.set_xlim(0, w)
    ax.set_ylim(0, h)
    ax.set_aspect("equal")


def box(ax, x, y, w, h, title, sub="", fc="white", ec=INK, fs=10.5):
    ax.add_patch(FancyBboxPatch((x - w / 2, y - h / 2), w, h, fc=fc, ec=ec, lw=1.5,
                                boxstyle="round,pad=0,rounding_size=0.12", zorder=3))
    if sub:
        ax.text(x, y + 0.14, title, ha="center", va="center", fontsize=fs, weight="bold", zorder=4)
        ax.text(x, y - 0.2, sub, ha="center", va="center", fontsize=fs - 1.5, color=INK, zorder=4)
    else:
        ax.text(x, y, title, ha="center", va="center", fontsize=fs, zorder=4, linespacing=1.4)


def diamond(ax, x, y, w, h, text, fs=9.5):
    ax.add_patch(Polygon([(x - w / 2, y), (x, y + h / 2), (x + w / 2, y), (x, y - h / 2)],
                         closed=True, fc=TINT["yellow"], ec=INK, lw=1.5, zorder=3))
    ax.text(x, y, text, ha="center", va="center", fontsize=fs, linespacing=1.3, zorder=4)


def arrow(ax, p0, p1, color=INK, style="-|>", lw=1.5, ls="-"):
    ax.add_patch(FancyArrowPatch(p0, p1, arrowstyle=style, mutation_scale=14, color=color,
                                 lw=lw, ls=ls, shrinkA=0, shrinkB=0, zorder=5))


def texture(ax, x0, x1, y0, y1, seed, lo=0.15, hi=0.75):
    """A blurry made-up picture, filling a rectangle."""
    rng = np.random.default_rng(seed)
    n = max(2, int(6 * (x1 - x0) / max(y1 - y0, 1e-9)))
    ax.imshow(rng.uniform(lo, hi, (6, n)), cmap="gray", vmin=0, vmax=1, interpolation="bicubic",
              extent=(x0, x1, y0, y1), aspect="auto", zorder=2)


def tricky_shot():
    """Two gaps, plus a clear sky (even, a bit darker) and a thin shadow (bright, uneven)."""
    img = strip(W, H, gaps=GAPS, seed=3)
    r0, r1 = int(0.15 * H), int(0.85 * H)
    img[r0:r1, 300:380] = 0.82 + np.random.default_rng(1).normal(0, 0.006, (r1 - r0, 80))
    img[r0:r1, 600:650] = 0.90 + np.random.default_rng(2).normal(0, 0.06, (r1 - r0, 50))
    return np.clip(img, 0, 1).astype(np.float32)


def image_axes(ax, img, aspect="equal"):
    ax.imshow(img, cmap="gray", vmin=0, vmax=1, extent=(0, W, H, 0), aspect=aspect)
    ax.set_yticks([])
    ax.spines["left"].set_visible(False)


# --- 1. the big picture ---------------------------------------------------------------

def fig_pipeline():
    fig, ax = canvas(13.6, 4.4)
    y, bw, bh = 2.5, 1.9, 1.1
    xs = [1.0, 3.9, 6.8, 9.7, 12.6]
    items = [("Backlit film", "light box", TINT["gray"], ""),
             ("Camera", "takes a real shot", TINT["blue"], "camera.py"),
             ("detect_frame", "where is the frame?", TINT["yellow"], "detect.py"),
             ("center_frame", "how far to move?", TINT["green"], "centering.py"),
             ("Arduino", "stepper motor", TINT["orange"], "arduino.py")]
    for x, (title, sub, fc, src) in zip(xs, items):
        box(ax, x, y, bw, bh, title, sub, fc=fc)
        if src:
            ax.text(x, y - bh / 2 - 0.12, src, ha="center", va="top", fontsize=8.5,
                    color=GRAY, family="monospace")
    for x0, x1, lab in zip(xs, xs[1:], ["light", "1024 px\ngray image", "offset_px\n+ status",
                                        "M<steps>"]):
        arrow(ax, (x0 + bw / 2, y), (x1 - bw / 2, y))
        ax.text((x0 + x1) / 2, y + 0.1, lab, ha="center", va="bottom", fontsize=8.5)
    # not centered: move and shoot again
    ax.plot([13.2, 13.2, 1.0], [y - bh / 2, 0.6, 0.6], color=INK, lw=1.5)
    arrow(ax, (1.0, 0.6), (1.0, y - bh / 2))
    ax.text(6.8, 0.7, "not centered yet: the motor moves the film, the camera shoots again",
            ha="center", va="bottom", fontsize=9.5)
    # centered: keep it
    arrow(ax, (9.7, y + bh / 2), (9.7, 3.65), color=GREEN)
    ax.text(9.7, 3.72, "centered: this shot is the scan, advance to the next frame",
            ha="center", va="bottom", fontsize=9.5, color=GREEN)
    finish(ax, 13.6, 4.4)
    save(fig, "pipeline.png")


def fig_offset():
    img = strip(W, H, gaps=GAPS, seed=3)
    d = D.detect_frame(img, "negative", FRAME_W)
    fc = W / 2 + d.offset_px
    x0, x1 = fc - d.frame_width_px / 2, fc + d.frame_width_px / 2
    fig, ax = plt.subplots(figsize=(10, 5.6))
    image_axes(ax, img)
    for s, e in d.gaps:
        ax.add_patch(Rectangle((s, 0), e - s, H, fill=False, ec=RED, lw=2))
        ax.text((s + e) / 2, H * 0.06, "gap", ha="center", va="center", color=RED, bbox=WHITE_BOX)
    for x in (x0, x1):
        ax.plot([x, x], [H, -40], color=GREEN, lw=1.2)
    ax.plot([fc, fc], [H, -215], color=GREEN, lw=2.6)
    ax.plot([W / 2, W / 2], [H, -215], color=BLUE, lw=2, ls="--")
    arrow(ax, (x0, -40), (x1, -40), color=GREEN, style="<|-|>", lw=1.3)
    ax.text(680, -48, f"frame_width_px = {x1 - x0:.0f} px", ha="center", va="bottom",
            color=GREEN, bbox=WHITE_BOX)
    arrow(ax, (W / 2, -130), (fc, -130), color=INK, lw=1.6)
    ax.text(W / 2 + 14, -130,
            f"offset_px = frame center − image center = {fc:.0f} − {W / 2:.0f} = {d.offset_px:+.0f} px"
            "\nnegative: the frame is left of center",
            ha="left", va="center", fontsize=9.5)
    ax.text(fc - 8, -205, "frame center", ha="right", va="bottom", color=GREEN, weight="bold")
    ax.text(W / 2 + 8, -205, "image center", ha="left", va="bottom", color=BLUE, weight="bold")
    ax.set_xlim(0, W)
    ax.set_ylim(H, -250)
    ax.set_xlabel("x (px) — the film runs along this axis")
    save(fig, "offset.png")


# --- 3. what a frame edge looks like ---------------------------------------------------

def _film_strip(ax, y0, negative, seed):
    left, right, ht = 0.3, 11.7, 2.0
    ax.add_patch(Rectangle((left, y0), right - left, ht, fc="#e6e6e6" if negative else "#161616",
                           ec=GRAY, lw=1, zorder=1))
    for x in np.arange(left + 0.12, right - 0.25, 0.42):
        for yy in (y0 + 0.12, y0 + ht - 0.34):
            ax.add_patch(FancyBboxPatch((x, yy), 0.2, 0.22, fc="white", ec="#9ca3af", lw=0.6,
                                        boxstyle="round,pad=0,rounding_size=0.04", zorder=3))
    lo, hi = (0.12, 0.7) if negative else (0.3, 0.97)
    for i, (a, b) in enumerate([(left, 1.4), (1.85, 6.05), (6.5, 10.7), (11.15, right)]):
        texture(ax, a, b, y0 + 0.45, y0 + ht - 0.45, seed + i, lo, hi)
    ax.add_patch(Rectangle((6.05, y0 - 0.06), 0.45, ht + 0.12, fill=False, ec=RED, lw=2.2, zorder=4))
    return y0 + ht


def fig_film():
    fig, ax = canvas(12, 6.6)
    top = _film_strip(ax, 3.7, True, 40)
    ax.text(0.3, top + 0.3, "Negative", fontsize=13, weight="bold", va="bottom")
    ax.text(6.275, top + 0.3, "gap: unexposed, bare film base\n→ the brightest columns, "
            "evenly bright top to bottom", ha="center", va="bottom", color=RED, fontsize=10)
    ax.text(3.95, 4.7, "picture", ha="center", va="center", fontsize=10, bbox=WHITE_BOX, zorder=5)
    ax.annotate("sprocket holes\n(outside the rows that are looked at)", xy=(10.2, top - 0.2),
                xytext=(10.2, top + 0.3), ha="center", va="bottom", fontsize=9,
                arrowprops={"arrowstyle": "-|>", "color": INK, "lw": 1.2})
    top = _film_strip(ax, 0.4, False, 50)
    ax.text(0.3, top + 0.3, "Slide", fontsize=13, weight="bold", va="bottom")
    ax.text(6.275, top + 0.3, "gap: unexposed slide film is opaque → the darkest columns\n"
            "the detector flips the image (1 − value), then works as for a negative",
            ha="center", va="bottom", color=RED, fontsize=10)
    finish(ax, 12, 6.6)
    save(fig, "film.png")


# --- 4. two curves ---------------------------------------------------------------------

def fig_columns():
    img = tricky_shot()
    xg, xp = 110, 250
    fig = plt.figure(figsize=(12.5, 4.8))
    gs = fig.add_gridspec(1, 3, width_ratios=[2.4, 1, 1], wspace=0.22)
    ax = fig.add_subplot(gs[0])
    image_axes(ax, img)
    ax.axhspan(H / 4, 3 * H / 4, color=BLUE, alpha=0.13)
    for yy in (H / 4, 3 * H / 4):
        ax.axhline(yy, color=BLUE, ls="--", lw=1)
    ax.axvline(xp, color=ORANGE, lw=2.4)
    ax.axvline(xg, color=RED, lw=2.4)
    ax.text(W - 10, H / 4 + 12, "analysis band: the middle half of the rows", ha="right",
            va="top", color=BLUE, bbox=WHITE_BOX)
    ax.text(W - 10, 12, "sprocket holes, film edge: not used", ha="right", va="top",
            fontsize=9, color=GRAY, bbox=WHITE_BOX)
    ax.set_xticks([])
    ax.set_title("For every column x, look at its pixels inside the band")
    rows = np.arange(H)
    band = slice(H // 4, 3 * H // 4)
    for k, (x, c, name) in enumerate(((xp, ORANGE, "picture column"), (xg, RED, "gap column"))):
        a = fig.add_subplot(gs[k + 1])
        col = img[:, x]
        m, s = col[band].mean(), col[band].std()
        a.plot(col, rows, color="#d1d5db", lw=1)
        a.plot(col[band], rows[band], color=c, lw=1.2)
        a.axvspan(m - s, m + s, color=c, alpha=0.14)
        a.axvline(m, color=INK, lw=1.4)
        for yy in (H / 4, 3 * H / 4):
            a.axhline(yy, color=BLUE, ls="--", lw=1)
        a.set_ylim(H, 0)
        a.set_xlim(0, 1)
        a.set_yticks([])
        a.set_xlabel("brightness\n(line: mean, shaded: ± std)")
        a.set_title(f"{name}, x = {x}\nmean[x] = {m:.2f}   std[x] = {s:.3f}", color=c, fontsize=10)
    save(fig, "columns.png")


def fig_profiles():
    img = tricky_shot()
    d = D.detect_frame(img, "negative", FRAME_W)
    mean, std = D._profiles(img, "negative")
    base = np.percentile(mean, 99)
    gap_cols = (mean > base - D.BASE_MARGIN) & (std < D.GAP_MAX_STD)
    fig, axes = plt.subplots(3, 1, figsize=(10, 10), sharex=True,
                             gridspec_kw={"height_ratios": [2.2, 1, 1]})
    ax = axes[0]
    ax.imshow(np.asarray(annotate(img, d)), extent=(0, W, H, 0), aspect="auto")
    ax.axhspan(H / 4, 3 * H / 4, color=BLUE, alpha=0.10)
    for yy in (H / 4, 3 * H / 4):
        ax.axhline(yy, color=BLUE, lw=1, ls="--")
    for x, label in [(110, "gap"), (850, "gap"), (340, "sky"), (625, "thin\nshadow")]:
        ax.text(x, 40, label, ha="center", va="top", fontsize=9, bbox=WHITE_BOX)
    ax.set_title(f"The shot, annotated (frame offset {d.offset_px:+.0f} px, "
                 f"width {d.frame_width_px:.0f} px)")
    ax.set_yticks([])
    ax = axes[1]
    ax.plot(mean, color=INK, lw=1)
    ax.axhline(base, color=GREEN, lw=1, label="bare-base level (99th percentile of the means)")
    ax.axhline(base - D.BASE_MARGIN, color=RED, lw=1, ls="--",
               label=f"base − {D.BASE_MARGIN}: a gap column must be above")
    ax.set_ylabel("mean[x]")
    ax.set_ylim(0.3, 1.0)
    ax.legend(loc="lower right", fontsize=8)
    ax = axes[2]
    ax.plot(std, color=INK, lw=1)
    ax.axhline(D.GAP_MAX_STD, color=RED, lw=1, ls="--",
               label=f"{D.GAP_MAX_STD}: a gap column must be below")
    ax.set_ylabel("std[x]")
    ax.set_ylim(0, 0.2)
    ax.set_xlabel("x (column, px)")
    ax.legend(loc="upper right", fontsize=8)
    for a in axes[1:]:
        for s, e in D._runs(gap_cols, 1):
            a.axvspan(s, e, color=RED, alpha=0.15)
    fig.tight_layout()
    save(fig, "profiles.png")


# --- 5. which columns are gaps ---------------------------------------------------------

def fig_quadrant():
    img = tricky_shot()
    mean, std = D._profiles(img, "negative")
    thr = np.percentile(mean, 99) - D.BASE_MARGIN
    kind = np.full(W, "picture", dtype=object)
    for s, e in GAPS:
        kind[s:e] = "gap"
    kind[300:380], kind[600:650] = "sky", "thin"
    fig, ax = plt.subplots(figsize=(8.5, 6.2))
    ax.add_patch(Rectangle((0, thr), D.GAP_MAX_STD, 1.0 - thr, color=RED, alpha=0.10, lw=0))
    ax.axhline(thr, color=RED, ls="--", lw=1.2)
    ax.axvline(D.GAP_MAX_STD, color=RED, ls="--", lw=1.2)
    for k, c, lab in (("picture", GRAY, "ordinary picture"), ("sky", BLUE, "clear sky"),
                      ("thin", ORANGE, "thin shadow"), ("gap", RED, "real gap")):
        sel = kind == k
        ax.scatter(std[sel], mean[sel], s=10, color=c, alpha=0.65,
                   label=f"{lab} ({sel.sum()} columns)")
    t = {"fontsize": 10, "weight": "bold"}
    ax.text(0.0015, 0.985, "GAP\nbright and even", va="top", color=RED, **t)
    ax.text(0.198, 0.985, "bright but uneven\n→ not a gap", va="top", ha="right", **t)
    ax.text(0.0015, 0.31, "even but too dark\n→ not a gap", va="bottom", **t)
    ax.text(0.198, 0.31, "neither", va="bottom", ha="right", **t)
    ax.text(0.199, thr + 0.006, f"base − {D.BASE_MARGIN}", ha="right", va="bottom", color=RED,
            fontsize=9)
    ax.text(D.GAP_MAX_STD + 0.002, 0.6, f"std = {D.GAP_MAX_STD}", color=RED, fontsize=9,
            rotation=90, va="center")
    ax.set_xlim(0, 0.2)
    ax.set_ylim(0.3, 1.0)
    ax.set_xlabel("std[x]: how uneven the column is, top to bottom")
    ax.set_ylabel("mean[x]: how bright the column is")
    ax.legend(loc="center right", fontsize=9, framealpha=0.95)
    ax.set_title("Each dot is one column of the shot above")
    save(fig, "quadrant.png")


# --- 6. runs -----------------------------------------------------------------------------

def fig_runs():
    n = 60
    raw = np.zeros(n, bool)
    raw[5:12] = raw[14:21] = raw[30:34] = raw[42:54] = True
    merged, final = np.zeros(n, bool), np.zeros(n, bool)
    for s, e in D._runs(raw, 1):
        merged[s:e] = True
    kept = D._runs(raw, 10)
    for s, e in kept:
        final[s:e] = True
    fig, ax = plt.subplots(figsize=(12, 3.8))
    ax.axis("off")
    rows = [(2.4, raw, "1. gap_cols\n(one cell per column)"),
            (1.2, merged, "2. holes under 3 px\nare filled"),
            (0.0, final, "3. runs under 10 px\nare dropped")]
    for y, mask, label in rows:
        for i, v in enumerate(mask):
            ax.add_patch(Rectangle((i, y), 1, 0.8, fc=RED if v else "white", ec="#d1d5db", lw=0.6))
        ax.text(-1, y + 0.4, label, ha="right", va="center", fontsize=9.5)
    ax.annotate("2-px hole\n(one noisy column)", xy=(13, 3.2), xytext=(13, 3.75), ha="center",
                va="bottom", fontsize=9, arrowprops={"arrowstyle": "-|>", "color": INK})
    ax.annotate("4 px: dust or a scratch", xy=(32, 3.2), xytext=(32, 3.75), ha="center",
                va="bottom", fontsize=9, arrowprops={"arrowstyle": "-|>", "color": INK})
    ax.add_patch(Rectangle((12, 1.2), 2, 0.8, fill=False, ec=INK, lw=1.8))
    ax.add_patch(Rectangle((30, 0.0), 4, 0.8, fill=False, ec=GRAY, lw=1.4, ls="--"))
    for s, e in kept:
        ax.text((s + e) / 2, -0.12, f"gap ({s}, {e})", ha="center", va="top", fontsize=9.5,
                color=RED, weight="bold")
    ax.set_xlim(-16, n + 1)
    ax.set_ylim(-0.75, 4.5)
    save(fig, "runs.png")


# --- 7. pairs ----------------------------------------------------------------------------

def fig_pairs():
    A, F, B = (90, 130), (420, 438), (830, 870)
    fig, ax = plt.subplots(figsize=(11, 4.4))
    ax.axis("off")
    texture(ax, 0, W, 0, 60, seed=11)
    for (s, e), name in ((A, "gap A"), (F, "false gap F\n(a bright, even band in the picture)"),
                         (B, "gap B")):
        ax.add_patch(Rectangle((s, 0), e - s, 60, fc="#e6e6e6", ec=RED, lw=1.8, zorder=3))
        ax.text((s + e) / 2, -10, name, ha="center", va="top", fontsize=9.5, color=RED)
    lo = A[1] + FRAME_W * (1 - D.WIDTH_TOLERANCE)
    hi = A[1] + FRAME_W * (1 + D.WIDTH_TOLERANCE)
    ax.add_patch(Rectangle((lo, 64), hi - lo, 22, fc=TINT["green"], ec=GREEN, lw=1, zorder=2))
    ax.text(hi + 8, 75, "A's end + W ± 5%:\nwhere the next gap must start", va="center",
            fontsize=8.5, color=GREEN)

    def dim(x0, x1, h, text, ok):
        c = GREEN if ok else GRAY
        for x in (x0, x1):
            ax.plot([x, x], [60, h], color=c, lw=0.9, ls=":")
        arrow(ax, (x0, h), (x1, h), color=c, style="<|-|>", lw=1.5)
        ax.text((x0 + x1) / 2, h + 6, text, ha="center", va="bottom", color=c, fontsize=10,
                weight="bold" if ok else "normal")

    dim(A[1], F[0], 135, f"{F[0] - A[1]} px = {(F[0] - A[1]) / FRAME_W:.2f} W  ✗", False)
    dim(F[1], B[0], 135, f"{B[0] - F[1]} px = {(B[0] - F[1]) / FRAME_W:.2f} W  ✗", False)
    dim(A[1], B[0], 255, f"{B[0] - A[1]} px = {(B[0] - A[1]) / FRAME_W:.2f} W  ✓   this is the frame",
        True)
    ax.text(0, 330, f"Calibrated frame width W = {FRAME_W} px: every pair of gaps is tried",
            fontsize=11, weight="bold")
    ax.set_xlim(-10, W + 10)
    ax.set_ylim(-110, 345)
    save(fig, "pairs.png")


# --- 7b. what counts as an edge ------------------------------------------------------------

def _dense_share(img, x0, x1, base):
    band = img[H // 4: 3 * H // 4]
    return float((band[:, x0:x1].mean(axis=1) < base - D.BASE_MARGIN).mean())


def fig_edges():
    gap = 40
    # The previous frame ends at 100; then the gap and a part of this frame as clear as the
    # base, in one run. A clear band inside the picture, fading out. A real gap at 840.
    img = strip(W, H, gaps=[(100, 300), (520, 545), (840, 880)], seed=31)
    rng = np.random.default_rng(4)
    for x0, x1 in ((490, 520), (545, 575)):
        img[:500, x0:x1] = np.clip(0.9 + rng.normal(0, 0.008, (500, x1 - x0)), 0, 1)
    d = D.detect_frame(img, "negative", FRAME_W, gap)
    mean, _ = D._profiles(img, "negative")
    base = np.percentile(mean, 99)
    fig, ax = plt.subplots(figsize=(11.5, 6.3))
    image_axes(ax, img)
    ax.set_xticks([])
    ax.set_yticks([])
    for s, e in d.gaps:
        ax.add_patch(Rectangle((s, 0), e - s, H, fill=False, ec=RED, lw=1.6))
        for x, side, x0 in ((s, "right", s - D.EDGE_PROBE), (e, "left", e)):
            share = _dense_share(img, x0, x0 + D.EDGE_PROBE, base)
            ok = share >= D.DENSE_SHARE
            ax.text(x + (-6 if side == "right" else 6), 60 if side == "right" else 130,
                    f"dense in\n{share:.0%} of rows\n" + ("edge ✓" if ok else "no edge ✗"),
                    ha=side, va="center", fontsize=8.5, color=GREEN if ok else RED,
                    bbox=WHITE_BOX)
    left = W / 2 + d.offset_px - d.frame_width_px / 2
    right = left + d.frame_width_px
    for x in (left, right):
        ax.axvline(x, color=GREEN, lw=2.2)
    arrow(ax, (100, H - 70), (left, H - 70), color=GREEN, style="<|-|>", lw=1.6)
    ax.text((100 + left) / 2, H - 92, "one gap", ha="center", va="bottom", color=GREEN,
            fontsize=9, bbox=WHITE_BOX)
    ax.text(left + 8, H - 30, "this frame starts here: a gap's width after the previous one ends",
            color=GREEN, fontsize=9.5, va="center", bbox=WHITE_BOX)
    ax.text(right - 8, H - 150, "and ends here", color=GREEN, fontsize=9.5, va="center",
            ha="right", bbox=WHITE_BOX)
    ax.set_title(f"status {d.status}: the two edges are {d.frame_width_px:.0f} px apart "
                 f"(calibrated width {FRAME_W})", fontsize=11)
    save(fig, "edges.png")


# --- 8. one gap only ---------------------------------------------------------------------

def fig_lone():
    s, e = 140, 180
    half, c, near = FRAME_W / 2, W / 2, D.LONE_GAP_RANGE * FRAME_W
    fig, ax = plt.subplots(figsize=(11.5, 4.8))
    ax.axis("off")
    ax.axvspan(c - near, c + near, ymin=0.14, ymax=0.93, color=GREEN, alpha=0.12, lw=0)
    ax.text(c, 368, f"believable: within ±15% of W of the center (±{near:.0f} px)", ha="center",
            va="bottom", color=GREEN, fontsize=9.5)
    texture(ax, 0, W, 0, 60, seed=12)
    ax.add_patch(Rectangle((s, 0), e - s, 60, fc="#e6e6e6", ec=RED, lw=1.8, zorder=3))
    ax.add_patch(Rectangle((-620, 0), 620, 60, fill=False, ec="#d1d5db", ls="--"))
    ax.text(-310, 30, "outside the shot", ha="center", va="center", color=GRAY, fontsize=9)
    ax.text(W / 2 + 120, -12, "the shot (1024 px)", ha="center", va="top", fontsize=9)
    ax.text((s + e) / 2, 64, "the only gap", ha="center", va="bottom", color=RED, fontsize=9,
            bbox=WHITE_BOX, zorder=6)
    ax.plot([c, c], [0, 360], color=BLUE, ls="--", lw=1.6, zorder=1)
    ax.text(c + 6, 352, "image center", color=BLUE, fontsize=9, va="top")
    c1, c2 = e + half, s - half
    ax.add_patch(Rectangle((e, 110), FRAME_W, 70, fc=TINT["green"], ec=GREEN, lw=1.8, zorder=3))
    ax.plot([c1, c1], [110, 180], color=GREEN, lw=2.5, zorder=4)
    ax.text(c1, 104, "its center", ha="center", va="top", color=GREEN, fontsize=8.5, zorder=6)
    ax.text(e + half, 145, f"reading 1: frame to the RIGHT of the gap\ncenter = e + W/2 = {c1:.0f}"
            f"  →  offset {c1 - c:+.0f} px   ✓", ha="center", va="center", fontsize=9.5, zorder=6,
            bbox={"fc": TINT["green"], "ec": "none", "pad": 1})
    ax.add_patch(Rectangle((s - FRAME_W, 230), FRAME_W, 70, fc=TINT["red"], ec=RED, lw=1.8,
                           ls="--", zorder=3))
    ax.plot([c2, c2], [230, 300], color=RED, lw=2.5, zorder=4)
    ax.text(c2, 224, "its center", ha="center", va="top", color=RED, fontsize=8.5, zorder=6)
    ax.text(s - half, 265, f"reading 2: frame to the LEFT of the gap\ncenter = s − W/2 = {c2:.0f}"
            f"  →  offset {c2 - c:+.0f} px   ✗", ha="center", va="center", fontsize=9.5, zorder=6,
            bbox={"fc": TINT["red"], "ec": "none", "pad": 1})
    ax.plot([e, e], [60, 110], color=GREEN, ls=":", lw=1.2)
    ax.plot([s, s], [60, 230], color=RED, ls=":", lw=1.2)
    ax.text(s, -8, "s", ha="center", va="top", fontsize=10, color=RED, weight="bold")
    ax.text(e, -8, "e", ha="center", va="top", fontsize=10, color=RED, weight="bold")
    ax.set_xlim(-640, 1060)
    ax.set_ylim(-50, 400)
    save(fig, "lone-gap.png")


# --- 8b. decision tree -------------------------------------------------------------------

def fig_decision():
    fig, ax = canvas(10.8, 8.3)
    xd, xo, dw, dh, ow, oh = 3.3, 8.7, 5.4, 1.6, 3.6, 0.95
    ys = [7.4, 5.4, 3.4]
    qs = ["≥ 90% of the columns\nare gap columns?",
          "a start and an end one frame\nwidth apart (± 5%)?",
          "edges on one side that put\nthe frame near the center,\nand all readings agree?"]
    outs = [("EMPTY", "no film in view", TINT["gray"], GRAY),
            ("OK", "the pair closest to the center", TINT["green"], GREEN),
            ("PARTIAL", "one edge + the calibrated width", TINT["yellow"], GOLD)]
    for y, q, (t, sub, fc, ec) in zip(ys, qs, outs):
        diamond(ax, xd, y, dw, dh, q)
        box(ax, xo, y, ow, oh, t, sub, fc=fc, ec=ec)
        arrow(ax, (xd + dw / 2, y), (xo - ow / 2, y))
        ax.text((xd + dw / 2 + xo - ow / 2) / 2, y + 0.08, "yes", ha="center", va="bottom")
    yn = 1.5
    ends = [y + dh / 2 for y in ys[1:]] + [yn + oh / 2]
    for y0, end in zip(ys, ends):
        arrow(ax, (xd, y0 - dh / 2), (xd, end))
        ax.text(xd + 0.12, (y0 - dh / 2 + end) / 2, "no", va="center")
    box(ax, xd, yn, ow, oh, "NONE", "ask the user to line it up", fc=TINT["red"], ec=RED)
    finish(ax, 10.8, 8.3)
    save(fig, "decision.png")


# --- 9. calibration ----------------------------------------------------------------------

def fig_two_distances():
    scale, lost = 0.491, 12                       # about what the prototype measures
    steps = np.array([200, 600])
    shift = scale * (steps - lost)
    fig, ax = plt.subplots(figsize=(8.6, 4.6))
    xs = np.array([0, 660])
    ax.plot(xs, scale * (xs - lost), color=GREEN, lw=2.2,
            label=f"through both points: {scale:.3f} px per step")
    naive = shift[0] / steps[0]
    ax.plot(xs, naive * xs, color=RED, lw=1.6, ls="--",
            label=f"from zero through the first point only: {naive:.3f} px per step")
    ax.plot(steps, shift, "o", color=INK, ms=8, zorder=5)
    for n, y in zip(steps, shift):
        ax.annotate(f"{n} steps: {y:.0f} px", (n, y), xytext=(n - 12, y + 16), ha="right",
                    fontsize=10)
    ax.plot([lost], [0], "o", color=ORANGE, ms=8, zorder=5)
    ax.annotate(f"the line crosses zero at {lost} steps:\nlost at the start of every move",
                (lost, 0), xytext=(28, 200), color=ORANGE, fontsize=9.5,
                arrowprops={"arrowstyle": "-|>", "color": ORANGE})
    ax.set_xlabel("motor steps sent in one move")
    ax.set_ylabel("how far the picture moved (px)")
    ax.set_xlim(0, 660)
    ax.set_ylim(-10, 330)
    ax.legend(loc="lower right", fontsize=9)
    save(fig, "two-distances.png")


def fig_shift():
    big = strip(W + 200, H, gaps=[(250, 290)], seed=5)
    shift = 37
    a, b = big[:, 100:100 + W], big[:, 100 - shift:100 - shift + W]
    cols = D._lit_columns(a, b)
    pa, pb = a[:, cols].mean(axis=0), b[:, cols].mean(axis=0)
    n = len(pa)
    lags = np.arange(-150, 151)
    corr = np.array([D._correlation(pa[max(0, -lag):min(n, n - lag)], pb[max(0, lag):min(n, n + lag)])
                     for lag in lags])
    pa, pb = pa - pa.mean(), pb - pb.mean()
    measured = D.measure_shift(a, b)
    fig, axes = plt.subplots(2, 1, figsize=(10, 6.4))
    ax = axes[0]
    ax.plot(pa, color=BLUE, lw=1.2, label="shot A (before the move)")
    ax.plot(pb, color=ORANGE, lw=1.2, label="shot B (after the move)")
    ax.set_xlabel("x (column, px)")
    ax.set_ylabel("column mean − image mean")
    ax.legend(loc="upper right", fontsize=8.5)
    ax.set_title("Each shot reduced to one curve: the brightness of every column")
    ax = axes[1]
    ax.plot(lags, corr, color=INK, lw=1.2)
    ax.axvline(measured, color=RED, lw=1.2, ls="--")
    ax.text(measured + 4, corr.max(), f"peak at {measured:+.2f} px  (true shift: {shift} px)",
            color=RED, va="top")
    ax.set_xlabel("lag: how far B is slid over A (px)")
    ax.set_ylabel("how alike (correlation)")
    ax.set_title("Slide B over A: the lag where they match best is the shift")
    fig.tight_layout()
    save(fig, "shift.png")


def fig_mask():
    img = strip(W, H, gaps=[(560, 600)], seed=7)
    img[:, :110] = 0.02
    img[:, 930:] = 0.02
    cols = D._lit_columns(img, img)
    colmean = img.mean(axis=0)
    thr = max(D.MASK_LEVEL, 0.15 * np.percentile(colmean, 95))
    fig, (a1, a2) = plt.subplots(2, 1, figsize=(10, 7), sharex=True,
                                 gridspec_kw={"height_ratios": [1.6, 1]})
    image_axes(a1, img, aspect="auto")
    a1.axvspan(cols.start, cols.stop, color=BLUE, alpha=0.13)
    for x in (55, 977):
        a1.text(x, H / 2, "pressure-frame mask\n(does not move)", rotation=90, color="white",
                ha="center", va="center", fontsize=9)
    a1.text((cols.start + cols.stop) / 2, 20, "compared: the film, which moves", ha="center",
            va="top", color=BLUE, bbox=WHITE_BOX)
    a2.plot(colmean, color=INK, lw=1)
    a2.axhline(thr, color=RED, ls="--", lw=1.2,
               label=f"lit: above max(0.04, 15% of the 95th percentile) = {thr:.2f}")
    a2.axvspan(cols.start, cols.stop, color=BLUE, alpha=0.13,
               label="compared: lit in both shots, minus a 1% margin")
    a2.set_ylim(0, 1)
    a2.set_ylabel("column mean")
    a2.set_xlabel("x (column, px)")
    a2.legend(loc="upper center", bbox_to_anchor=(0.5, -0.3), ncol=2, fontsize=8.5, frameon=False)
    fig.tight_layout()
    save(fig, "mask.png")


# --- 10. centering -------------------------------------------------------------------------

def fig_centering_loop():
    fig, ax = canvas(11.2, 8.2)
    xm, xo, dw, dh, ow, oh = 3.9, 8.9, 3.6, 1.25, 3.9, 0.95
    box(ax, xm, 7.4, 3.6, 0.8, "shoot, then detect_frame()", fc=TINT["blue"])
    steps = [(5.9, "status is\nempty or none?", "STOP", "empty: no film · none: failed",
              TINT["gray"], GRAY),
             (4.25, "|offset| ≤ 4 px?", "CENTERED", "keep the shot (uncertain if partial)",
              TINT["green"], GREEN),
             (2.6, "4 corrections\nalready made?", "UNCERTAIN", "keep the best effort",
              TINT["yellow"], GOLD)]
    prev = 7.4 - 0.4
    for y, q, t, sub, fc, ec in steps:
        arrow(ax, (xm, prev), (xm, y + dh / 2))
        if prev < 7:
            ax.text(xm + 0.12, (prev + y + dh / 2) / 2, "no", va="center")
        diamond(ax, xm, y, dw, dh, q)
        box(ax, xo, y, ow, oh, t, sub, fc=fc, ec=ec)
        arrow(ax, (xm + dw / 2, y), (xo - ow / 2, y))
        ax.text((xm + dw / 2 + xo - ow / 2) / 2, y + 0.08, "yes", ha="center", va="bottom")
        prev = y - dh / 2
    ym = 0.8
    arrow(ax, (xm, prev), (xm, ym + 0.5))
    ax.text(xm + 0.12, (prev + ym + 0.5) / 2, "no", va="center")
    box(ax, xm, ym, 5.0, 1.0, "steps = round(−offset_px / px_per_step)\nmove_settled(steps)",
        fc=TINT["orange"], fs=10)
    ax.plot([xm - 2.5, 0.5, 0.5], [ym, ym, 7.4], color=INK, lw=1.5)
    arrow(ax, (0.5, 7.4), (xm - 1.8, 7.4))
    ax.text(0.35, 4.1, "shoot again", rotation=90, ha="center", va="center", fontsize=9.5)
    finish(ax, 11.2, 8.2)
    save(fig, "centering-loop.png")


def _backlash(moves, play=20):
    x = y = 0.0
    xs, ys = [x], [y]
    for m in moves:
        for _ in range(abs(m)):
            x += np.sign(m)
            y = min(max(y, x), x + play)      # the film only follows once the play is taken up
            xs.append(x)
            ys.append(y)
    return np.array(xs), np.array(ys)


def fig_backlash():
    fig, axes = plt.subplots(1, 2, figsize=(11.5, 4.2), sharey=True)
    for ax, moves, title in ((axes[0], [-70], "A plain move of −70 steps"),
                             (axes[1], [-100, 30], "move_settled(−70): −100, then +30")):
        xs, ys = _backlash(moves)
        t = np.arange(len(xs))
        ax.plot(t, xs, color=GRAY, ls="--", lw=1.4, label="motor shaft")
        ax.plot(t, ys, color=BLUE, lw=2.2, label="film")
        ax.axhline(-70, color=GREEN, ls=":", lw=1.4, label="target: −70")
        ax.axvspan(0, 20, color=ORANGE, alpha=0.12, lw=0)
        ax.set_title(title, fontsize=11)
        ax.set_xlabel("motor steps sent")
        end = ys[-1]
        ok = abs(end + 70) < 0.5
        ax.annotate(f"film ends at {end:.0f}" + ("  ✓\nlast motion forwards" if ok else
                                                 f"\n{abs(end + 70):.0f} steps short ✗"),
                    xy=(t[-1], end), xytext=(t[-1] - 4, end + 32), ha="right",
                    color=GREEN if ok else RED, fontsize=10, weight="bold",
                    arrowprops={"arrowstyle": "-|>", "color": GREEN if ok else RED})
    for ax in axes:
        ax.text(10, -45, "gear play:\nthe film\ndoesn't\nmove yet", ha="center", va="center",
                fontsize=8.5, color=ORANGE)
    axes[0].set_ylabel("position (steps)")
    axes[0].legend(loc="lower left", fontsize=8.5)
    axes[0].set_ylim(-110, 10)
    fig.suptitle("Gear play of 20 steps and an overshoot of 30, for illustration: the scanner "
                 "overshoots by 1.5 times the play it measured",
                 fontsize=10, color=GRAY, y=0.0)
    fig.tight_layout()
    save(fig, "backlash.png")


# --- 11. over a strip ------------------------------------------------------------------------

def fig_pitch():
    tracker = PitchTracker(1630)
    measured = [1652, 1649, 1654, 2104, 1649, 1651, 1653, 1648]
    advance, accepted = [], []
    for m in measured:
        advance.append(tracker.next_steps)
        accepted.append(abs(m - tracker.initial) <= tracker.max_dev * tracker.initial)
        tracker.record(m)
    k = np.arange(1, len(measured) + 1)
    fig, ax = plt.subplots(figsize=(10, 4.6))
    ax.axhline(1630, color=GRAY, ls="--", lw=1.2)
    ax.text(0.6, 1631, "the format's nominal pitch: 38 mm = 1630 steps", color=GRAY,
            fontsize=9, va="bottom")
    ax.step(k, advance, where="mid", color=ORANGE, lw=2, label="advance used (median of the last 5)")
    top = 1672
    for x, m, ok in zip(k, measured, accepted):
        if ok:
            ax.plot(x, m, "o", color=BLUE, ms=7)
        else:
            ax.plot(x, top, "x", color=RED, ms=10, mew=2.5)
            ax.annotate(f"{m}: more than 25% off\n(the film slipped): ignored", xy=(x, top),
                        xytext=(x + 0.3, top - 6), color=RED, fontsize=9, va="top")
    ax.plot([], [], "o", color=BLUE, label="measured spacing (advance + centering correction)")
    ax.annotate("the first advance is the\nnominal one, off by 22", xy=(1, 1630),
                xytext=(1.3, 1610), fontsize=9, va="top",
                arrowprops={"arrowstyle": "-|>", "color": INK})
    ax.set_xticks(k, [f"{i}→{i + 1}" for i in k])
    ax.set_xlabel("from frame → to frame")
    ax.set_ylabel("motor steps")
    ax.set_ylim(1595, 1678)
    ax.legend(loc="center right", fontsize=9)
    save(fig, "pitch.png")


# --- 12. reading the annotated shot -------------------------------------------------------------

def fig_annotate():
    img = strip(W, H, gaps=[(90, 130), (640, 660), (830, 870)], seed=3)
    d = D.detect_frame(img, "negative", FRAME_W)
    fig, ax = plt.subplots(figsize=(10, 8.6))
    ax.imshow(np.asarray(annotate(img, d)), extent=(0, W, H, 0), interpolation="nearest")
    ax.axis("off")
    fc = W / 2 + d.offset_px
    labels = [("red box: a gap the frame was placed by", (110, 150), (0, -160), "left", RED),
              ("faint box: a bright band looked at, not used", (650, 150), (W, -160), "right", GRAY),
              ("thin green: frame edges", (830, 330), (W, -100), "right", GREEN),
              ("thick green: frame center", (fc, 420), (fc - 20, -40), "right", GREEN),
              ("white: image center", (W / 2, 420), (W / 2 + 20, -40), "left", INK)]
    for text, xy, xytext, ha, c in labels:
        ax.annotate(text, xy=xy, xytext=xytext, ha=ha, va="center", color=c, fontsize=10,
                    weight="bold", arrowprops={"arrowstyle": "-|>", "color": c, "lw": 1.3})
    ax.set_xlim(0, W)
    ax.set_ylim(H, -190)
    save(fig, "annotate.png")


if __name__ == "__main__":
    for f in (fig_pipeline, fig_offset, fig_film, fig_columns, fig_profiles, fig_quadrant,
              fig_runs, fig_pairs, fig_edges, fig_lone, fig_decision, fig_two_distances, fig_shift,
              fig_mask,
              fig_centering_loop, fig_backlash, fig_pitch, fig_annotate):
        f()

# Frame detection and centering, in depth

This is the long version of [How it works › Finding the frame](how-it-works.md#finding-the-frame).
It follows one shot through the whole chain: from the camera's JPEG to "move the film 70
steps forward", with the reasoning behind each threshold.

The code lives in three files:

| File | What it does |
|---|---|
| [`detect.rs`](../src/detect.rs) | Looks at **one picture** and says where the frame is (`detect_frame`), or compares **two pictures** and says how far the film moved (`measure_shift`). Pure image analysis, no hardware. |
| [`operations.rs`](../src/operations.rs) | `calibrate`: links pixels to motor steps. `annotate`: draws what the detector saw. |
| [`centering.rs`](../src/centering.rs) | `center_frame`: the detect → move → detect loop. `scan_strip`: the whole strip, frame after frame. |

The plots below come from running the real detector on synthetic shots (see
[Reproducing the figures](#14-reproducing-the-figures)).

---

## 1. The big picture

![The camera shoots, detect_frame finds the frame, center_frame turns the offset into motor steps, the Arduino moves the film, and the loop repeats until the frame is centered](images/frame-detection/pipeline.png)

Everything is done in **one dimension**. The film runs left to right across the picture
(the image x axis), and the motor can only move it along x. So the detector only needs one
number: **how far the frame's center is from the image's center, in pixels**. The
vertical position is fixed by the film gate and never measured.

![The offset is the frame center minus the image center: here 480 − 512 = −32 px](images/frame-detection/offset.png)

Sign convention, used everywhere: `offset_px = frame center − image center`. **Negative**
means the frame is left of center, **positive** means right.

---

## 2. Getting a picture to analyse

The camera takes a **real shot** (see [why not live view](how-it-works.md#shooting-why-not-live-view)).
`Gphoto2ShotCamera::preview()` in [`camera.rs`](../src/camera.rs), with
[`image.rs`](../src/image.rs), then:

1. reads the JPEG's brightness only, and averages it in blocks of 2×2, 4×4 or 8×8 pixels
   to bring a 40 Mpx shot down to a size just above the one wanted;
2. resizes to **1024 px wide**, keeping the aspect ratio;
3. converts to 32-bit floats with values from **0.0 (black) to 1.0 (white)**.

Color isn't needed: on a backlit strip, *how much light gets through* is all that matters.
1024 px is plenty. A 2 mm gap between 35mm frames is still around 40 px wide.

---

## 3. What a frame edge looks like

![A negative strip, where the gap between frames is the brightest part, and a slide strip, where it is the darkest](images/frame-detection/film.png)

A negative is a *negative*: where the scene was bright, the film got dark. Where nothing
was exposed at all, between frames and along the edges, it's just **clear film base**,
which lets through the most light. So in the shot, **gaps are the brightest columns**.

They have a second property: a gap is the **same brightness from top to bottom**, because
there's no picture in it. Those two properties, **as bright as the base** and **evenly
bright**, are the whole detector.

For **slides** (positives) it's reversed: unexposed slide film is nearly opaque, so gaps
are the *darkest* columns. The detector flips the image (`1.0 − value`) and from then on
treats both the same way.

---

## 4. From a 2-D picture to two 1-D curves

`_profiles()` shrinks the picture to two numbers per column. Only the **middle half of the
rows** is used. The sprocket holes and the film's edges are bright, so they would make
every column look partly like a gap.

![For a picture column, the pixel values inside the band vary a lot; for a gap column, they are flat and high](images/frame-detection/columns.png)

For every column `x`, inside that band:

- `mean[x]` is the average brightness: **how bright** the column is;
- `std[x]` is the standard deviation: **how uneven** it is, top to bottom.

The orange column crosses picture: mean 0.46, std 0.156. The red column is in a gap: mean
0.90, std 0.008, almost perfectly flat.

Doing that for all 1024 columns gives two curves. This shot also contains a **clear sky**
(x ≈ 300–380) and a **thin shadow** (x ≈ 600–650), the two things most easily mistaken
for a gap:

![The annotated shot, then the mean curve with the base threshold, then the std curve with the evenness threshold; only the two real gaps pass both](images/frame-detection/profiles.png)

---

## 5. Which columns are gap columns?

```python
base     = np.percentile(mean, 99)                 # brightness of bare film
gap_cols = (mean > base - 0.04) & (std < 0.02)     # bright enough AND even enough
```

**`base`, the reference brightness, is measured on every shot**, not hard-coded. The 99th
percentile of the column means is "the brightest columns, ignoring a few outliers". That
is the bare film base, whatever the exposure, the light's brightness, or the film stock.
So nothing needs recalibrating when you change the lamp or the camera settings.

Then each column must pass **both** tests. Plotting every column of the shot above by its
two numbers shows why one test alone isn't enough:

![Each column as a dot, mean against std: the gaps sit alone in the bright-and-even corner; the sky is even but too dark, the thin shadow is bright but uneven](images/frame-detection/quadrant.png)

| Region | mean vs base | std | Gap? | Why |
|---|---|---|---|---|
| **Real gap** | ≈ base | ~0.01 | ✅ | clear base, nothing in it |
| **Clear sky** | 0.05+ below | low (even) | ❌ fails test 1 | sky is dense on the negative, so it's darker than bare base, even though it's uniform |
| **Thin shadow** | ≈ base | 0.03+ | ❌ fails test 2 | as clear as base in places, but it has *detail*, so it's uneven |
| **Ordinary picture** | well below | high | ❌ fails both | |

---

## 6. From gap columns to gaps

`gap_cols` is a row of 1024 true/false values. `_runs()` turns it into a list of
`(start, end)` ranges, in two clean-up passes:

![Three rows of cells: the raw gap columns, then a 2-px hole filled, then a 4-px speck dropped, leaving two gaps](images/frame-detection/runs.png)

1. **Holes narrower than 3 px are filled.** One noisy column shouldn't split a gap in two.
2. **Runs narrower than max(4 px, 1% of the width)** (10 px at 1024) are dropped. That's
   a speck of dust or a bright scratch, not a gap.

**Empty check:** if **90%** or more of the columns are gap columns, there's no film in
view (past the end of the strip): status `empty`.

---

## 7. From gaps to a frame

A frame is the stretch **between** two gaps: from the **end** of one to the **start**
of the next.

### With a calibrated frame width (the normal case)

```python
frames = [(a_end, b_start) for every pair of gaps a, b (a left of b)
          if |(b_start − a_end) − expected_width| ≤ 5% of expected_width]
```

Every pair is tried, not just neighbours. That way a false gap *inside* the picture is
skipped over:

![Gaps A, F and B: A to F is 0.41 W and F to B is 0.56 W, both rejected; A to B is exactly W, so it is the frame](images/frame-detection/pairs.png)

**±5%** is roughly ±1.8 mm on a 36 mm frame. That's enough for cameras that space their
frames slightly differently, and tight enough to reject coincidences.

### Without calibration

Only neighbouring gaps, at least **30%** of the image width apart.

### Picking one

There can be more than one candidate: a frame and a half of the next. The one **closest
to the image center** wins:

```python
x0, x1 = min(frames, key=lambda f: abs((f[0] + f[1]) / 2 - center))
offset_px      = (x0 + x1) / 2 − center
frame_width_px = x1 − x0
```

Status `ok`.

---

## 8. Only one edge visible: the fallback

At the start of a strip, or with a pressure-frame window that hides one gap, there can be
a single gap. It says *the frame starts here* or *the frame ends here*, but not which.
Both readings are computed, and only one that puts the frame **within 15% of the frame
width from the image center** is believed:

![One gap at s–e. Reading 1 puts the frame to its right, 18 px from center: believed. Reading 2 puts it to its left, 722 px off: rejected](images/frame-detection/lone-gap.png)

Why near the center? The film was just advanced by one frame (or lined up by hand), so the
frame should be *roughly* centered. A reading that says "the frame is far off" is more
likely a false gap.

More safeguards:

- **Wide runs are excluded.** A bright run wider than **15%** of the frame width can't be a
  real gap (35mm: 2 mm of 36; 6×6: 6 of 56). It's a gap merged with clear picture (a thin
  negative, a sky at the edge) or blank film. Its edge is in the wrong place, so it can't
  be used alone. (It *can* be used in step 7, if a real gap sits exactly a frame width away.)
- **The readings must agree.** If several lone gaps give believable readings that differ
  by more than **2%** of the frame width, nobody can tell which is right.

If it passes: status `partial` (the average of the readings). If not: status `none`. The
scan then asks you to line the frame up instead of moving film on a guess.

### The whole decision tree

![Decision tree: mostly gap columns means EMPTY; two gaps a frame width apart means OK; a believable lone gap means PARTIAL; otherwise NONE](images/frame-detection/decision.png)

---

## 9. Calibration: pixels ↔ motor steps

The detector gives pixels. The motor wants steps. `calibrate()` in
[`operations.rs`](../src/operations.rs) measures the ratio once per setup:
shoot A, move the film **200 steps**, shoot B, and measure how far the picture moved.
`px_per_step = shift / 200`.

The sign matters. Depending on how the camera is mounted, a positive motor move can push
the picture left or right in the image. Keeping the sign means the scanner doesn't care.

### Method a: frame edges, when both shots have a whole frame

![Shot A has its frame center at 450, shot B at 541: the film moved 91 px for 200 steps, so px_per_step is 0.455](images/frame-detection/calibration.png)

`shift = B.offset_px − A.offset_px`. The gaps are sharp, so this is precise, and it isn't
fooled by uneven lighting.

### Method b: cross-correlation, otherwise (`measure_shift`)

If the edges aren't visible, compare the **whole brightness profile**. Reduce each shot to
its column means (as in step 4, but using all rows), subtract the average, and slide B
over A to find the lag where they match best:

![Top: the column brightness curves of shots A and B, the same shape shifted. Bottom: the match score for each lag peaks at +37 px, the true shift](images/frame-detection/shift.png)

Two refinements:

- **Sub-pixel peak.** The best lag is a whole number. A parabola fitted through the peak and
  its two neighbours (`y0, y1, y2`) gives the true top:
  `lag += 0.5 · (y0 − y2) / (y0 − 2·y1 + y2)`.
- **Ignoring the mask.** The pressure frame's window is a dark border that **doesn't move
  with the film**. If it were included, it would pull the match towards "no shift".
  `_lit_columns()` keeps only the columns that are lit in **both** shots, minus a 1% margin
  on each side:

![A shot with the dark pressure-frame mask on both sides; only the lit columns between them are compared](images/frame-detection/mask.png)

### Frame width

The calibration also stores `frame_width_px`, which steps 7 and 8 need. It's measured
directly when shot A shows a whole frame. Otherwise it's calculated from the format:

`frame_width_px = |px_per_step| × steps_per_mm × frame_mm`

**Worked example** (35mm, sprocket drive): `steps_per_mm = 2038 / 47.5 ≈ 42.9`. If 200
steps moved the picture 91 px, `px_per_step = 0.455`, and a 36 mm frame is
`0.455 × 42.9 × 36 ≈ 703 px` wide in a 1024 px shot.

---

## 10. Centering: closing the loop

`center_frame()` in [`centering.rs`](../src/centering.rs):

![Centering loop: shoot and detect; stop if empty or none; done if within 4 px; give up after 4 corrections; otherwise move by −offset / px_per_step and shoot again](images/frame-detection/centering-loop.png)

**The correction:** the frame is `offset_px` away from the center, so the film must move
`−offset_px`. Divided by `px_per_step`, that's steps. With the numbers above: frame at
−32 px, `px_per_step = 0.455`, so `steps = round(32 / 0.455) = +70`.

**Why a loop, and not one move?** The calibration is never perfect, the motor's gears have
play, and the film can slip a little. Shooting again after each move checks the result,
and the next correction fixes what's left. It usually takes 0 or 1 correction. Four is
the limit.

**Tolerance: 4 px.** In a 1024 px shot of a 36 mm frame, that's about 0.2 mm on the film.

### Backlash: always arrive from the same side

The 28BYJ-48's gearbox has play. When the motor reverses, the first few steps only take
up that play and the film doesn't move. A backwards correction would always fall short.

`move_settled()` in [`arduino.rs`](../src/arduino.rs) makes every move end
going **forwards**: a backwards move of `n` steps becomes `n − 30`, then `+30`.

![Left: a plain −70 move leaves the film at −50 because of gear play. Right: −100 then +30 lands the film exactly at −70, with the last motion forwards](images/frame-detection/backlash.png)

---

## 11. Over a whole strip

`scan_strip()` repeats: advance one frame, `center_frame()`, shoot, and so on. Three
more ideas sit on top of the detector.

### Learning the frame spacing (`PitchTracker`)

![The advance starts at the nominal 1630 steps, then follows the median of the measured spacings, about 1650; a 2104-step outlier from a slip is ignored](images/frame-detection/pitch.png)

The advance starts at the format's nominal pitch (38 mm = 1630 steps for 35mm). After
each frame that came out **centered**, following another centered one, the real distance
between the two is recorded. The next advance is the **median of the last five**. A
spacing more than **25%** off the nominal pitch (the film slipped, someone pressed a
button) is ignored. After a few frames, frames land centered on the first shot and no
corrections are needed.

### Blank frames and the end of the strip

A position counts as **nothing here** when:

- the detector says `empty`, or
- it says `none` and **≥ 70%** of the view is bare-film runs (a thin negative stays under
  45%; past the end of the strip it's about 85%), or
- centering pulled the film **backwards** by more than half a frame. It found the frame
  it had *already* shot, so there's nothing new ahead.

The first time, the scan assumes a blank frame and looks one frame further. The second
time in a row, it's the end of the strip and the scan stops.

### When to ask for help

| Result | What the scan does |
|---|---|
| `centered` | shoot, move on |
| `uncertain`, within 16 px (4× tolerance) | shoot anyway, log "only roughly centered" |
| `uncertain`, more than 16 px off | pause: "won't center, calibration may be stale"; you line it up with the buttons |
| `failed` | pause: "frame not found"; you line it up |

---

## 12. Seeing what the detector saw

The app's **Check framing** button (and `film-scanner preview`) runs the detector on one
shot and draws its findings with `annotate()`:

![The annotated shot: red boxes for the gaps used, a faint box for a bright band not used, green lines for the frame edges and center, a white line for the image center](images/frame-detection/annotate.png)

The distance between the thick green line and the white line is the offset. If a faint
box sits where you'd expect a gap, that's the gap the detector *didn't* believe. The
table in step 5 usually says why.

---

## 13. All the knobs

| Constant | Value | Where | Meaning |
|---|---|---|---|
| `BASE_MARGIN` | 0.04 | detect | a gap column is within this of the bare-base brightness |
| `GAP_MAX_STD` | 0.02 | detect | …and at most this uneven, top to bottom |
| `EMPTY_FRACTION` | 0.9 | detect | this share of gap columns means no film |
| `MIN_FRAME_FRACTION` | 0.3 | detect | uncalibrated: a frame is at least this share of the width |
| `WIDTH_TOLERANCE` | 0.05 | detect | two gaps frame a picture if within ±5% of the calibrated width |
| `MAX_GAP_FRACTION` | 0.15 | detect | a real gap is at most this share of the frame width |
| `LONE_GAP_RANGE` | 0.15 | detect | one gap alone must put the frame this close to center |
| `LONE_GAP_AGREEMENT` | 0.02 | detect | several lone gaps must agree to this |
| `MASK_LEVEL` | 0.04 | detect | columns darker than this are the pressure-frame mask |
| `MAX_OFFSET_PX` | 4 | centering | centered when within this many pixels |
| `max_iter` | 4 | centering | corrections before giving up |
| `MOSTLY_BARE` | 0.7 | centering | this share of bare film, frame not found: nothing here |
| `backlash` | 30 | arduino | overshoot steps for backwards moves |
| `MIN_CAL_SHIFT_PX` | 10 | operations | calibration refuses a smaller shift (motor not turning?) |

All brightness values are on the 0–1 scale, after the slide flip.

---

## 14. Reproducing the figures

All the figures come from
[`images/frame-detection/make_figures.py`](images/frame-detection/make_figures.py). It runs
the Python the app was ported from, kept in [`reference/`](../reference/README.md), on
synthetic strips from [`reference/tests/synth.py`](../reference/tests/synth.py). The code
shown on this page is that Python too: it reads more easily than the loops of
[`detect.rs`](../src/detect.rs), and [`tools/parity.py`](../tools/parity.py) checks that
the two find the same thing. The script needs Python;
[uv](https://docs.astral.sh/uv/) fetches what it imports:

```sh
uv run --no-project --with matplotlib --with numpy --with pillow --with pyserial \
    python docs/images/frame-detection/make_figures.py
```

Any real shot can be explored the same way, from the `reference/` folder:

```python
from film_scanner.detect import load_gray, _profiles, detect_frame
img = load_gray("shot.jpg")
mean, std = _profiles(img, "negative")      # plot these two
print(detect_frame(img, "negative", expected_width_px=700))
```

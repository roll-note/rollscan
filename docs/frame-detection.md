# Frame detection and centering, in depth

This is the long version of [How it works › Finding the frame](how-it-works.md#finding-the-frame).
It follows one picture through the whole chain: from what the camera sends to "move the
film 70 steps forward", with the reasoning behind each threshold.

The picture is a look through the camera's **live view** when it has one, and a real shot
when it hasn't. Everything from section 3 on is the same for both; where the two differ,
it is said.

The code lives in three files:

| File | What it does |
|---|---|
| [`detect.rs`](../src/detect.rs) | Looks at **one picture** and says where the frame is (`detect_frame`, `detect_frame_with` when the film's base was measured), or compares **two pictures** and says how far the film moved (`measure_shift`). `measure_base`: the film's bare base, in a picture of it. Pure image analysis, no hardware. |
| [`operations.rs`](../src/operations.rs) | `film_base`: measures the film's base before a calibration. `calibrate`: links pixels to motor steps. `annotate`: draws what the detector saw. |
| [`centering.rs`](../src/centering.rs) | `center_frame`: the detect → move → detect loop. `scan_strip`: the whole strip, frame after frame, and the check of each photo. |
| [`camera.rs`](../src/camera.rs) | `frame_at_rest`: the film as the live view shows it once it has stopped moving. |

The plots below come from running the real detector on synthetic shots (see
[Reproducing the figures](#14-reproducing-the-figures)). They were drawn before the live
view was used: where a figure says "shoot", read "look at the film".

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

### Through the live view

`frame_at_rest()` in [`camera.rs`](../src/camera.rs) reads the live view, about 20 frames
a second on the X-T5, each 1024 px wide:

1. **Let the first quarter of a second go by.** The camera shows what it saw a moment
   ago, and the film has only just stopped.
2. **Wait for the film to be at rest.** Each frame is compared with the one before
   (`profile_change()` in [`detect.rs`](../src/detect.rs)): the largest change in a
   column's mean brightness, once a change of the whole picture's brightness is taken out
   (a lamp that flickers changes every column alike). Under **0.1**, the film is at rest.
   Film that is still moving goes by whole pixels between two frames and changes the columns
   at a frame's edge by far more than that. A room that shakes the camera by a tenth of a
   pixel changes the columns at the window's edge by 0.02 to 0.05 (measured on the
   prototype): that is not the film moving, and a tighter limit never let it pass.
3. **Three frames at rest, then the mean of the next five.** Any frame that differs from
   the one before starts the count again. The mean has less noise than a single frame,
   so the frame's place is read more finely.

If nothing comes to rest within **10 seconds**, or the live view stops, that is an error
and the scan ends: film is never moved on a picture that can't be trusted.

No shot is taken. The picture is brightness only, values from **0.0 (black) to 1.0
(white)**, with the black bars the camera adds above and below a 3:2 picture; they are
outside the rows the detector reads (section 4).

### In a real shot

Without one, and for the check of every shot that is kept, the picture is a **real
shot**. `Gphoto2ShotCamera::preview()` in [`camera.rs`](../src/camera.rs), with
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
base     = np.percentile(median_of_9(mean), 99)    # brightness of bare film
gap_cols = (mean > base - 0.04) & (std < 0.02)     # bright enough AND even enough
```

**`base`, the reference brightness, is never hard-coded.** It is the film's own, known in
one of three ways, from the surest to the least sure:

1. **Measured at the calibration** (next section): the detector is given the base's level
   and its grain.
2. **Learned as the scan goes**, when it wasn't measured: from the gaps on either side of
   each frame found with both its edges.
3. **Guessed from the picture**, when there is neither yet: the 99th percentile of the
   column means, "the brightest columns, ignoring a few outliers", once lines thinner than
   9 columns are taken out (a camera's sharpening leaves bright fringes beside sharp dark
   edges, brighter than anything on the film).

**For the guess, lines thinner than 9 columns are taken out first** (each column is replaced by the median
of the 9 around it, for this one number only). A camera sharpens what its live view shows,
and that leaves a column or two brighter than anything on the film beside every sharp dark
edge: the window's sides, each dense bar in a picture. On a picture with many such edges
those fringes were the brightest hundredth of the columns, the level came out 0.04 too
high, and the real gaps were just too dark to count: no gap was found at all.

### The film's base, measured

A guess from each picture goes wrong on a frame with no gap in view (the brightest part of
the picture is taken for the base), and `0.02` is a limit set on still photos: a live view
is grainier. So the calibration starts by measuring the base on the film that is about to
be scanned (`measure_base()` in [`detect.rs`](../src/detect.rs)):

| Measured in | How | What it gives |
|---|---|---|
| **A blank frame** | unexposed film in front of the camera, from one side of the window to the other | the base's **level**, its **grain** (how uneven a column of it is), and the **light across the picture** (the level column by column: a lamp and a lens are never quite even) |
| **A gap picked by hand** | a rectangle drawn on the live view, inside a gap between two frames | level and grain. For film that came back from the lab already cut, with no blank frame |
| **Nothing** | skipped | the base is learned as the scan goes (2 above) |

With a measured base, the two tests become:

```python
gap_cols = (mean > level_at(x) - 0.04) & (std < max(0.02, 1.5 * grain))
```

`level_at(x)` is the light across the picture where a blank frame was measured, the one
level otherwise. A measure refuses what is not all bare film: a blank frame with a picture
in it, a rectangle that runs over a gap's edge.

**The measure belongs to one film, one exposure and one lamp.** A colour negative's orange
base and a black-and-white base are not as clear as each other, and on the prototype the
base read 0.54, 0.58 and 0.60 to 0.64 over one afternoon as the setup was changed (it held
to 0.003 while it wasn't). So:

- **Scan with manual exposure**, or the level moves with every picture.
- **One calibration for each film**: a scan asks for one made for the roll it is given.
- **A measure that is out of date is not silently replaced by a guess.** Nothing on a film
  is clearer than its base: when a picture shows something more than `0.04` brighter than
  the measured base (`base_out_of_date()`), the measure is another film's. The scan stops
  and asks; it goes on with a guess only once you have said so. (A picture all *darker*
  than the base says nothing: a dense frame with no gap in view is that too.)

The photos themselves are read without the measure: a photo's tones are not the live
view's.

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

`gap_cols` is a row of 1024 true/false values. `_runs()` and `_bridge()` turn it into a
list of `(start, end)` ranges, in three clean-up passes:

![Three rows of cells: the raw gap columns, then a 2-px hole filled, then a 4-px speck dropped, leaving two gaps](images/frame-detection/runs.png)

1. **Holes narrower than 3 px are filled.** One noisy column shouldn't split a gap in two.
2. **A break of at most 6 px is bridged when it is grain, not picture**: every column in it
   as bright as the base, and no more uneven than **0.04** (twice the limit for a gap
   column). In a live view the bare base sits close to the 0.02 limit (0.015, some columns
   0.03), and a speck of dust on it pushes a few columns over: from one frame to the next
   a gap was cut in two, and its edge lost. (The figure shows passes 1 and 3.)
3. **Runs narrower than max(4 px, 1% of the width)** (10 px at 1024) are dropped. That's
   a speck of dust or a bright scratch, not a gap.

**Empty check:** if **90%** or more of the columns are gap columns, there's no film in
view (past the end of the strip): status `empty`.

---

## 7. From gaps to a frame

A frame is the stretch **between** two gaps: from the **end** of one to the **start**
of the next. Before calibration that is all there is to go on: two gaps in a row, at least
**30%** of the image width apart.

Once calibrated, the detector knows how wide a frame is (`W`) and how wide a gap is (`g`),
and it is much more careful about what it calls an edge.

### An edge is where dense picture borders a bright run

On a well-exposed negative every bright run is a gap, and both its ends are frame edges. On
a **thin** negative that isn't true: the parts of a picture where the scene was dark are as
clear and even as the bare base. They merge with the gap into one wide run, or show up as
clear bands inside the picture. A run's end is then just the place where the picture slowly
gets denser.

So for each end of each run, the detector looks at the **4 columns just outside it** and
counts in how many rows the picture is dense there (darker than the base by more than
0.04). If they aren't, it looks **up to 8 columns further out**: between a gap and the
picture a live view shows a soft fringe, 3 to 8 columns as bright as the base but too
uneven to belong to the run, and the dense picture starts right after it. The edge is put
at the first dense column found, not at the run's end. A frame's edge is a straight line from top to bottom: wherever the picture next to
it has any density, it shows. Measured on real thin negatives, a frame edge is dense in
**60 to 100%** of the rows, and the fading end of a clear band in **35% or less**. The limit
is **50%**.

![A thin negative: the previous frame ends in dense picture, then one bright run holds the gap and the clear start of this frame. A clear band further in fades out on both sides. The real gap on the right is bordered by dense picture on both sides](images/frame-detection/edges.png)

Two more rules:

- **The window is not a frame.** The pressure frame's window is black beyond its edge,
  like very dense picture. A run that starts within 1% of the picture's width of the lit
  area's edge gets nothing from that side.
- **A run wider than 1.5 gaps may belong to the neighbour.** It is a gap merged with clear
  picture. Where dense picture borders it, a frame does end or start there, but it may be
  the **previous or next** frame, and this one is then one gap's width further. Both
  readings are kept, and the rest of the evidence decides.

That gives two lists: places where this frame may **start**, and places where it may
**end**.

Two kinds of edges are told apart from those, for the case where only one side can be
used (section 8):

- **A gap seen from both sides**: dense picture on both sides of a run, a gap's width apart
  (within 25%). Nothing in a picture looks like that from top to bottom: its two edges are
  the surest there are.
- **An edge that is not seen**: dense picture on one side of a run only, and from that edge
  to the run's other end is a gap's width (within 25%). The run is then the gap, and the
  other frame starts (or ends) at its other end, in picture too clear to show it. This is
  the thin negative whose frame begins as clear as the base, next to a neighbour that
  doesn't.

### Both edges: status `ok`

```python
frames = [(x0, x1) for x0 in starts for x1 in ends
          if |(x1 − x0) − W| ≤ 5% of W]
```

Every start is tried with every end, not just neighbours. That way a false edge *inside*
the picture is skipped over:

![Gaps A, F and B: A to F is 0.41 W and F to B is 0.56 W, both rejected; A to B is exactly W, so it is the frame](images/frame-detection/pairs.png)

**±5%** is roughly ±1.8 mm on a 36 mm frame. That's enough for cameras that space their
frames slightly differently, and tight enough to reject coincidences.

There can be more than one candidate: a frame and a half of the next. The one **closest
to the image center** wins:

```python
x0, x1 = min(frames, key=lambda f: abs((f[0] + f[1]) / 2 - center))
offset_px      = (x0 + x1) / 2 − center
frame_width_px = x1 − x0
```

---

## 8. Only one edge visible: the fallback

At the start of a strip, with a window that hides one gap, or on a thin negative, there may
be edges on one side only. Each gives a reading: a start puts the frame's center at
`start + W/2`, an end at `end − W/2`. Only a reading that puts the frame **within 15% of
the frame width from the image center** is believed:

![One gap at s–e. Reading 1 puts the frame to its right, 18 px from center: believed. Reading 2 puts it to its left, 722 px off: rejected](images/frame-detection/lone-gap.png)

Why near the center? The film was just advanced by one frame (or lined up by hand), so the
frame should be *roughly* centered. A reading that says "the frame is far off" is more
likely a false edge.

**The readings must agree.** If several believable readings differ by more than **2%** of
the frame width, nobody can tell which is right.

**Except that a gap seen from both sides is believed over the rest.** When one of its two
edges gives a believable reading, the other readings are not asked: an edge inside a
picture (where it turns as clear as the base, say) can look like a frame's end and point
somewhere else, and used to veto the one reading that was right.

**An edge that is not seen only ever counts here**, as one reading among the others: it is
never paired with another edge to call a frame `ok`, and nothing is worked out from it in
turn.

If it passes: status `partial` (the average of the readings). If not: status `none`. The
scan then asks you to line the frame up instead of moving film on a guess. On a very thin
roll that happens often: when neither this frame nor its neighbours are dense at their
edges, there is nothing to see.

### The whole decision tree

![Decision tree: mostly gap columns means EMPTY; a start and an end a frame width apart means OK; believable edges on one side that agree means PARTIAL; otherwise NONE](images/frame-detection/decision.png)

---

## 9. Calibration: pixels ↔ motor steps

The detector gives pixels. The motor wants steps. `calibrate()` in
[`operations.rs`](../src/operations.rs) measures the ratio once per setup, and at the same
time what the rig loses between the motor and the film.

The sign matters. Depending on how the camera is mounted, a positive motor move can push
the picture left or right in the image. Keeping the sign means the scanner doesn't care.

### Four looks, two distances

The obvious way is to shoot, move 200 steps, shoot again, and divide. On the prototype that
reads **5% too low**, because every move loses a few steps at its start whatever its length:
while the motor is at rest the film relaxes, and the first steps only take that up. Over
200 steps a loss of 10 steps is 5%; over 600 it is under 2%.

So calibration moves **twice**, and uses the difference:

1. forwards 100 steps, further than any play, so the film starts from a known state;
2. picture A, forwards **200 steps**, picture B;
3. forwards **600 steps**, picture C;
4. backwards 200 steps, picture D; then the film is brought back to about where it started.

Each picture is a look through the live view (section 2), so calibrating takes no shot.
Without a live view, each is a real shot.

![The picture's shift against the steps sent, for 200 and 600 steps: the line through the two points gives the true scale and crosses zero at the steps lost; a line from zero through the first point alone is too flat](images/frame-detection/two-distances.png)

```python
px_per_step = (shift_BC − shift_AB) / (600 − 200)        # the loss cancels out
dead_steps  = 200 − |shift_AB / px_per_step|              # lost at the start of a move
play_steps  = 200 − |shift_CD / px_per_step|              # lost on turning round
```

**Measured on the prototype:** 0.4625 px per step over 200 steps alone, 0.4867 over 600
alone, and **0.491** from the two together, which agrees with the film itself (the spacing
between two frames in the picture is 38 mm). The rig loses 6 to 14 steps at the start of a
move and 45 to 53 on turning round.

### Measuring a shift (`measure_shift`)

Each shift is measured on the **whole brightness profile**. Reduce each shot to its column
means (as in step 4, but using all rows), and slide one over the other to find the lag
where they are most alike:

![Top: the column brightness curves of shots A and B, the same shape shifted. Bottom: how alike they are at each lag peaks at +37 px, the true shift](images/frame-detection/shift.png)

**Alike** means correlated: at each lag, only the columns the two shots share are
compared, each with its own average taken off and scaled by its own spread, so a score is
1 when one is the other made brighter or more contrasted. Lags where they share less than
half the columns aren't tried, which caps a shift at half the window: 600 steps move the
picture about 300 px of 1000.

The plain sum of products that this replaced grows with the overlap, so it favours small
lags. Most pictures are contrasted enough for that not to matter. On a thin negative,
flat but for a gap or two, it read 71 px for a move of 142 and 124 px for one of 396: the
calibration then said 0.74 px a step where the film moved 0.51, and frames 1148 px wide in
a picture 1024 px wide.

Two refinements:

- **Sub-pixel peak.** The best lag is a whole number. A parabola fitted through the peak and
  its two neighbours (`y0, y1, y2`) gives the true top:
  `lag += 0.5 · (y0 − y2) / (y0 − 2·y1 + y2)`.
- **Ignoring the mask.** The pressure frame's window is a dark border that **doesn't move
  with the film**. If it were included, it would pull the match towards "no shift".
  `_lit_columns()` keeps only the columns that are lit in **both** shots, minus a 1% margin
  on each side:

![A shot with the dark pressure-frame mask on both sides; only the lit columns between them are compared](images/frame-detection/mask.png)

The frame found in each shot isn't used for this: over 600 steps the frame nearest the
center isn't the same one in both, and on a thin negative it may not be a frame at all.

### Frame and gap width

The calibration also stores `frame_width_px` and `gap_px`, which steps 7 and 8 need. Both
come from the format, which says how wide a frame and a gap are in millimetres, and from
how many pixels a millimetre is in the picture:

```
frame_width_px = px_per_mm × frame_mm
gap_px         = px_per_mm × (pitch_mm − frame_mm)
```

`px_per_mm` is read off the **height of the film in the picture**. The pressure frame's
window is exactly as tall as a frame (24 mm for 35mm film, standard or panoramic; 56 mm for
120 film), so:

```
px_per_mm = film_height_px ÷ height_mm
```

`film_height_px()` in [`detect.rs`](../src/detect.rs) measures it in the first look of the
calibration: the tallest stretch of lit rows, a row being lit when its brightest few pixels
are (the gaps keep a row lit however dense the picture is along it). The camera is taken
to be level with the film: a window that leans in the picture reads taller than it is.

The motor gives a second, rougher answer: `|px_per_step| × steps_per_mm`, where
`steps_per_mm` is the drive's on paper. On the prototype it came out 1 to 2.5% under the
height's, 5% on a thin roll. It is the fallback when the window's top or bottom isn't in
the picture, and the cross-check: when the two are more than 10% apart, the height still
stands, being what the detector will see, and the calibration warns that the motor and the
picture disagree. Either the film slipped (calibrate again), or the window isn't as tall as
a frame.

> **The window must be exactly as tall as the frame.** That is how the parts in this
> repository are made. With a pressure frame of your own whose window is taller or shorter,
> the height says the wrong scale and frames are looked for at the wrong width: the
> calibration's warning says so when it is more than 10% off.

Neither is measured between two gaps. On a thin negative, the two "gaps" on either side of
a frame can be any two bright bands: on the prototype that gave 954 px, then 510 px, for a
frame of 758.

**Worked example** (35mm): the film shows 533 px tall in a 1024 px live view, so
`px_per_mm = 533 / 24 ≈ 22.2`: a 36 mm frame is `≈ 800 px` wide and the 2 mm gap `≈ 44 px`.
A panoramic frame on the same film is `22.2 × 65 ≈ 1443 px`. The motor's scale, with
`px_per_step = 0.510` and `steps_per_mm = 2038 / 47.5 ≈ 42.9`, says `21.9`: close enough
for the height to be believed.

### Live view or shots: a calibration is used the way it was made

The calibration file records what its pixels were measured in: `"source": "live"` or
`"shot"`. A scan refuses a calibration of the other kind ("Calibrate again: the camera is
now used with its live view"), because nothing guarantees that a live frame and a shot
show the film at exactly the same scale. A file with no source was made in shots, before
the live view was used.

---

## 10. Centering: closing the loop

`center_frame()` in [`centering.rs`](../src/centering.rs):

![Centering loop: shoot and detect; stop if empty or none; done if within 4 px; give up after 4 corrections; otherwise move by −offset / px_per_step and shoot again](images/frame-detection/centering-loop.png)

**The correction:** the frame is `offset_px` away from the center, so the film must move
`−offset_px`. Divided by `px_per_step`, that's steps. For example: frame at −32 px and
`px_per_step = 0.455` give `steps = round(32 / 0.455) = +70`.

**Why a loop, and not one move?** The calibration is never perfect, the motor's gears have
play, and the film can slip a little. Looking again after each move checks the result,
and the next correction fixes what's left. It usually takes 0 or 1 correction. Four is
the limit.

Through the live view a look costs under a second and no shot. Without one, each look is a
real shot, and the last one is the one that is kept.

**Where the frame is wanted.** Normally in the middle: offset 0. When the photos are known
to come out shifted from the live view (next section), the loop aims at the opposite of
that shift, so that the *photo* is centered. Everything in the loop is then measured from
that target instead of from 0.

**Tolerance: 4 px.** In a 1024 px shot of a 36 mm frame, that's about 0.2 mm on the film.

### Play: always arrive from the same side

Between the motor and the film there is play, in the 28BYJ-48's gearbox and between the
sprocket's teeth and the perforations. When the motor reverses, the first steps only take
up that play and the film doesn't move. A backwards correction would always fall short.

`move_settled()` in [`arduino.rs`](../src/arduino.rs) makes every move end going
**forwards**: a backwards move of `n` steps becomes `n − overshoot`, then `+overshoot`.
What is lost turning round is lost twice, once each way, and cancels out. The overshoot is
**one and a half times the play calibration measured** (30 steps if it wasn't measured), so
it is always more than the play.

![Left: a plain −70 move leaves the film at −50 because of gear play. Right: −100 then +30 lands the film exactly at −70, with the last motion forwards](images/frame-detection/backlash.png)

A move **forwards** has the steps lost at the start of a move (`dead_steps`) added to it.
Without that, a correction of a few pixels asks for fewer steps than the rig loses, and the
film doesn't move at all.

The scanner counts what the film was asked to move, not what the motor turned, so the
learned frame spacing isn't thrown off by any of this. The arrows in the app move the film
the same way.

---

## 11. Over a whole strip

`scan_strip()` repeats: advance one frame, `center_frame()`, shoot, and so on. Four
more ideas sit on top of the detector.

### Checking the photo (live view only)

Through the live view, the frame is centered in one picture and photographed in another.
The photo is what counts, so it is checked: the frame is looked for in its JPEG, scaled to
1024 px, exactly as in section 2.

- **The photo shows the frame with both edges (`ok`), more than 8 px off-center:** the
  film is moved by what the photo shows, the photo is deleted and taken once more. The
  log says "the photo came out +20 px off-center, taking it again". Once only: the second
  photo is kept as it is.
- **The photo doesn't show the frame clearly** (`partial`, `none`), or has no JPEG: it is
  kept. The live view's answer stands.
- **The frame was lined up by hand:** never corrected. It is shot where it was put.

**Learning the shift.** Each checked photo also gives a number: where the photo shows the
frame, minus where the live view showed it. `PhotoShift` keeps the last five and takes
their **median**. The next frames are centered at minus that in the live view. So a camera
whose photos come out 20 px from its live view costs one retake on the first frame of a
roll, and none after.

Without a live view there is nothing to check: the photo kept *is* the picture the frame
was centered in.

### Learning the film's base (`BaseLearner`)

When the base was not measured at the calibration, the scan learns it: after each frame
found with **both** its edges, the gaps on either side of it are measured like a gap picked
by hand (`learn_base()`), and the base the next frames are looked for with is the
**median of the last five** such measures. A frame placed by one edge teaches nothing: it
isn't sure enough. Until the first frame is found with both edges, the base is the guess
of section 5. A base that was measured is never replaced by what is learned.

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
| the film is clearer than its measured base | pause: the measure is not this film's; you choose to go on with a guess, or stop and calibrate again |

---

## 12. Seeing what the detector saw

With a live view, the app draws the detector's findings on every live frame, all the
time: the same marks as below. The **Check framing** button looks once the film is at
rest and writes the result in the activity list; without a live view it takes a shot and
shows it. `rollscan preview` saves the picture with the findings drawn by `annotate()`:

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
| `GRAIN_MARGIN` | 1.5 | detect | with the base's grain measured: a gap column may be this many times as uneven |
| `BLANK_SPREAD` | 0.1 | detect | a blank frame's columns are within this of one another |
| `MIN_PICKED` | 4 × 16 | detect | columns and rows a gap picked by hand must have |
| `BaseLearner::WINDOW` | 5 | centering | frames the base is learned from, when it wasn't measured |
| `NEARLY_EVEN_STD` | 0.04 | detect | a break in a gap is bridged when its columns are as bright as the base and at most this uneven |
| `MAX_BREAK` | 6 | detect | ...and the break is at most this many columns wide |
| `EMPTY_FRACTION` | 0.9 | detect | this share of gap columns means no film |
| `MIN_FRAME_FRACTION` | 0.3 | detect | uncalibrated: a frame is at least this share of the width |
| `WIDTH_TOLERANCE` | 0.05 | detect | a start and an end frame a picture if within ±5% of the calibrated width |
| `EDGE_PROBE` | 4 | detect | columns looked at just outside a run, to see what borders it |
| `EDGE_REACH` | 8 | detect | ...or up to this many columns further out, past a soft fringe |
| `DENSE_SHARE` | 0.5 | detect | a run's end is a frame edge if the picture is dense there in this share of the rows |
| `WIDE_RUN` | 1.5 | detect | a run wider than this many gaps may be bordered by the neighbouring frame |
| `GAP_TOLERANCE` | 0.25 | detect | a run this close to the gap's width, with a frame's dense edge on one side, is the gap |
| `MAX_GAP_FRACTION` | 0.15 | detect | …or, without a gap width in the calibration, wider than this share of the frame |
| `LONE_GAP_RANGE` | 0.15 | detect | edges on one side only must put the frame this close to center |
| `LONE_GAP_AGREEMENT` | 0.02 | detect | several such readings must agree to this |
| `MASK_LEVEL` | 0.04 | detect | columns darker than this are the pressure-frame mask |
| `MAX_OFFSET_PX` | 4 | centering | centered when within this many pixels |
| `MAX_CORRECTIONS` | 4 | centering | corrections before giving up |
| `RETAKE_PX` | 8 | centering | live view: a photo found further off-center than this is taken again |
| `PhotoShift::WINDOW` | 5 | centering | live view: photos the shift between live view and photo is learned from |
| `REST_CHANGE` | 0.1 | camera | two live frames differ by less than this: the film is at rest |
| `REST_FRAMES` | 3 | camera | frames in a row that must show it at rest |
| `AVERAGE_FRAMES` | 5 | camera | frames at rest averaged into the picture that is analysed |
| `Rest::REAL.settle` | 0.25 s | camera | live frames let go by after a move, before looking |
| `Rest::REAL.limit` | 10 s | camera | longest wait for the film to be seen at rest |
| `MOSTLY_BARE` | 0.7 | centering | this share of bare film, frame not found: nothing here |
| `BACKLASH` | 30 | arduino | overshoot steps for backwards moves, when the play wasn't measured (else 1.5 × the play) |
| `TAKE_UP_STEPS` | 100 | arduino | calibration's first move forwards, longer than any play |
| `CAL_STEPS` | 200 | operations | calibration's short move; the long one is three times that |
| `MIN_CAL_SHIFT_PX` | 10 | operations | calibration refuses a smaller shift (motor not turning?) |
| `HEIGHT_AGREEMENT` | 0.10 | operations | the film's height gives the scale when within this of the motor's |

All brightness values are on the 0–1 scale, after the slide flip.

---

## 14. Reproducing the figures

All the figures come from
[`images/frame-detection/make_figures.py`](images/frame-detection/make_figures.py). It runs
the Python the app was ported from, kept in [`reference/`](../reference/README.md), on
synthetic strips from [`reference/tests/synth.py`](../reference/tests/synth.py). The code
shown on this page is that Python too: it reads more easily than the loops of
[`detect.rs`](../src/detect.rs), and [`tools/parity.py`](../tools/parity.py) checks that
the two find the same thing. (The Python has no measured base: it is the detector as it
guesses the base from each picture, and that is what the check compares.) The script needs Python;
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
print(detect_frame(img, "negative", expected_width_px=758, gap_px=42))
```

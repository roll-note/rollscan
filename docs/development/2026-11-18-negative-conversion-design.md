# A new way of converting negatives, and adjustments on the positive - design

Status: approved on 2026-11-18. Issues: #15 (the conversion), #25 (the adjustments).

## Why

The positives the app makes today come from a density calculation followed by a print
curve. The maintainer converts the same RAW files in other software with a result he
prefers, and wants the app's positives to look like those. Measured on his files, that
look comes from a different calculation: a reciprocal instead of a logarithm, a
square-root encoding instead of a print curve. No tuning of the present method reaches
it, so the method is replaced.

Once the conversion is right, a few adjustments on the positive make a frame look good
without leaving the app.

## What was measured

Kept outside the repository, on the maintainer's files only:

- 25 black-and-white frames (Fujifilm X-T5) with the black and white points of their
  reference conversions, 6 of them with the reference positive as a 16-bit TIFF.
- 2 colour frames with their reference positive as a JPEG.

Results:

- Given the reference's level values, the steps below reproduce its tone curve to about
  1/255 on all six frames.
- The black point computed here matches the reference to three decimals.
- The white point does not match frame by frame: the reference sits where about
  0.002 % of our pixels are brighter, between 0.0001 % and 0.013 % depending on the
  frame. Sharpening and demosaicing differ, and they decide how high dust and grain
  peak. The default below is calibrated on that roll and can be changed.
- Without a camera colour profile, colours come out 5 to 25 % less saturated than the
  reference on the two colour frames. No profile is used; the saturation adjustment is
  there for that.

Only the X-T5 was measured. The constant `GAIN` below may differ on other cameras.

## Goals

- Tone and neutral balance as close to the reference as the measurements allow.
- One method, with fewer choices than today.
- Basic adjustments on the positive, frame by frame.

## Not done

- A camera colour profile, sharpening, noise reduction, lens corrections.
- Contrast, curves, a grey picker for the white balance.
- Copying one frame's adjustments to others. Later.
- Keeping adjustments after the app is quit.

## What must not happen

- No other software is named anywhere: not in the code, the comments, the page, the
  documentation, the commit messages or the pull requests. The documentation describes
  what the app does and why, in its own terms.
- The RAW file is never changed.

## Approaches considered

1. **Replace the current conversion** (chosen by the maintainer). One method. The
   Print and Linear looks and the density-based black and white points go away.
2. Keep both behind a switch. Nothing lost, but two sets of controls, tests and
   documentation for a method being left behind.
3. Keep the density method and fit its curve to the reference. Rejected: the two are
   different functions of the light, a fit would hold for one roll only.

## Two pull requests

1. The conversion, on `feat/15-negative-conversion`, on top of the conversion already
   written there and not merged yet.
2. The adjustments, on `feat/25-negative-adjustments`, created from the first and
   merged after it.

## Part 1: the conversion

`v` is a sensor value as `raw.rs` reads it today (black level off, 1.0 the ceiling,
demosaiced, nothing else). Everything is done per channel `c`.

1. **Base and white balance.** `base` is measured as today (median of the base area, or
   given, or guessed). `wb_c = base_g / base_c`, so green stays 1. `n_sat = max(wb)`.
2. **Inversion.** `n = wb_c * max(v, 1/65535)`, then
   `lin = clamp(GAIN * 0.01 * (1/n - 1/n_sat), 0, 1)` with `GAIN = 1.04`.
3. **Encoding.** `e = 1.075 * sqrt(lin) - 0.075` when `lin > 0.01947`, else
   `3.8521 * lin`.
4. **Levels.** Measured inside the frame area, on the picture shrunk until its long
   side is 2000 pixels at most (4 times for the camera measured; each pixel the mean of
   those it replaces), channel by channel. The app's preview is that same small copy,
   so the screen and the saved file get the same levels on any camera:
   - `lo` is the value that `clip_shadows` percent of the frame lies below (0.5 by
     default: the value that lands nearest the reference black points once the
     conversion was built and run on the six frames);
   - `hi` is the value that `clip_highlights` percent lies above (0.001 by default at
     this scale, which is the 0.002 % measured at full size).
   - `w = clamp(0.02 + (e - lo) / (hi - lo) * 0.96, 0, 1)`.
   - A channel is never stretched over less than a minimum span, as today, and the
     report says so. The value of that minimum is the builder's call.
5. **Decoding.** `light = w ^ 1.8`.
6. **Output.** The sRGB curve, 16 bits, TIFF, as today.

The film holder is left out of the levels, as today. It lets almost no light through,
so its `lin` is far above 1 before the clamp; the builder picks the threshold and tests
it.

Why the base still matters although the levels are set channel by channel: the white
balance decides how much room each channel has before `lin` reaches 1 and clips. On a
colour frame, converting with no white balance instead of the base's moved the result
by 15 steps of 255 on average.

### What changes for someone using the app

- "Film base" keeps its gesture. It now sets the white balance of the negative.
- The rendering choice (Print, Scene light) disappears.
- One clipping setting becomes two: shadows and highlights.
- The right-hand panel shows the white balance and the levels (0 to 1) instead of
  densities.

Command line:

- `--look` is removed.
- `--clip` becomes `--clip-shadows` and `--clip-highlights`.
- `--black r,g,b` and `--white r,g,b` are levels between 0 and 1, the values the
  command prints, so a roll can still be converted with one frame's numbers.
- `--black-at` and `--white-at` keep their meaning, in the new units.
- `--base`, `--base-rgb`, `--frame` are unchanged.

The `convert` command has not been merged or released yet, so none of this breaks
anything for anyone: plain `feat` commits.

Warnings keep their intent with new tests: a channel clipped in the scan, highlights
lost (a share of the frame at `lin = 1`), a flat frame, holder inside the frame area,
base not pointed at.

`docs/negative-conversion.md` is rewritten for the new method.

## Part 2: adjustments on the positive

Six sliders, all at zero by default, applied to `w` after the levels and before the
decoding, in this order:

1. **Black point, white point.** They move `lo` and `hi` of every channel together, by
   a share of `hi - lo`.
2. **Warmth, tint.** Each channel is raised to its own power, which keeps black and
   white where they are and shifts the colour of the mid-tones: warmth trades red
   against blue, tint trades green against the two others.
3. **Saturation.** `w = Y + s * (w - Y)` with `Y = 0.299 r + 0.587 g + 0.114 b`.
4. **Brightness.** `w = w ^ p`, the same `p` for the three channels.

The ranges and how a slider's position maps to its number are the builder's call: the
middle is "no change", the ends are strong but usable.

They are kept frame by frame: each negative in the list has its own six values, shown
when it is selected, with a button that puts them back to zero. The base, the frame
area and the clipping stay shared by the whole list, as today. Adjustments are sent
with the recipe, so the saved TIFF is what the screen shows. They are forgotten when
the app is quit, like the rest of the list.

The command line gets the same six as options.

## Checking it

- Unit tests on synthetic pictures: a grey wedge stays grey; the black and white points
  land on 0.02 and 0.98; the formula is checked against values computed by hand; each
  adjustment at zero changes nothing, and moves the picture the right way otherwise.
- On the maintainer's files, outside the repository: the six reference TIFFs, expected
  within about 1/255 when given the reference's levels, and within a few steps with our
  own white point.

## Left to the builder

- Module layout inside `negative.rs`, histogram or sort for the percentiles, lookup
  tables.
- The minimum span and the holder threshold.
- Slider ranges, wording of the warnings and of the panel.

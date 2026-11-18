# Turning a colour negative into a positive

The app turns the RAW file of a frame, shot on the scanner, into a positive saved as a
16-bit TIFF. It needs no camera and no Arduino.

## In the app

Pick **Convert** at the top of the window.

1. **Add RAW files**, or drag them from the file manager onto the window, whichever
   view is showing. The files themselves are never changed. Each one shows as it was
   shot: nothing is converted yet.
2. Under the picture, pick **Film base** and click on bare film, in a gap between two
   frames or on the rebate; or drag a rectangle there, bare film and nothing else. A
   click measures a small square around it. It is measured once and serves
   for every negative in the list, so they must be of the same film. It is kept until
   the app is quit.
3. Pick **Frame** and drag a rectangle just inside the frame, leaving out the rebate, the
   gaps and the film holder. The black and white points are measured there, at the same
   place in every negative.
4. Press **Convert**: the negative shows as a positive, and from then on follows the
   rendering and the clipping chosen on the left, and what is drawn on it. **Show the
   negative again** goes back.
5. **Save this positive**, or **Save all**, converted on the screen or not. The files go
   where the scans go, named after the RAW file: `DSCF0012_positive.tif`. Saving again
   replaces the file saved before.

The right-hand panel shows the base and the densities used, and what to check: a channel
clipped in the scan, a thin negative, a frame area that holds some of the film holder.

## From the command line

`rollscan convert` does the same to one file:

```bash
rollscan convert DSCF0012.RAF \
    --base 6620,6880,500,4500 \
    --frame 1560,6480,120,5040
```

- `--base x0,x1,y0,y1` is an area of bare film: a gap between two frames, or the rebate.
  Without it, the clearest film in the picture is taken for the base, which is wrong
  when bare light shows around the film or through a sprocket hole.
- `--frame x0,x1,y0,y1` is the frame itself, without rebate, gaps or holes. Without it,
  the middle of the picture is used.
- `--clip 0.1` is the percentage of the frame left to clip at each end of each channel.
- `--look print` (the default) or `--look linear`.
- `--black r,g,b` and `--white r,g,b` give the black and white points by hand, as
  densities above the base; `--black-at` and `--white-at` take an area of the negative
  instead.
- `--base-rgb r,g,b` gives the base as the sensor reads it, when it was measured before.

The command prints the base and the densities it used, so that a roll can be converted
with the same numbers from one frame to the next.

The method follows what is publicly known of Capture One's Film Negative mode. Three
kinds of statements are kept apart below: **[C1]** is what Capture One has said of its
own mode, **[film]** is general film science, **[ours]** is a choice made here. Nothing
is known of Capture One's internals beyond the **[C1]** lines.

What is confirmed **[C1]**: since 16.7.4, a Film Negative mode sends the picture through
a pipeline of its own, which inverts it and changes how the tools behave and the order
they are applied in. "Convert Negative" switches to that mode and applies Auto Levels.
The levels are set channel by channel, with a clipping percentage kept apart from the
one used for ordinary pictures. There are no profiles for particular films.

## What goes in

The RAW file is read as the sensor measured it **[ours]**: black level taken off, scaled
so that 1.0 is the sensor's ceiling, the three colours filled in at every pixel
(Markesteijn's method, one pass, on Fujifilm's X-Trans; the reading library's own
choice on other sensors). No white balance, no colour matrix, no curve. A value is then
proportional to the light that came through the film.

## The steps

### 1. The film's base

`base = (Rb, Gb, Bb)` is the median of each channel over the area of bare film. The
median does not move for a speck of dust or a scratch in that area.

**[film]** The orange colour of a negative comes from coloured couplers that are there
whether the film was exposed or not, on top of the base's own tint and of the fog. In
each channel that is a density added to everything, the same everywhere. A density added
is a transmittance multiplied, so dividing by the base takes the mask away. (The mask is
there to cancel the dyes' unwanted absorptions, so it does thin out a little where the
film is dense; "constant" is true to a first order.)

### 2. Transmittance

`T = I / base`, for each pixel and channel, held between `epsilon = 0.0001` and 1.
1 is "as clear as the base". Above 1 is noise, a light leak or a hole, and reads as 1.

### 3. Density

`D = -log10(T)`.

**[film]** Why a density and not `1 - x`: on the straight part of its characteristic
curve a film answers `D = gamma * log10(H) + constant`, `H` being the exposure and
`gamma` the contrast of that dye layer. So `D` follows the logarithm of the light of the
scene. The mask and the fog, which are offsets, are subtracted; a difference in contrast
between layers is a factor; and the densities of dyes stacked on one another add up.
`1 - x` does none of that: it turns a ratio of light into a difference.

After the division, a density of 0 is film that received no light: the deepest shadow of
the positive. The highest density is its brightest highlight.

### 4. Levels, channel by channel

For each channel, `lo` and `hi` are the densities that `clip` percent of the frame lie
below and above. Then `N = clamp((D - lo) / (hi - lo), 0, 1)`.

**[film]** This does two things at once. The three layers do not have the same `gamma`,
which shows as a cast that changes from the shadows to the highlights: stretching each
channel's own range to 0..1 divides each by its own contrast. And making the darkest and
the brightest tones of each channel meet makes them neutral, which takes most of an
overall cast away.

The numbers must come from the frame alone. Rebate, gaps and holes are bare base, and a
film holder is opaque: either would set the black or the white point by itself. Whatever
lets through less than a thousandth of the base's light in a channel (a density of 3) is
taken for the holder and left out **[ours]**, and the command says so when it finds
some: give `--frame` then.

Clipping more gives more contrast and a firmer neutral, and loses detail at both ends.
0.1 % to 1 % is the usual range; the default here is 0.1 % **[ours]**, and dust that
covers less than that does not move the levels.

Points given by hand are densities, and an area picked on the negative goes through the
same `T` then `D` sums before it is used. A black or white point forces that tone to be
neutral: on a sunset or under a forest canopy, where nothing was neutral, that removes a
colour that was in the scene.

### 5. From `N` to a picture

`N` is a logarithm of light, not light. Two ways to render it:

- `--look linear`, the light of the scene: `E = 10^((N - 1) * R)`. `R` is the logarithm
  of the ratio between the brightest and the darkest tone kept, 0.3 for each stop; it is
  1.8 here, six stops **[ours]**. Honest and flat, with hard clipping at both ends.
- `--look print`, as on paper: `N` is the exposure of a paper whose density falls from
  `Dmax` to none along an S-shaped curve, `Dp = Dmax * (1 - S(N))` with `S` a logistic
  curve brought to 0 and 1 at the ends, then `light = 10^-Dp`, stretched so that the
  paper's black is black. `Dmax` is 1.7 and the curve's steepness 4.5 **[ours]**.

The print look is the default: the levels have just clipped both ends of the range, and
a toe and a shoulder are what make that clipping gentle.

### 6. Output

The sRGB curve is applied last, and the picture is written on 16 bits a channel.

## Where an adjustment goes

Anything done before the inversion acts backwards: brightening the negative darkens the
positive, warming it cools the positive. So what a person adjusts (the look, the black
and white points) acts on the positive side here. This is probably why Capture One
reorders some tools and turns others off in its Film Negative mode; that is an
inference, not something it has said.

## What goes wrong, and what happens then

| Case | What is done |
|---|---|
| Brighter than the base (`T > 1`) | Read as the base: density 0 |
| Almost no light (`T` near 0) | Held at `epsilon`: density 4 at most, never infinite |
| A channel clipped in the scan | Converted anyway, with a warning: shoot with less exposure |
| Highlights so dense they are noise | Warning past a density of 2.5: shoot with more exposure |
| A thin or flat negative | A channel is never stretched over less than 0.15 of density, and the command says so |
| One colour fills the frame | The levels over-correct: give `--black` and `--white` taken from a neutral frame of the same roll |
| Dust and scratches | Left out by the clipping percentage, as long as they cover less than it |

## Not done: the dyes' crosstalk

**[film]** Each dye also absorbs outside its own band, so each channel's density holds a
little of the two other layers. Since densities add, the mix is linear in density, and a
3 x 3 matrix applied to `(D_r, D_g, D_b)` undoes it; applied to linear values it would
be the wrong operation. The matrix depends on the film's dyes and on the light and the
sensor used to scan it, so it has to be measured for each film. That is what tools with
film profiles do; Capture One apparently does not **[C1]**, and neither does this.

The camera's own colour matrix is not applied either **[ours]**: the positive is in the
sensor's colours, written as if they were sRGB's. Greys are grey; colours are a little
less saturated than they should be.

## Checking it

- `cargo test negative` converts a synthetic step wedge, with an orange base and three
  layers of different contrasts: the steps come out neutral and evenly spaced.
- On real film: shoot a grey card or a step wedge, convert, and check the same two
  things.
- Against Capture One: the same RAW, Convert Negative at a known clipping, a 16-bit TIFF
  out, then compare the grey patches and each channel's curve with this command's
  output at the same clipping.

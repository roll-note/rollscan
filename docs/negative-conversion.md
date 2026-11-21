# Turning a negative into a positive

The app turns the RAW file of a frame, shot on the scanner, into a positive saved as a
16-bit TIFF. It needs no camera and no Arduino. It works for colour and for
black-and-white negatives.

## In the app

Pick **Convert** at the top of the window.

1. The RAW files of the latest scan of negatives are already there: they come in by
   themselves when **Convert** is shown, during the scan as after it. After a scan,
   **Convert the N negatives**, under **Start scan**, takes you there. Each file comes in
   once: one you remove stays out. For other files, **Add RAW files**, or drag them
   from the file manager onto the window, whichever view is showing. The files
   themselves are never changed. Each one shows as it was shot: nothing is converted
   yet.
2. Under the picture, pick **Film base** and click on bare film, in a gap between two
   frames or on the rebate; or drag a rectangle there, bare film and nothing else. A
   click measures a small square around it. It is measured once and serves
   for every negative in the list, so they must be of the same film. It is kept until
   the app is quit.
3. Pick **Frame** and drag a rectangle just inside the frame, leaving out the rebate, the
   gaps and the film holder. The black and white points are measured there, at the same
   place in every negative.

   A rectangle drawn roughly is put right afterwards: drag inside it to move it, or one
   of its edges or corners to resize it. The film's base moves the same way. Starting
   outside it draws another.

   ![A negative as shot, with the film's base and the frame drawn on it](images/app-convert-draw.png)

   *A black-and-white negative of a radio telescope, as the X-T5 shot it, before
   converting: the film's base drawn in yellow on the gap at the left, the frame in
   green.*

4. Press **Convert**: the negative shows as a positive, and from then on follows the
   clipping chosen on the left, and what is drawn on it. **Show the negative again**
   goes back.
5. Under **Adjustments**, change the positive shown: black point, white point, warmth,
   tint, saturation, brightness. Drag a slider or type its value, from -100 to 100; 0
   changes nothing. Each negative keeps its own. The arrow beside a slider, or a double
   click on it, puts that one back; **Reset all adjustments** puts them all back.
   **Black and white** takes every colour out, whatever cast the film has (a black and
   white film that comes out sepia, for one), and saves a grey TIFF. Warmth and tint
   then work as a coloured filter on the lens would: they change how light each colour
   of the scene comes out in grey. Saturation has nothing left to do and is greyed out.

   ![A positive with its adjustments in use, shown cropped to the frame](images/app-convert-adjust.png)

   *Another negative of the same roll, converted with the base and the frame drawn on the
   first one, then warmed and given a deeper black and brighter mid-tones. **On the
   screen** is ticked, so only the frame shows.*

6. Under **Crop to the frame**, **On the screen** shows only the frame, as it will be
   kept; untick it to draw or move the frame again. **In the saved file** keeps only
   the frame in the TIFF, and is ticked to begin with.
7. **Save this positive**, or **Save all**, converted on the screen or not. The files go
   where the scans go, named after the RAW file: `DSCF0012_positive.tif`. Saving again
   replaces the file saved before.

The right-hand panel shows the base, the white balance and the black and white points
used, and what to check: a channel clipped in the scan, tones too bright to hold, a thin
negative, a frame area that holds some of the film holder.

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
- `--clip-shadows 0.5` and `--clip-highlights 0.001` are the percentages of the frame
  left to clip to black and to white in each channel.
- `--black r,g,b` and `--white r,g,b` give the black and white points by hand, as the
  command prints them (between 0 and 1); `--black-at` and `--white-at` take an area of
  the negative instead.
- `--base-rgb r,g,b` gives the base as the sensor reads it, when it was measured before.
- `--black-point`, `--white-point`, `--warmth`, `--tint`, `--saturation` and
  `--brightness` adjust the positive, each from -1 to 1, 0 changing nothing.

The command prints the base, the white balance and the two points it measured, so that a
roll can be converted with the same numbers from one frame to the next.

## What goes in

The RAW file is read as the sensor measured it: black level taken off, scaled so that
1.0 is the sensor's ceiling, the three colours filled in at every pixel (Markesteijn's
method, one pass, on Fujifilm's X-Trans; the reading library's own choice on other
sensors). No white balance, no colour matrix, no curve. A value is then proportional to
the light that came through the film.

## The steps

Everything is done channel by channel.

### 1. The film's base, and the white balance it gives

`base = (Rb, Gb, Bb)` is the median of each channel over the area of bare film. The
median does not move for a speck of dust or a scratch in that area.

The orange colour of a colour negative is there whether the film was exposed or not: it
multiplies the light of every pixel by the same amount in each channel. So the base is
made grey, and the mask with it, by a white balance: `wb = Gb / base`, which leaves
green as it is. `n = wb * value` is the balanced value.

### 2. The reciprocal

`lin = 1.04 * 0.01 * (1/n - 1/n_sat)`, never below 0.

The less light came through the film, the more the scene had sent: the positive is the
reciprocal of the negative. `n_sat` is the largest term of the white balance, which is
what a sensor at its ceiling reads once balanced: taking `1/n_sat` away puts the
brightest thing the sensor can see at black exactly. A value of no light at all is read
as one step of the sensor, so nothing is ever divided by zero.

`lin` above 1 is brighter than the positive can hold, and is held at 1. Far above (10
and more), no film is that dense: it is the film holder.

### 3. The encoding

`e = 1.075 * sqrt(lin) - 0.075`, and `3.8521 * lin` below `lin = 0.01947`, where the two
meet.

A square root spreads the tones the way the eye tells them apart, so that the levels of
the next step act evenly from the shadows to the highlights. The straight part near
black keeps the noise there from being stretched.

### 4. Levels, channel by channel

For each channel, `lo` is the value that 0.5 % of the frame lies below, and `hi` the one
that 0.001 % lies above. Then
`w = 0.02 + (e - lo) / (hi - lo) * 0.96`, held between 0 and 1: the black point lands
just above black and the white point just under white, which leaves a little room at
both ends.

This is what takes the colour cast away. Each channel's darkest and brightest tones are
made to meet the two others', so they are neutral, whatever is left of the mask and
whatever the light of the scene was.

Three things about how they are measured:

- **In the frame alone.** Rebate, gaps and holes are bare base, and a film holder lets
  nothing through: either would set the black or the white point by itself. What is
  recognised as holder is left out, and the app says so when it finds some: draw the
  frame then.
- **On a small copy of the picture.** Grain is much stronger than the tones it sits
  on, most of all in the highlights of the positive, where little light came through.
  The picture is first shrunk until its long side is 2000 pixels at most (4 times for a
  40-megapixel camera), each pixel the mean of those it replaces: that measures the
  tones, not the grain. What is shown in the app is that same small copy, so what is
  saved is what was shown.
- **Almost no clipping of the highlights.** Dust is opaque, so it is white in the
  positive, and it is small. A share as small as 0.001 % reaches past it only when the
  frame is clean. On a dusty frame the white point lands on the dust and the picture
  comes out dark: clip more highlights.

The base still matters although each channel is stretched on its own: the white balance
decides how much room a channel has before it reaches 1 and is held there. With the
wrong one, a channel loses its brightest tones and the two others do not.

A black or white point forces that tone to be neutral: on a sunset or under a forest
canopy, where nothing was neutral, that removes a colour that was in the scene.

### 5. Decoding

`light = w ^ 1.8`.

### 6. Output

The sRGB curve is applied last, and the picture is written on 16 bits a channel.

## Adjusting the positive

Anything done before the inversion acts backwards: brightening the negative darkens the
positive, warming it cools the positive. So the adjustments act on the positive, after
the levels and before the decoding, in this order:

| Adjustment | What it does | At its end (100 in the app, 1 on the command line) |
|---|---|---|
| Black point | Moves every channel's black point up into the picture: a deeper black | A quarter of the way to the white point |
| White point | Moves every channel's white point down into the picture: a brighter white | A quarter of the way to the black point |
| Warmth | Raises each channel to its own power: more red and less blue in the mid-tones | Red's exponent 0.71, blue's 1.41 |
| Tint | The same between green and the two others: more magenta above 0, more green below | Green's exponent 1.41, the others' 0.84 |
| Saturation | Moves each pixel away from its own grey, or towards it | Twice as far; -1 is no colour at all |
| Brightness | Raises the three channels to one power | Exponent 0.5 |

Warmth, tint and brightness are powers, counted between the picture's black and its
white (the two targets of the levels): those two stay where they are, and only what lies
between moves. That is also why warmth and tint do not undo the levels, which a white
balance changed on the negative would: the levels set the two ends, these set the
middle.

Saturation is there for what is not done below: with no colour profile of the camera,
colours come out less saturated than they were, and this brings them back.

In the app the adjustments are kept negative by negative, and forgotten when the app is
quit, like the list itself. The base, the frame and the clipping stay shared by the
whole list.

## What goes wrong, and what happens then

| Case | What is done |
|---|---|
| Brighter than the sensor's ceiling once balanced | Black |
| No light at all | Read as one step of the sensor: very bright, never infinite |
| A channel clipped in the scan | Converted anyway, with a warning: shoot with less exposure |
| Tones brighter than the positive can hold | Held at white, with a warning past 0.1 % of the frame: shoot with more exposure |
| The film holder in the frame area | Left out of the levels, with a warning: draw the frame |
| A thin or flat negative | The measured points of a channel are never closer than 0.05, and the app says so |
| One colour fills the frame | The levels over-correct: give `--black` and `--white` taken from a neutral frame of the same roll |
| Dust and scratches | Left out by the clipping, as long as they cover less than it |

## Not done

- **The camera's colours.** The positive is in the sensor's own colours, written as if
  they were sRGB's: no colour profile of the camera is applied. Greys are grey; colours
  are less saturated than they should be.
- **The film's own colours.** Each dye of a colour film also absorbs outside its own
  band, and each layer has its own contrast, so the mid-tones can keep a slight cast
  that the levels, which only set the two ends, do not remove.
- **Sharpening, noise reduction and lens corrections.**

## Where the numbers come from

The constants (1.04, the encoding, 1.8, the two targets, the two clippings) were set by
measuring conversions of real negatives shot with a Fujifilm X-T5. The method does not
depend on the camera, but 1.04 and the clippings may suit another one a little less
well. The clippings are settings.

## Checking it

- `cargo test negative` converts synthetic step wedges with an orange base: a grey film
  comes out grey from the black target to the white one, the levels are those of the
  frame, dust and the holder do not move them.
- On real film: shoot a grey card or a step wedge, convert, and check that it is grey
  and that its steps are told apart from end to end.

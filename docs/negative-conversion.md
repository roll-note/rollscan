# Turning a negative into a positive

The app turns the RAW file of a frame shot on the scanner into a positive, saved as a
16-bit TIFF. Colour or black-and-white; no camera or Arduino needed.

## In the app

Pick **Convert** at the top of the window.

1. **Bring in the negatives.** The RAW files of the latest scan of negatives come in by
   themselves when **Convert** is shown, during the scan or after. After a scan,
   **Convert the N negatives**, under **Start scan**, leads there.
   - Each file comes in once: one you remove stays out.
   - For others, use **Add RAW files**, or drag them from the file manager onto the
     window, in either view.
   - Files are never changed, and show as shot until converted.
2. **Film base.** Pick **Film base** under the picture and click on bare film (a gap or
   the rebate), or drag a rectangle over bare film only. A click measures a small square
   around it. The base serves every negative in the list, so they must be the same film;
   it is kept until the app is quit.
3. **Frame.** Pick **Frame** and drag a rectangle just inside the frame, without rebate,
   gaps or film holder. The black and white points are measured there, at the same place
   in every negative.

   Drag inside a rectangle to move it, or an edge or corner to resize it; the film's base
   too. Dragging outside draws a new one.

   ![A negative as shot, with the film's base and the frame drawn on it](images/app-convert-draw.png)

   *A black-and-white negative of a radio telescope, as the X-T5 shot it: the film's base
   in yellow on the gap at the left, the frame in green.*

4. **Convert.** The negative becomes a positive, and from then on follows the clipping
   chosen on the left and what is drawn on it. **Show the negative again** goes back.
5. **Adjustments**: black point, white point, warmth, tint, saturation, brightness.
   - Drag a slider or type a value, -100 to 100; 0 changes nothing. Each negative keeps
     its own.
   - The arrow beside a slider, or a double click on it, resets it; **Reset all
     adjustments** resets all.
   - **Black and white** removes every colour, whatever the film's cast (a
     black-and-white film come out sepia, say), and saves a grey TIFF. Warmth and tint
     then act like a coloured lens filter, changing how light each scene colour turns
     out in grey. Saturation is greyed out.

   ![A positive with its adjustments in use, shown cropped to the frame](images/app-convert-adjust.png)

   *Another negative of the roll, converted with the first one's base and frame, then
   warmed, with a deeper black and brighter mid-tones. **On the screen** is ticked, so
   only the frame shows.*

6. **Crop to the frame.** **On the screen** shows only the frame, as kept; untick it to
   redraw or move the frame. **In the saved file**, ticked at first, keeps only the frame
   in the TIFF.
7. **Save this positive**, or **Save all**, converted on the screen or not. Files go to
   the scans' folder, named after the RAW file: `DSCF0012_positive.tif`. Saving again
   replaces the file.

The right-hand panel shows the base, white balance, and black and white points used. It
warns of a channel clipped in the scan, tones too bright to hold, a thin negative, or
film holder inside the frame area.

## From the command line

`rollscan convert` does the same to one file:

```bash
rollscan convert DSCF0012.RAF \
    --base 6620,6880,500,4500 \
    --frame 1560,6480,120,5040
```

- `--base x0,x1,y0,y1`: bare film, a gap or the rebate. Without it, the clearest film in
  the picture is used, which is wrong when bare light shows around the film or through
  a sprocket hole.
- `--frame x0,x1,y0,y1`: the frame, without rebate, gaps or holes. Default: the middle
  of the picture.
- `--clip-shadows 0.5`, `--clip-highlights 0.001`: percent of the frame clipped to black
  and to white, per channel.
- `--black r,g,b`, `--white r,g,b`: black and white points by hand, as the command
  prints them (0 to 1). `--black-at`, `--white-at` take an area of the negative instead.
- `--base-rgb r,g,b`: a base measured before, as the sensor reads it.
- `--black-point`, `--white-point`, `--warmth`, `--tint`, `--saturation`,
  `--brightness`: adjust the positive, -1 to 1; 0 changes nothing.

It prints the base, white balance and both points, so a whole roll can share them.

## What goes in

The RAW file as the sensor measured it: black level removed, scaled so 1.0 is the
sensor's ceiling, colours filled in at every pixel (Markesteijn's method, one pass, on
Fujifilm's X-Trans; the reading library's choice on other sensors). No white balance,
colour matrix or curve, so a value is proportional to the light through the film.

## The steps

Everything is done channel by channel.

### 1. The film's base, and the white balance it gives

`base = (Rb, Gb, Bb)` is each channel's median over the bare film, unmoved by dust or a
scratch there.

A colour negative's orange mask scales every pixel by the same amount per channel,
exposed or not. A white balance turns the base, and the mask, grey: `wb = Gb / base`,
green unchanged. `n = wb * value` is the balanced value.

### 2. The reciprocal

`lin = 1.04 * 0.01 * (1/n - 1/n_sat)`, never below 0.

Less light through the film means more from the scene: the positive is the negative's
reciprocal. `n_sat`, the white balance's largest term, is what a sensor at its ceiling
reads once balanced, so subtracting `1/n_sat` puts the brightest thing it can see at
exactly black. No light reads as one sensor step, so nothing divides by zero.

`lin` above 1 is held at 1. Far above (10 and more), no film is that dense: it is the
film holder.

### 3. The encoding

`e = 1.075 * sqrt(lin) - 0.075`, and `3.8521 * lin` below `lin = 0.01947`, where the two
meet.

The square root spreads tones the way the eye tells them apart, so the levels act evenly
from shadows to highlights. The straight part near black keeps its noise from being
stretched.

### 4. Levels, channel by channel

Per channel, `lo` is the value 0.5 % of the frame lies below, `hi` the one 0.001 % lies
above. Then `w = 0.02 + (e - lo) / (hi - lo) * 0.96`, held between 0 and 1: black and
white points land just inside black and white, with a little room at both ends.

This removes the colour cast: each channel's darkest and brightest tones meet the
others', so they are neutral, whatever is left of the mask and whatever the scene's
light.

They are measured:

- **In the frame alone.** Rebate, gaps and holes are bare base, and a holder lets
  nothing through: either would set a point alone. Anything taken for holder is left out,
  with a warning: draw the frame then.
- **On a small copy.** Grain is far stronger than the tones under it, most of all in the
  positive's highlights. The picture is shrunk to 2000 pixels on its long side at most
  (4 times for a 40-megapixel camera), each pixel the mean of those it replaces: tones,
  not grain. The app shows that copy, so what is saved is what was shown.
- **With almost no highlight clipping.** Dust is opaque, so white and small in the
  positive; 0.001 % gets past it only on a clean frame. On a dusty one the white point
  lands on the dust and the picture comes out dark: clip more highlights.

The base still matters: the white balance sets how much room a channel has before it
reaches 1. With the wrong one, a channel loses its brightest tones and the others don't.

A black or white point forces that tone neutral. On a sunset or under a forest canopy,
where nothing was neutral, that removes a colour the scene had.

### 5. Decoding

`light = w ^ 1.8`.

### 6. Output

The sRGB curve is applied last, and the picture is written on 16 bits a channel.

## Adjusting the positive

Before the inversion, everything acts backwards: brightening the negative darkens the
positive, warming it cools it. So adjustments act on the positive, after the levels and
before the decoding, in this order:

| Adjustment | What it does | At its end (100 in the app, 1 on the command line) |
|---|---|---|
| Black point | Moves every channel's black point up into the picture: a deeper black | A quarter of the way to the white point |
| White point | Moves every channel's white point down into the picture: a brighter white | A quarter of the way to the black point |
| Warmth | Raises each channel to its own power: more red and less blue in the mid-tones | Red's exponent 0.71, blue's 1.41 |
| Tint | The same between green and the two others: more magenta above 0, more green below | Green's exponent 1.41, the others' 0.84 |
| Saturation | Moves each pixel away from its own grey, or towards it | Twice as far; -1 is no colour at all |
| Brightness | Raises the three channels to one power | Exponent 0.5 |

Warmth, tint and brightness are powers between the picture's black and white (the
levels' two targets), which stay put. So unlike a white balance on the negative, warmth
and tint don't undo the levels: the levels set the ends, these the middle.

Saturation makes up for the missing camera colour profile, which leaves colours less
saturated than they were.

In the app, adjustments are per negative and forgotten on quit, like the list. The base,
frame and clipping are shared by the whole list.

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

- **The camera's colours.** The positive is in the sensor's colours, written as sRGB,
  with no camera profile. Greys are grey; colours are undersaturated.
- **The film's own colours.** Each dye also absorbs outside its band, and each layer has
  its own contrast, so mid-tones can keep a slight cast the levels don't remove.
- **Sharpening, noise reduction and lens corrections.**

## Where the numbers come from

The constants (1.04, the encoding, 1.8, the two targets, the two clippings) come from
converting real negatives shot with a Fujifilm X-T5. The method doesn't depend on the
camera, but 1.04 and the clippings may suit another a little less. The clippings are
settings.

## Checking it

- `cargo test negative` converts synthetic step wedges with an orange base: a grey film
  stays grey from the black target to the white, the levels come from the frame, and
  dust and the holder don't move them.
- On real film: convert a shot of a grey card or step wedge, and check it is grey with
  every step told apart.

# How Convert works

How [Convert](negative-conversion.md) turns a negative into a positive, for the curious.
Nothing in it is needed to convert a roll.

## What goes in

The RAW file as the sensor measured it: black level removed, scaled so 1.0 is the
sensor's ceiling, colours filled in at every pixel (Markesteijn's method, one pass, on
Fujifilm's X-Trans; the reading library's choice on other sensors). No white balance,
colour matrix, colour profile or curve, so a value is proportional to the light through
the film.

A negative shot askew is straightened first, before anything else: turned about its
middle by the angle set, each pixel read between the four nearest. The corners that come
from outside the picture let no light through, so they count as film holder and stay out
of the levels. The frame, the base and the points picked are all drawn on the picture
straightened.

## The steps

Everything is done channel by channel.

### 1. The film's base

`base = (Rb, Gb, Bb)` is each channel's median over the bare film, unmoved by dust or a
scratch there.

Every value is divided by it: `t = value / base`, 1 on bare film in every channel. A
colour negative's orange mask scales every pixel by the same amount per channel, exposed
or not, so this removes it. It also makes how bright the negative was shot not matter: a
scan two stops darker gives the same `t`.

The white balance shown, `wb = Gb / base` (green unchanged), is the same thing seen from
the sensor.

### 2. The colour layers

`t' = t ^ (1 / layer)`, with `layer = 1` for green.

Each dye layer of a colour film has its own contrast: on a frame of the X-T5 shot on 120
film, blue's density range was 1.33 times green's and red's 0.81 times. The levels below
make the darkest and the brightest tones neutral, but not those between: blue rises
faster than green and the mid-tones turn blue. Bringing each layer to green's contrast
makes a grey grey all the way.

`layer` is measured on the frame: the slope of the channel's density over the base
against green's, a straight line fitted across the frame's film that takes neither
channel for exact. A flat frame (green's densities spreading less than 0.03) is left at 1.
From greys picked by hand, the line goes through the base, a grey too:
`layer = Σ d · d_green / Σ d_green²` over the greys.

Both are held between 0.5 and 2. A black-and-white film measures close to 1.

### 3. The reciprocal

`lin = 1.04 * 0.01 * (1/n - 1/n_sat)`, with `n = 0.124 * t'`, never below 0.

Less light through the film means more from the scene: the positive is the negative's
reciprocal. 0.124 is what the base read in green on the scans the constants were measured
on, so those convert as they did. `n_sat`, the white balance's largest term, puts a
sensor at its ceiling at exactly black. No light reads as one sensor step, so nothing
divides by zero.

`lin` is not held at 1: the densest parts of a negative stay apart from each other
until the levels.

### 4. The encoding

`e = 1.075 * sqrt(lin) - 0.075`, and `3.8521 * lin` below `lin = 0.01947`, where the two
meet.

The square root spreads tones the way the eye tells them apart, so the levels act evenly
from shadows to highlights. The straight part near black keeps its noise from being
stretched.

### 5. Levels, channel by channel

Per channel, `lo` is the value 0.5 % of the frame lies below. Then
`w = 0.02 + (e - lo) / (hi - lo) * 0.96`: black and white points land just inside black
and white, with a little room at both ends. What lies past them is held at black or
white at the end, after the adjustments.

The white points `hi` are found in two steps:

1. **Sure highlights.** Per channel, `sure` is the value 1 % of the frame lies above:
   bright tones there are many of, not dust.
2. **Widened alike.** Every channel's span from `lo` to `sure` is widened by the same
   share `k`: `hi = sure + k * (sure - lo)`. `k` is the largest one that takes a channel
   to `top`, the value 0.001 % of the frame lies above in it, and never less than 0.

So the sure highlights come out the same in the three channels, and the brightest tone
of the frame just reaches white in the channel that needs the most room. Measured
channel by channel instead, a highlight bright in one channel alone (a speck of dust
denser in one dye layer, a scratch, a coloured light) would set that channel's white
point alone and tint the highlights and the mid-tones.

This removes the colour cast left at both ends, whatever is left of the mask and whatever
the scene's light.

They are measured:

- **In the frame alone.** Rebate, gaps and holes are bare base, and a holder lets
  nothing through: either would set a point alone. Anything taken for holder is left out,
  with a warning: draw the frame then.
- **On a small copy.** Grain is far stronger than the tones under it, most of all in the
  positive's highlights. The picture is shrunk to 2000 pixels on its long side at most
  (4 times for a 40-megapixel camera), each pixel the mean of those it replaces: tones,
  not grain. The app shows that copy, so what is saved is what was shown. The layers are
  measured on the same copy.
- **With almost no highlight clipping.** Dust is opaque, so white and small in the
  positive; 0.001 % gets past it only on a clean frame. On a dusty one the white points
  land on the dust and the picture comes out dark, though not tinted: clip more
  highlights, or pick the white point.

A point picked on the picture replaces the measured one in each channel: what lies under
it is the black or the white of that channel.

A black or white point forces that tone neutral. On a sunset or under a forest canopy,
where nothing was neutral, that removes a colour the scene had.

### 6. Adjustments and curves

See below. The curves come last, on the values held between 0 and 1.

### 7. Decoding and output

`light = w ^ 1.8`, then the sRGB curve, written on 16 bits a channel.

## Adjusting the positive

Before the inversion, everything acts backwards: brightening the negative darkens the
positive, warming it cools it. So adjustments act on the positive, after the levels and
before the decoding, in this order:

| Adjustment | What it does | At its end (100 in the app, 1 on the command line) |
|---|---|---|
| Black point | Moves every channel's black point up into the picture: a deeper black | A quarter of the way to the white point |
| White point | Moves every channel's white point down into the picture: a brighter white | A quarter of the way to the black point |
| Shadows: warmth, tint | Moves each channel's black point its own way: warmth lowers red's and raises blue's, tint (magenta) raises green's and lowers the others' | A twentieth of the way, red and blue; tint moves green that far and the others half |
| Highlights: warmth, tint | The same with the white points | The same |
| Warmth | Raises each channel to its own power: more red and less blue in the mid-tones | Red's exponent 0.71, blue's 1.41 |
| Tint | The same between green and the two others: more magenta above 0, more green below | Green's exponent 1.41, the others' 0.84 |
| Saturation | Moves each pixel away from its own grey, or towards it | Twice as far; -1 is no colour at all |
| Contrast | An S-curve through mid-grey (18 % light): darker below it, brighter above, or the reverse | The slope at mid-grey doubled, or halved |
| Brightness | Raises the three channels to one power | Exponent 0.5 |
| Exposure | Multiplies the light, black included | Two stops: four times the light, or a quarter |
| Curves | Through the points given, smooth and never overshooting them, flat before the first and after the last; a channel's own curve, then the one for all | |

Warmth, tint, contrast and brightness are powers between the picture's black and white
(the levels' two targets), which stay put. So unlike a white balance on the negative,
warmth and tint don't undo the levels: the levels set the ends, these the middle. The
grey picker solves warmth and tint so that the area picked comes out with its three
channels equal; the adjustments after them keep a grey grey.

Saturation makes up for the missing camera colour profile, which leaves colours less
saturated than they were.

In the app, adjustments, the black and white points picked, rotation and the frames of
their own are per negative and forgotten on quit, like the list. The base, the shared
frame, the greys, the layers, the clipping, the frame's shape and the crop serve the
whole list. Taking out its last negative puts them all back as when the app opens, so
the next film starts afresh.

## What goes wrong, and what happens then

| Case | What is done |
|---|---|
| Brighter than the sensor's ceiling once balanced | Black |
| No light at all | Read as one step of the sensor: very bright, never infinite |
| A channel clipped in the scan | Converted anyway, with a warning: shoot with less exposure |
| The base reads under a sixteenth of the sensor's ceiling | Converted anyway, with a warning: shoot with more exposure, the densest parts will be noisy |
| The film holder in the frame area | Left out of the levels, with a warning: draw the frame |
| A thin or flat negative | The measured points of a channel are never closer than 0.05, and the app says so; the layers are left at 1 |
| One colour fills the frame | The levels over-correct, and the layers measured on it are wrong: pick the black and white points, or give `--black`, `--white` and `--layers` taken from a neutral frame of the same roll, or keep that frame's layers for every negative |
| A grey picked on bare film | Refused: it says nothing of the layers |
| A black point picked no darker than white, or a white point no brighter than black, in a channel | Refused, and the channel named |
| Dust and scratches | Left out by the clipping, as long as they cover less than it; one bright in a single channel widens all three white points alike, so it darkens the picture a little but casts no colour |

## Not done

- **The camera's colours.** The positive is in the sensor's colours, written as sRGB,
  with no camera matrix or colour profile. Greys are grey; colours are undersaturated.
- **Each dye's colour beyond its contrast.** Each dye also absorbs outside its band;
  the layers' contrasts are evened out, not that.
- **Sharpening, noise reduction and lens corrections.**

## Where the numbers come from

The constants (1.04, 0.124, the encoding, 1.8, the two targets, the two clippings) come
from converting real negatives shot with a Fujifilm X-T5. The method doesn't depend on the
camera, but 1.04 and the clippings may suit another a little less. The clippings and the
layers are settings.

## Checking it

- `cargo test negative` converts synthetic step wedges with an orange base: a grey film
  and a colour film whose three layers have different contrasts both come out grey at
  every step, the same negative shot two stops darker gives the same positive, its
  densest steps stay apart, the layers are measured or solved from greys, the levels come
  from the frame, dust and the holder don't move them, a speck bright in one channel
  leaves the wedge grey, and points picked on it come out black and white in every
  channel.
- On real film: convert a shot of a grey card or step wedge, and check it is grey with
  every step told apart.

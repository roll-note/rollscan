# Turning a negative into a positive

The camera's pictures of a negative are still negatives. **Convert**, in the app, turns
their RAW files into positives, colour or black and white, saved as TIFF (16 or 8 bits)
or JPEG, or sent to RollNote. No camera or Arduino needed: it works on any RAW negative
shot on the scanner.

The pictures on this page show RAW files of a black-and-white roll shot with an X-T5 on
the scanner.

## The Convert view

Pick **Convert** at the top of the window.

![The Convert view: a negative converted to a positive, with the film's base and the frame drawn on it](images/app-convert.png)

*A black-and-white negative converted: the tools on the left of the picture, the
negatives in a strip under it, the negative's adjustments on the right.*

| Where | What is there |
|---|---|
| Left | **Presets**: looks set at a click, the app's and yours |
| Left of the picture | What a click on it does: **Move**, **Film base**, **Frame**, **Greys**; then **Pick a grey**, **Pick the black point**, **Pick the white point**, the two turns and the crop |
| Under the picture | A toolbar: the frame's shape while drawing frames, "As shot", **Before / after**, **Clipping**, the zoom, the side panels' button and **Picture alone** |
| Bottom | The negatives, as thumbnails marked converted, adjusted or saved, and which are selected |
| Right | Two tabs. **This negative**: as shot or positive, the histogram, the warnings and the adjustments. **All negatives**: what is drawn, the colour layers, the clipping, and what was saved or sent. Under both, **Copy**, **Save**, and, with negatives selected, **Convert N** |

Point at any control for a moment to see what it does and its key; `?` lists the keys.
The panels hide and show as in Scan: each on its own with the toolbar's buttons or `F7`,
`F6` and `F8`, the sides with **Tab**, all of them with **Shift + Tab**; drag their inner
edges, the strip's too, to resize them.

## Converting, step by step

In short: bring in the negatives, draw the film's base and the frame, convert, adjust,
save.

1. **Bring in the negatives.** The RAW files of the latest scan of negatives come in by
   themselves when **Convert** is shown, during the scan or after. After a scan,
   **Convert the N negatives**, under **Start scan**, leads there, and a click on a
   negative in Scan's strip shows that one.
   - Each file comes in once: one you remove (the cross on its thumbnail) stays out.
   - For others, use **+** at the start of the strip, or drag them from the file manager
     onto the window, in either view.
   - Files are never changed, and show as shot until converted.
   - Each thumbnail is marked once its negative is converted, adjusted (or turned, or
     given a frame of its own) and saved; the saved mark goes when something changes
     after the save.
   - A click shows a negative, Left and Right show the one before or after. Ctrl-click
     selects negatives, Shift-click selects the ones between, Ctrl+A selects them all
     and Esc none.
2. **Film base.** Pick the yellow tool beside the picture (or press `1`) and click on bare
   film (a gap or the rebate), or drag a rectangle over bare film only. A click measures a
   small square around it. The base serves every negative in the list, so they must be
   the same film; it is kept until the app is quit or the last negative is taken out.
3. **Frame.** Pick the green tool (`2`) and drag a rectangle just inside the frame,
   without rebate, gaps or film holder. The black and white points are measured there,
   and it is what the crop keeps.
   - **Shape**, in the toolbar under the picture while drawing frames, keeps the frame to a
     format's shape whichever way round it is drawn: 3:2 (35mm and 6 × 9), 1:1 (6 × 6),
     4:3 (6 × 4.5), 5:4 (6 × 7), 35mm panoramic, or free. A frame already drawn takes the
     new shape, the largest inside it, centred.
   - The first frame drawn serves every negative. Drawing or moving one after that changes
     it on the negative shown only, which then has a frame of its own. Under **All
     negatives**, the cross beside **Frame** takes that one away (the shared frame serves
     it again), and **Use this frame for all** makes it the frame of every negative
     without one of its own.
   - Drag inside a rectangle to move it, or an edge or corner to resize it; the film's
     base too. Dragging outside draws a new one.
   - **Move** (the hand, `H`, or Esc from another tool) draws nothing: once zoomed in
     (the wheel, or a double click), dragging moves the picture. Space held, or the
     middle button, moves it with any tool.

   ![A negative with the film's base, the frame and a grey drawn on it](images/app-convert-draw.png)

   *A black-and-white negative of a radio telescope, as the X-T5 shot it: the film's base
   in yellow on the gap at the left, the frame in green, a grey in blue. **All negatives**
   lists what is drawn.*

4. **Positive.** Under **This negative**, **Convert** or **Positive** (or `Y`) converts
   the negative shown; it then follows the clipping and what is drawn on it. Until then
   its adjustments are greyed out. **As shot** goes back, and holding `B` shows it as
   shot for as long as the key is down. With negatives selected, **Convert N** under the
   right panel (or Shift + `Y`) turns them all into positives, or all back.
5. **Colour layers**, under **All negatives**: how much contrast the film's red and blue
   layers have, as a share of green's (see [step 2](#2-the-colour-layers) below). They are
   measured on each negative, and shown in grey in the two fields. To set them for every
   negative in the list:
   - type them;
   - or **Use this one's for all**: the ones measured on the negative shown;
   - or pick the blue tool (`3`) and click on things that were grey in the scene (a grey
     card, a white wall, a cloud, asphalt), or drag a rectangle over one. One grey is
     enough, the film's base being another; more, from dark to light, give a surer
     result. Bare film is refused.

   **Back to auto** goes back to measuring them.
6. **Adjustments**, under **This negative**, in groups that fold and stay as you left
   them: **Tone** (black point, white point, exposure, contrast, brightness, and the
   black and white points picked on the picture), **Colour** (black and white, warmth and
   tint of the mid-tones, the shadows and the highlights, saturation), **Curves**, and
   **Details** (what was measured).
   - Drag a slider or type a value, -100 to 100; 0 changes nothing. Each negative keeps
     its own, and a folded group says how many of its own are changed.
   - The arrow beside a slider, or a double click on it, resets it; the arrow beside
     **As shot** and **Positive** resets them all.
   - The histogram shows the frame's red, green and blue, as shot or as a positive, and
     the share of it clipped to black and to white.
   - **Pick a grey** (the target beside the picture, `G`), then click on something that
     was grey in the scene: warmth and tint are set to make it grey. Esc stops.
   - **Pick the black point** (the moon beside the picture, `K`) or **the white point**
     (the sun, `W`), then click on the darkest part of the picture, which should be
     black, or the brightest, which should be white, or drag a rectangle over it. Each
     channel's point is set from what is under it, so it comes out neutral: a
     semi-automatic way between the levels measured and curves by hand. Under **Tone**,
     **Picked on the picture** says which points are picked; the arrow beside one
     measures it again. A pick that would put black above white in a channel is
     refused. A point is kept as the colour of the film picked, so copying the tone to
     other negatives of the same film gives them the same black or white.
   - **Curves**: click to add a point, drag it, double-click it to remove it. Dragging the
     bottom-left point to the right clips the shadows to black, the top-right one to the
     left the highlights to white. **All** acts on the three channels, **R**, **G** and
     **B** on one, before **All**. The arrow beside them straightens the curve picked.
   - **Black and white** removes every colour, whatever the film's cast (a
     black-and-white film come out sepia, say), and saves a grey TIFF. Warmth and tint
     then act like a coloured lens filter, changing how light each scene colour turns
     out in grey. Saturation and the curves of one channel are greyed out.

   ![A positive with its adjustments in use, shown cropped to the frame](images/app-convert-adjust.png)

   *The same negative converted, its white point picked on a cloud, with a little less
   exposure, more contrast and warmer mid-tones, shown cropped to the frame.*

7. **Crop and turn.** The crop tool beside the picture (`C`) shows only the frame, as
   kept; press it again to redraw or move the frame. **Crop saved files to the frame**,
   under **All negatives** and ticked at first, keeps only the frame in the TIFF. The two
   arrows (`[` and `]`) turn the negative shown a quarter turn, on the screen and in the
   saved file, after the crop. Each negative keeps its own, and what is drawn on it turns
   with it.
8. **Copy to others.** The copy button beside **Save** gives other negatives the
   settings of the one shown. Tick what to copy: tone, colour, curves, rotation, frame,
   each shown with its value; a part with nothing set puts theirs back to none. Then pick
   the negatives selected, or every other one. What was ticked is kept for next time.
   Quicker: Ctrl + C copies the tone, colour and curves of the one shown, Ctrl + V puts
   them on the negatives selected, or the one shown. A **preset**, at the left, sets a
   look the same way; **+** beside **Presets** keeps the one shown's as yours.

   To judge an adjustment, use **Before / after** (`V`) and **Clipping** (`J`)
   ([Looking closer](#looking-closer)).
9. **Save** (or `S`) the negative shown, or, with negatives selected, **Save N** saves
   them all, converted on the screen or not. A dialog asks first:
   - **Folder**: the scans' folder at first; **Choose…** picks another. The scans' own
     folder, set in Scan, stays as it is.
   - **File type**: **TIFF, 16 bits** keeps every tone, to edit further; **TIFF, 8 bits**
     is half the size; **JPEG** is small, to share, at the **Quality** set with its
     slider (1 to 100, 90 at first).

   Files are named after the RAW file: `DSCF0012_positive.tif`, or `.jpg`. The dialog
   says when files of those names are already there, which saving replaces. The folder,
   the type and the quality are kept for next time.

   ![The Save dialog: the folder, and TIFF, 16 bits picked](images/app-convert-save.png)

Under **This negative**, the warnings say when a channel was clipped in the scan, a scan
was shot far too dark, a negative is thin, or film holder shows inside the frame area.
**Details** shows the base, white balance, black and white points, and the layers used
("set" when they were not measured).

## Looking closer

**Picture alone** (or `F`) puts the window full screen with only the picture and its
toolbar: no panels, strip or tools. Their keys still work. `F`, `Esc` or the same button
brings everything back.

![The positive alone, full screen, with only its toolbar under it](images/app-convert-alone.png)

**Before / after** (or `V`), on a converted negative, shows it as shot at the left of a
line and as a positive at the right, placed alike: drag the line along the picture to
compare. `V` or `Esc` leaves it.

![Before / after on a radio telescope: the negative as shot at the left of the line, the positive at its right](images/app-convert-split.png)

**Clipping** (or `J`) paints over the picture what the positive clips: red where a
channel is at its brightest, blue where one is at its darkest. The two small triangles at
the top corners of the histogram light up when more than 1 % of the frame clips at that
end; a click on either does the same as `J`.

![Clipping on: the highlights the positive clips painted red over the picture, the histogram's highlights triangle lit](images/app-convert-clipping.png)

## Presets

**Presets**, at the left, set a look at a click: Neutral, Punchy, Soft, Warm, Cool, Black
and white, High-contrast black and white. Point at one to see what it sets. It goes on
the negatives selected, or the one shown, and sets the tone, colour and curves, never the
frame, the turn or the black and white points picked. **+** beside **Presets** keeps the
negative shown's settings as a preset of yours, under a name; the **×** that appears on
one of yours removes it.

![The presets at the left of Convert, the app's seven and one of yours, Night](images/app-convert-presets.png)

## Send to RollNote

When **RollNote** sends **Positives** ([Send to RollNote](using-the-app.md#send-to-rollnote)),
**Send to RollNote**, next to **Save** in the right panel, sends the negatives selected,
or the one shown when none is. Each is converted as it is set on the screen, without being
saved, so there's no need to press **Save** first. The app asks before sending, saying how
many and to which shoot.

![Convert asking before it sends four positives to the RollNote shoot Lisieux in red](images/app-convert-rollnote.png)

*Four negatives selected and converted: **Send 4 to RollNote** asks first.*

They go in file order (`roll_07` before `roll_14`) to the shoot's frames without a
picture; when there are fewer such frames than negatives, the last ones aren't sent. No
frame is added and no picture replaced. When a negative would land on a frame of another
number (`roll_14` on frame 1), the app says which and asks before sending. What was
sent, and to which frame, shows under **All negatives**, **Saved**.

## Keyboard shortcuts

| Key | What it does |
|---|---|
| Left, Right | Show the previous or the next negative |
| Ctrl + click, Shift + click | Select a negative in the strip, or the ones between |
| Ctrl + A, Esc | Select every negative, or none |
| `Y` | Convert the negative shown, or show it as shot again |
| Shift + `Y` | Convert the negatives selected, or show them all as shot again |
| `C` | Show only the frame, or the whole picture again |
| `F` | Show the picture alone, full screen; `F` or Esc brings the panels back |
| `B`, held | Show the negative as shot, to compare |
| `V` | Before and after side by side, the line between them dragged; `V` or Esc leaves |
| `J` | Show the clipped highlights red and the clipped shadows blue on the picture |
| Ctrl + `C`, Ctrl + `V` | Copy the tone, colour and curves of the negative shown; paste them on the negatives selected, or the one shown (Cmd on a Mac) |
| Tab | Hide or show both side panels |
| Shift + Tab | Hide or show every panel, the strip too |
| `F7`, `F8` | Hide or show the presets, or the panel at the right |
| `F6` | Hide or show the strip of negatives |
| `S` | Save the positive shown |
| `H` | Move: a click draws nothing, a drag moves the picture once zoomed in |
| `1`, `2`, `3` (`&`, `é`, `"` on a French keyboard) | Draw the film base, the frame or greys; Esc goes back to Move |
| `G` | Pick a grey; Esc stops |
| `K`, `W` | Pick the black or the white point of each channel; Esc stops |
| `[`, `]` | Turn the negative shown a quarter left or right |
| `+`, `-`, `0` (`à`) | Zoom in, out, or show the whole picture |
| `?` | Show the list |

On the picture, the mouse wheel zooms; with **Move**, Space held, or the middle button,
dragging moves the picture.

One file at a time from a terminal: [`rollscan convert`](command-line.md#convert).

---

*The rest of this page is how the conversion works, for the curious. Nothing in it is
needed to convert a roll.*

## What goes in

The RAW file as the sensor measured it: black level removed, scaled so 1.0 is the
sensor's ceiling, colours filled in at every pixel (Markesteijn's method, one pass, on
Fujifilm's X-Trans; the reading library's choice on other sensors). No white balance,
colour matrix, colour profile or curve, so a value is proportional to the light through
the film.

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

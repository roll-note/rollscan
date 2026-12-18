# Convert negatives

The camera's pictures of a negative are still negatives. **Convert**, in the app, turns
their RAW files into positives, colour or black and white, saved as TIFF or JPEG, or sent
to RollNote. No camera or Arduino needed. Every control, and the shortcuts: [the app, in
depth](app-in-depth.md#convert). How the conversion works: [how Convert
works](how-convert-works.md).

The pictures on this page show RAW files of a black-and-white roll shot with an X-T5 on
the scanner.

## The Convert view

Pick **Convert** at the top of the window. If you have used Lightroom or darktable, it
will look familiar.

![The Convert view: a negative converted to a positive, with the film's base and the frame drawn on it](images/app-convert.png)

| Where | What is there |
|---|---|
| Left | **Presets**: looks set at a click |
| Left of the picture | The tools: **Move**, **Film base**, **Frame**, **Greys**, the black and white point pickers, the turns and the crop |
| Under the picture | **Before / after**, **Clipping**, **Grid**, the zoom |
| Bottom | The negatives, as thumbnails |
| Right | **Rotation**, the negative's histogram and adjustments, **Save** |

## Converting

1. **Bring in the negatives.** The latest scan's negatives come in by themselves. For
   others, use **+** at the start of the strip, or drag them onto the window.
2. **Film base.** Pick the yellow tool (`1`) and click on bare film: a gap between frames,
   or the rebate. It serves every negative of the film.
3. **Frame.** Pick the green tool (`2`) and drag a rectangle just inside the frame. A
   negative shot askew? Make it level first with **Rotation**, at the top right: a
   slider and a field in degrees, to a tenth (`↑` `↓` in the field, or Alt + `←` `→`,
   turn it a tenth). What is drawn on it is then drawn on the picture straightened.

   ![A negative with the film's base, the frame and a grey drawn on it](images/app-convert-draw.png)

4. **Positive.** Press **Positive** (or `Y`). With negatives selected, **Convert N** turns
   them all.
5. **Adjust.** Exposure, contrast, colour and curves, at the right; or a **preset** at the
   left. **Pick the black point** and **the white point** set them from the picture.

   ![A positive with its adjustments in use, shown cropped to the frame](images/app-convert-adjust.png)

6. **Save** (or `S`): TIFF, 16 bits, to edit further, or JPEG, to share. The files are
   named after the RAW file: `DSCF0012_positive.tif`.

To judge an adjustment, **Before / after** (`V`) shows the negative and the positive side
by side, and **Clipping** (`J`) paints what the positive clips. **Grid** (Ctrl + `G`) lays
thirds, the golden ratio, a golden spiral or a fine grid over the picture, to compose and
to straighten by; `O` shows the next one. More: [looking
closer](app-in-depth.md#looking-closer).

![Before / after on a radio telescope: the negative as shot at the left of the line, the positive at its right](images/app-convert-split.png)

## Sending to RollNote

When the app sends **Positives** to RollNote ([send to
RollNote](app-in-depth.md#send-to-rollnote)), **Send to RollNote**, next to **Save**, sends
the negatives selected as positives, without saving them first. More: [sending positives to
RollNote](app-in-depth.md#sending-positives-to-rollnote).

One file at a time from a terminal: [`rollscan convert`](command-line.md#convert).

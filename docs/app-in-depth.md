# The app, in depth

Everything [scan a roll](using-the-app.md) leaves out: every part of the window and every
setting, why the camera is set as it is, the other ways to calibrate, what happens during
a scan, sending pictures to RollNote, and the keyboard shortcuts. For what the app does
behind each button, see [how it works](how-it-works.md).

## The window

| Where | What is there |
|---|---|
| Top bar | **Scan** and **Convert** at the left. At the right, **Camera** and **Scanner** (with a list of ports), each lit green when connected, and **Refresh**; then **Shortcuts** and **Quit**. **Version X.Y.Z is out** opens a newer version's download page ([updating](installing-in-depth.md#updating)) |
| Left | **Film**, **Roll** (name, file name, folder, number of frames, first number), **Setup** (calibration, hardware test) and **RollNote** (the shoot the pictures go to). Kept between sessions |
| Middle | The **live view**: what the camera sees, live, with what the scanner found drawn on it and what the marks mean in its corner. Under it a toolbar: the frame being scanned and where it is, the film controls (and **Check framing** for a camera without a live view), **Marks** and the zoom. Under that, the strip of the frames the scan saved |
| Right | **Scan**: the frame counter, a checklist of what is missing, **Start scan**, the **Activity** log |

The checklist's buttons are **Refresh** for the camera or the scanner, **Calibrate** for
the calibration. A greyed-out button is waiting for one of those, or for the current task
to end. What is picked (the film, the frame size, a length, a tool in Convert) is tinted
blue.

**Folding and hiding panels.** Click a group's title on the left to fold it or open it
again; folded, it says what it holds beside its title (*35mm 36 × 24, negative*).
**RollNote** starts folded; **Setup** opens by itself while the scanner needs
calibrating.

Like a photo editor's, the panels make room for the picture. Each has a button of its own
along the window's edge, as in Lightroom: the small tab with an arrow at the left edge,
the right edge and under the strip hides that panel, and stays there to bring it back.
The three buttons at the right end of the toolbar under the picture do the same, lit
while their panel shows; so do `F7`, `F6` and `F8`. **Tab** hides both side panels and
brings them back, and **Shift + Tab** every panel, the strip too. Drag the edge between a
side panel and the picture to make it wider or narrower, and the top edge of the strip to
make it higher, its pictures growing with it. The app remembers what is folded, what
shows and each size.

## Camera settings

| Setting | Value | Why |
|---|---|---|
| Focus | Manual, focused once on the film grain | Autofocus can hunt on a uniform negative |
| Exposure | Manual, [set on the bare film](#setting-the-exposure) | Every frame exposed alike, and the bare film stays as bright as at the calibration |
| Image quality | RAW+JPEG (or JPEG) | The scanner reads the JPEG; keep the RAW for converting and editing |
| Shutter | Electronic | Frames that need a nudge are shot again; this spares the mechanical shutter |
| USB mode | Tethered shooting | So the computer can take the pictures. Webcam and card-reader modes won't work |

**Fujifilm X-T5:** set *Connection Setting → PC Connection Mode* to
**USB TETHER SHOOTING AUTO**. *RAW Recording* on *Lossless Compressed* roughly halves
each shot's transfer time.

### Setting the exposure

Set it once, on the bare film, before calibrating, and leave it for the whole roll:

1. Bring a gap between two frames, or a blank frame, under the camera.
2. Turn on the camera's histogram, in red, green and blue if it can.
3. Keep the lowest ISO and the aperture you focused at, and change the shutter speed until
   the bare film is as bright as it gets without touching the right edge in any channel.
   On a colour negative's orange base, red reaches it first.
4. Calibrate, then scan, without touching it again.

The bare film is the clearest part of a negative, and the same between every two frames.
A frame isn't: its brightness depends on how it was shot, so an exposure set on a frame
changes with the frame you picked, and one set on a thin frame can clip the bare film.
Don't set it on the light alone, with no film either: the orange base holds back a stop
or more, and the dense parts of the negative come out noisier.

A frame shot too dark or too bright on the roll needs nothing more: Convert measures the
bare film in the scans, divides every picture by it, and sets the black and white of each
frame on that frame alone. Convert says when the exposure was wrong after all: *a channel
clipped* (less exposure next time), or *the base reads under a sixteenth of the sensor's
ceiling* (more exposure, the densest parts will be noisy). See [how Convert
works](how-convert-works.md).

## Connecting

- **Camera** shows the model, or *Not found*. Any camera but the Fujifilm X-T5 is marked
  *(untested)*: it may work, nobody has tried yet.
- **Scanner** shows the Arduino's port (the name your computer gives the USB connection).

The checklist turns green line by line: *Camera connected*, *Scanner connected*, then the
calibration. On Windows, **Set up the camera** is needed once per camera
([Windows and the camera](installing-in-depth.md#windows-and-the-camera)).

## The film settings

- **Frame size**: 36 × 24 or Panoramic for 35mm; 6 × 4.5, 6 × 6, 6 × 7 or 6 × 9 for 120.
  It sets how far the film advances, and must match the scanner's pressure frame.
- **Film type**: the gaps between frames are the brightest part of a negative, the
  darkest of a slide.

## Testing the motor and servo

Open **Setup**, on the left under **Roll**, and press **Test motor & servo**. No camera
needed.

![Setup open on the left, and the result of the test in the Activity log](images/app-motor-test.png)

*The **Activity** log says what you should have seen, and what to check if nothing
moved.*

The pressure frame lifts twice; the film moves a little forward, then back. Nothing
moved? Check every GND wire, then the power jumper on the ULN2003 board, then the servo's
signal wire on D9 ([troubleshooting](troubleshooting.md#the-scanner)). Run it after
building the scanner, and whenever the film stops moving.

## Moving the film

Forward takes the film towards the sprocket, so a strip laid in from the other side only
moves once its end reaches the teeth. To feed it in from the sprocket's side instead, so
that the sprocket holds it from its first frame, open **Setup** and tick **Turn the motor
the other way**. Forward is still forward in the app, and the calibration holds either
way. The scanner's own **FWD**, **BACK** and **FRAME** buttons, if you wired them, still
turn the motor the usual way.

Each button under the picture lifts the pressure frame, moves the film, and lowers it.

| Button | Moves | Keyboard |
|---|---|---|
| Outer pair | One whole frame, back or forward | Shift + Left, Shift + Right |
| Inner pair | The length picked between them, back or forward | Left, Right |
| .25, .5, 1, 2, 5, 10 | Pick that length, in millimetres | Up for a longer one, Down for a shorter one |

The length is remembered. Keys work whenever you are not typing in a field.

Zoom with the mouse wheel, the **+** and **-** buttons at the right of the toolbar under
the picture, or a double click. Drag to move around; the percentage between **-** and
**+** shows the whole picture again.

With [the optional buttons](scanner-in-depth.md#the-buttons-optional) on the scanner,
hold **FWD** or **BACK** to move the film, or press **FRAME** to advance one frame. Never
press **FRAME** during a scan.

## What the live view shows

- **Red boxes**: the gaps the frame was placed by. Fainter boxes: bright bands it
  ignored.
- **Green lines**: the frame's edges and center.
- **White line**: the middle of the picture.

Under it, at the left of the toolbar: *Frame found, 12 px left of the center*, *Frame
found, centered*, *Frame not found* or *No film in view*, after a green dot when a frame
is found and an amber one when it isn't. **Marks** (or `M`), at its right, hides the
marks and shows them again, to see the film alone.

The live view freezes a few seconds at each shot. If it stops, the picture says so:
check the camera, then press **Refresh**. It is off while **Convert** is shown, unless a
scan runs, and starts again in a few seconds when you come back to **Scan**.

**Without a live view** (some cameras don't send one; the **Activity** log then says
*Live view not available*), the app still works. The picture is the last shot, and
**Check framing** appears by the film controls: it shoots once, draws the same marks, and
the **Activity** log gives the frame's offset in pixels, or says it wasn't found. That
shot is not saved.

## The roll's settings

- **Name**: the roll. A calibration is made for the roll of that name, so name it first.
- **File name** (optional): starts every file name; empty, it is the roll's name.
  `paris` gives `paris_01.jpg`, `paris_02.jpg` and so on, plus each RAW file if the
  camera records RAW+JPEG. The first names show under the field. Change this, not the
  roll's name, to rename files without calibrating again.
- **Saved in**: the folder. Type it in the field, or press **Change** for your system's
  folder picker; **Show scans in the file manager** opens it. It starts as
  `Pictures/film-scans` in your home folder (`Pictures/Film scans` on Windows).
- **Frames**: frames on the strip, 1 to 99; 36 or 24 for an uncut roll. Too many is
  fine: at the end of the strip the scan asks, and **End of roll** ends it.
- **First number**: the first file's number. 1 for a new roll; 7 for the second strip of
  a roll cut in sixes.

The app never overwrites a scan: if a file name is taken, the scan won't start and asks
you to change the file name or the first number.

## Send to RollNote

Optional. Under **RollNote**, at the bottom of the left side (click its title to open
it), the scan's pictures go to a shoot in [RollNote](https://roll-note.com), in the order
they are shot, each to the shoot's next frame without a picture. Rollscan never adds a
frame and never replaces a picture: make the frames in RollNote first.

- **Server**: leave it empty for RollNote itself. A self-hosted RollNote has an API
  address of its own (the one its web app talks to, `https://api.example.org` say): type
  it before the key. It is kept with the key; to change it, **Remove** the key and type
  both again. An address that redirects to another is refused, so that the key never goes
  elsewhere: type the one it redirects to.
- **API key**: make one in RollNote, under Profile, Connected apps, Rollscan, and paste
  it here. It is checked with the server above, and kept on this computer only;
  **Remove** forgets it, and the server with it.
- **Shoot**: the shoot the pictures go to, with its number of frames and its film under
  it. **Refresh** reads the list again.
- **Send pictures to this shoot**: on by default; off, nothing is sent.
- **Send** (negatives only): **Scans** sends the camera's pictures as they are shot;
  **Positives** sends nothing during the scan, and the positives go from Convert instead
  ([sending positives](#sending-positives-to-rollnote)). Slides always send the
  camera's pictures.

![The RollNote group at the bottom of the left side, with a key kept and a shoot picked](images/app-rollnote.png)

*A key kept for a RollNote served on this computer, its server shown above it, and the
shoot **Lisieux in red** picked: its 36 frames and its film show under it, and the
checklist says which frames the scan's pictures will go to.*

Each picture is sent at 1600 px on its long edge. The checklist over **Start scan** says
which frames the scan's pictures will go to, warns when those frames' numbers aren't the
pictures' own (picture 1 going to frame 3), says how many won't fit when the shoot has
fewer frames without a picture than the scan has frames, or that RollNote is out of reach.
None of it stops the scan, and the shooting never waits for RollNote: each picture sent,
or why not, shows in the **Activity** log. The first picture that can't be sent stops the
sending, so that no later picture lands on its frame: the log lists the frames left, to
send from Convert's **Send to RollNote**, starting with the one that failed.

## Calibrating

Calibration teaches the scanner your setup: how far the picture moves when the motor
turns, how wide a frame is, and how clear this film's **base** is (the bare film between
frames, with no picture on it). The base changes from one film stock to another, and
cameras space their frames a little differently: hence once per film. Press
**Calibrate**, beside *Not calibrated yet* in the checklist, or in **Setup**.

### The film's base

The scanner finds the gaps between frames by how clear the bare film is. Show it some,
one of three ways:

- **A blank frame** (best; it also shows how even the light is): put unexposed film under
  the camera and press **Measure this blank frame**. A roll's end usually has two or
  three; the leader has seen light, so it won't do.
- **A gap** (cut film, no blank frame): draw a rectangle on the live view inside a gap,
  clear of both pictures, and press **Measure what I drew**.
- **Neither:** press **Skip: learn it while scanning**, and the base is learned from the
  frames found during the scan.

![The first step of the calibration, with a rectangle drawn inside a gap](images/app-calibrate-base.png)

*A rectangle drawn in yellow inside the gap on the left, ready for **Measure what I
drew**.*

### The frame

Keep the whole height of the pressure frame's window in view, black above and below: the
frame size is read off it, as the printed pressure frame's window is exactly one frame
tall (make your own the same). The app looks four times, moving the film forward twice
and back once, then returns it near where it was. **Cancel** keeps the old calibration.

![The second step of the calibration, under the live view](images/app-calibrate-frame.png)

*The base is measured (in a gap drawn on the live view); with a frame roughly centered,
**Calibrate** finishes.*

Done: **Setup** and the checklist say *Calibrated for 35mm 36 × 24*, with the date and
how the base was found; the checklist's last line turns green, and the button reads
**Calibrate again**. The **Activity** log gives the measured numbers.

### When to calibrate again

The base is measured at one exposure: a scan meeting clearer film (another film, or
another exposure) stops and asks before guessing. Calibrate again when you change:

- the film or the roll's name (the checklist then says *Calibrated for another film*);
- the lens, camera height, magnification, exposure or lamp;
- the format: **Setup** opens by itself with *calibrate again for …*.

*The picture only moved … px* means the film did not follow the motor: check it is
loaded, perforations on the sprocket.

## During a scan

With a live view, a frame costs one photo, and the live view freezes about five seconds
for each photo. Without one, an off-center shot is deleted and retaken: about 12 seconds
per frame on an X-T5.

- The counter shows the frames saved; the picture keeps showing the film, and the
  toolbar under it says which frame is being scanned.
- Each frame saved joins the strip under the picture, the newest at the right. Click a
  negative there to open it in Convert; a slide opens in your picture viewer. The strip
  keeps the scan's frames until the next scan starts.
- The **Activity** log reports each frame: *saved*, *only roughly centered*, *nothing
  here (blank frame?)*.
- The settings on the left are locked, and the window cannot be closed.
- **Do not press FRAME on the scanner.** The Arduino would advance on its own; the app
  notices, but that frame may be skipped.

Only bare film where a frame should be (a blank frame, a failed one, or the end of the
strip) pauses the scan: **End of roll** ends it there, **Skip it** looks one frame
further, **Shoot it** keeps the frame as it is, lined up with the film controls first if
need be. The scanner's guess is the button offered first: **Skip it** for one empty
position, **End of roll** for a second in a row, or before the first frame. The
command line takes that guess without asking. For negatives, **Convert the N negatives**
opens Convert with the scan's RAW files.

The first frames need the most corrections. Once the scanner has learned the frame
spacing of the camera that shot the roll, a few frames in, most are centered at once.

![The scan paused on a frame it could not find](images/app-scan-paused.png)

*Frame 7 has no gap the scanner can see: the scan waits for you. A paused frame is shot
as it is, once centered by eye.*

*This film's base looks different* means the film is clearer than the calibrated base
(another film or exposure). **Go on with a guess** guesses the base from each picture;
**Stop scan** lets you [calibrate again](#calibrating).

*won't center … calibration may be stale* in the log: the corrections no longer bring
the frame to the middle. Stop, calibrate again, and restart from that frame with **First
number**.

**Quit** releases the camera and the scanner after asking. Use it before uploading
firmware or using the camera elsewhere: the open app keeps both. While Convert is saving
or sending positives, the app can't be quit or closed: wait for them to be done.

## Convert

Every control of Convert, which [convert negatives](negative-conversion.md) goes through
in short.

### The Convert view

Pick **Convert** at the top of the window.

![The Convert view: a negative converted to a positive, with the film's base and the frame drawn on it](images/app-convert.png)

*A black-and-white negative converted: the tools on the left of the picture, the
negatives in a strip under it, the negative's adjustments on the right.*

| Where | What is there |
|---|---|
| Left | **Presets**: looks set at a click, the app's and yours |
| Left of the picture | What a click on it does: **Move**, **Film base**, **Frame**, **Greys**; then **Pick a grey**, **Pick the black point**, **Pick the white point**, the two turns and the crop |
| Under the picture | A toolbar: the frame's shape while drawing frames, "As shot", **Before / after**, **Clipping**, **Grid** and its menu, the zoom, the side panels' button and **Picture alone** |
| Bottom | The negatives, as thumbnails marked converted, adjusted or saved, and which are selected |
| Right | Two tabs. **This negative**: as shot or positive, the histogram, the warnings and the adjustments. **All negatives**: what is drawn, the colour layers, the clipping, and what was saved or sent. Under both, **Copy**, **Save**, and, with negatives selected, **Convert N** |

Point at any control for a moment to see what it does and its key; `?` lists the keys.
The panels hide and show as in Scan: each on its own with the toolbar's buttons or `F7`,
`F6` and `F8`, the sides with **Tab**, all of them with **Shift + Tab**; drag their inner
edges, the strip's too, to resize them.

### Converting, every step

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
   layers have, as a share of green's (see [how Convert works](how-convert-works.md#2-the-colour-layers)). They are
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

   To level a negative shot askew, **Rotation**, at the top of the right panel, turns
   it by degrees, clockwise above 0, from -45 to 45: drag the slider, type the angle to a
   tenth, or press `↑` or `↓` in the field, or Alt + `←` or `→`, for a tenth at a time. A
   double click on the slider or the arrow beside it puts it back to 0. It works as shot
   or as a positive, and comes before everything else: the base, the frame, the greys and
   the points are drawn on the picture straightened, and the corners it brings in are
   left out of the levels, as the film holder is. It is copied with the rotation, but not
   pasted or put by a preset.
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
   says when files of those names are already there, which saving replaces. Two RAW files
   of the same name saved together do not replace each other: the second becomes
   `DSCF0012_positive_2.tif`. The folder, the type and the quality are kept for next time.

   ![The Save dialog: the folder, and TIFF, 16 bits picked](images/app-convert-save.png)

Under **This negative**, the warnings say when a channel was clipped in the scan, a scan
was shot far too dark, a negative is thin, or film holder shows inside the frame area.
**Details** shows the base, white balance, black and white points, and the layers used
("set" when they were not measured).

### Looking closer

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

**Grid** (or Ctrl + `G`) lays lines over the picture, to compose and to straighten by.
`O` shows the next one, and the menu beside the button picks one:

- **Thirds**: the picture cut in three each way.
- **Golden ratio**: the same, the lines closer to the middle, at 0.382 and 0.618.
- **Golden spiral**: the picture cut again and again into a square and what is left,
  and the spiral that goes through them.
- **Golden triangles**: a diagonal, and from the two other corners the lines square
  to it.
- **Diagonals**: from each corner, a line at 45 degrees.
- **Fine grid**: small, nearly square cells, to set a horizon or a wall level with
  **Rotation**.

**Clockwise** and **Mirrored** turn the spiral and the triangles the other way round;
Shift + `O` goes through them. The menu also sets the lines' **Colour** (white, black,
red, yellow, magenta or cyan), and **Fit the frame**: on, the grid covers the frame once
one is drawn, and follows a frame while it is drawn; off, it covers the whole picture.
With **Crop**, what is shown is the frame, and the grid covers it. The grid zooms and
moves with the picture, is never saved in the positive, and is as you left it the next
time the app opens.

### Presets

**Presets**, at the left, set a look at a click: Neutral, Punchy, Soft, Warm, Cool, Black
and white, High-contrast black and white. Point at one to see what it sets. It goes on
the negatives selected, or the one shown, and sets the tone, colour and curves, never the
frame, the turn or the black and white points picked. **+** beside **Presets** keeps the
negative shown's settings as a preset of yours, under a name; the **×** that appears on
one of yours removes it.

![The presets at the left of Convert, the app's seven and one of yours, Night](images/app-convert-presets.png)

### Sending positives to RollNote

When **RollNote** sends **Positives** ([Send to RollNote](#send-to-rollnote)),
**Send to RollNote**, next to **Save** in the right panel, sends the negatives selected,
or the one shown when none is. Each is converted as it is set on the screen, without being
saved, so there's no need to press **Save** first. The app asks before sending, saying how
many and to which shoot.

![Convert asking before it sends four positives to the RollNote shoot Lisieux in red](images/app-convert-rollnote.png)

*Four negatives selected and converted: **Send 4 to RollNote** asks first.*

They go in file order (`roll_07` before `roll_14`) to the shoot's frames without a
picture; when there are fewer such frames than negatives, the last ones aren't sent. No
frame is added and no picture replaced. When a negative would land on a frame of another
number (`roll_14` on frame 1), the app says which and asks before sending. If one can't be
sent, the ones after it aren't either, as they would take its frame: the app says which one
failed, and you send again from that one on. What was sent, and to which frame, shows under
**All negatives**, **Saved**.

## Keyboard shortcuts

**Shortcuts**, top right, or `?` lists those of the view shown. They pause while you type
in a field.

### In Scan

| Key | What it does |
|---|---|
| Left, Right | Move the film back or forward by the chosen length |
| Up, Down | Choose a longer or shorter length |
| Shift + Left, Shift + Right | Move the film by one frame |
| `+`, `-` | Zoom in or out of the picture |
| `0` (`à` on a French keyboard) | Show the whole picture |
| `S` | Start the scan |
| Esc | Stop the scan |
| Enter | Shoot the frame a paused scan is waiting for |
| `F` | Check the framing (cameras without a live view) |
| `R` | Refresh: look for the camera and the scanner again |
| `M` | Show or hide the marks of what the scanner found |
| Tab | Hide or show both side panels |
| Shift + Tab | Hide or show every panel, the strip too |
| `F7`, `F8` | Hide or show the left panel, or the right one |
| `F6` | Hide or show the strip under the picture |
| `?` | Show the list |

On the picture, the mouse wheel zooms and dragging pans.

### In Convert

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
| Ctrl + `G` | Show or hide the grid over the picture (Cmd on a Mac) |
| `O` | Show the next grid: thirds, golden ratio, golden spiral, golden triangles, diagonals, fine grid |
| Shift + `O` | Turn or mirror the golden spiral or triangles |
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
| Alt + `←`, `→` (`{`, `}` on a US keyboard) | Rotate the negative shown a tenth of a degree left or right |
| `↑`, `↓` in a number field | One step more or less: 1 for an adjustment, a tenth of a degree for **Rotation**, a hundredth for a layer |
| `+`, `-`, `0` (`à`) | Zoom in, out, or show the whole picture |
| `?` | Show the list |

On the picture, the mouse wheel zooms; with **Move**, Space held, or the middle button,
dragging moves the picture.

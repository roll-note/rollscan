# Using the app

A tour of the window, then a first roll from start to finish. You need the scanner built,
wired and flashed ([build guide](build-guide.md), steps 1 to 6) and the app installed
([installation](installation.md)).

The pictures come from the tests' simulated scanner (`rollscan --simulated`, in a build
made with the `simulated` feature): grey squares for film, and a stand-in camera. Those of
Convert show RAW files of a black-and-white roll shot with an X-T5 on the scanner.

1. [The window](#1-the-window)
2. [Connect the camera and the scanner](#2-connect-the-camera-and-the-scanner)
3. [Choose the film](#3-choose-the-film)
4. [Test the motor and servo](#4-test-the-motor-and-servo)
5. [Move the film](#5-move-the-film)
6. [Check the framing](#6-check-the-framing)
7. [Name the roll](#7-name-the-roll)
8. [Calibrate](#8-calibrate)
9. [Scan](#9-scan)
10. [When the scan pauses](#10-when-the-scan-pauses)
11. [The next strip, and quitting](#11-the-next-strip-and-quitting)
12. [Convert negatives](#12-convert-negatives)
13. [Keyboard shortcuts](#13-keyboard-shortcuts)

---

## 1. The window

![The Rollscan window: settings on the left, the live view in the middle, the scan on the right](images/app.png)

*Calibrated and ready to scan. Red marks the gaps between frames, green the frame's
center; the line under the picture says how far the frame is from the middle.*

| Where | What is there |
|---|---|
| Top bar | **Scan** and **Convert** at the left. At the right, **Camera** and **Scanner** (with a list of ports), each lit green when connected, and **Refresh**; then **Shortcuts** and **Quit**. **Version X.Y.Z is out** opens a newer version's download page ([updating](installation.md#updating)) |
| Left | **Film**, **Roll** (name, file name, folder, number of frames, first number), **Setup** (calibration, hardware test) and **RollNote** (the shoot the pictures go to). Kept between sessions |
| Middle | The live view, with what the scanner found drawn on it, and zoom buttons. Under it, where the frame is, what the marks mean, the film controls, and **Check framing** for a camera without a live view |
| Right | **Scan**: the frame counter, a checklist of what is missing, **Start scan**, the **Activity** log |

Click a group's title on the left to fold it or open it again; folded, it says what it
holds beside its title (*35mm 36 × 24, negative*). The app remembers which are folded.
**RollNote** starts folded; **Setup** opens by itself while the scanner needs
calibrating.

A greyed-out button is waiting for the scanner, the camera, a calibration, or the current
task to end. The checklist says which, with the button that does what is missing beside
its line: **Refresh** for the camera or the scanner, **Calibrate** for the calibration.
What is picked (the film, the frame size, a length, a tool in Convert) is tinted blue.

---

## 2. Connect the camera and the scanner

Plug in the Arduino and the camera, on and in its tethered-shooting USB mode
([setting up the camera](build-guide.md#8-set-up-the-camera)). Then open Rollscan, or
press **Refresh** if it is already open.

- **Camera** shows the model, or *Not found*. Any camera but the Fujifilm X-T5 is marked
  *(untested)*: it may work, nobody has tried yet.
- **Scanner** shows the Arduino's port. If several are listed, pick the Arduino's.

The checklist turns green line by line: *Camera connected*, *Scanner connected*, then the
calibration ([step 8](#8-calibrate)). Still *Not found*? See
[troubleshooting](troubleshooting.md#the-app).

---

## 3. Choose the film

Under **Film**:

- **35mm** or **120**: the film bed and roller on the scanner.
- **Frame size**: 36 × 24 or Panoramic for 35mm; 6 × 4.5, 6 × 6, 6 × 7 or 6 × 9 for 120.
  It sets the advance, and must match the scanner's pressure frame.
- **Film type**: **Negative** or **Slide**. The gaps between frames are the brightest
  part of a negative, the darkest of a slide.

---

## 4. Test the motor and servo

Open **Setup**, on the left under **Roll**, and press **Test motor & servo**. No camera needed.

![Setup open on the left, and the result of the test in the Activity log](images/app-motor-test.png)

*The **Activity** log says what you should have seen, and what to check if nothing
moved.*

The pressure frame lifts twice; the film moves a little forward, then back. Nothing
moved? Check every GND wire, then the power jumper on the ULN2003 board, then the servo's
signal wire on D9 ([troubleshooting](troubleshooting.md#transport)).

Run it after building the scanner, and whenever the film stops moving.

---

## 5. Move the film

To load a strip, lift the pressure frame, lay the film with the sprocket's teeth in the
perforations (on 120, the roller's O-rings on the film's margins), and lower the frame.

Forward takes the film towards the sprocket, so a strip laid in from the other side only
moves once its end reaches the teeth. To feed it in from the sprocket's side instead, so
that the sprocket holds it from its first frame, open **Setup** and tick **Turn the motor
the other way**. Forward is still forward in the app, and the calibration holds either
way. The scanner's own **FWD**, **BACK** and **FRAME** buttons still turn the motor the
usual way.

Each button under the picture lifts the pressure frame, moves the film, and lowers it.

| Button | Moves | Keyboard |
|---|---|---|
| Outer pair | One whole frame, back or forward | Shift + Left, Shift + Right |
| Inner pair | The length picked between them, back or forward | Left, Right |
| .25, .5, 1, 2, 5, 10 | Pick that length, in millimetres | Up for a longer one, Down for a shorter one |

The length is remembered. Keys work whenever you are not typing in a field.

Zoom with the mouse wheel, the **+** and **-** buttons at the top right of the picture,
or a double click. Drag to move around; the percentage between **-** and **+** shows the
whole picture again.

On the scanner, hold **FWD** or **BACK** to move the film, or press **FRAME** to advance
one frame. Never press **FRAME** during a scan ([step 9](#9-scan)).

---

## 6. Check the framing

The live view shows what the scanner finds (picture in [step 1](#1-the-window)):

- **Red boxes**: the gaps the frame was placed by. Fainter boxes: bright bands it
  ignored.
- **Green lines**: the frame's edges and center.
- **White line**: the middle of the picture.

Under it: *Frame found, 12 px left of the center*, *Frame found, centered*, *Frame not
found* or *No film in view*, after a green dot when a frame is found and an amber one
when it isn't.

Aim for the strip running left to right, the whole frame in view with a little gap each
side, and a red box on each gap. No red boxes usually means the gaps are out of view or
the exposure is off ([the frame isn't found](troubleshooting.md#the-frame-isnt-found)).

The live view freezes a few seconds at each shot. If it stops, the picture says so:
check the camera, then press **Refresh**.

**Without a live view**, the picture is the last shot, and **Check framing** appears by
the film controls. It shoots once, draws the same marks, and the **Activity** log gives
the frame's offset in pixels, or says it wasn't found. That shot is not saved.

---

## 7. Name the roll

Under **Roll**:

- **Name**: the roll. A calibration is made for the roll of that name
  ([step 8](#8-calibrate)), so name it first.
- **File name** (optional): starts every file name; empty, it is the roll's name.
  `paris` gives `paris_01.jpg`, `paris_02.jpg` and so on, plus each RAW file if the
  camera records RAW+JPEG. The first names show under the field. Change this, not the
  roll's name, to rename files without calibrating again.
- **Saved in**: the folder. Type it in the field, or press **Change** for your system's
  folder picker; **Show scans in the file manager** opens it. It starts as
  `Pictures/film-scans` in your home folder (`Pictures/Film scans` on Windows).
- **Frames**: frames on the strip, 1 to 99; 36 or 24 for an uncut roll. Too many is
  fine: the scan stops at the end of the strip.
- **First number**: the first file's number. 1 for a new roll; 7 for the second strip of
  a roll cut in sixes.

The app never overwrites a scan: if a file name is taken, the scan won't start and asks
you to change the file name or the first number.

### Send to RollNote

Under **RollNote**, at the bottom of the left side (click its title to open it), the
scan's pictures go to a shoot in [RollNote](https://roll-note.com), in the order they
are shot, each to the shoot's next frame without a picture. Rollscan never adds a frame
and never replaces a picture: make the frames in RollNote first.

- **Server**: leave it empty for RollNote itself. A self-hosted RollNote has an API
  address of its own (the one its web app talks to, `https://api.example.org` say): type
  it before the key. It is kept with the key; to change it, **Remove** the key and type
  both again.
- **API key**: make one in RollNote, under Profile, Connected apps, Rollscan, and paste
  it here. It is checked with the server above, and kept on this computer only;
  **Remove** forgets it, and the server with it.
- **Shoot**: the shoot the pictures go to, with its number of frames and its film under
  it. **Refresh** reads the list again.
- **Send pictures to this shoot**: on by default; off, nothing is sent.
- **Send** (negatives only): **Scans** sends the camera's pictures as they are shot;
  **Positives** sends nothing during the scan, and the positives go from Convert instead
  ([step 12](#12-convert-negatives)). Slides always send the camera's pictures.

![The RollNote group at the bottom of the left side, with a key kept and a shoot picked](images/app-rollnote.png)

*A key kept for a RollNote served on this computer, its server shown above it, and the
shoot **Lisieux in red** picked: its 36 frames and its film show under it, and the
checklist says which frames the scan's pictures will go to.*

Each picture is sent at 1600 px on its long edge. The checklist over **Start scan** says
which frames the scan's pictures will go to, warns when those frames' numbers aren't the
pictures' own (picture 1 going to frame 3), says how many won't fit when the shoot has
fewer frames without a picture than the scan has frames, or that RollNote is out of reach.
None of it stops the scan, and the shooting never waits for RollNote: each picture sent,
or why not, shows in the **Activity** log. Pictures that can't be sent are not sent
again later: send them by hand in RollNote.

---

## 8. Calibrate

Calibration measures how far the picture moves per motor step, how wide a frame is, and
how clear this film's bare base is. **Start scan** stays greyed out until it is done.

Press **Calibrate**, beside *Not calibrated yet* in the checklist, or in **Setup**. Two
steps follow, shown under the picture.

**1. The film's base**, which the scanner uses to find the gaps. Show it bare film:

- unexposed film (a blank frame at a roll's end), then **Measure this blank frame**;
- or a rectangle drawn inside a gap, clear of both pictures, then **Measure what I drew**;
- or neither: **Skip: learn it while scanning**.

![The first step of the calibration, with a rectangle drawn inside a gap](images/app-calibrate-base.png)

*A rectangle drawn in yellow inside the gap on the left, ready for **Measure what I
drew**.*

**2. A frame.** Bring a frame with a picture roughly to the middle, the whole height of
the pressure frame's window in view, and press **Calibrate**. The app looks four times,
moving the film forward twice and back once, then returns it near where it was.
**Cancel** keeps the old calibration.

Done: **Setup** and the checklist say *Calibrated for 35mm 36 × 24*, with the date and
how the base was found; the checklist's last line turns green, and the button reads
**Calibrate again**. The **Activity** log gives the measured numbers.

Calibrate again when you change:

- the film or the roll's name (the checklist then says *Calibrated for another film*);
- the lens, camera height, magnification, exposure or lamp;
- the format: **Setup** opens by itself with *calibrate again for …*.

*The picture only moved … px* means the film did not follow the motor: check it is
loaded, perforations on the sprocket.

---

## 9. Scan

1. Line up the **first frame** until the line under the picture says it is found and
   near the center.
2. Press **Start scan**.

Each frame is found, nudged to the center, shot, and the film advances. With a live view
that costs one photo per frame. Without one, an off-center shot is deleted and retaken:
about 12 seconds per frame on an X-T5.

![A scan in progress: 21 frames of 36 saved, Stop scan in place of Start scan](images/app-scan.png)

*The counter and **Activity** log follow each saved frame; the left side is locked.
Frame 7 was lined up by hand.*

While it runs:

- The counter shows the frames saved; the picture keeps showing the film.
- The **Activity** log reports each frame: *saved*, *only roughly centered*, *nothing
  here (blank frame?)*.
- The settings on the left are locked, and the window cannot be closed.
- **Stop scan** replaces **Start scan**. It stops after the current frame; what was
  saved stays.
- **Do not press FRAME on the scanner.** The Arduino would advance on its own; the app
  notices, but that frame may be skipped.

The scan ends after the frames you asked for, or at the end of the strip: one empty
position is skipped as a blank frame, two in a row end the film. The log says *Done*,
with the file count and folder. For negatives, **Convert the N negatives** opens
[Convert](#12-convert-negatives) with the scan's RAW files.

The first frames need the most corrections. Once the scanner has learned the frame
spacing of the camera that shot the roll, a few frames in, most are centered at once.

---

## 10. When the scan pauses

A frame the scanner can't find (very dark, very thin, or edges lost in the gaps) pauses
the scan: *Frame 12 wasn't found. Line it up with the arrows below, then shoot it.*

![The scan paused on a frame it could not find](images/app-scan-paused.png)

*Frame 7 has no gap the scanner can see: the scan waits for you.*

1. Center the frame by eye with the film controls.
2. Press **Shoot it** (or Enter). The shot is kept as is, and the scan goes on.

Or press **Stop scan**.

*This film's base looks different* means the film is clearer than the calibrated base
(another film or exposure). **Go on with a guess** guesses the base from each picture;
**Stop scan** lets you [calibrate again](#8-calibrate).

*won't center … calibration may be stale* in the log: the corrections no longer bring
the frame to the middle. Stop, [calibrate again](#8-calibrate), and restart from that
frame with **First number**.

---

## 11. The next strip, and quitting

Next strip of the same roll: load it, line up its first frame, set **First number** to
the number after the last file and **Frames** to the strip's count, and press **Start
scan**. The calibration holds while the film, camera, lens and format stay the same.

New roll: change the **Name**, set **First number** to 1, and calibrate.

**Quit**, top right, releases the camera and the scanner after asking. Use it before
uploading firmware or using the camera elsewhere: the open app keeps both.

---

## 12. Convert negatives

**Convert**, top left, turns RAW negatives from the scanner into positives, without the
camera or the scanner.

![The Convert view: a negative converted to a positive, with the film's base and the frame drawn on it](images/app-convert.png)

*A black-and-white negative converted: the tools on the left of the picture, the
negatives in a strip under it, the negative's adjustments on the right.*

| Where | What is there |
|---|---|
| Left of the picture | What a click on it does: **Move**, **Film base**, **Frame**, **Greys**; then **Pick a grey**, **Pick the black point**, **Pick the white point**, the two turns and the crop |
| Over the picture | A bar of its own, never covering the picture: the frame's shape at its left while drawing frames, "As shot", the zoom and **Picture alone** at its right |
| Bottom | The negatives, as thumbnails marked converted, adjusted or saved, and which are selected |
| Right | **This negative**: as shot or positive, the histogram, the warnings and the adjustments. **All negatives**: what is drawn, the colour layers, the clipping, and what was saved or sent. Under both, **Copy**, **Save**, and, with negatives selected, **Convert N** |

Point at any control for a moment to see what it does and its key. The latest scan's
negatives come in by themselves; add others with **+** or by dropping them on the
window. Draw the base and the frame, press **Convert**, adjust, and **Save**: it asks for
the folder and the file type, TIFF or JPEG. Details in
[Turning a negative into a positive](negative-conversion.md#in-the-app).

**Picture alone** (or `F`) puts the window full screen with only the picture and the bar
over it: no panels, strip or tools. Their keys still work. `F`, `Esc` or the same button
brings everything back.

![The positive alone, full screen, with only the zoom and the button that brings the panels back](images/app-convert-alone.png)

When **RollNote** sends **Positives** ([Send to RollNote](#send-to-rollnote)), **Send to
RollNote**, next to **Save** in the right panel, sends the negatives selected, or the one
shown when none is. Each is converted as it is set on the screen, without being saved,
so there's no need to press **Save** first. The app asks before sending, saying how many
and to which shoot.

![Convert asking before it sends four positives to the RollNote shoot Lisieux in red](images/app-convert-rollnote.png)

*Four negatives selected and converted: **Send 4 to RollNote** asks first.*

They go in file order (`roll_07` before `roll_14`) to the shoot's frames without a
picture; when there are fewer such frames than negatives, the last ones aren't sent. No
frame is added and no picture replaced. When a negative would land on a frame of another
number (`roll_14` on frame 1), the app says which and asks before sending. What was
sent, and to which frame, shows under **All negatives**, **Saved**.

---

## 13. Keyboard shortcuts

**Shortcuts**, top right, or `?` lists those of the view shown. They pause while you type
in a field.

In **Scan**:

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
| `?` | Show the list |

On the picture, the mouse wheel zooms and dragging pans.

In **Convert**:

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

---

Something went differently? See [troubleshooting](troubleshooting.md), and
[how it works](how-it-works.md) for what happens behind each button.

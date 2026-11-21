# Using the app

A tour of the Rollscan window, then a first roll from start to finish. It assumes the
scanner is assembled, wired and flashed ([build guide](build-guide.md), steps 1 to 6)
and the app is installed ([installation](installation.md)).

The pictures on this page were taken with the simulated scanner the tests use: the film
is a pattern of grey squares, and the camera is a stand-in for an X-T5.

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

*Calibrated and ready to scan. The live view shows the gaps between frames in red and
the frame's center in green; the line under it says how far the frame is from the
middle.*

| Where | What is there |
|---|---|
| Top bar | **Scan** and **Convert**, the two things the app does; **Camera** and **Scanner**: what the app found, with a list of ports for the scanner; **Refresh**, **Shortcuts** and **Quit**. When a newer version is out, **Version X.Y.Z is out** opens its download page ([updating](installation.md#updating)) |
| Left | What you are scanning: **Film**, **Roll** (name, file name, folder, number of frames, first number), and **Setup** (calibration and the hardware test) |
| Middle | What the camera sees, live, with what the scanner found drawn on it, and the zoom buttons. Under it, the controls that move the film, and **Check framing** for a camera without a live view |
| Right | **Scan**: the frame counter, a checklist of what is still missing, **Start scan**, and the **Activity** log |

The app remembers everything you set on the left from one session to the next.

A button that is greyed out is waiting for something: the scanner, the camera, a
calibration, or the end of what the app is doing right now. The checklist on the right
says which.

---

## 2. Connect the camera and the scanner

Plug in the Arduino and the camera (switched on, in its tethered-shooting USB mode: see
[setting up the camera](build-guide.md#8-set-up-the-camera)), then open Rollscan.

- **Camera** shows the model once it is found, or *Not found*. A camera other than the
  Fujifilm X-T5 is marked *(untested)*: it may well work, nobody has tried it yet.
- **Scanner** shows the Arduino's port. If several ports are listed, pick the Arduino's.

Plugged something in after opening the app? Press **Refresh**.

On the right, the checklist turns green line by line: *Camera connected*, *Scanner
connected*, and the calibration, which comes in [step 8](#8-calibrate).

Still *Not found*? See [troubleshooting](troubleshooting.md#the-app).

---

## 3. Choose the film

Under **Film**, on the left:

- **35mm** or **120**: the film bed and roller fitted on the scanner.
- **Frame size**: 36 × 24 or Panoramic for 35mm; 6 × 4.5, 6 × 6, 6 × 7 or 6 × 9 for 120.
  It sets how far the film advances between frames, and it must match the pressure frame
  on the scanner.
- **Film type**: **Negative** or **Slide**. The scanner looks for the gaps between
  frames, which are the brightest part of a negative and the darkest part of a slide.

---

## 4. Test the motor and servo

Open **Setup**, at the bottom left, and press **Test motor & servo**. The camera is not
needed for this.

![Setup open on the left, and the result of the test in the Activity log](images/app-motor-test.png)

*After the test, the **Activity** log says what you should have seen, and what to check
if nothing moved.*

The pressure frame lifts twice and the film moves a little forward, then back to where
it was. If nothing moves, the **Activity** log tells you what to check: every GND wire
first, then the power jumper on the ULN2003 board, then the servo's signal wire on D9.
More in [troubleshooting](troubleshooting.md#transport).

Do this once after building the scanner, and again whenever the film stops moving.

---

## 5. Move the film

Load a strip: lift the pressure frame, lay the film on the bed so that the sprocket's
teeth sit in the perforations (on 120, so that the roller's O-rings rest on the film's
margins), and lower the frame.

The buttons under the picture move the film. Each press lifts the pressure frame, moves,
and lowers it again.

| Button | Moves | Keyboard |
|---|---|---|
| Outer pair | One whole frame, back or forward | Shift + Left, Shift + Right |
| Inner pair | The length picked between them, back or forward | Left, Right |
| .25, .5, 1, 2, 5, 10 | Pick that length, in millimetres | Up for a longer one, Down for a shorter one |

The app remembers the length you picked. The keyboard works whenever you are not typing
in a field.

To look closely at the edges of the frame, zoom in on the picture: the mouse wheel, the
**+** and **-** buttons at the top right of the picture, or a double click. Drag the
picture to move around in it, and press the percentage between **-** and **+** to see
the whole picture again.

The three buttons on the scanner do the same without the app: hold **FWD** or **BACK**
to move the film, press **FRAME** to advance one frame. Leave **FRAME** alone during a
scan (see [step 9](#9-scan)).

---

## 6. Check the framing

With a camera that has a live view, the middle of the window shows what it sees, all
the time, with what the scanner finds drawn on it (see the picture in
[step 1](#1-the-window)):

- **Red boxes**: the gaps between frames that the frame was placed by. Fainter boxes are
  bright bands it looked at and did not use.
- **Green lines**: the frame's edges and its center.
- **White line**: the middle of the picture.

The line under the picture says *Frame found, 12 px left of the center*, *Frame found,
centered*, *Frame not found* or *No film in view*.

What you want to see: the strip running left to right, the whole frame in the picture
with a little of the gap on each side, and a red box on each of those gaps. If not, move
the camera or the film until it is so. No red boxes at all usually means the gaps are
out of the picture or the exposure is off: see
[the frame isn't found](troubleshooting.md#the-frame-isnt-found).

The live view freezes for a few seconds each time the camera takes a picture. If it
stops, the picture says so: check the camera, then press **Refresh**.

A camera without a live view shows the last picture it took instead, and **Check
framing** appears next to the film controls. Press it: the camera takes one picture, the
app draws the same marks on it, and the **Activity** log says how far the frame is from
the middle, in pixels, or that the frame was not found. That picture is only for
checking: it is not saved with your scans.

---

## 7. Name the roll

Under **Roll**, on the left:

- **Name**: the roll. Each film gets its own calibration, made for the roll of that
  name (see [step 8](#8-calibrate)): name the roll before you calibrate.
- **File name** (optional): the start of every file name. Left empty, the files are named
  after the roll. With `paris`, you get `paris_01.jpg`, `paris_02.jpg`, and so on, plus the
  RAW file of each shot if the camera records RAW+JPEG. The line under the field shows the
  first file names. Change the file name, not the roll's name, to call the files
  something else without having to calibrate again.
- **Saved in**: where the files go. **Change** opens a folder picker, where you can also
  create a folder. **Show scans in the file manager** opens that folder. The first time,
  it is `Pictures/film-scans` in your home folder (`Pictures/Film scans` on Windows).
- **Frames**: how many frames are on the strip in the scanner, from 1 to 99. For a whole
  uncut roll, 36 or 24. A little too many is fine: the scan stops by itself at the end of
  the strip.
- **First number**: the number of the first file. Leave it at 1 for a new roll; for the
  second strip of a roll cut in strips of six, set it to 7.

The app never overwrites a scan. If a file with the same name is already in the folder,
the scan refuses to start and asks you to change the file name or the first number.

---

## 8. Calibrate

Calibration measures how far the picture moves for each step of the motor, how wide a
frame is in the picture, and how clear this film's bare base is. Without it the app
cannot turn "the frame is 40 pixels to the left" into a movement of the film, so **Start
scan** stays greyed out until it is done.

Open **Setup** and press **Calibrate**. It goes in two steps, shown under the picture.

**First, the film's base.** The scanner finds the gaps between frames by how clear the
bare film is, and that changes with every film. Show it bare film, one of three ways:

- Put unexposed film in front of the camera (a blank frame, at the end of a roll) and
  press **Measure this blank frame**.
- Draw a rectangle on the live view inside a gap between two frames, clear of the two
  pictures, and press **Measure what I drew**.
- With neither, press **Skip: learn it while scanning**.

![The first step of the calibration, with a rectangle drawn inside a gap](images/app-calibrate-base.png)

*The film's base: a rectangle drawn in yellow inside the gap on the left, ready for
**Measure what I drew**.*

**Then, a frame.** Bring a frame with a picture roughly to the middle, with the whole
height of the pressure frame's window in the picture, and press **Calibrate**. The app
looks at the film four times, moving it forward twice and back once in between, and
brings it back to about where it was. **Cancel** leaves the calibration as it was.

When it is done, **Setup** and the checklist say *Calibrated for 35mm 36 × 24* with the
date and how the film's base was found, and the last line of the checklist turns green.
The **Activity** log gives the numbers it measured. The button now reads **Calibrate
again**.

Calibrate again when you change:

- the film: the roll's name, or the film in the scanner. The checklist says *Calibrated
  for another film* when the name changes;
- the lens, the height of the camera, the magnification, the exposure or the lamp;
- the film format. A calibration belongs to one format: pick another and **Setup**
  opens by itself and says *calibrate again for …*.

If calibration fails with *The picture only moved … px*, the film did not follow the
motor: check that film is loaded and that the perforations sit on the sprocket.

---

## 9. Scan

1. Line up the **first frame** of the strip with the film controls, until the line under
   the picture says the frame is found and near the center.
2. Press **Start scan**.

For each frame the scanner looks where the frame is, nudges the film until it is
centered, takes the picture, and advances by one frame. Through a live view this costs
one photo per frame. A camera without a live view is centered from real shots instead:
an off-center shot is deleted and taken again, about 12 seconds per frame on an X-T5.

![A scan in progress: three frames of 36 saved, Stop scan in place of Start scan](images/app-scan.png)

*A scan under way: the counter and the **Activity** log follow each frame saved, and the
settings on the left are locked.*

While it runs:

- The counter on the right shows how many frames are saved, and the picture in the
  middle keeps showing the film.
- The **Activity** log says what happens to each frame: *saved*, *only roughly
  centered*, *nothing here (blank frame?)*.
- The settings on the left are locked until the scan ends.
- **Stop scan** replaces **Start scan**. The scan stops once the frame in progress is
  finished; what was saved stays.
- The window cannot be closed during a scan: stop the scan first.
- **Do not press FRAME on the scanner.** The Arduino would advance a frame on its own.
  The app notices and says so in the log, but that frame may be skipped.

The scan ends by itself after the number of frames you asked for, or earlier at the end
of the strip: one empty position is taken for a blank frame and skipped, two in a row
for the end of the film. The log then says *Done*, with the number of files and where
they are. For negatives, **Convert the N negatives** then opens
[Convert](#12-convert-negatives) with the RAW files of the scan already in it.

The first frames of a roll take the most corrections. The scanner learns the frame
spacing of the camera that shot the roll, and after a few frames most are centered at
once.

---

## 10. When the scan pauses

A frame the scanner cannot find stops the scan: a very dark or very thin frame, or one
whose edges melt into the gaps. A message appears over the picture: *Frame 12 wasn't
found. Line it up with the arrows below, then shoot it.*

![The scan paused on a frame it could not find](images/app-scan-paused.png)

*Frame 5 has no gap the scanner can see: the scan waits for you to line it up.*

1. Move the film with the controls under the picture until the frame looks centered to
   you.
2. Press **Shoot it** (or Enter). The picture is taken and kept as it is, and the scan
   carries on with the next frame.

Or press **Stop scan** to end there.

The scan also pauses when the film is clearer than the base measured at the calibration
(another film, or another exposure): *This film's base looks different*. **Go on with a
guess** carries on, guessing the base from each picture; **Stop scan** lets you
[calibrate again](#8-calibrate) for this film.

If the log says *won't center … calibration may be stale*, the corrections no longer
bring the frame to the middle: stop, [calibrate again](#8-calibrate), and start again
from that frame with **First number**.

---

## 11. The next strip, and quitting

For the next strip of the same roll: load it, line up its first frame, set **First
number** to the number after the last file saved, set **Frames** to the number of frames
on the strip, and press **Start scan**. The calibration stays valid as long as the film,
the camera, the lens and the format do not change.

For a new roll, change the **Name**, put **First number** back to 1, and calibrate for
that film.

**Quit**, top right, releases the camera and the scanner, after asking. Use it before
uploading firmware to the Arduino or using the camera with another program: while the
app is open, it keeps both to itself.

---

## 12. Convert negatives

**Convert**, at the top left, turns the RAW files of negatives shot on the scanner into
positives. It needs neither the camera nor the scanner.

![The Convert view: a negative converted to a positive, with the film's base and the frame drawn on it](images/app-convert.png)

*A black-and-white negative converted. The film's base is outlined in yellow, the frame
in green; the panel on the right gives what the conversion measured.*

The RAW files of the latest scan of negatives are already there, each once: they come
in by themselves when **Convert** is shown. Add other RAW files with **Add RAW files**,
or drop them on the window. Draw the film's base and the frame on the picture, press
**Convert**, adjust the positive if you like, and save it as a 16-bit TIFF in the
scans' folder. [Turning a negative into a positive](negative-conversion.md#in-the-app)
goes through it step by step.

---

## 13. Keyboard shortcuts

**Shortcuts**, top right, lists them, and so does `?`. They wait while you type in a
field, and only `?` works in **Convert**.

| Key | What it does |
|---|---|
| Left, Right | Move the film back or forward by the chosen length |
| Up, Down | Choose a longer or shorter length |
| Shift + Left, Shift + Right | Move the film by one frame |
| `+`, `-` | Zoom in or out of the picture |
| `0` | Show the whole picture |
| `S` | Start the scan |
| Esc | Stop the scan |
| Enter | Shoot the frame a paused scan is waiting for |
| `F` | Check the framing (cameras without a live view) |
| `R` | Refresh: look for the camera and the scanner again |
| `?` | Show the list |

On the picture, the mouse wheel zooms and dragging moves it.

---

Something went differently from what is described here? See
[troubleshooting](troubleshooting.md), and [how it works](how-it-works.md) for what the
scanner does behind each of these buttons.

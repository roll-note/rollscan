# Using the app

A tour of the Rollscan window, then a first roll from start to finish. It assumes the
scanner is assembled, wired and flashed ([build guide](build-guide.md), steps 1 to 6)
and the app is installed ([installation](installation.md)).

1. [The window](#1-the-window)
2. [Connect the camera and the scanner](#2-connect-the-camera-and-the-scanner)
3. [Choose the film](#3-choose-the-film)
4. [Test the motor and servo](#4-test-the-motor-and-servo)
5. [Move the film](#5-move-the-film)
6. [Check the framing](#6-check-the-framing)
7. [Calibrate](#7-calibrate)
8. [Name the roll](#8-name-the-roll)
9. [Scan](#9-scan)
10. [When the scan pauses](#10-when-the-scan-pauses)
11. [The next strip, and quitting](#11-the-next-strip-and-quitting)

---

## 1. The window

![The scanner app](images/app.png)

| Where | What is there |
|---|---|
| Top bar | **Camera** and **Scanner**: what the app found, a list of ports for the scanner, **Refresh**, and **Quit** |
| Left | What you are scanning: **Film**, **Roll** (name, folder, number of frames), and **Setup** (calibration and the hardware test) |
| Middle | The latest picture, with what the scanner found drawn on it. Under it, the arrows that move the film and **Check framing** |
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
connected*, and the calibration, which comes in [step 7](#7-calibrate).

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

The pressure frame lifts twice and the film moves a little forward, then back to where
it was. If nothing moves, the message under **Start scan** tells you what to check: every
GND wire first, then the power jumper on the ULN2003 board, then the servo's signal wire
on D9. More in [troubleshooting](troubleshooting.md#transport).

Do this once after building the scanner, and again whenever the film stops moving.

---

## 5. Move the film

Load a strip: lift the pressure frame, lay the film on the bed so that the sprocket's
teeth sit in the perforations (on 120, so that the roller's O-rings rest on the film's
margins), and lower the frame.

The six arrows under the picture move the film. Each one lifts the pressure frame, moves,
and lowers it again.

| Arrow | Moves | Keyboard |
|---|---|---|
| Outer pair | One whole frame | |
| Double arrows | A fifth of a frame | Shift + Left, Shift + Right |
| Single arrows | About 0.5 mm | Left, Right |

The keyboard arrows work whenever you are not typing in a field.

The three buttons on the scanner do the same without the app: hold **FWD** or **BACK**
to move the film, press **FRAME** to advance one frame. Leave **FRAME** alone during a
scan (see [step 9](#9-scan)).

---

## 6. Check the framing

Press **Check framing**. The camera takes one picture and the app shows it with what it
found:

- **Red boxes**: the gaps between frames that the frame was placed by. Fainter boxes are
  bright bands it looked at and did not use.
- **Green lines**: the frame's edges and its center.
- **White line**: the middle of the picture.

The **Activity** log says how far the frame is from the middle, in pixels, or that the
frame was not found.

What you want to see: the strip running left to right, the whole frame in the picture
with a little of the gap on each side, and a red box on each of those gaps. If not, move
the camera or the film and check again. No red boxes at all usually means the gaps are
out of the picture or the exposure is off: see
[the frame isn't found](troubleshooting.md#the-frame-isnt-found).

This picture is only for checking. It is not saved with your scans.

---

## 7. Calibrate

Calibration measures how far the picture moves for each step of the motor. Without it
the app cannot turn "the frame is 40 pixels to the left" into a movement of the film, so
**Start scan** stays greyed out until it is done.

1. Bring a frame roughly to the middle of the picture, with the arrows.
2. Open **Setup** and press **Calibrate**.
3. Wait. The app takes four pictures, moving the film forward twice and back once
   between them, and brings the film back to about where it was.

When it is done, **Setup** shows *Calibrated for 35mm 36 × 24* with the date, and the
last line of the checklist turns green. The **Activity** log gives the numbers it
measured.

Calibrate again when you change:

- the lens, the height of the camera, or the magnification;
- the film format. A calibration belongs to one format: pick another and **Setup**
  opens by itself and says *calibrate again for …*.

If calibration fails with *The picture only moved … px*, the film did not follow the
motor: check that film is loaded and that the perforations sit on the sprocket.

---

## 8. Name the roll

Under **Roll**, on the left:

- **Name**: the start of every file name. With the name `paris`, you get
  `paris_01.jpg`, `paris_02.jpg`, and so on, plus the RAW file of each shot if the
  camera records RAW+JPEG. The line under the fields shows the first file names.
- **Saved in**: where the files go. **Change** opens a folder picker, where you can also
  create a folder. **Show scans in the file manager** opens that folder. The first time,
  it is `Pictures/film-scans` in your home folder (`Pictures/Film scans` on Windows).
- **Frames**: how many frames are on the strip in the scanner, from 1 to 99. For a whole
  uncut roll, 36 or 24. A little too many is fine: the scan stops by itself at the end of
  the strip.
- **First number**: the number of the first file. Leave it at 1 for a new roll; for the
  second strip of a roll cut in strips of six, set it to 7.

The app never overwrites a scan. If a file with the same name is already in the folder,
the scan refuses to start and asks you to change the roll name or the first number.

---

## 9. Scan

1. Line up the **first frame** of the strip with the arrows, and press **Check
   framing** to make sure it is found.
2. Press **Start scan**.

For each frame the scanner takes a picture and looks where the frame is. Centered: the
picture is kept and the film advances by one frame. Off-center: the film is nudged, the
picture is taken again and the off-center one is deleted. Expect about 12 seconds per
frame on an X-T5.

While it runs:

- The counter on the right shows how many frames are saved, and the picture in the
  middle shows each frame as it is kept.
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
they are.

The first frames of a roll take the most retakes. The scanner learns the frame spacing
of the camera that shot the roll, and after a few frames most are centered on the first
picture.

---

## 10. When the scan pauses

A frame the scanner cannot find stops the scan: a very dark or very thin frame, or one
whose edges melt into the gaps. A message appears over the picture: *Frame 12 wasn't
found. Line it up with the arrows below, then shoot it.*

1. Move the film with the arrows until the frame looks centered to you.
2. Press **Shoot it**. The picture is taken and kept as it is, and the scan carries on
   with the next frame.

Or press **Stop scan** to end there.

If the log says *won't center … calibration may be stale*, the corrections no longer
bring the frame to the middle: stop, [calibrate again](#7-calibrate), and start again
from that frame with **First number**.

---

## 11. The next strip, and quitting

For the next strip of the same roll: load it, line up its first frame, set **First
number** to the number after the last file saved, set **Frames** to the number of frames
on the strip, and press **Start scan**. The calibration stays valid as long as the
camera, the lens and the format do not change.

For a new roll, change the **Name** and put **First number** back to 1.

**Quit**, top right, releases the camera and the scanner. Use it before uploading
firmware to the Arduino or using the camera with another program: while the app is open,
it keeps both to itself.

---

Something went differently from what is described here? See
[troubleshooting](troubleshooting.md), and [how it works](how-it-works.md) for what the
scanner does behind each of these buttons.

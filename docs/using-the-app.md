# Scan a roll

A roll, from start to finish. You need the scanner built ([build the
scanner](build-guide.md)) and the app installed ([install the app](installation.md)).
Every setting, the other ways to calibrate, the shortcuts and sending to RollNote: [the
app, in depth](app-in-depth.md).

1. [The window](#the-window)
2. [Set up the camera](#set-up-the-camera)
3. [Connect the camera and the scanner](#connect-the-camera-and-the-scanner)
4. [Choose the film](#choose-the-film)
5. [Load and move the film](#load-and-move-the-film)
6. [Check the framing](#check-the-framing)
7. [Name the roll](#name-the-roll)
8. [Calibrate](#calibrate)
9. [Scan](#scan)
10. [When the scan pauses](#when-the-scan-pauses)
11. [The next strip, and quitting](#the-next-strip-and-quitting)
12. [Convert the negatives](#convert-the-negatives)

The pictures of Scan come from the tests' simulated scanner: grey squares for film, and a
stand-in camera.

---

## The window

![The Rollscan window: settings on the left, the live view in the middle, the scan on the right](images/app.png)

*Calibrated and ready to scan. Red marks the gaps between frames, green the frame's
center.*

| Where | What is there |
|---|---|
| Top bar | **Scan** and **Convert**; **Camera** and **Scanner**, lit green when connected, and **Refresh** |
| Left | The film, the roll, **Setup** (calibration, hardware test) and **RollNote** |
| Middle | The camera's **live view**, with what the scanner found drawn on it; the film controls under it |
| Right | The frame counter, a checklist of what is missing, **Start scan**, the **Activity** log |

**The checklist** at the right is your guide: it lists what is still missing before you
can scan, with the button that fixes each line beside it.

---

## Set up the camera

Mount the camera on the copy stand, pointing straight down at the film, so that the strip
runs **left to right in the picture**. Frame the whole frame plus a little of the gap on
each side: the scanner centers each frame using those gaps.

| Setting | Value |
|---|---|
| Focus | Manual, focused once on the film grain |
| Exposure | Manual, set on the bare film between two frames |
| Image quality | RAW+JPEG (or JPEG) |
| Shutter | Electronic |
| USB mode | Tethered shooting |

Why each one, how to set the exposure, and the Fujifilm X-T5's menus: [camera
settings](app-in-depth.md#camera-settings).

---

## Connect the camera and the scanner

Plug in the Arduino and the camera (on, in its tethered USB mode). Then open Rollscan, or
press **Refresh** if it is already open. **Camera** shows the model and **Scanner** the
Arduino's port; if several ports are listed, pick the Arduino's.

On Windows, the first time, press **Set up the camera** too. Still *Not found*? See
[troubleshooting](troubleshooting.md#the-app).

---

## Choose the film

Under **Film**, pick **35mm** or **120**, the **frame size** (it must match the pressure
frame on the scanner), and **Negative** or **Slide**.

---

## Load and move the film

Lift the pressure frame, lay the film with the sprocket's teeth in the perforations (on
120, the roller's O-rings on the film's margins), and lower the frame.

The buttons under the picture move the film: the outer pair by a whole frame, the inner
pair by the length picked between them.

---

## Check the framing

The live view draws what the scanner finds: **red boxes** on the gaps between frames,
**green lines** on the frame's edges and center, a **white line** in the middle of the
picture. Aim for the whole frame in view and a red box on each gap. Use the live view to
focus, too.

No red boxes usually means the gaps are out of view or the exposure is off ([the frame
isn't found](troubleshooting.md#the-frame-isnt-found)).

---

## Name the roll

Under **Roll**, type the roll's **Name** (a calibration is made for it, so name it first),
check the folder in **Saved in**, and set **Frames** (frames on the strip) and **First
number** (1 for a new roll). Files are named `name_01.jpg`, `name_02.jpg` and so on.

To send each picture to a shoot in [RollNote](https://roll-note.com): [send to
RollNote](app-in-depth.md#send-to-rollnote).

---

## Calibrate

Calibration teaches the scanner your setup and your film. **Start scan** stays greyed out
until it is done; do it once per film. Press **Calibrate**, in the checklist:

1. **The film's base.** Put a blank frame (unexposed film) under the camera and press
   **Measure this blank frame**. No blank frame? [Other ways](app-in-depth.md#the-films-base).

   ![The first step of the calibration](images/app-calibrate-base.png)

2. **A frame.** Bring a frame with a picture roughly to the middle, the whole height of the
   pressure frame's window in view, and press **Calibrate**.

Stay on manual exposure until the scan ends. Calibrate again when you change the film,
the lens, the camera height, the exposure or the light.

---

## Scan

1. Line up the **first frame** until the line under the picture says it is found.
2. Press **Start scan**.

Each frame is found, nudged to the center, shot, and the film advances. **Stop scan**
stops after the current frame. Don't press **FRAME** on the scanner during a scan.

![A scan in progress: 25 frames of 36 saved](images/app-scan.png)

The scan ends after the frames you asked for, or at the end of the strip. The **Activity**
log says *Done*, with the file count and folder.

---

## When the scan pauses

A frame the scanner can't find (very dark, very thin) pauses the scan. Center it by eye
with the film controls, and press **Shoot it** (or Enter). Or press **Stop scan**.

Only bare film where a frame should be pauses it too: the end of the roll, or a blank or
failed frame. Press **End of roll** to end the scan there, **Skip it** to look one frame
further, or **Shoot it** to keep it as it is.

What the other messages mean: [during a scan](app-in-depth.md#during-a-scan).

---

## The next strip, and quitting

Next strip of the same roll: load it, line up its first frame, set **First number** to the
number after the last file, and press **Start scan**. New roll: change the **Name**, set
**First number** to 1, and calibrate.

**Quit**, top right, releases the camera and the scanner.

---

## Convert the negatives

The camera's pictures are still negatives. **Convert**, top left, turns them into
positives: **next, [convert negatives](negative-conversion.md)**.

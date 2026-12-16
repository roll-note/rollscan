# Using the app

Your first roll, from start to finish. You need the scanner built
([build guide](build-guide.md)) and the app installed ([installation](installation.md)).

1. [The window](#the-window)
2. [Set up the camera](#set-up-the-camera)
3. [Connect the camera and the scanner](#connect-the-camera-and-the-scanner)
4. [Choose the film](#choose-the-film)
5. [Test the motor and servo](#test-the-motor-and-servo)
6. [Load and move the film](#load-and-move-the-film)
7. [Check the framing](#check-the-framing)
8. [Name the roll](#name-the-roll)
9. [Calibrate](#calibrate)
10. [Scan](#scan)
11. [When the scan pauses](#when-the-scan-pauses)
12. [The next strip, and quitting](#the-next-strip-and-quitting)
13. [Convert the negatives](#convert-the-negatives)

The pictures of Scan come from the tests' simulated scanner: grey squares for film, and a
stand-in camera.

---

## The window

![The Rollscan window: settings on the left, the live view in the middle, the scan on the right](images/app.png)

*Calibrated and ready to scan. Red marks the gaps between frames, green the frame's
center; the line under the picture says how far the frame is from the middle.*

| Where | What is there |
|---|---|
| Top bar | **Scan** and **Convert** at the left. At the right, **Camera** and **Scanner** (with a list of ports), each lit green when connected, and **Refresh**; then **Shortcuts** and **Quit**. **Version X.Y.Z is out** opens a newer version's download page ([updating](installation.md#updating)) |
| Left | **Film**, **Roll** (name, file name, folder, number of frames, first number), **Setup** (calibration, hardware test) and **RollNote** (the shoot the pictures go to). Kept between sessions |
| Middle | The **live view**: what the camera sees, live, with what the scanner found drawn on it and what the marks mean in its corner. Under it a toolbar: the frame being scanned and where it is, the film controls (and **Check framing** for a camera without a live view), **Marks** and the zoom. Under that, the strip of the frames the scan saved |
| Right | **Scan**: the frame counter, a checklist of what is missing, **Start scan**, the **Activity** log |

**The checklist** at the right is your guide: it lists what is still missing before you
can scan, with the button that fixes each line beside it (**Refresh** for the camera or
the scanner, **Calibrate** for the calibration). A greyed-out button is waiting for one of
those, or for the current task to end.

What is picked (the film, the frame size, a length, a tool in Convert) is tinted blue.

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

---

## Set up the camera

Mount the camera on the copy stand, pointing straight down at the film, so that the
strip runs **left to right in the picture**. Frame the whole frame plus a little of the
gap on each side: the scanner centers each frame using those gaps.

On the camera:

| Setting | Value | Why |
|---|---|---|
| Focus | Manual, focused once on the film grain | Autofocus can hunt on a uniform negative |
| Exposure | Manual | Every frame exposed alike, and the bare film stays as bright as at the calibration |
| Image quality | RAW+JPEG (or JPEG) | The scanner reads the JPEG; keep the RAW for converting and editing |
| Shutter | Electronic | Frames that need a nudge are shot again; this spares the mechanical shutter |
| USB mode | Tethered shooting | So the computer can take the pictures. Webcam and card-reader modes won't work |

**Fujifilm X-T5:** set *Connection Setting → PC Connection Mode* to
**USB TETHER SHOOTING AUTO**. *RAW Recording* on *Lossless Compressed* roughly halves
each shot's transfer time.

---

## Connect the camera and the scanner

Plug in the Arduino and the camera (on, in its tethered USB mode). Then open Rollscan, or
press **Refresh** if it is already open.

- **Camera** shows the model, or *Not found*. Any camera but the Fujifilm X-T5 is marked
  *(untested)*: it may work, nobody has tried yet.
- **Scanner** shows the Arduino's port (the name your computer gives the USB connection).
  If several are listed, pick the Arduino's.

The checklist turns green line by line: *Camera connected*, *Scanner connected*, then the
calibration ([Calibrate](#calibrate)). Still *Not found*? See
[troubleshooting](troubleshooting.md#the-app).

On Windows, the first time, press **Set up the camera** too
([installing on Windows](installation.md#windows)).

---

## Choose the film

Under **Film**:

- **35mm** or **120**: the film bed and roller on the scanner.
- **Frame size**: 36 × 24 or Panoramic for 35mm; 6 × 4.5, 6 × 6, 6 × 7 or 6 × 9 for 120.
  It sets how far the film advances, and must match the scanner's pressure frame.
- **Film type**: **Negative** or **Slide**. The gaps between frames are the brightest
  part of a negative, the darkest of a slide.

---

## Test the motor and servo

Open **Setup**, on the left under **Roll**, and press **Test motor & servo**. No camera
needed.

![Setup open on the left, and the result of the test in the Activity log](images/app-motor-test.png)

*The **Activity** log says what you should have seen, and what to check if nothing
moved.*

The pressure frame lifts twice; the film moves a little forward, then back. Nothing
moved? Check every GND wire, then the power jumper on the ULN2003 board, then the servo's
signal wire on D9 ([troubleshooting](troubleshooting.md#the-scanner)).

Run it after building the scanner, and whenever the film stops moving.

---

## Load and move the film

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

Zoom with the mouse wheel, the **+** and **-** buttons at the right of the toolbar under
the picture, or a double click. Drag to move around; the percentage between **-** and
**+** shows the whole picture again.

On the scanner, hold **FWD** or **BACK** to move the film, or press **FRAME** to advance
one frame. Never press **FRAME** during a scan ([Scan](#scan)).

---

## Check the framing

The live view shows what the scanner finds (picture in [The window](#the-window)):

- **Red boxes**: the gaps the frame was placed by. Fainter boxes: bright bands it
  ignored.
- **Green lines**: the frame's edges and center.
- **White line**: the middle of the picture.

Under it, at the left of the toolbar: *Frame found, 12 px left of the center*, *Frame
found, centered*, *Frame not found* or *No film in view*, after a green dot when a frame
is found and an amber one when it isn't. **Marks** (or `M`), at its right, hides the
marks and shows them again, to see the film alone.

Aim for the strip running left to right, the whole frame in view with a little gap each
side, and a red box on each gap. Use the live view to focus, too. No red boxes usually
means the gaps are out of view or the exposure is off
([the frame isn't found](troubleshooting.md#the-frame-isnt-found)).

The live view freezes a few seconds at each shot. If it stops, the picture says so:
check the camera, then press **Refresh**.

**Without a live view** (some cameras don't send one; the **Activity** log then says
*Live view not available*), the app still works. The picture is the last shot, and
**Check framing** appears by the film controls: it shoots once, draws the same marks, and
the **Activity** log gives the frame's offset in pixels, or says it wasn't found. That
shot is not saved.

---

## Name the roll

Under **Roll**:

- **Name**: the roll. A calibration is made for the roll of that name
  ([Calibrate](#calibrate)), so name it first.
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

Optional. Under **RollNote**, at the bottom of the left side (click its title to open
it), the scan's pictures go to a shoot in [RollNote](https://roll-note.com), in the order
they are shot, each to the shoot's next frame without a picture. Rollscan never adds a
frame and never replaces a picture: make the frames in RollNote first.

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
  ([sending positives](negative-conversion.md#send-to-rollnote)). Slides always send the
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
or why not, shows in the **Activity** log. Pictures that can't be sent are not sent
again later: send them by hand in RollNote.

---

## Calibrate

Calibration teaches the scanner your setup: how far the picture moves when the motor
turns, how wide a frame is, and how clear this film's **base** is (the bare film between
frames, with no picture on it). **Start scan** stays greyed out until it is done.

**Calibrate for each film**, since the base changes from one film stock to another and
cameras space their frames a little differently. A calibration is made for the roll's
name, so name the roll first.

Press **Calibrate**, beside *Not calibrated yet* in the checklist, or in **Setup**. Two
steps follow, shown under the picture.

**1. The film's base.** The scanner finds the gaps between frames by how clear the bare
film is. Show it some, one of three ways:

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

**2. A frame.** Bring a frame with a picture roughly to the middle, and press
**Calibrate**. Keep the whole height of the pressure frame's window in view, black above
and below: the frame size is read off it, as the printed pressure frame's window is
exactly one frame tall (make your own the same). The app looks four times, moving the
film forward twice and back once, then returns it near where it was. **Cancel** keeps the
old calibration.

![The second step of the calibration, under the live view](images/app-calibrate-frame.png)

*The base is measured (in a gap drawn on the live view); with a frame roughly centered,
**Calibrate** finishes.*

Done: **Setup** and the checklist say *Calibrated for 35mm 36 × 24*, with the date and
how the base was found; the checklist's last line turns green, and the button reads
**Calibrate again**. The **Activity** log gives the measured numbers.

**Stay on manual exposure until the scan ends:** the base is measured at one exposure. A
scan meeting clearer film (another film, or another exposure) stops and asks before
guessing.

Calibrate again when you change:

- the film or the roll's name (the checklist then says *Calibrated for another film*);
- the lens, camera height, magnification, exposure or lamp;
- the format: **Setup** opens by itself with *calibrate again for …*.

*The picture only moved … px* means the film did not follow the motor: check it is
loaded, perforations on the sprocket.

---

## Scan

1. Line up the **first frame** until the line under the picture says it is found and
   near the center.
2. Press **Start scan**.

Each frame is found, nudged to the center, shot, and the film advances. With a live view
that costs one photo per frame, and the live view freezes about five seconds for each
photo. Without one, an off-center shot is deleted and retaken: about 12 seconds per frame
on an X-T5.

![A scan in progress: 25 frames of 36 saved, Stop scan in place of Start scan, the frames saved in the strip under the picture](images/app-scan.png)

*The counter and **Activity** log follow each saved frame; the left side is locked.
Frame 7 was lined up by hand.*

While it runs:

- The counter shows the frames saved; the picture keeps showing the film, and the
  toolbar under it says which frame is being scanned.
- Each frame saved joins the strip under the picture, the newest at the right. Click a
  negative there to open it in Convert; a slide opens in your picture viewer. The strip
  keeps the scan's frames until the next scan starts.
- The **Activity** log reports each frame: *saved*, *only roughly centered*, *nothing
  here (blank frame?)*.
- The settings on the left are locked, and the window cannot be closed.
- **Stop scan** replaces **Start scan**. It stops after the current frame; what was
  saved stays.
- **Do not press FRAME on the scanner.** The Arduino would advance on its own; the app
  notices, but that frame may be skipped.

The scan ends after the frames you asked for, or at the end of the strip: one empty
position is skipped as a blank frame, two in a row end the film. The log says *Done*,
with the file count and folder. For negatives, **Convert the N negatives** opens Convert
with the scan's RAW files.

The first frames need the most corrections. Once the scanner has learned the frame
spacing of the camera that shot the roll, a few frames in, most are centered at once.

---

## When the scan pauses

A frame the scanner can't find (very dark, very thin, or edges lost in the gaps) pauses
the scan: *Frame 12 wasn't found. Line it up with the arrows below, then shoot it.*

![The scan paused on a frame it could not find](images/app-scan-paused.png)

*Frame 7 has no gap the scanner can see: the scan waits for you.*

1. Center the frame by eye with the film controls.
2. Press **Shoot it** (or Enter). The shot is kept as is, and the scan goes on.

Or press **Stop scan**.

*This film's base looks different* means the film is clearer than the calibrated base
(another film or exposure). **Go on with a guess** guesses the base from each picture;
**Stop scan** lets you [calibrate again](#calibrate).

*won't center … calibration may be stale* in the log: the corrections no longer bring
the frame to the middle. Stop, [calibrate again](#calibrate), and restart from that
frame with **First number**.

---

## The next strip, and quitting

Next strip of the same roll: load it, line up its first frame, set **First number** to
the number after the last file and **Frames** to the strip's count, and press **Start
scan**. The calibration holds while the film, camera, lens and format stay the same.

New roll: change the **Name**, set **First number** to 1, and calibrate.

**Quit**, top right, releases the camera and the scanner after asking. Use it before
uploading firmware or using the camera elsewhere: the open app keeps both.

---

## Convert the negatives

The camera's pictures are still negatives. **Convert**, top left, turns the RAW files into
positives, colour or black and white, without the camera or the scanner: the latest
scan's negatives come in by themselves.

![The Convert view: a negative converted to a positive, with the film's base and the frame drawn on it](images/app-convert.png)

**Next: [turning a negative into a positive](negative-conversion.md)** goes through it.

---

## Keyboard shortcuts

**Shortcuts**, top right, or `?` lists those of the view shown. They pause while you type
in a field. Convert's are in [its own page](negative-conversion.md#keyboard-shortcuts).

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
| `M` | Show or hide the marks of what the scanner found |
| Tab | Hide or show both side panels |
| Shift + Tab | Hide or show every panel, the strip too |
| `F7`, `F8` | Hide or show the left panel, or the right one |
| `F6` | Hide or show the strip under the picture |
| `?` | Show the list |

On the picture, the mouse wheel zooms and dragging pans.

---

Something went differently? See [troubleshooting](troubleshooting.md), and
[how it works](how-it-works.md) for what happens behind each button.

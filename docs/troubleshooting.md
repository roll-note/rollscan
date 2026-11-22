# Troubleshooting

Most of these were met while building the prototype.

## Transport

### The servo or the motor doesn't move, but the Arduino answers `OK`

The Arduino answers `OK` once it has *sent* the signals, so `OK` only proves the
firmware runs. Nothing moving means power or ground:

- **Check every GND connection first.** A loose ground stops the servo and motor while
  everything looks fine. Push each GND wire in firmly, or replace it.
- Is the **power jumper** on the ULN2003 board in place?
- Do the stepper driver and the servo get 5V? With a multimeter, measure between their
  `+` and `-` pins.
- If they run from a separate 5V supply, its GND must also be connected to an Arduino
  GND.

### The motor moves but the film doesn't

**The roller doesn't turn with the motor:** it is slipping on the motor shaft. The
D-shaped hole should be a push fit: reprint the roller with a smaller `SHAFT_D` (see
[changing the design](../hardware/README.md#changing-the-design)).

**120: the roller turns and the film stays, or moves only now and then.** The O-rings
are slipping on the film.

- Are the leaf springs the pair for your O-rings' thickness (`leaf_120_oring2` for 2 mm,
  `leaf_120_oring2_5` for 2.5 mm), both in their slots in the insert, crown up? A 2 mm
  O-ring stands half a millimetre higher than a 2.5 mm one: under the 2.5 mm leaves it
  hardly touches the film.
- Wipe the O-rings and the film's path with alcohol. O-rings are often sold oiled.
- Press the roller's front end down with a finger while the film advances. If the film
  now moves, the leaf springs lift the roller in its front support: press more
  (`LEAF_PRESS`, 1.3 mm as designed; try 1.6) and print the two leaf springs again. See
  [changing the design](../hardware/README.md#changing-the-design).
- Still slipping: wrap one turn of PTFE plumber's tape round the crown of each leaf
  spring. The film then slides more easily over the leaf, which holds it back while the
  O-ring pulls it.

**120: the motor hums and nothing turns.** The leaf springs press too hard for the
motor: print them for less press (`LEAF_PRESS` 1.0).

### The pressure frame doesn't lift, or doesn't lie flat

The servo horn is in the wrong position, or the angles don't suit your build. Adjust
`PLATE_UP` and `PLATE_DOWN` near the top of the firmware (servo angles in degrees) and
upload again.

### A button does nothing, or acts as if it's always pressed

On a 4-legged push button, two pairs of legs are permanently connected. If you wired a
connected pair, the Arduino sees the button as always pressed. Use two **diagonally
opposite** legs.

### "Port busy" or "unable to open port" when uploading or scanning

Something else has the serial port open, most often a serial monitor in another
terminal. Close it (Ctrl+C) and try again. Only one program can use the port at a time.

## Camera

### `gphoto2 --auto-detect` lists nothing

- Is the camera switched on, connected, and in its tethered-shooting USB mode? On the
  X-T5: *PC Connection Mode → USB TETHER SHOOTING AUTO*. Webcam and card-reader modes
  won't work.
- A desktop file manager may have grabbed the camera as a storage device: close it, or
  unplug and replug the camera.

### macOS: "Could not claim the USB device"

macOS has taken control of the camera. The app stops the process that does it each time
it looks for the camera, so quit Photos and Image Capture and press **Refresh**. From
the command line, run `killall PTPCamera ptpcamerad` first (see
[installation on macOS](installation.md#macos); untested).

### Windows: the camera "Needs setting up"

Windows gives the camera a driver gphoto2 can't use. Press **Set up the camera** and
accept the administrator prompt (see [installation on Windows](installation.md#windows)).
If it was refused or cancelled, press it again. If it keeps failing, switch
the camera to WinUSB by hand with [Zadig](https://zadig.akeo.ie/): *Options* →
*List All Devices*, choose the camera, *WinUSB*, **Replace Driver**. Then press
**Refresh**.

### Windows: the camera was set up, but another app no longer sees it

That's the WinUSB driver: [give the camera back to Windows](installation.md#windows)
from the Device Manager. Rollscan offers to set it up again the next time.

### The camera stops responding to gphoto2

Unplug the USB cable, wait a few seconds and plug it back in. On the X-T5, switching the
camera off isn't enough while the cable is connected, because the camera stays powered
over USB.

### The app shows no live view

When the camera gives no live view, the app says so in the activity list ("Live view not
available") and works without it: frames are centered from real shots, and Check framing
takes one and shows it.

If the live view stops while the app is running, press **Refresh**. If it doesn't come
back, unplug the camera for a few seconds: a shot left in the camera's memory blocks its
live view, and unplugging empties that memory. See
[how it works](how-it-works.md#shooting-why-not-live-view).

### "Calibrate again: the camera is now used with its live view"

A calibration is measured either through the live view or in real shots, and is only
used the way it was made. Calibrating again takes a minute. You see this once after
updating to a version with the live view, and again if the camera stops giving one.

### "Calibrate for this film first"

A calibration is made for one roll: it carries that film's base (how clear its bare film
is) and the exact width of its frames. The app knows the roll by the name you gave it, so
a scan under another name asks for a new calibration. It takes a minute: see
[Calibrate](build-guide.md#9-calibrate).

### "This film is clearer than the base measured at the calibration"

The scan found something on the film brighter than the bare film it was shown at the
calibration, and nothing on a film is clearer than its base. So the measure is another
film's, or the exposure or the lamp changed since. The scan waits for you:

- **Stop scan**, calibrate again for this film, and start over: the right answer when you
  did change something.
- **Go on with a guess**: the scanner goes back to guessing the base from each picture for
  the rest of this scan, as it does when nothing was measured.

Keep the camera on manual exposure from the calibration to the end of the scan.

### "That is not a blank frame" / "What you picked is not all bare film"

The film's base is only measured in bare film. A blank frame must be unexposed from one
side of the window to the other, with no part of a picture in view. A rectangle must stay
inside a gap: draw it a little narrower than the gap, clear of the two pictures, and at
least a few pixels wide and tall. With no bare film to show, press **Skip**.

### "The picture in the live view never came to rest"

Before looking at the film, the scanner waits for the live view to stop changing. If
something in the picture keeps moving or flickering for ten seconds (a lamp that
flickers, a strip that is still curling, a hand in the way), it gives up. Check the light
and the film, then try again. A room that shakes the camera a little is allowed for (a
tenth of a pixel from one frame to the next is normal); a camera that visibly wobbles on
its mount is not: tighten it.

### "The camera refused to take the picture"

In USB tether mode the X-T5 keeps every shot in its own memory until the computer deletes
it, and refuses to shoot once about 12 RAW+JPEG pairs have piled up there. The scanner
deletes each shot from the camera after downloading it, so this shouldn't happen during a
scan. If it does (shots left over from another program, say), unplug the camera's USB cable
for a few seconds to empty that memory, then press Refresh.

### "The camera saved no JPEG"

The scanner analyses the JPEG of each shot. Set image quality to RAW+JPEG (or JPEG).

## Detection

### The frame isn't found

Look at the live view in the app (or run `rollscan preview` and look at the
picture): red boxes are the gaps the frame was placed by, faint boxes are bright bands it
looked at and didn't use, and the green lines are the frame's edges and center.

- **No red boxes:** the gaps between frames aren't visible, or aren't bright enough.
  Frame a little wider so that some of the gap on both sides is in the picture, and
  check that the exposure doesn't clip the film base to pure white or leave it too dark.
- **The strip runs up and down in the picture:** the scanner expects the film to run
  left to right. Rotate the camera.
- **A red box inside a picture:** a very pale area was taken for a gap. Calibration
  saves the frame width, and with it the scanner only accepts gaps that are a frame's
  width apart. Re-run `calibrate` with a frame that is detected correctly.
- **Thin negatives:** where the picture is as clear as the bare base, the frame's own
  edge can't be seen. The scanner then goes by the edge of the frame before or after it,
  if that one is dense; when neither is, it asks you to line the frame up. Wider
  pressure-frame windows help: more of the neighbouring frames is in view.
- **Frames found in the wrong place after an update:** calibrate again. Calibrations made
  before the gap's width was recorded place thin frames less well.
- **Slides:** add `--polarity positive` before the command.

### Frames come out slightly off-center

- Re-run `calibrate` after any change to the lens, camera height or magnification.
- Calibrating twice should give nearly the same numbers. If the pixels per motor step
  change by more than a percent or two from one time to the next, the film is slipping
  or catching somewhere between the motor and the camera.
- The first frames of a roll are the least accurate while the scanner learns your
  camera's frame spacing.

### "won't center … calibration may be stale"

The corrections aren't converging: the calibration doesn't match the setup any more.
Re-run `calibrate`.

## The app

### Rollscan doesn't open

Look at the app's log: `~/.local/state/rollscan/app.log` on Linux,
`~/Library/Logs/rollscan.log` on macOS, `%APPDATA%\rollscan\app.log` on Windows. The
most common cause is the port: another program already uses port 8765
(`rollscan --listen-port 8766` uses another one). Opening Rollscan a second time just
shows the copy that's already running.

### "Port busy" when using the command line or uploading to the Arduino

The app holds the camera and the scanner while it runs. Press **Quit** in the app
first.

### The app says "No scanner found" or "No camera found"

Plug it in, then press **Refresh**. For the scanner, pick the right port in the list next
to it if there are several.

## Software

### `scan` says a file already exists

The scanner never overwrites earlier scans. Use another `--name`, or continue the
numbering with `--start`.

### Errors about the serial port on Linux ("Permission denied")

Your user needs access to the Arduino's serial port. The `.deb` package installs a rule
for that. With the AppImage, install the rule yourself (see
[installation](installation.md#other-linux-appimage)), then unplug the Arduino and plug
it back in.

### `rollscan: command not found`, or "couldn't run gphoto2"

The first means the app was installed without the `.deb` (run the AppImage file itself
instead). The second means gphoto2 isn't installed: see
[installation](installation.md).

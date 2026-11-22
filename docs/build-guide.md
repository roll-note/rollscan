# Build guide

From a pile of parts to your first scanned roll. Allow an afternoon for printing and
assembly and an hour for setup. No soldering is needed: everything plugs together with
jumper wires.

1. [What you need](#1-what-you-need)
2. [Print the parts](#2-print-the-parts)
3. [Assemble the transport](#3-assemble-the-transport)
4. [Wire the electronics](#4-wire-the-electronics)
5. [Flash the Arduino](#5-flash-the-arduino)
6. [Test the transport](#6-test-the-transport)
7. [Install the software](#7-install-the-software)
8. [Set up the camera](#8-set-up-the-camera)
9. [Calibrate](#9-calibrate)
10. [Scan a roll](#10-scan-a-roll)

---

## 1. What you need

### Electronics

| Part | Qty | Notes |
|---|---|---|
| Arduino Uno (or a clone) + USB cable | 1 | |
| 28BYJ-48 5V stepper motor with ULN2003 driver board | 1 | Usually sold together |
| SG90 micro servo | 1 | Comes with screws and horns |
| Push buttons | 3 | Any momentary switch; small 6 × 6 mm tactile buttons are fine |
| Jumper wires (and a small breadboard, optional) | ~15 | |

### Hardware

| Part | Qty | Notes |
|---|---|---|
| Screws + nuts for the motor's two mounting ears | 2 | About 10 mm long. M2 with nuts works (the prototype uses them; loose in the 4.2 mm holes, but it holds); M3 or M4 fill the holes better |
| A 6 cm piece of 1.75 mm filament | 1 | Cut into the pressure frame's hinge pin (3 to 4 cm) and, for 35mm, the insert's two locking pins (about 1 cm each) |
| O-rings, 10 mm inner diameter × 2 or 2.5 mm thick | 2 | **120 only**. 9 mm inner diameter works too. Print the leaf springs for their thickness. Wipe them with alcohol: they are often sold oiled, and then slip on the film |

### Camera side

| Part | Notes |
|---|---|
| A digital camera gphoto2 can trigger over USB | Developed with a Fujifilm X-T5. Check yours on the [libgphoto2 support list](http://www.gphoto.org/proj/libgphoto2/support.php) |
| A macro lens | One that fills the frame with a 35mm negative (1:1, or close to it). The prototype uses a **Laowa 65 mm f/2.8 2× Ultra Macro APO** |
| A copy stand or tripod | To hold the camera pointing straight down at the film |
| A flat LED light panel | The legs are sized for a 20 mm thick panel such as a CineStill CS-Lite (see [changing the design](../hardware/README.md#changing-the-design)) |

### Computer

Linux (tested on Arch Linux), Windows 11 (tested; Windows 10 untested) or macOS
(untested). See [installing the software](installation.md).

---

## 2. Print the parts

See **[hardware/README.md](../hardware/README.md)** for the list of parts for each film
format and the printing notes. In short: deck, two legs, then the insert, roller and
frame(s) for your film. Print the insert in a dark filament.

---

## 3. Assemble the transport

![The 35mm assembly](../hardware/images/assembly_35mm_standard.png)

*Grey: the universal base. Teal: the insert for this film width. Blue: the pressure frame
and the roller. Green: servo and stepper.*

1. **Legs.** Push the pegs of the two legs into the holes under the deck, one leg at
   each end. It's a firm push fit.
2. **Stepper.** Bolt the 28BYJ-48 to the back face of the tall motor wall with its two
   mounting ears (M2 screws and nuts are enough), so that its shaft comes through the
   wall towards the front.
3. **Roller.** For 120, first stretch an O-ring into each of the roller's two grooves.
   Slide the roller's thin front stub into the hole in the small front support, then
   push its D-shaped back hole onto the motor shaft. It should turn freely in the support
   and not slip on the shaft.

   ![Motor coupling](../hardware/images/detail_motor_coupling.png)

4. **Servo.** Lay the SG90 on its side and push it through the U-shaped cut-out in the
   servo wall, shaft towards the film. Fix it with the two screws that came with it.
   Don't fit the horn yet.

   ![Servo mount](../hardware/images/detail_servo_mount.png)

5. **Insert.** For 120, first lay a leaf spring in each of the insert's two slots, crown
   up: the pair made for your O-rings' thickness. Slide the insert into the guides on the
   deck from the left, until it stops against the end stop on the right. Its slots let it
   pass under the sprocket; on 120 the O-rings press the leaf springs down as they come
   under them. Then lock it. 35mm: push a locking pin into each of the two small holes at
   its left end. 120: nothing to do. Its two ears rode over the guides on the way in, and
   dropped behind their ends when it reached the stop; to take it out, lift its left end
   until they clear the guides.
6. **Pressure frame.** Place the frame's hinge barrel between the two hinge blocks on the
   insert and push the piece of 1.75 mm filament through all three. The pin is tight in
   the insert and free in the frame, so the frame swings up and down.
7. **Servo horn.** Fit it in [step 6](#6-test-the-transport), once the Arduino has moved
   the servo to its rest position.
8. **Light.** Slide the light panel under the deck, between the legs, centered under the
   opening.

---

## 4. Wire the electronics

![Wiring diagram](../hardware/images/wiring.png)

*Also available as a [vector SVG](../hardware/wiring/wiring.svg). It is drawn by
[`make_wiring.py`](../hardware/wiring/make_wiring.py); edit and re-run that script to
change it.*

| From | To Arduino Uno |
|---|---|
| ULN2003 board IN1, IN2, IN3, IN4 | D4, D5, D6, D7 |
| ULN2003 board `+` / `-` | 5V / GND |
| Servo signal (orange or yellow wire) | D9 |
| Servo power (red) / ground (brown or black) | 5V / GND |
| BACK button | D10, other leg to GND |
| FWD button | D11, other leg to GND |
| FRAME button | D12, other leg to GND |

- Plug the motor's 5-wire connector into the ULN2003 board.
- Leave the **power jumper** on the ULN2003 board in place; without it the board gets no
  power.
- The buttons need no resistors: the firmware turns on the Arduino's internal pull-ups.
- On 4-legged buttons, two legs are always connected to each other. Use two **diagonally
  opposite** legs, which always go through the switch.
- Push every **GND** wire in firmly. A loose ground is the most common reason for a servo
  or motor that silently does nothing.

---

## 5. Flash the Arduino

With [arduino-cli](https://arduino.github.io/arduino-cli/):

```bash
arduino-cli core install arduino:avr
arduino-cli lib install Stepper Servo
arduino-cli compile --fqbn arduino:avr:uno firmware/film_scanner
arduino-cli upload -p /dev/ttyACM0 --fqbn arduino:avr:uno firmware/film_scanner
```

`arduino-cli board list` shows the port. On macOS it looks like
`/dev/cu.usbmodem14101`.

Or with the Arduino IDE: open `firmware/film_scanner/film_scanner.ino`, install the
**Stepper** and **Servo** libraries from the Library Manager, select *Arduino Uno*, and
upload.

---

## 6. Test the transport

As soon as it's powered, the Arduino moves the servo to its rest position.

1. **Fit the servo horn** so that it sits just under the pressure frame's lift arm
   without lifting it.
2. **Try the buttons.** Holding FWD or BACK lifts the frame and moves the film slowly;
   keep holding and it speeds up after a second. FRAME advances one full frame.
3. **Try the serial commands** (optional). Open a serial monitor at 9600 baud:

   ```bash
   arduino-cli monitor -p /dev/ttyACM0 -c baudrate=9600
   ```

   Wait two seconds (opening the port restarts the Arduino), then type `+` and Enter.
   The frame lifts, the film moves about 0.5 mm, the frame drops, and the Arduino
   answers `OK`. `M1630` advances one 35mm frame. Close the monitor (Ctrl+C) when
   you're done: the scanner software needs the port to itself.

Once the software is installed (step 7), the app's **Test motor & servo** button does
the same check without a terminal, and works without the camera connected.

If the frame lifts too little or too much, change `PLATE_UP` and `PLATE_DOWN` near the
top of the sketch (servo angles in degrees) and upload again.

---

## 7. Install the software

Install the app for your system: the `.deb` package on Debian and Ubuntu, the AppImage
on other Linux, the `-setup.exe` installer on Windows, the `.dmg` on macOS (untested).
See **[installing the software](installation.md)** for each of them.

Then open **Rollscan** from your applications. Its window shows whether it found the
camera and the scanner.

Steps 8 to 10 below are the short version. **[Using the app](using-the-app.md)** goes
through the window button by button, and a first roll from start to finish.

---

## 8. Set up the camera

Mount the camera pointing straight down at the film, with the strip running **left to
right in the picture**. Frame it so you see the whole frame plus a little of the gap on
each side: that gap is what the scanner centers on.

On the camera:

| Setting | Value | Why |
|---|---|---|
| Focus | Manual, focused once on the film grain | Autofocus can hunt on a uniform negative |
| Exposure | Manual | Every frame exposed the same way, and the film's base stays where the calibration measured it |
| Image quality | RAW+JPEG (or JPEG) | The scanner reads the JPEG; keep the RAW for editing |
| Shutter | Electronic | A frame that needs a nudge is shot again; this spares the mechanical shutter |

**Fujifilm X-T5:** set *Connection Setting → PC Connection Mode* to
**USB TETHER SHOOTING AUTO**. Setting *RAW Recording* to *Lossless Compressed* roughly
halves the transfer time of each shot.

Connect the camera over USB and check that gphoto2 sees it:

```bash
gphoto2 --auto-detect
```

Then press **Refresh** in the app. Its window now shows what the camera sees, live: use it
to frame and focus. The red outlines are the gaps it found between frames, the green
lines the frame's edges and center, the white line the middle of the picture, and the
line of text underneath says how far the frame is from the center. (If the app says
"Live view not available", it works without: see
[troubleshooting](troubleshooting.md#the-app-shows-no-live-view).)

---

## 9. Calibrate

Calibration measures three things: how far the picture moves for each motor step, how
wide a frame is in the picture, and how clear this film's bare base is. **Do it for each
film**: the base changes with the film stock, and cameras differ a little in the width of
their frames. A scan asks for a calibration made for the roll it is given (the roll's
name). Do it again, too, whenever you change the lens, the camera height, the exposure or
the lamp.

Choose your film and frame size in the app, give the roll its name, and press
**Calibrate**. It goes in two steps.

**1. The film's base.** The scanner finds the gaps between frames by how clear the bare
film is. Show it, in one of three ways:

- **A blank frame**: put unexposed film in front of the camera (the end of a roll usually
  has two or three such frames; the leader is no good, it has seen light) and press
  **Measure this blank frame**. This is the best measure: it also shows how even the light
  is across the picture.
- **A gap**: with film that came back already cut and has no blank frame, draw a rectangle
  on the live view inside a gap between two frames, and press **Measure what I drew**.
  Stay inside the gap, clear of the two pictures.
- **Skip**: with neither, the scanner learns the base from the frames it finds as it scans.

**2. A frame.** Put a frame with a picture in front of the camera, roughly centered, and
press **Calibrate**. Have the whole height of the window in the picture, with black above
and below it: the calibration reads the size of a frame off the height of the film it
sees, which works because the window of the printed pressure frame is exactly as tall as
a frame. With a pressure frame of your own, make its window that tall too.

![The second step of the calibration, under the live view](images/app-calibrate-frame.png)

*The film's base is measured (in a gap drawn on the live view); now a frame is roughly
centered, and **Calibrate** finishes the job. The app here runs against the simulated
scanner used by the tests.*

Keep the camera on **manual exposure** from the calibration to the end of the scan: the
base is measured at one exposure. If a scan meets film clearer than the base it was given
(another film, another exposure), it stops and asks before going on with a guess.

The live view shows what the scanner finds at any time. With a camera that has no live
view, **Check framing** takes a picture and shows where it found the frame (the button is
only there for those cameras). A calibration
belongs to one format and one film: the app tells you when what you picked needs a new
one.

From the command line, the calibration's second step alone is:

```bash
rollscan calibrate
rollscan preview
```

The command line doesn't measure the film's base or record which roll the calibration is
for: the app asks for a calibration of its own before it scans. `rollscan scan` uses the
one made here, and guesses the base from each picture.

`calibrate` looks at the film four times (through the live view, without taking a
picture, when the camera has one): it moves the film 200 steps, then 600 more, then 200 back.
The two moves forwards give the scale, and what the rig loses at the start of every move
(the difference between them doesn't depend on that loss); the move back gives the play on
turning round. It saves the result to `~/.config/rollscan/calibration.json` and brings
the film back to about where it was. `preview` looks once and saves
`preview.png`: the gaps the frame was placed by are outlined in red (other bright bands it
looked at, faintly), and the frame's edges and center are green lines. The white line is
the image center.

If `preview` doesn't find the frame, look at
[troubleshooting](troubleshooting.md#the-frame-isnt-found).

---

## 10. Scan a roll

Line up the first frame with the FWD and BACK buttons, or with the app's arrows: pick how
far a press moves the film (0.25 to 10 mm) between the two arrows, and use the outer
buttons to move a whole frame. The mouse wheel zooms in the picture to check the edges of
the frame, and dragging moves it. Set the folder and number of frames in the app (the
roll's name goes in before calibrating, since the calibration is made for it), and press
**Start scan**. Files are named after the roll (`roll42_01.raf`); fill
**File name** to call them something else without changing the roll, which would ask for
a new calibration. The live
view stays on throughout, and freezes for about five seconds each time a photo is taken.
If a frame can't be found, the scan pauses and asks you to line it up: move the film with
the arrows while you watch it, then press **Shoot it**.

![A scan paused on a frame the scanner could not find](images/app-scan-paused.png)

*The scan waits over the picture: line the frame up with the controls under it, then
**Shoot it**, or **Stop scan**.*

From the command line:

```bash
rollscan scan 35mm 36 --name roll42 --out ~/scans/roll42
```

For every frame, the scanner centers the frame by looking through the live view, takes
the picture, and checks it. You get `roll42_01.raf` + `roll42_01.jpg`, `roll42_02…`, and
so on. (A camera without a live view is centered from real shots instead: around 12
seconds per frame on an X-T5.)

Most of this can be done from the keyboard: the arrow keys move the film (with Shift, a
whole frame; up and down change how far), `S` starts the scan, `Esc` stops it, and `?`
lists the rest.

While it runs:

- **A frame can't be found, or won't center:** the scan pauses. Line the frame up with
  the buttons and press Enter to shoot it, or type `q` to stop.
- **A blank frame** is skipped. Two empty positions in a row mean the end of the strip,
  and the scan stops by itself.
- **Don't press FRAME** during a scan: the Arduino would advance a whole frame on its
  own. The software notices and warns you, but that frame is skipped.

Options:

| Option | What it does |
|---|---|
| `35mm`, `pano`, `6x45`, `6x6`, `6x7`, `6x9` | The film format (sets the initial frame spacing) |
| `--name`, `--out` | File name prefix and output folder |
| `--start 7` | Number the first file 7, to continue a roll cut into strips |

Two options apply to every command, so they go **before** it:

| Option | What it does |
|---|---|
| `--polarity positive` | For slides: `rollscan --polarity positive scan …` |
| `--port /dev/…` | The Arduino's serial port, if it isn't `/dev/ttyACM0` |

Existing files are never overwritten: a scan refuses to start if its first file names
are already taken. Use another `--name`, or `--start` after your last frame.

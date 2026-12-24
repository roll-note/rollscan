# Quick start

From a pile of parts to a scanned roll, in the fewest steps: an afternoon of printing,
an hour of building, then the app does the scanning. This page assumes you know your
camera. Under each step, **Need more?** leads to its full guide.

## 1. Get the parts

- An **Arduino Uno** and its USB cable
- A **28BYJ-48 stepper** with its **ULN2003** board (sold together)
- An **SG90 servo**
- About **10 jumper wires**
- **2 screws with nuts** for the motor (M3, about 10 mm), and **4 cm of 1.75 mm filament**
- For 120 film only: **2 O-rings**, 10 mm inside, 2 mm thick
- A **camera the computer can control over USB** (see the
  [gphoto2 list](http://www.gphoto.org/proj/libgphoto2/support.php)), a **macro lens**, a
  **copy stand**, and a **flat LED panel** about 20 mm thick

**Need more?** [What you need, part by part](build-guide.md#what-you-need)

## 2. Print the parts

The deck, two legs, then your film's insert, roller and pressure frame, and, for 120, the
two leaf springs for your O-rings. Print the insert in a dark filament.

**Need more?** [Which files, and how to print them](../hardware/README.md)

## 3. Put it together

![The scanner assembled for 35mm](../hardware/images/assembly_35mm_standard.png)

1. Push the **legs** into the holes under the deck.
2. Bolt the **stepper** behind the tall motor wall, shaft through to the front.
3. Push the **roller** onto the motor shaft, its thin end in the small front support (on
   120, put the O-rings in its grooves first).
4. Screw the **servo**, on its side, into the cut-out of the servo wall. No horn yet.
5. Slide the **insert** into the deck from the left until it locks (on 120, lay the leaf
   springs in its slots first).
6. Pin the **pressure frame** to the insert with the filament.
7. Slide the **light** under the deck, between the legs.

**Need more?** [Assemble the transport, with close-ups](build-guide.md#assemble-the-transport)

## 4. Wire it

![Wiring diagram: the stepper board on D4 to D7, the servo on D9](../hardware/images/wiring-minimal.png)

| From | To the Arduino |
|---|---|
| ULN2003 IN1 to IN4 | D4 to D7 |
| ULN2003 `+` / `-`, servo red / brown | 5V / GND |
| Servo signal (orange) | D9 |

No soldering. Push every GND wire in firmly.

**Need more?** [Wire the electronics](build-guide.md#wire-the-electronics)

## 5. Flash the Arduino

In the [Arduino IDE](https://www.arduino.cc/en/software), open
[`firmware/film_scanner/film_scanner.ino`](../firmware/film_scanner/film_scanner.ino),
install **Stepper** and **Servo** from the Library Manager, pick *Arduino Uno*, and press
**Upload**. Then fit the servo horn just under the pressure frame's arm, without lifting
it.

**Need more?** [Flash the Arduino, and test it](build-guide.md#flash-the-arduino)

## 6. Install the app

Get it from the [download page](https://scan.roll-note.com/download/):

- **Debian, Ubuntu:** the `.deb`, then `sudo apt install ./rollscan_*.deb`.
- **Other Linux:** install gphoto2 and the serial port rule (or use the one command), then
  run the AppImage.
- **Windows:** run the `-setup.exe`. The first time, press **Set up the camera** in the app.
- **macOS:** untested; install gphoto2 with Homebrew, then open the `.dmg`.

**Need more?** [Install the app, system by system](installation.md)

## 7. Set up the camera

Point it straight down at the film, the strip running left to right in the picture, the
whole frame in view with a little of the gap on each side. Manual focus, manual exposure,
RAW+JPEG, and the camera's **tethered USB** mode.

**Need more?** [Set up the camera](using-the-app.md#set-up-the-camera)

## 8. Calibrate

Plug in the camera and the Arduino and open **Rollscan**. In **Setup**, on the left, press
**Test motor & servo**: the pressure frame lifts and the film moves. Then pick your film,
type the roll's name, and press **Calibrate**:

1. Put a blank frame (unexposed film) under the camera and press **Measure this blank
   frame**.
2. Bring a frame with a picture to the middle and press **Calibrate**.

Once per film.

**Need more?** [Calibrate, step by step](using-the-app.md#calibrate)

## 9. Scan

![A scan in progress](images/app-scan.png)

Line up the first frame, set the number of **Frames**, and press **Start scan**. Each frame
is found, centered, shot, and the film moves on. If one can't be found, the scan waits:
center it with the arrows under the picture and press **Shoot it**.

Your scans are in `Pictures/film-scans` (`Pictures/Film scans` on Windows).

**Need more?** [Scan a roll](using-the-app.md#scan)

## 10. Turn the negatives into positives

Press **Convert**, top left. If you have used Lightroom or darktable, it will feel
familiar: the negatives in a strip, the picture large, the adjustments on the right. Draw
the film's base and the frame, press **Positive**, adjust, and save.

**Need more?** [Convert negatives](negative-conversion.md)

---

Something didn't work? [Fix a problem](troubleshooting.md).

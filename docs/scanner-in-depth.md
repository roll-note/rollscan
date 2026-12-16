# The scanner, in depth

What [build the scanner](build-guide.md) leaves out: why the parts are the way they are,
the other ways to do each step, and how to adjust the scanner once it runs. Nothing here
is needed for a first build.

## The parts, more closely

- **Motor screws.** M2 screws with nuts hold the motor (the prototype uses them), but are
  loose in its 4.2 mm holes; M3 or M4 fit better.
- **Push buttons.** Small 6 × 6 mm tactile buttons are fine. On a 4-legged button, two
  pairs of legs are joined inside: diagonally opposite legs always go through the switch.
- **O-rings (120).** 10 mm inner diameter, 2 or 2.5 mm thick; 9 mm inner diameter works
  too. Print the leaf springs that match their thickness. Wipe them with alcohol: they are
  often sold oiled, and then slip on the film.
- **The hinge pin.** The filament is tight in the insert's hinge blocks and free in the
  pressure frame, so the frame swings.
- **The insert's lock.** Its two ears drop behind the deck's guides at the end stop. Its
  slots pass under the sprocket; on 120, the O-rings press the leaf springs down.
- **The roller.** It should turn freely without slipping on the motor shaft.
- **The camera side.** Developed with a Fujifilm X-T5 and a **Laowa 65 mm f/2.8 2× Ultra
  Macro APO** (1:1 fills the frame with a 35mm negative). The legs are sized for a 20 mm
  thick panel such as a CineStill CS-Lite; for another, see [changing the
  design](../hardware/README.md#changing-the-design).

## The wiring

The diagram is also a [vector SVG](../hardware/wiring/wiring.svg), drawn by
[`make_wiring.py`](../hardware/wiring/make_wiring.py): edit and re-run it to change it.

No resistors are needed: the firmware turns on the Arduino's own pull-ups for the three
buttons. The ULN2003 board takes its power through its jumper: without it, the motor gets
none.

## Flashing with arduino-cli

From a terminal, with [arduino-cli](https://arduino.github.io/arduino-cli/), in the
repository:

```bash
arduino-cli core install arduino:avr
arduino-cli lib install Stepper Servo
arduino-cli compile --fqbn arduino:avr:uno firmware/film_scanner
arduino-cli upload -p /dev/ttyACM0 --fqbn arduino:avr:uno firmware/film_scanner
```

`arduino-cli board list` shows the Arduino's port, if it isn't `/dev/ttyACM0` (on macOS,
something like `/dev/cu.usbmodem14101`). Quit Rollscan first: while open, it keeps the
port.

## Adjusting the servo

`PLATE_UP` and `PLATE_DOWN`, at the top of
[the firmware](../firmware/film_scanner/film_scanner.ino), are the servo's angles in
degrees with the pressure frame lifted and lowered. The frame lifts too little or too
much? Change them and upload the firmware again.

## The scanner's buttons

Held, **FWD** and **BACK** lift the pressure frame and move the film, faster after a
second. **FRAME** advances one frame. They work without the computer; the app's **Turn the
motor the other way** setting doesn't change them.

Once the app is installed, **Test motor & servo**, in **Setup**, checks the motor and the
servo from the computer ([the app, in depth](app-in-depth.md#testing-the-motor-and-servo)).

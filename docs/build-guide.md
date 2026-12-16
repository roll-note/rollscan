# Build guide

From a pile of parts to a scanner that moves film: an afternoon of printing, then an hour
of assembly and wiring. No soldering: everything plugs together with jumper wires.

1. [What you need](#what-you-need)
2. [Print the parts](#print-the-parts)
3. [Assemble the transport](#assemble-the-transport)
4. [Wire the electronics](#wire-the-electronics)
5. [Flash the Arduino](#flash-the-arduino)
6. [Test the transport](#test-the-transport)

Then [install the app](installation.md) and [scan your first roll](using-the-app.md).

---

## What you need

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
| Screws + nuts for the motor's two mounting ears | 2 | About 10 mm long. M2 with nuts holds (the prototype uses them) but is loose in the 4.2 mm holes; M3 or M4 fit better |
| A 4 cm piece of 1.75 mm filament | 1 | The pressure frame's hinge pin (3 to 4 cm) |
| O-rings, 10 mm inner diameter × 2 or 2.5 mm thick | 2 | **120 only**. 9 mm inner diameter works too. Print the leaf springs for their thickness. Wipe them with alcohol: they are often sold oiled, and then slip on the film |

### Camera side

| Part | Notes |
|---|---|
| A digital camera the computer can control over USB | The app drives it through [gphoto2](http://www.gphoto.org/). Developed with a Fujifilm X-T5; check yours on the [gphoto2 support list](http://www.gphoto.org/proj/libgphoto2/support.php) |
| A macro lens | One that fills the frame with a 35mm negative (1:1, or close to it). The prototype uses a **Laowa 65 mm f/2.8 2× Ultra Macro APO** |
| A copy stand or tripod | To hold the camera pointing straight down at the film |
| A flat LED light panel | The legs are sized for a 20 mm thick panel such as a CineStill CS-Lite (see [changing the design](../hardware/README.md#changing-the-design)) |

### Computer

Linux (tested on Arch Linux), Windows 11 (tested; Windows 10 untested) or macOS
(untested). See [installing the app](installation.md).

---

## Print the parts

**[Printed parts](../hardware/README.md)** lists which files to print for your film and
how to print them. In short: the deck, two legs, then your film's insert, roller and
pressure frame(s). Print the insert in a dark filament.

---

## Assemble the transport

![The 35mm assembly](../hardware/images/assembly_35mm_standard.png)

*Grey: the base, the same for every film. Teal: the insert for this film width. Blue: the
pressure frame and the roller. Green: servo and stepper.*

1. **Legs.** Push their pegs into the holes under the deck, one leg at each end (a firm
   fit).
2. **Stepper.** Bolt the 28BYJ-48 by its two ears to the back of the tall motor wall (M2
   screws and nuts are enough), shaft poking through to the front.
3. **Roller.** For 120, first stretch an O-ring into each groove. Slide its thin front
   stub into the small front support, then push its D-shaped back hole onto the motor
   shaft. It should turn freely without slipping on the shaft.

   ![Motor coupling](../hardware/images/detail_motor_coupling.png)

4. **Servo.** Push the SG90, on its side, through the U-shaped cut-out in the servo wall,
   shaft towards the film, and screw it in. Leave the horn off for now.

   ![Servo mount](../hardware/images/detail_servo_mount.png)

5. **Insert.** For 120, first lay a leaf spring crown up in each of its two slots: the
   pair for your O-rings' thickness. Slide the insert into the deck's guides from the
   left until it hits the end stop (its slots pass under the sprocket; on 120 the O-rings
   press the springs down). Its two ears drop behind the guides' ends at the stop and lock
   it. To take it out, lift its left end until they clear.
6. **Pressure frame.** Put its hinge barrel between the insert's two hinge blocks and
   push the filament pin through all three. The pin is tight in the insert and free in
   the frame, so the frame swings.
7. **Light.** Slide the panel under the deck, between the legs, centered under the
   opening.

The servo horn goes on last, [once the Arduino runs](#test-the-transport).

---

## Wire the electronics

![Wiring diagram](../hardware/images/wiring.png)

*Also as a [vector SVG](../hardware/wiring/wiring.svg), drawn by
[`make_wiring.py`](../hardware/wiring/make_wiring.py): edit and re-run it to change it.*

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
- Keep the board's **power jumper** on: without it, no power.
- No resistors needed: the Arduino's own pull-ups are turned on.
- On 4-legged buttons, use two **diagonally opposite** legs: they always go through the
  switch.
- Push every **GND** wire in firmly: a loose ground is the most common cause of a servo
  or motor that silently does nothing.

---

## Flash the Arduino

The Arduino's program (its *firmware*) is in
[`firmware/film_scanner`](../firmware/film_scanner/film_scanner.ino). Put it on the
Arduino once:

**With the [Arduino IDE](https://www.arduino.cc/en/software):** open
`firmware/film_scanner/film_scanner.ino`, install **Stepper** and **Servo** from the
Library Manager, select *Arduino Uno*, and press **Upload**.

**Or with [arduino-cli](https://arduino.github.io/arduino-cli/)**, in a terminal:

```bash
arduino-cli core install arduino:avr
arduino-cli lib install Stepper Servo
arduino-cli compile --fqbn arduino:avr:uno firmware/film_scanner
arduino-cli upload -p /dev/ttyACM0 --fqbn arduino:avr:uno firmware/film_scanner
```

`arduino-cli board list` shows the Arduino's port, if it isn't `/dev/ttyACM0` (on macOS,
something like `/dev/cu.usbmodem14101`).

---

## Test the transport

Once powered, the Arduino moves the servo to its resting position.

1. **Fit the servo horn** just under the pressure frame's lift arm, without lifting it.
2. **Try the buttons.** Hold **FWD** or **BACK**: the frame lifts and the film moves,
   faster after a second. **FRAME** advances one frame.

The frame lifts too little or too much? Change `PLATE_UP` and `PLATE_DOWN` (servo angles
in degrees) at the top of the firmware and upload it again.

Nothing moves? See [troubleshooting](troubleshooting.md#the-scanner).

Once the app is installed, its **Test motor & servo** button checks the same, from the
computer.

---

**Next: [install the app](installation.md).**

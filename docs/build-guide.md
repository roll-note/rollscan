# Build the scanner

From a pile of parts to a scanner that moves film: an afternoon of printing, then an hour
of assembly and wiring. No soldering: everything plugs together with jumper wires.

1. [What you need](#what-you-need)
2. [Print the parts](#print-the-parts)
3. [Assemble the transport](#assemble-the-transport)
4. [Wire the electronics](#wire-the-electronics)
5. [Flash the Arduino](#flash-the-arduino)
6. [Test the transport](#test-the-transport)

Then [install the app](installation.md) and [scan a roll](using-the-app.md). Why each
part is the way it is, and other ways to do each step: [the scanner, in
depth](scanner-in-depth.md).

---

## What you need

| Part | Qty | Notes |
|---|---|---|
| Arduino Uno (or a clone) + USB cable | 1 | |
| 28BYJ-48 5V stepper motor with ULN2003 driver board | 1 | Usually sold together |
| SG90 micro servo | 1 | Comes with screws and horns |
| Jumper wires | ~10 | A small breadboard helps, but is optional |
| Screws + nuts for the motor's two ears | 2 | M3, about 10 mm |
| 1.75 mm filament | 4 cm | The pressure frame's hinge pin |
| O-rings, 10 mm inner diameter × 2 mm | 2 | **120 only** |

And on the camera side: a camera the computer can control over USB (it goes through
[gphoto2](http://www.gphoto.org/); check yours on its
[support list](http://www.gphoto.org/proj/libgphoto2/support.php)), a macro lens that
fills the frame with a 35mm negative, a copy stand, and a flat LED panel about 20 mm thick.

The computer: Linux, Windows 11 or macOS (untested). See [install the app](installation.md).

---

## Print the parts

**[Printed parts](../hardware/README.md)** lists which files to print for your film and
how to print them. In short: the deck, two legs, then your film's insert, roller and
pressure frame(s), and, for 120, the two leaf springs for your O-rings. Print the insert in
a dark filament.

---

## Assemble the transport

![The 35mm assembly](../hardware/images/assembly_35mm_standard.png)

*Grey: the base, the same for every film. Teal: the insert for this film width. Blue: the
pressure frame and the roller. Green: servo and stepper.*

1. **Legs.** Push their pegs into the holes under the deck, one leg at each end.
2. **Stepper.** Bolt the 28BYJ-48 by its two ears to the back of the tall motor wall,
   shaft poking through to the front.
3. **Roller.** For 120, first stretch an O-ring into each groove. Slide its thin front
   stub into the small front support, then push its D-shaped back hole onto the motor
   shaft.

   ![Motor coupling](../hardware/images/detail_motor_coupling.png)

4. **Servo.** Push the SG90, on its side, through the U-shaped cut-out in the servo wall,
   shaft towards the film, and screw it in. Leave the horn off for now.

   ![Servo mount](../hardware/images/detail_servo_mount.png)

5. **Insert.** For 120, first lay a leaf spring crown up in each of its two slots. Slide
   the insert into the deck's guides from the left until it locks at the end stop. To take
   it out, lift its left end.
6. **Pressure frame.** Put its hinge barrel between the insert's two hinge blocks and
   push the filament pin through all three.
7. **Light.** Slide the panel under the deck, between the legs, centered under the
   opening.

The servo horn goes on last, [once the Arduino runs](#test-the-transport).

---

## Wire the electronics

![Wiring diagram: the stepper board on D4 to D7, the servo on D9](../hardware/images/wiring-minimal.png)

| From | To Arduino Uno |
|---|---|
| ULN2003 board IN1, IN2, IN3, IN4 | D4, D5, D6, D7 |
| ULN2003 board `+` / `-` | 5V / GND |
| Servo signal (orange or yellow wire) | D9 |
| Servo power (red) / ground (brown or black) | 5V / GND |

- Plug the motor's 5-wire connector into the ULN2003 board, and keep the board's **power
  jumper** on.
- Push every **GND** wire in firmly: a loose ground is the most common cause of a servo
  or motor that silently does nothing.

That is all a scan needs: the app moves the film. Three push buttons can also move it by
hand, without the computer, which helps when testing: [the
buttons](scanner-in-depth.md#the-buttons-optional).

---

## Flash the Arduino

In the [Arduino IDE](https://www.arduino.cc/en/software), open
[`firmware/film_scanner/film_scanner.ino`](../firmware/film_scanner/film_scanner.ino),
install **Stepper** and **Servo** from the Library Manager, select *Arduino Uno*, and press
**Upload**. From a terminal instead: [flashing with
arduino-cli](scanner-in-depth.md#flashing-with-arduino-cli).

---

## Test the transport

Once powered, the Arduino moves the servo to its resting position. **Fit the servo horn**
just under the pressure frame's lift arm, without lifting it.

Once the app is installed, **Test motor & servo**, in its **Setup**, lifts the pressure
frame and moves the film a little ([testing the motor and
servo](app-in-depth.md#testing-the-motor-and-servo)). The frame lifts too little or too
much: [adjust the servo](scanner-in-depth.md#adjusting-the-servo). Nothing moves:
[troubleshooting](troubleshooting.md#the-scanner).

---

**Next: [install the app](installation.md).**

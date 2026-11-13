# film-scanner

Scans a strip of film with a Fujifilm X-T5, hands-off. For every frame the laptop
looks through the camera, nudges the film until the frame is centered, takes the
picture, and moves on to the next one, learning your camera's frame spacing as it
goes. The Arduino only moves film; the laptop does the thinking.

## Hardware

| Part | Arduino Uno pin |
|---|---|
| 28BYJ-48 stepper via ULN2003: IN1, IN2, IN3, IN4 | D4, D5, D6, D7 |
| SG90 servo (pressure plate) signal | D9 |
| BACK button (other leg to GND) | D10 |
| FWD button (other leg to GND) | D11 |
| FRAME button (other leg to GND) | D12 |

Driver and servo need 5V and a solid ground shared with the Uno.
On 4-leg push buttons, use two diagonally opposite legs.

Flash the firmware:

```bash
arduino-cli lib install Stepper Servo
arduino-cli compile --fqbn arduino:avr:uno firmware/film_scanner
arduino-cli upload -p /dev/ttyACM0 --fqbn arduino:avr:uno firmware/film_scanner
```

The buttons still work on their own: hold FWD/BACK to jog, FRAME to advance one frame.

## Camera (X-T5)

- `sudo pacman -S gphoto2`
- Set the USB connection mode to tethered shooting (*USB TETHER SHOOTING AUTO*).
- Manual focus (focus once on the grain), manual exposure, so every frame matches.
- Image quality RAW+JPEG (or JPEG): the JPEG is what the scanner looks at.
- Electronic shutter: frames are centered from real shots, and a frame that needs a
  nudge is shot again, so this spares the mechanical shutter.
- Frame the strip so a little of the gap on **both** sides of the frame is visible;
  that gap is what the scanner centers on.
- `gphoto2 --auto-detect` should list the X-T5.

## Use

```bash
uv sync
uv run film-scanner calibrate                 # once per setup: how far the picture moves per step
uv run film-scanner preview                   # saves preview.png with the detected frame drawn on it
uv run film-scanner scan 35mm 36 --name roll42 --out ~/scans/roll42
```

Formats: `35mm`, `pano`, `6x45`, `6x6`, `6x7`, `6x9`. Slides: add `--polarity positive`
(before the command: `film-scanner --polarity positive scan ...`).

Recalibrate whenever the camera, lens or magnification changes.

During a scan:
- a frame that can't be found pauses the scan: line it up with FWD/BACK, press Enter
  (or `q` to stop);
- a frame that won't center (stale calibration, slipping roller) pauses the same way;
- a blank frame is skipped; two empty positions in a row end the scan (end of strip);
- don't press FRAME: the Arduino advances a whole frame on its own. The scan warns that
  a frame may have been skipped.

Existing files are never overwritten: a scan refuses to start if `roll42_01.*` (etc.)
already exists. To continue a roll cut into strips, number on from the last frame:

```bash
uv run film-scanner scan 35mm 6 --name roll42 --start 7 --out ~/scans/roll42
```

## How it works

The X-T5's live view over USB stops working after the first capture (until the camera
is unplugged), so the scanner doesn't use it. It takes a real shot, finds the frame in the
JPEG, and if the frame is off-center, nudges the film, shoots again and deletes the
off-center attempt. Once the advance has learned your camera's frame spacing, most frames
are kept on the first shot (about 4–6 s each).

`detect.py` looks at the middle rows of that shot, scaled to 1024 px wide. Between frames the film
is unexposed, so on a negative those columns are the brightest and evenly bright from
top to bottom (a thin shadow inside a picture is bright but not even). The two gaps give
the frame's position; the offset from the image center, divided by the calibrated
pixels-per-step, is the correction sent to the Arduino. Backwards corrections overshoot
and come back forwards so the gearbox backlash is always taken up the same way. The
distance between two well-centered frames is fed to a running median, so the advance
adapts to the camera that shot the roll.

## Development

```bash
uv run pytest
```

Tests run against a simulated scanner (`tests/rig.py`): film, a motor with gear
backlash, and synthetic previews (`tests/synth.py`).

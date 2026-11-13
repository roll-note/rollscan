# Hardware

![All assemblies](images/overview_1_assemblies.png)

The scanner is one **universal base** (deck + two legs, motor and servo mounted on it)
plus a **kit per film width**: a film bed (the *insert*), a roller, and one pressure
frame per frame size. Swapping formats takes a minute: slide the insert out, change the
roller and the frame.

| Folder | What it's for |
|---|---|
| [`stl/`](stl/) | Ready to slice, already in print orientation |
| [`step/`](step/) | Editable in Fusion, FreeCAD, Onshape…; `assembly_*.step` shows everything in place |
| [`cad/film_scanner_parts.py`](cad/film_scanner_parts.py) | The parametric source all of the above is generated from |
| [`wiring/`](wiring/) | The wiring diagram (SVG) and the script that draws it |
| [`images/`](images/) | Renders and the wiring diagram as PNG, used in the docs |

## What to print

**Always:**

| File | Qty | Notes |
|---|---|---|
| `deck.stl` | 1 | 240 × 126 mm, the largest part. 220 mm clear between the legs for the light |
| `leg.stl` | 2 | |

**For 35mm** (printed and tested):

| File | Qty | Notes |
|---|---|---|
| `insert_35mm.stl` | 1 | Film bed. Print in a dark filament (see below) |
| `roller_35mm.stl` | 1 | 10-tooth sprocket, 47.5 mm of film per turn |
| `frame_35mm_standard.stl` | 1 | 36 × 24 frames |
| `frame_35mm_panoramic.stl` | optional | 65 × 24 frames (XPan and similar) |

**For 120** (designed, **not yet printed or tested**):

| File | Qty | Notes |
|---|---|---|
| `insert_120.stl` | 1 | Film bed |
| `roller_120.stl` | 1 | Takes two O-rings, 10 mm inner diameter × 2.5 mm thick |
| `frame_120_6x45.stl`, `frame_120_6x6.stl`, `frame_120_6x7.stl`, `frame_120_6x9.stl` | 1 each needed | One per frame size you shoot |

## Printing

- **Orientation:** the STLs are exported the way they should sit on the bed (rollers
  stand on their back face, with the motor-shaft hole facing down).
- **Inserts in a dark filament.** On the 35mm insert, a 0.8 mm skirt covers the deck's
  light opening around the film; in a light-coloured filament it would glow and fog the
  edges of your scans.
- **Servo cut-out:** the top of the cut-out in the servo wall is a printed bridge. It may
  sag a little, and there is 1 mm of clearance for that.
- **Fits:** the legs push into the deck firmly, and the roller pushes onto the motor
  shaft. If your printer runs tight or loose, adjust `PEG_GAP` and `SHAFT_D` in the
  CadQuery script rather than forcing the parts.
- **Locking pins:** cut two pieces of 1.75 mm filament a bit longer than the 5 mm deep
  holes, so you can pull them out. They go through the insert into blind holes in the
  deck and stop the insert sliding out.

## Changing the design

Every dimension is a named parameter at the top of
[`cad/film_scanner_parts.py`](cad/film_scanner_parts.py), with a comment saying what it
does. The ones you are most likely to change:

| Parameter | Default | Change it when |
|---|---|---|
| `LIGHT_HEIGHT` | 20 mm | Your light panel is thicker or thinner (sets the leg height) |
| `LIGHT_GAP` | 12 mm | You want the light closer to or further from the film |
| `PEG_GAP` | 0.15 mm | Legs too tight or too loose in the deck |
| `SHAFT_D`, `SHAFT_FLAT` | 5.35 / 3.35 mm | Roller too tight or too loose on the motor shaft |

Then regenerate every STL and STEP:

```bash
cd hardware/cad
uv run --no-project --python 3.12 --with cadquery python film_scanner_parts.py
```

This installs CadQuery in a throwaway environment on Python 3.12, which is known to
work (CadQuery's 3D kernel is only published for some Python versions), and takes a
few seconds once downloaded. The script
writes its files next to itself; move them into `../stl/` and `../step/`.

## Close-ups

| | |
|---|---|
| ![Motor coupling](images/detail_motor_coupling.png) | ![Servo mount](images/detail_servo_mount.png) |
| The roller pushes onto the stepper's shaft through the motor wall | The servo lies on its side in the U-shaped cut-out |
| ![Locking pins](images/detail_lock_pin_overview.png) | ![Locking pin close-up](images/detail_lock_pin_closeup.png) |
| Two pieces of 1.75 mm filament through the insert and the deck stop the insert sliding out | Push the insert against its end stop, then drop the pin in; pull it out to swap |
| ![Hold-down lips](images/detail_holddown_lips.png) | |
| The lips beside the sprocket stop the film following the teeth; both ends are ramped to guide the film's leading edge under | |

# Hardware

![All assemblies](images/overview_1_assemblies.png)

One **universal base** (deck + two legs, carrying the motor and servo) takes a **kit per
film width**: a film bed (the *insert*), a roller, and one pressure frame per frame size.
Swapping formats takes a minute: slide the insert out, change the roller and the frame.

| Folder | What it's for |
|---|---|
| [`stl/`](stl/) | Ready to slice, already in print orientation |
| [`step/`](step/) | Editable in Fusion, FreeCAD, Onshape…; `assembly_*.step` shows everything in place |
| [`cad/film_scanner_parts.py`](cad/film_scanner_parts.py) | The parametric source all of the above is generated from |
| [`wiring/`](wiring/) | The wiring diagrams (SVG), minimal and with the optional buttons, and the script that draws them |
| [`images/`](images/) | Renders and the wiring diagrams as PNG, used in the docs |

## What to print

**Always:**

| File | Qty | Notes |
|---|---|---|
| `deck.stl` | 1 | 240 × 126 mm, the largest part. 220 mm clear between the legs for the light |
| `leg.stl` | 2 | |

**For 35mm** (printed and tested):

| File | Qty | Notes |
|---|---|---|
| `insert_35mm.stl` | 1 | Film bed. Print in a dark filament (see below). Its locking ears are **not printed** yet; the bed before them, with pins, was |
| `roller_35mm.stl` | 1 | 10-tooth sprocket, 47.5 mm of film per turn |
| `frame_35mm_standard.stl` | 1 | 36 × 24 frames |
| `frame_35mm_panoramic.stl` | optional | 65 × 24 frames (XPan and similar) |

**For 120** (printed and tested with 10×2 mm O-rings and their leaf springs; the leaf
springs for 2.5 mm O-rings are **not printed**):

| File | Qty | Notes |
|---|---|---|
| `insert_120.stl` | 1 | Film bed, with a slot under each O-ring for its leaf spring |
| `roller_120.stl` | 1 | Takes two O-rings, 10 mm inner diameter (9 works too), 2 or 2.5 mm thick |
| `leaf_120_oring2.stl`, `leaf_120_oring2_5.stl` | 2 | Leaf springs: they press the film up against the O-rings. Print the pair for your O-rings: `oring2` for 2 mm thick, `oring2_5` for 2.5 mm. On their side, as exported |
| `frame_120_6x45.stl`, `frame_120_6x6.stl`, `frame_120_6x7.stl`, `frame_120_6x9.stl` | 1 each needed | One per frame size you shoot |

## Printing

- **Orientation:** the STLs are exported as they sit on the bed (rollers on their back
  face, motor-shaft hole down).
- **Inserts in a dark filament.** The 35mm insert's 0.8 mm skirt around the film covers
  the deck's light opening; in a light colour it would glow and fog your scans' edges.
- **Servo cut-out:** its top is a printed bridge; 1 mm of clearance allows for sag.
- **Fits:** the legs push firmly into the deck, the roller onto the motor shaft. Too
  tight or loose? Adjust `PEG_GAP` and `SHAFT_D` in the CadQuery script rather than
  forcing the parts.
- **Locking ears:** each insert has a flat ear on each side, no pins. They ride over the
  deck's guides as it slides in, then drop behind their ends at the end stop. Lift its
  left end a little to take it out. An older deck still has the two pin holes; they are
  no longer used.
- **Leaf springs (120):** the pair for your O-rings' thickness, in PLA, on their side as
  exported, so the layers run along the spring and its thickness comes out exact. Lay
  one crown up in each slot of the insert. They take up the fraction of a millimetre the
  O-rings need to grip, which no printed part holds. A thinner O-ring stands higher, so
  its leaf is higher: each is pressed down 1.3 mm by its own O-rings, about 0.6 N.
- **O-rings (120):** wipe them with alcohol first: they are often sold oiled, and then
  slip on film.
- **A deck printed earlier** has an 8 mm shorter light opening. It only hides the two ends
  of the 6x9 window; everything else fits.
- **A deck printed before December 2026** has a slot through it past each end of the
  insert: the film's end can catch in it. The deck now slopes down there, solid. Only the
  deck needs reprinting; the legs are unchanged.

## Changing the design

Every dimension is a named, commented parameter at the top of
[`cad/film_scanner_parts.py`](cad/film_scanner_parts.py). The likeliest to change:

| Parameter | Default | Change it when |
|---|---|---|
| `LIGHT_HEIGHT` | 20 mm | Your light panel is thicker or thinner (sets the leg height) |
| `LIGHT_GAP` | 12 mm | You want the light closer to or further from the film |
| `PEG_GAP` | 0.15 mm | Legs too tight or too loose in the deck |
| `SHAFT_D`, `SHAFT_FLAT` | 5.35 / 3.35 mm | Roller too tight or too loose on the motor shaft |
| `LEAF_PRESS`, `LEAF_T` | 1.3 / 0.8 mm | The 120 roller slips on the film (press more), or the motor can't turn it (press less, or a thinner leaf). Only the two leaf springs need reprinting |
| `LEAF_ORINGS` | 2 and 2.5 mm | Your O-rings have another thickness: add it, and a leaf is made for it. Up to 2.5 mm, the width of the roller's grooves |
| `GAP_SHOW` | 3.5 / 7.5 mm (35mm / 120) | Your camera spaces its frames further apart than the windows show. The deck's light opening (`OPEN_X`) already fits the 6x9 window |

Then regenerate every STL and STEP:

```bash
cd hardware/cad
uv run --no-project --python 3.12 --with cadquery python film_scanner_parts.py
```

This runs CadQuery in a throwaway Python 3.12 environment, known to work (CadQuery's 3D
kernel is only published for some Python versions), and takes seconds once downloaded.
Move the files it writes next to the script into `../stl/` and `../step/`.

## Close-ups

| | |
|---|---|
| ![Motor coupling](images/detail_motor_coupling.png) | ![Servo mount](images/detail_servo_mount.png) |
| The roller pushes onto the stepper's shaft through the motor wall | The servo lies on its side in the U-shaped cut-out |
| ![Locking ears, 35mm](images/detail_lock_ear_35mm.png) | ![Locking ears, 120](images/detail_lock_ear_120.png) |
| 35mm: an arm on each side of the bed reaches out and drops behind the end of the deck's guide | 120: the same ears, on the full-width insert |
| ![Leaf spring](images/detail_leaf_spring.png) | ![Hold-down lips](images/detail_holddown_lips.png) |
| 120: under each O-ring the bed is cut away, and a leaf spring pushes the film up against it | The lips beside the sprocket stop the film following the teeth; their ramped ends guide the film's leading edge under |

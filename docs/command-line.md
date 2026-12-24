# The command line

Everything you need is in the app. This page is for those who prefer a terminal, or want
to script a scan: the app is also a command, `rollscan`, that calibrates, scans and
converts without opening a window. It needs no graphics driver.

What only the app does: measuring the film's base at the calibration, testing the motor
and servo, and sending pictures to RollNote.

## Where the command is

| System | The command |
|---|---|
| Debian, Ubuntu (`.deb`) | `rollscan`, on your PATH |
| Other Linux (AppImage) | The AppImage file itself, with the same arguments |
| macOS | `/Applications/Rollscan.app/Contents/MacOS/rollscan` |
| Windows | `%LOCALAPPDATA%\Rollscan\rollscan.exe` |

`rollscan --help` lists the commands, and `rollscan <command> --help` the options of one.
Run without a command, it opens the app.

Quit the app before using the command line: the open app holds the camera and the
scanner, and the command would say the port is busy.

With the camera connected in its tethered USB mode, this should list it:

```bash
gphoto2 --auto-detect
```

## Options for every command

They go **before** the command: `rollscan --polarity positive scan …`.

| Option | What it does |
|---|---|
| `--port …` | The Arduino's serial port. Without it, the first port that looks like an Arduino. On macOS, find it with `ls /dev/cu.usbmodem*`; on Windows it's a `COM` port (`--port COM3`) |
| `--polarity positive` | For slides. The default is `negative` |
| `--reverse-motor` | For film fed in from the sprocket's side: every move turns the motor the other way, as **Turn the motor the other way** does in the app |
| `--backlash …` | The gear play to take up on turning round, in motor steps, from 0 to 1000. Default: the calibration's, or 30 |
| `--listen-port …` | The local port the app listens on, so that opening it twice shows the one already open. Default 8765. When another program uses that port, the app opens all the same, and opening it twice gives two windows: pick another port |

## Calibrate

```bash
rollscan calibrate --format 35mm
rollscan preview
```

`calibrate` measures how far the picture moves per motor step, with a frame roughly
centered. `--format` records which format it is for (`35mm`, `pano`, `6x45`, `6x6`,
`6x7`, `6x9`). `--steps` sets the length of its first move, from 1 to 3000 motor steps
(200 by default; the second is three times as long). It saves `calibration.json` in the settings folder
(`~/.config/rollscan/` on Linux, `%APPDATA%\rollscan` on Windows) and brings the film back
near where it was. [How it works](how-it-works.md#centering) says what it measures.

It skips the film's base and the roll's name, so the app still asks for a calibration of
its own. `rollscan scan` uses this one and guesses the base from each picture.

Calibrate again after changing the lens, the camera's height or the magnification.

`preview` takes one look at the film and saves `preview.png`, marked like the app's live
view: red boxes on the gaps the frame was placed by, faint boxes on bright bands it
ignored, green lines on the frame's edges and center. `--out` saves it elsewhere. Frame not
found? See [troubleshooting](troubleshooting.md#the-frame-isnt-found).

## Scan

```bash
rollscan scan 35mm 36 --name roll42 --out ~/scans/roll42
```

| Argument | What it does |
|---|---|
| `35mm`, `pano`, `6x45`, `6x6`, `6x7`, `6x9` | The film format (sets the first frame spacing) |
| `36` | How many frames to scan. Too many is fine: the scan stops at the end of the strip |
| `--name` | The start of every file name. Default `roll` |
| `--out` | The folder. Default: the current one |
| `--start 7` | Number the first file 7, to continue a roll cut into strips |

Line up the first frame before starting. Each frame is centered, shot and checked, giving
`roll42_01.raf`, `roll42_01.jpg`, `roll42_02…`. Without a live view, frames are centered
from real shots: around 12 seconds a frame on an X-T5.

While it runs:

- **A frame isn't found or won't center:** the scan pauses. Line it up with the
  scanner's buttons and press Enter to shoot it, or `q` to stop.
- **Blank frames** are skipped; two in a row mean the end of the strip, and the scan
  stops.
- **Don't press FRAME** on the scanner: the Arduino would advance a frame by itself. The
  scan warns you, but that frame is skipped.

Files are never overwritten: a scan won't start if its first file names are taken. Use
another `--name`, or `--start` after your last frame.

## Convert

`rollscan convert` turns one RAW negative into a positive, as Convert does in the app
([Turning a negative into a positive](negative-conversion.md) says how it works):

```bash
rollscan convert DSCF0012.RAF \
    --base 6620,6880,500,4500 \
    --frame 1560,6480,120,5040
```

Areas are in pixels of the RAW file: `x0,x1,y0,y1`.

| Option | What it does |
|---|---|
| `--out …` | Where to save the positive. Default: next to the RAW file, as `.tif` |
| `--base x0,x1,y0,y1` | Bare film: a gap or the rebate. Without it, the clearest film in the picture is used, which is wrong when bare light shows around the film or through a sprocket hole |
| `--base-rgb r,g,b` | A base measured before, as the sensor reads it |
| `--frame x0,x1,y0,y1` | The frame, without rebate, gaps or holes. Default: the middle of the picture |
| `--layers r,b` | Red's and blue's layer contrast as a share of green's. Default: measured on the frame |
| `--layers-from x0,x1,y0,y1` | An area that was grey in the scene, to solve the layers from. Give it again for more greys |
| `--clip-shadows 0.5`, `--clip-highlights 0.001` | Percent of the frame clipped to black and to white, per channel |
| `--black r,g,b`, `--white r,g,b` | Black and white points by hand, as the command prints them |
| `--black-at`, `--white-at` | An area of the negative to show as black or white, each channel its own. Refused when black would land above white |
| `--grey-at x0,x1,y0,y1` | An area to come out grey: sets warmth and tint |
| `--black-point`, `--white-point`, `--shadow-warmth`, `--shadow-tint`, `--highlight-warmth`, `--highlight-tint`, `--warmth`, `--tint`, `--saturation`, `--contrast`, `--brightness`, `--exposure` | Adjust the positive, -1 to 1; 0 changes nothing. [Adjusting the positive](how-convert-works.md#adjusting-the-positive) says what each does |
| `--curve 0:0,0.5:0.6,1:1` | A curve through points `x:y`, 0 to 1, on the three channels, flat before its first point and after its last. `--curve-red`, `--curve-green`, `--curve-blue` act on one |
| `--black-and-white` | A grey TIFF |
| `--angle 1.5` | Straighten the negative first, turned clockwise this many degrees, to a tenth: -45 to 45. The areas given are on the picture straightened |
| `--rotate 90` | Turn the saved positive clockwise: 90, 180 or 270 degrees, after the straightening |

It prints the base, white balance, layers and both points, so a whole roll can share
them.

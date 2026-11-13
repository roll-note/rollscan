# Scanner app and installers: design

Status: approved 2026-11-13 (with the transport test added) · branch `feat/gui` · 2026-11-13

## Intent

Make the scanner usable by someone who isn't comfortable with a terminal. Today it
takes five or so manual steps to install (uv, gphoto2 through the system package
manager, download, `uv sync`, serial-port permissions) and every scan is a typed
command with flags. The goal: **install by double-clicking one file, then scan by
clicking buttons**, with the scan settings remembered between sessions.

This is for people who want to scan their film, not develop the scanner. The
existing command line stays for people who prefer it.

## Goals

1. **An app with buttons** for day-to-day use:
   - choose the film (35mm / 120) and the frame size that fits it (35mm: standard,
     panoramic; 120: 6×4.5, 6×6, 6×7, 6×9), negative or slide, roll name, output folder,
     number of frames, starting number;
   - see whether the camera and the scanner (Arduino) are connected;
   - see the calibration status (done or not, when) and run it with a button;
   - take a test shot and see the photo with the detected frame drawn on it;
   - move the film with arrow buttons (small nudge, bigger move, both directions);
   - start a scan, follow it live (frame n of N, latest shot, messages), stop it;
   - when a frame can't be found or won't center, the scan pauses and the app asks the
     user to line it up with the arrows, then **Shoot it** or **Stop**;
   - **test the motor and servo without a camera** (Eliott's addition): one button that
     checks the transport on its own, useful right after building or rewiring.
2. **Settings are remembered** (the "config"): everything in goal 1's first bullet,
   plus the serial port. Written for the user, never edited by hand.
3. **Installers** for Linux, macOS and Windows that do every install step, ask before
   anything needing admin rights, and leave a launcher to open the app.
4. **Docs** lead with the installers; the manual steps stay as a fallback.

## Non-goals

- Flashing the Arduino or tuning the servo angles from the app (stay in the build guide).
- Exposing the detection thresholds or other internals in the UI.
- Remote or multi-user access: one person, on the computer the scanner is plugged into.
- Native binaries (`.exe`, `.dmg`, `.app`). The installers are scripts.
- Replacing or changing the command line's behaviour.

## Anti-goals (failure even if it "works")

- An installer that changes the system without saying so: every `sudo`, admin prompt or
  group change is announced before it happens.
- A scan that can't be stopped from the app, or that leaves the film moving after Stop.
- The app reachable from other machines on the network (it moves hardware and writes
  files, with no login): it listens on `127.0.0.1` only.
- Adding Node.js or another runtime to install: the whole point is fewer prerequisites.
- Claiming macOS or Windows work: both installers ship marked **untested**.

## Constraints

- gphoto2 has no Windows build, so Windows runs everything inside **WSL2**, with
  **usbipd-win** passing the camera and the Arduino through (see
  `docs/installation.md`).
- On the X-T5, live view dies after the first capture; the app uses the existing
  shot-based camera (`Gphoto2ShotCamera`): a "test shot" is a real photo.
- The serial port and the camera can each be held by one program at a time: the app
  holds both for as long as it runs; the CLI and the app can't run together.
- Opening the serial port restarts the Uno (2 s): the app opens it once, at start or
  when the user picks a port, not per action.
- One hardware operation at a time (a scan, a calibration, a test shot or a move).

## Approaches considered

1. **Local web app served by the scanner's own Python code (chosen).** `film-scanner
   app` starts a small web server on `127.0.0.1` and opens the browser on it. Reuses the
   camera, detection and centering code directly; no new runtime; identical on Linux,
   macOS and WSL2 (WSL2 forwards `localhost` to the Windows browser). Downside: a
   browser tab rather than a window of its own.
2. **Native desktop window** (Tk or Qt). Classic app look, but Tk looks dated, Qt adds a
   few hundred MB, and under WSL2 the window relies on WSLg. Rejected.
3. **Node.js web server.** Would call or rewrite the Python code: two languages and two
   runtimes to install, the opposite of the goal. Rejected.

Eliott left the format open (".sh, .exe, .dmg, whatever … can also be a regular web
server"); option 1 is my pick and he didn't object. Installers for macOS and Windows
alongside Linux were his explicit addition.

## Design

### Settings and calibration files

- `~/.config/film-scanner/settings.json` (new): `film` (`35mm` | `120`), `frame`
  (`standard` | `panoramic` | `6x45` | `6x6` | `6x7` | `6x9`), `polarity`, `name`,
  `out_dir`, `frames`, `start`, `port`. Saved whenever a setting changes; defaults on
  first run (35mm, standard, negative, `roll`, `~/Pictures/film-scans`, 36, 1, first
  Arduino-looking port).
- Film + frame map onto the existing format keys: 35mm standard → `35mm`, panoramic →
  `pano`, 120 sizes → `6x45` … `6x9`. Choosing a film limits the frame list to its sizes.
- `~/.config/film-scanner/calibration.json` (existing) gains an optional `format` field
  (e.g. `35mm`, `6x7`), written by `calibrate` in both the CLI and the app; older files
  without it still load. *(My call, after the review.)* The calibration is only valid for
  the format it was made with: 35mm and 120 use different rollers (different steps per
  mm), and each frame size has its own frame width. The app shows the status as
  **Calibrated for 35mm standard, 13 Nov**, and when the selected format differs it shows
  **"Calibrated for 35mm standard: recalibrate for 6×7"** next to the Recalibrate button.
  Start scan then asks for confirmation instead of silently scanning badly. A file
  without `format` shows "Calibrated (format unknown)".
- The CLI keeps its flags; it doesn't read `settings.json`.

### Output folder *(my call, after the review)*

- A text field plus a **Browse** button that opens a simple folder browser inside the
  page (go into a folder, go up, create a new folder), served by the backend, since a web
  page can't open the system's folder picker and hand back a path.
- An **Open folder** button opens the scans folder in the system file manager
  (`xdg-open`, `open`, or `explorer.exe` with a translated path under WSL2).
- Default: `~/Pictures/film-scans` on Linux and macOS. Under WSL2 the default is the
  **Windows** Pictures folder (`Pictures\Film scans`, reached as
  `/mnt/c/Users/<user>/Pictures/Film scans`, found with `wslpath`), so Windows users find
  their scans where they expect. A Windows-style path typed into the field
  (`C:\Users\…`) is translated with `wslpath`.

### Backend (Python)

- New subcommand `film-scanner app [--no-browser] [--listen-port N]`, in a new package
  `film_scanner/app/`.
- Framework (my call): **FastAPI + uvicorn**, mature and small; live updates with
  Server-Sent Events. The frontend is static HTML/CSS/JS shipped in the package, no
  build step.
- The calibrate / test-shot / scan logic now in `cli.py` moves into a shared module
  (e.g. `operations.py`) that both the CLI and the app call, so behaviour stays
  identical.
- A single **session** object owns the Arduino and the camera, a lock that allows one
  operation at a time, and the current state (`idle`, `calibrating`, `shooting`,
  `scanning`, `waiting_for_user`, `error`).
- **Scan** runs in a background thread. `scan_strip` gains two optional hooks, unused by
  the CLI: a `should_stop()` check at each frame and in each pause, and a per-frame
  callback (frame number, saved files, the analysed image and detection). Stop takes
  effect at the next frame boundary or immediately during a pause; the current move
  always finishes (the firmware can't be interrupted mid-move).
- **Pause for the user:** the `ask_manual` callback blocks until the browser sends
  "shoot" or "stop". While paused, the arrow buttons are allowed.
- **Arrow buttons:** small = the firmware's nudge (20 steps, ~0.5 mm), big = a fifth of
  the frame pitch. Allowed when idle or paused, refused (button disabled) otherwise.
- **Status:** camera via `gphoto2 --auto-detect`; Arduino via the serial port list
  (`serial.tools.list_ports`), preferring Arduino USB IDs (2341, CH340 clones 1a86).
  A dropdown lets the user pick another port. Re-checked on demand ("Refresh").
- **Images:** the latest analysed shot with gaps and frame center drawn (same drawing as
  `preview`), served as a scaled JPEG; the browser reloads it when an event says it
  changed.
- **Errors** (`CameraError`, `ArduinoError`, serial errors) end the operation, are shown
  as a readable message, and leave the session usable after a Refresh.

### Working without a camera, and the transport test

- The app starts and stays usable with only the Arduino connected (or only the camera).
  Each action declares what it needs: calibrate, test shot and scan need both; the
  arrows and the transport test need only the Arduino. Unavailable buttons are disabled
  with the reason ("Connect the camera").
- **Test motor & servo** sends `+` then `-` (existing firmware commands, no reflash):
  the plate lifts and drops twice, the film moves about 0.5 mm forward then back and ends
  where it started. Each command must answer `OK`; the page then says what should have
  happened ("the plate lifted twice and the film moved slightly forward, then back") and,
  if the user saw nothing move, what to check first: every GND wire, the ULN2003's power
  jumper, the servo on D9 (from `docs/troubleshooting.md`). No answer from the Arduino is
  reported as a connection problem.

### Frontend

One page, layout as sketched in conversation: settings on the left, latest shot on the
right, arrows and action buttons below, progress and messages at the bottom. Buttons
are disabled when their action isn't allowed. Plain English UI. Exact styling is the
builder's.

### Installers

All three live at the repo root and are run from a downloaded zip (no git needed).
*(My call, after the review.)* Each **copies the project to a fixed place** and runs
from there, so the downloaded folder can be deleted afterwards:
`~/.local/share/film-scanner` on Linux and inside WSL2, `~/Library/Application
Support/film-scanner` on macOS. Settings and calibration live in `~/.config/film-scanner`
and are never touched. **Re-running the installer from a newer zip updates**: it
replaces the code and always re-runs `uv sync`; system packages already installed are
skipped.

- **`install.sh` (Linux; tested on Arch only):** detects pacman / apt / dnf, installs
  gphoto2 (announcing the `sudo`), installs uv with its official script if missing,
  runs `uv sync`, adds the user to `uucp` (Arch) or `dialout` (Debian/Ubuntu/Fedora) and
  says a re-login is needed, creates `~/.local/share/applications/film-scanner.desktop`
  that runs `film-scanner app`.
- **`install.command` (macOS; untested, double-clickable):** requires Homebrew (if
  missing, explains and offers to run Homebrew's official installer), `brew install
  gphoto2 uv`, `uv sync`, creates `~/Desktop/Film Scanner.command` that stops
  `PTPCamera` / `ptpcamerad`, then starts the app.
- **`install-windows.bat` (Windows; untested, double-clickable):** relaunches
  `install-windows.ps1` as administrator, which installs WSL2 + Ubuntu if missing (and
  says to reboot and run it again), installs usbipd-win with winget, runs `install.sh`
  inside Ubuntu (which copies the project to its fixed place there), and creates a
  Desktop shortcut "Film Scanner" → `launch-windows.ps1`. The launcher binds and
  attaches the Arduino (USB vendor IDs 2341, 1a86) and any camera from a list of camera
  makers' vendor IDs (Fujifilm 04cb, Canon 04a9, Nikon 04b0, Sony 054c, Panasonic 04da,
  OM System/Olympus 07b4, Ricoh/Pentax 25fb, Leica 1a98; only Fujifilm tested, list easy
  to extend) with `usbipd ... --auto-attach`, starts `film-scanner app --no-browser` in
  WSL2 and opens the browser on it.

### Starting and quitting the app *(my call, after the review)*

- The launchers start the app **without a terminal window**. If it's already running
  (the launcher finds it answering on its port), they just open the page again: a
  second double-click never fights over the serial port.
- The page has a **Quit** button that releases the camera and the Arduino and stops the
  app (during a scan it asks to stop the scan first). Closing the tab alone doesn't stop
  it; the page says so next to the Quit button.
- On Windows, the launcher waits for the app to end, then detaches the USB devices
  (`usbipd detach`), so they're back in Windows.
- The app writes a log to `~/.local/state/film-scanner/app.log` (macOS:
  `~/Library/Logs/film-scanner.log`) for troubleshooting, since there's no terminal.

### Cameras

Any camera gphoto2 can drive (the status uses `gphoto2 --auto-detect`, whatever the
brand); only the Fujifilm X-T5 is tested, and the UI and docs say so.

### Docs

README "Install" section points to the three installers first; `installation.md`
starts with them and keeps the manual steps as "if the installer doesn't work";
`build-guide.md` step 10 shows the app first and the command line as an alternative.

## Testing

- Backend: tested against the existing simulated rig (`tests/rig.py`), through the web
  framework's test client: settings round-trip, format mapping, one-operation-at-a-time,
  a full simulated scan with events, pause → shoot, pause → stop, Stop mid-scan, error
  reporting, the app working with no camera (transport test and arrows allowed, camera
  actions refused), the transport test's `+`/`-` sequence.
- Installers: `shellcheck` on the shell scripts; `install.sh` run for real on Arch
  (idempotent path, everything already installed) and with a dry-run flag showing what
  it would do. macOS and Windows scripts: reviewed, not run.
- Manual: the app on the real scanner and X-T5.

## Left to the builder

Visual styling; exact HTTP routes and event names; how images are encoded; the dry-run
flag's name; wording of messages (plain English, no jargon).

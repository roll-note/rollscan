# Auto-Centering Film Scanner Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Scan a strip of film hands-off: for every frame the laptop looks through the Fujifilm X-T5, nudges the film until the frame is centered, takes the picture, advances, and learns the camera's frame spacing as it goes.

**Architecture:** The Arduino Uno firmware stays a dumb motion controller (existing `M`/`F`/`+`/`-` serial protocol, three jog/frame buttons). A Python package on the laptop drives the X-T5 through the `gphoto2` CLI, finds the frame in the live-view preview by locating the unexposed gaps between frames, converts the pixel offset to motor steps using a one-time calibration, and runs the center → capture → advance loop.

**Tech Stack:** Python 3.14, numpy, Pillow, pyserial, pytest; `gphoto2` CLI (system libgphoto2 from pacman); Arduino Uno + `arduino-cli`, Stepper and Servo libraries.

**Spec:** this document's Requirements section (gathered in conversation on 2026-11-13; there is no separate spec file).

## Requirements

1. Fully automatic per strip: no button press per frame.
2. Each frame is centered before capture by looking at the image ("auto-adapts to the frame"), not by trusting a fixed step count.
3. The advance distance adapts to the camera that shot the film (frame spacing varies between cameras, and 120 roller drive can slip).
4. Camera: Fujifilm X-T5, tethered over USB, pictures downloaded to the laptop.
5. When detection fails, the scan must not silently shoot a wrong frame: fall back to manual alignment with the jog buttons, then continue.
6. Formats from the original project: 35mm standard, 35mm panoramic, 120 6x4.5 / 6x6 / 6x7 / 6x9.
7. Code lives in a git repository (remote to be supplied later).

## Global Constraints

- Serial: `/dev/ttyACM0` default (override `--port`), 9600 baud; opening the port resets the Uno, wait 2.0 s before the first command.
- Firmware protocol is unchanged: `M<steps>\n` → `OK`, `+`/`-` → `OK`; unsolicited `CLICK` lines may appear (FRAME button) and must be ignored by the laptop side.
- Steps per mm: 35mm sprocket `2038 / 47.5`, 120 roller `2038 / 47.1` (from the original `scan.py`). Positive steps = film advances.
- Initial frame pitch (mm): `35mm` 38.0, `pano` 69.0, `6x45` 46.0, `6x6` 62.0, `6x7` 75.0, `6x9` 90.0.
- Camera access only through the `gphoto2` executable (subprocess); no Python gphoto2 binding (PyPI wheels bundle an older libgphoto2 that may predate X-T5 support).
- X-T5 live view sizes available: XGA 1024x768, VGA 640x480, QVGA; use XGA.
- No new firmware commands; the button sketch in `~/Downloads/film_scanner_buttons/` is the firmware.

## Review Focus

1. **Underexposed (thin) negative areas look like frame gaps.** A gap must be uniform along the whole column (low vertical std), not just bright. Test in Task 2: `test_thin_shadow_band_is_not_a_gap`.
2. **Only one gap visible** (frame larger than the view, or strip start/end). Expect a `partial` result using the expected frame width, not a crash or a wild offset. Test in Task 2: `test_single_gap_uses_expected_width`.
3. **Gear backlash in the 28BYJ-48** makes backwards corrections fall short, so centering oscillates. Every correction must finish moving forwards. Test in Task 4: `test_backward_correction_finishes_forward`.
4. **End of strip.** A blank, uniform backlight must stop the scan cleanly, not trigger manual fallback forever. Test in Task 2: `test_blank_backlight_is_empty`; in Task 5: `test_scan_stops_at_empty`.
5. **FRAME pressed mid-scan** emits `CLICK`, and the Uno then advances one frame by itself after 400 ms. The serial reader must skip `CLICK` lines, and the next centering pass must correct the offset without poisoning the learned pitch. Test in Task 3: `test_move_ignores_click_lines`; in Task 5: `test_large_correction_not_recorded_in_pitch`.

---

## File Structure

```
film-scanner/
  pyproject.toml                       package metadata, deps, `film-scanner` entry point
  README.md                            wiring, X-T5 setup, usage
  firmware/film_scanner/film_scanner.ino   button sketch (copied verbatim)
  src/film_scanner/
    __init__.py
    formats.py      format table, mm→steps
    detect.py       pure image analysis: find the frame, measure shifts
    arduino.py      serial protocol, position tracking, backlash-safe moves
    camera.py       gphoto2 CLI wrapper
    centering.py    center loop + adaptive pitch tracker
    cli.py          `scan`, `calibrate`, `preview` subcommands
  tests/
    synth.py        synthetic film-strip image generator for tests
    test_formats.py test_detect.py test_arduino.py test_centering.py test_cli.py
```

---

### Task 0: Hardware check (X-T5 + gphoto2) — manual, blocks Tasks 6–7 only

Tasks 1–5 are hardware-free and proceed regardless.

- [ ] **Step 1:** `sudo pacman -S gphoto2` (user runs it).
- [ ] **Step 2:** On the X-T5 set *Connection Setting → PC Connection Mode → USB TETHER SHOOTING AUTO* (exact menu wording to be confirmed on the camera), manual focus, manual exposure. Connect USB-C.
- [ ] **Step 3:** `gphoto2 --auto-detect` → Expected: a line containing `X-T5`.
- [ ] **Step 4:** `gphoto2 --set-config liveviewsize=0` then `gphoto2 --get-config liveviewsize` → record which index is XGA; `gphoto2 --capture-preview --filename /tmp/p.jpg --force-overwrite` → Expected: a JPEG; record its pixel size and time taken.
- [ ] **Step 5:** `gphoto2 --capture-image-and-download --filename "t.%C" --force-overwrite` → Expected: file(s) saved; record time taken and extensions (RAW+JPEG gives two).
- [ ] **Step 6:** Record findings at the bottom of this plan under "Hardware notes". If `--capture-preview` fails, switch `Camera.preview()` (Task 6) to capture a small JPEG (`imagesize`/`imagequality` config) instead of live view.

---

### Task 1: Project scaffold + formats

**Files:**
- Create: `pyproject.toml`, `src/film_scanner/__init__.py`, `src/film_scanner/formats.py`, `tests/test_formats.py`, `.gitignore`, `firmware/film_scanner/film_scanner.ino` (copy of `~/Downloads/film_scanner_buttons/film_scanner_buttons.ino`)

**Interfaces:**
- Produces: `FORMATS: dict[str, Format]`; `@dataclass(frozen=True) class Format: name: str; pitch_mm: float; steps_per_mm: float` with property `pitch_steps -> int` (rounded).

- [ ] **Step 1: Write the failing test** — `test_35mm_pitch_is_1630`: `FORMATS["35mm"].pitch_steps == 1630`; `test_6x6_uses_roller`: `FORMATS["6x6"].steps_per_mm == 2038 / 47.1`; `test_all_formats_present`: keys == `{"35mm","pano","6x45","6x6","6x7","6x9"}`.
- [ ] **Step 2:** `uv run pytest tests/test_formats.py -v` → FAIL (module missing).
- [ ] **Step 3:** Implement `formats.py` with the Global Constraints values. `pyproject.toml`: hatchling, `requires-python >=3.12`, deps `numpy`, `pillow`, `pyserial`; dev group `pytest`; script `film-scanner = "film_scanner.cli:main"`.
- [ ] **Step 4:** Run → PASS.
- [ ] **Step 5:** `git init`, commit `feat: scaffold package and film formats`.

---

### Task 2: Frame detection

**Files:** Create `src/film_scanner/detect.py`, `tests/synth.py`, `tests/test_detect.py`

**Interfaces:**
- Produces:
  - `@dataclass class Detection: status: Literal["ok","partial","none","empty"]; offset_px: float | None; frame_width_px: float | None; gaps: list[tuple[int,int]]`
    `offset_px` = frame center − image center along the film axis (image x). Positive = frame sits right of center.
  - `load_gray(path: str | Path) -> np.ndarray` (float32, 0–1, 2-D)
  - `detect_frame(img: np.ndarray, polarity: Literal["negative","positive"] = "negative", expected_width_px: float | None = None) -> Detection`
  - `measure_shift(a: np.ndarray, b: np.ndarray) -> float` — pixels the content moved along x from `a` to `b` (positive = moved right).
- `tests/synth.py`: `strip(width=1024, height=768, gaps=[(x0,x1),...], polarity="negative", noise=0.02, seed=0) -> np.ndarray` — frames filled with textured mid-grey content (random blobs), gaps at base level (0.9 for negative, 0.05 for positive), each frame band covering rows 15%–85% (sprocket margins above/below at base level).

**Algorithm (the part the tests don't pin):**
1. Work on the central 50% of rows (avoids sprocket holes / film edges).
2. Per column: `mean` and vertical `std`. For `positive`, use `1 - img`.
3. Base level `b` = 95th percentile of column means. Gap column: `mean > b - 0.08` **and** `std < 0.04`.
4. Gaps = runs of gap columns at least `max(4, 0.01 * width)` wide; merge runs closer than 3 px.
5. `empty`: ≥ 90% of columns are gap columns. `ok`: two gaps with a frame between them whose width ≥ 30% of image width → offset from the midpoint between the inner edges. `partial`: exactly one usable gap edge and `expected_width_px` given → frame assumed to extend `expected_width_px` from that edge, away from the gap. Otherwise `none`.
6. `measure_shift`: column-mean profiles of both images, subtract their means, full cross-correlation (`np.correlate(..., "full")`), argmax, parabolic sub-pixel refinement.

- [ ] **Step 1: Write failing tests:**
  - `test_centered_frame`: gaps `[(0,80),(944,1024)]` → `status == "ok"`, `abs(offset_px) < 2`, `abs(frame_width_px - 864) < 4`.
  - `test_frame_shifted_right`: gaps `[(40,120),(984,1024)]` → frame 120..984, center 552 → `offset_px ≈ +40` (±2).
  - `test_positive_polarity`: same as centered with `polarity="positive"` in synth and detect → `ok`, `|offset| < 2`.
  - `test_thin_shadow_band_is_not_a_gap`: centered strip plus a 60-px-wide band at x=500 that is bright (0.88) but only over rows 30%–60% → still `ok`, `|offset| < 2`.
  - `test_single_gap_uses_expected_width`: gaps `[(0,100)]` only, `expected_width_px=864` → `partial`, `offset_px ≈ (100+864/2) - 512 = 20` (±3).
  - `test_single_gap_without_expected_width_is_none`: same, no expected width → `none`.
  - `test_blank_backlight_is_empty`: uniform 0.9 + noise → `empty`.
  - `test_measure_shift`: `a = strip(...)`, `b = np.roll(a, 37, axis=1)` → `measure_shift(a,b) ≈ 37` (±0.5); and `-23` for a roll of -23.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement per the algorithm above.
- [ ] **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat: detect frame position from inter-frame gaps`.

---

### Task 3: Arduino link

**Files:** Create `src/film_scanner/arduino.py`, `tests/test_arduino.py`

**Interfaces:**
- Consumes: nothing.
- Produces: `class Arduino`:
  - `__init__(self, port: str = "/dev/ttyACM0", serial_factory=serial.Serial, boot_wait: float = 2.0)` — opens at 9600, `timeout=30`, sleeps `boot_wait`.
  - `move(self, steps: int) -> None` — sends `M{steps}\n`, reads lines until one equals `OK` (skips `CLICK` and blanks); raises `ArduinoError` on timeout (empty read). `steps == 0` sends nothing.
  - `position: int` — running sum of all steps moved.
  - `move_settled(self, steps: int, backlash: int) -> None` — if `steps < 0`: `move(steps - backlash)` then `move(backlash)`; else `move(steps)`. Net effect on `position` = `steps`.
  - `close(self) -> None`.
  - `class ArduinoError(RuntimeError)`.

- [ ] **Step 1: Failing tests** with a `FakeSerial` (records writes, returns queued lines from `readline()`; empty bytes when queue exhausted):
  - `test_move_sends_command_and_waits_ok`: queue `[b"OK\r\n"]`, `move(1630)` → written `b"M1630\n"`, `position == 1630`.
  - `test_move_ignores_click_lines`: queue `[b"CLICK\r\n", b"OK\r\n"]` → returns normally.
  - `test_move_timeout_raises`: empty queue → `ArduinoError`.
  - `test_backward_correction_finishes_forward`: `move_settled(-25, backlash=30)` → writes `[b"M-55\n", b"M30\n"]`, `position == -25`.
  - `test_forward_correction_single_move`: `move_settled(12, 30)` → `[b"M12\n"]`.
  - `test_zero_move_sends_nothing`.
- [ ] **Step 2–4:** fail → implement (`boot_wait=0` in tests) → pass.
- [ ] **Step 5:** Commit `feat: serial link to the Arduino with backlash-safe moves`.

---

### Task 4: Centering loop + adaptive pitch

**Files:** Create `src/film_scanner/centering.py`, `tests/test_centering.py`

**Interfaces:**
- Consumes: `detect_frame`, `Detection` (Task 2); `Arduino.move_settled`, `Arduino.position` (Task 3); a camera object with `preview() -> np.ndarray` (Task 6 implements; tests use a fake).
- Produces:
  - `@dataclass class Calibration: px_per_step: float; frame_width_px: float | None = None` with `save(path)` / `@classmethod load(path)` (JSON).
  - `@dataclass class CenterResult: status: Literal["centered","uncertain","empty","failed"]; detection: Detection; corrections: int`
  - `center_frame(camera, arduino, cal: Calibration, polarity: str, tolerance_px: float = 4.0, max_iter: int = 4, backlash: int = 30) -> CenterResult`
    Loop: preview → detect (passing `cal.frame_width_px`) → `empty` → return `empty`; `none` → return `failed`; `|offset| <= tolerance` → `centered` (or `uncertain` if detection was `partial`); else `arduino.move_settled(round(-offset / cal.px_per_step), backlash)`. After `max_iter` corrections without converging → `uncertain`.
  - `class PitchTracker`: `__init__(initial_steps: int, window: int = 5, max_dev: float = 0.25)`; `record(steps: int) -> None` (ignored if outside `initial ± max_dev`); `next_steps -> int` (median of the last `window` records, else `initial`).

- [ ] **Step 1: Failing tests** with `FakeRig` = fake camera + fake arduino sharing a simulated film position: `preview()` returns `synth.strip` whose gaps are shifted by `position * px_per_step` (px_per_step = 0.5) plus a hidden per-frame offset; fake arduino's `move_settled` updates position (and simulates 6 steps of backlash lost on direction change, so the backlash rule is actually exercised).
  - `test_centers_offset_frame`: start offset +60 px → `centered`, final `|offset| <= 4`, `corrections <= 3`.
  - `test_backlash_rig_still_converges`: start offset −60 px (needs backward move) → `centered`.
  - `test_empty_preview`: blank strip → `empty`, `corrections == 0`.
  - `test_failed_detection`: preview with no gaps (all content) → `failed`.
  - `test_pitch_tracker_median`: initial 1630, record 1640, 1650, 1645 → `next_steps == 1645`.
  - `test_pitch_tracker_rejects_outlier`: record 3260 → `next_steps == 1630`.
  - `test_calibration_roundtrip(tmp_path)`.
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5:** Commit `feat: center frames from preview and learn frame pitch`.

---

### Task 5: Scan orchestration

**Files:** Modify `src/film_scanner/centering.py` (add `scan_strip`), extend `tests/test_centering.py`

**Interfaces:**
- Consumes: Tasks 2–4; camera `capture(stem: Path) -> list[Path]` (Task 6).
- Produces: `scan_strip(camera, arduino, cal, fmt: Format, frames: int, out_dir: Path, name: str, polarity: str, ask_manual: Callable[[int], bool], log: Callable[[str], None] = print) -> list[Path]`
  For frame `i` in `1..frames`: if `i > 1`: `arduino.move_settled(tracker.next_steps, backlash)`. `center_frame`. On `empty` → log "end of strip", stop. On `failed` → `ask_manual(i)` (user jogs with buttons, returns `False` to abort) then capture. Capture to `out_dir / f"{name}_{i:02d}"`. If this and the previous frame were both `centered`, `tracker.record(position_now - position_at_previous_capture)`. Return all saved paths.

- [ ] **Step 1: Failing tests** (FakeRig with a strip whose true pitch is 1660 steps, initial 1630):
  - `test_scan_captures_all_frames`: 5 frames → 5 captures, each preview at capture time `|offset| <= 4`.
  - `test_pitch_adapts`: after 5 frames `tracker.next_steps` within 1660 ± 4 (expose tracker via return or by asserting the 5th advance in fake arduino's move log).
  - `test_scan_stops_at_empty`: strip with only 3 frames, ask for 6 → 3 captures, `ask_manual` never called.
  - `test_failed_detection_asks_user`: frame 2 undetectable → `ask_manual(2)` called once, still 3 captures for 3 frames; `ask_manual` returning `False` → stops.
  - `test_large_correction_not_recorded_in_pitch`: inject a +1630 step jump (simulated FRAME press) before frame 3 → capture still centered, `next_steps` stays within 1660 ± 4.
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5:** Commit `feat: hands-off strip scanning with manual fallback`.

---

### Task 6: gphoto2 camera wrapper (needs Task 0 findings)

**Files:** Create `src/film_scanner/camera.py`, `tests/test_camera.py`

**Interfaces:**
- Produces: `class Gphoto2Camera`: `__init__(self, runner=subprocess.run, tmp_dir: Path | None = None)`; `setup(self) -> None` (sets `liveviewsize` to the XGA index recorded in Task 0); `preview(self) -> np.ndarray` (runs `gphoto2 --capture-preview --filename <tmp>/preview.jpg --force-overwrite`, returns `load_gray`); `capture(self, stem: Path) -> list[Path]` (runs `gphoto2 --capture-image-and-download --filename "<stem>.%C" --force-overwrite`, returns files matching `stem.*`); `class CameraError(RuntimeError)` on non-zero exit, message includes gphoto2 stderr.

- [ ] **Step 1: Failing tests** with a fake `runner` that records argv and writes a synth JPEG to the requested filename: `test_preview_command_and_image`, `test_capture_returns_written_files`, `test_gphoto2_failure_raises_with_stderr`.
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5: Hardware smoke:** with X-T5 connected, `uv run python -c "from film_scanner.camera import Gphoto2Camera as C; c=C(); c.setup(); print(c.preview().shape)"` → Expected: `(768, 1024)`.
- [ ] **Step 6:** Commit `feat: drive the X-T5 through gphoto2`.

---

### Task 7: CLI, calibration, README

**Files:** Create `src/film_scanner/cli.py`, `tests/test_cli.py`, `README.md`

**Interfaces:**
- Consumes: everything above.
- Produces `main(argv: list[str] | None = None) -> int` with subcommands:
  - `calibrate [--steps 200] [--port]` → preview, `move_settled(+steps)`, preview, `px_per_step = measure_shift(a, b) / steps`; detect frame width on first preview; save `Calibration` to `~/.config/film-scanner/calibration.json`; print values. Refuses (exit 1) if `|shift| < 10 px`.
  - `preview [--out preview.png]` → saves the preview with detected gaps and frame center drawn (Pillow), prints the `Detection`. For tuning.
  - `scan FORMAT FRAMES [--name roll] [--out .] [--polarity negative|positive] [--port] [--backlash 30]` → loads calibration (exit 1 with "run film-scanner calibrate first" if missing), runs `scan_strip`; `ask_manual` prints "Frame N not found: line it up with the buttons, then Enter (q to stop)".
- [ ] **Step 1: Failing tests:** `test_scan_without_calibration_exits_1`, `test_unknown_format_rejected` (argparse choices), `test_calibrate_refuses_tiny_shift` (fakes injected via a `make_rig` hook).
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5:** README: wiring table (stepper D4–D7, servo D9, buttons D10/D11/D12 to GND), X-T5 settings from Task 0, framing advice ("frame so a little of the neighbouring gaps is visible on both sides"), the three commands.
- [ ] **Step 6: End-to-end on hardware:** `film-scanner calibrate`, then `film-scanner scan 35mm 6 --name test` on a real strip. Expected: 6 frames saved, each centered within the gap tolerance on visual check.
- [ ] **Step 7:** Commit `feat: command line, calibration and README`; add remote and push once the user supplies the repo URL.

---

## Hardware notes

(filled in during Task 0)

- 2026-11-13, X-T5 on gphoto2 2.5.32: detected as `Fuji Fujifilm X-T5`. `liveviewsize` choices XGA/VGA/QVGA, current XGA; **setting it is refused (0xa002)** even to the current value, so `setup()` only reads it. Preview = 1024x768 JPEG with black letterbox bars (~44 px top/bottom), 0.3–0.6 s each. `--capture-preview` saves as `thumb_<name>`. Capture RAW+JPEG (~82 MB .raf + ~16 MB .jpg, lowercase extensions) in 3.8–6.3 s; without `--keep` gphoto2 fails to delete from the card, so captures use `--keep`.
- **Open issue:** after any capture, `--capture-preview` fails (PriorityMode set refused, 0xa002; next process sees "PTP Session Already Opened") until the camera is unplugged. Same inside one `gphoto2 --shell` session, so it is not the per-command sessions. Next: test half-press of the shutter, IMAGE DISP = OFF, tether mode FIXED vs AUTO.
- Tried after that: shutter half-press (no effect), `gphoto2 --reset` (no effect). **USB WEBCAM mode** works as a UVC device (`FUJIFILM X-T5`, MJPEG 1920x1080 / 3840x2160 up to 59.94 fps; opening takes 2–4 s; one ffmpeg grab hung on a missing frame, so reads need a hard timeout), but the camera **can't take stills in webcam mode**.
- **Decision (2026-11-13, user chose option 2):** center from real shots (`Gphoto2ShotCamera`): `preview()` = take a shot and analyse its JPEG scaled to 1024 px; `capture()` keeps the last shot; unkept shots deleted. After manual alignment a fresh shot is taken. Future upgrade path: an HDMI capture dongle as a live-view source behind the same `preview()` interface.
- Shot camera verified on the X-T5 (2026-11-13): 6 consecutive shots via Gphoto2ShotCamera, no lock-up; 6.4–7.0 s per shot (RAW uncompressed ~82 MB + JPEG ~17 MB); keep = instant rename; analysis image 1024x683; temp folder empty after close().
- 2026-11-14: **capturing with `--keep` stops the camera after 12 shots.** In tether mode the X-T5 holds shots in its own RAM (`/store_10000001`, "Fixed RAM, read-only with delete") until the host deletes them; with 24 objects (12 RAW+JPEG pairs) there, `InitiateCapture` is refused (0xa002) and gphoto2 prints "Could not capture image" but **exits 0**. Deleting objects frees it at once, no replug needed. Without `--keep`, gphoto2 now downloads both files and deletes them cleanly (rc 0); the camera sometimes drops an older leftover RAF instead of the new one, but the count stays flat. So captures no longer use `--keep`, and a download followed by a failed delete is not an error.

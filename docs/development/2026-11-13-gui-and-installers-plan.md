# Scanner App and Installers Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A browser-based app (`film-scanner app`) that lets a non-technical user set up, test, calibrate and scan with buttons, plus double-clickable installers for Linux, macOS and Windows (WSL2).

**Architecture:** A FastAPI server, started by the existing package and bound to `127.0.0.1`, owns one `Session` (the Arduino, the camera, a one-operation-at-a-time lock, an event log). Long operations run in a background thread and publish events that the static page follows with Server-Sent Events. Calibrate / test shot / transport test logic moves into `operations.py`, shared with the CLI. Installers are shell / PowerShell scripts that copy the project to a fixed place, run `uv sync` and create a launcher.

**Tech Stack:** Python 3.12+, FastAPI, uvicorn, httpx (tests only), pyserial, existing numpy / Pillow code; vanilla HTML/CSS/JS (no build step); bash, PowerShell.

**Spec:** `docs/development/2026-11-13-gui-and-installers-design.md`

## Global Constraints

- Server listens on `127.0.0.1` only; default port **8765** (`--listen-port` to change).
- No Node.js or other new runtime; frontend is static files shipped in the package.
- Settings: `~/.config/film-scanner/settings.json`; calibration: `~/.config/film-scanner/calibration.json` (optional new `format` field, old files still load).
- Install locations: `~/.local/share/film-scanner` (Linux and inside WSL2), `~/Library/Application Support/film-scanner` (macOS). Re-running an installer updates and always runs `uv sync`.
- Logs: `~/.local/state/film-scanner/app.log` (Linux/WSL2), `~/Library/Logs/film-scanner.log` (macOS).
- macOS and Windows installers and docs say **untested**; Linux is tested on Arch.
- Every `sudo`, admin prompt or group change in an installer is announced before it runs.
- The CLI's behaviour and flags stay as they are (additions only: `calibrate --format`, the `app` subcommand).
- UI text in plain English; disabled buttons say why.
- Film / frame → format key: 35mm `standard`→`35mm`, `panoramic`→`pano`; 120 `6x45`,`6x6`,`6x7`,`6x9`→ same key.

## Review Focus

1. **Arduino unplugged or not answering mid-operation** → the operation ends, state `error` with a readable message, and Refresh reconnects. Test: Task 5 `test_arduino_error_sets_error_state_and_refresh_recovers`.
2. **Two tabs (or a double click) starting operations at once** → the second is refused with a reason, nothing runs twice. Test: Task 6 `test_second_operation_while_busy_is_refused`.
3. **A corrupt or hand-edited settings file** → defaults, no crash. Test: Task 1 `test_corrupt_settings_fall_back_to_defaults`.
4. **Scan into a folder that already holds this roll's files** → refused before anything moves, same rule as the CLI. Test: Task 5 `test_scan_refuses_existing_files`.
5. **Quit while a scan runs** → refused until the scan is stopped. Test: Task 6 `test_quit_during_scan_is_refused`.

---

## File Structure

```
src/film_scanner/
  settings.py        Settings dataclass, load/save, film/frame → format key, default folder
  operations.py      calibrate(), test_shot(), annotate(), transport_test(), existing_files()
  centering.py       (modify) Calibration.format, CenterResult.image, scan_strip hooks
  cli.py             (modify) use operations; calibrate --format; `app` subcommand
  app/
    __init__.py
    devices.py       serial port listing (Arduino first), camera detection via gphoto2
    folders.py       folder listing/creation, Windows-path translation, open in file manager
    session.py       Session: hardware, state machine, lock, events, scan thread, pause
    server.py        FastAPI routes + SSE, run(), single-instance ping
    static/index.html, app.js, style.css
install.sh  install.command  install-windows.bat  install-windows.ps1  launch-windows.ps1
tests/
  test_settings.py test_operations.py test_devices.py test_folders.py
  test_session.py test_server.py   (+ additions to test_centering.py, test_cli.py)
```

---

### Task 1: Settings

**Files:** Create `src/film_scanner/settings.py`, `tests/test_settings.py`

**Interfaces:**
- Produces:
  - `FILMS: dict[str, list[str]] = {"35mm": ["standard", "panoramic"], "120": ["6x45", "6x6", "6x7", "6x9"]}`
  - `format_key(film: str, frame: str) -> str` (raises `ValueError` for a frame not in `FILMS[film]`)
  - `@dataclass class Settings: film="35mm"; frame="standard"; polarity="negative"; name="roll"; out_dir: str; frames=36; start=1; port: str | None = None`
  - `default_out_dir(is_wsl: bool | None = None, windows_pictures: Callable[[], Path | None] = ...) -> Path` — `~/Pictures/film-scans`, or under WSL2 `<Windows Pictures>/Film scans`
  - `is_wsl() -> bool` (reads `/proc/version` for "microsoft")
  - `class SettingsStore: __init__(path: Path = DEFAULT_SETTINGS); load() -> Settings; save(s: Settings) -> None; update(**changes) -> Settings` (validates, saves)
  - `DEFAULT_SETTINGS = Path.home() / ".config" / "film-scanner" / "settings.json"`

- [ ] **Step 1: Failing tests:** `test_format_key_maps_frames` (`("35mm","panoramic")→"pano"`, `("120","6x7")→"6x7"`), `test_frame_must_match_film` (`format_key("35mm","6x7")` raises), `test_defaults_on_first_run(tmp_path)`, `test_update_saves_and_reloads(tmp_path)`, `test_update_rejects_unknown_frame(tmp_path)`, `test_changing_film_resets_frame_to_first_size(tmp_path)` (35mm/panoramic → film 120 gives frame `6x45`), `test_corrupt_settings_fall_back_to_defaults(tmp_path)` (file content `{not json`, and a valid JSON with an unknown key and `frames: "x"`), `test_default_out_dir_under_wsl(tmp_path)` (injected Windows Pictures path → `<it>/Film scans`).
- [ ] **Step 2:** `uv run pytest tests/test_settings.py -q` → FAIL (module missing).
- [ ] **Step 3:** Implement. Unknown keys ignored; invalid values replaced by defaults; WSL Windows Pictures found with `wslpath "$(cmd.exe /c echo %USERPROFILE%)"` + `/Pictures`, any failure → `None` → Linux default.
- [ ] **Step 4:** Run → PASS; full suite green.
- [ ] **Step 5:** Commit `feat(app): settings file and film/frame formats`.

---

### Task 2: Shared operations + calibration format

**Files:** Create `src/film_scanner/operations.py`, `tests/test_operations.py`; Modify `src/film_scanner/centering.py` (Calibration), `src/film_scanner/cli.py`, `tests/test_cli.py`

**Interfaces:**
- Produces:
  - `Calibration.format: str | None = None` (load ignores unknown keys, tolerates missing `format`)
  - `class CalibrationError(RuntimeError)`
  - `calibrate(camera, arduino, polarity: str, fmt_key: str | None, steps: int = 200, backlash: int = 30) -> Calibration` (raises `CalibrationError` if `|shift| < 10`; same measurement as today's `_calibrate`)
  - `test_shot(camera, polarity: str, cal: Calibration | None) -> tuple[np.ndarray, Detection]`
  - `annotate(img: np.ndarray, d: Detection) -> PIL.Image.Image` (today's preview drawing)
  - `transport_test(arduino, nudge: int = 20) -> None` → `arduino.move(nudge)` then `arduino.move(-nudge)` (same as the firmware's `+`/`-`)
  - `existing_files(out: Path, name: str, start: int, frames: int) -> list[Path]` (moved from cli `_existing`)
- CLI: `calibrate [--format KEY]` stores it; `preview` and `scan` unchanged in behaviour.

- [ ] **Step 1: Failing tests:** `test_calibrate_records_format` (Rig px 0.5, `fmt_key="6x7"` → `.format == "6x7"`, `px_per_step ≈ 0.5`), `test_calibrate_refuses_tiny_shift` (Rig px 0 → `CalibrationError`), `test_old_calibration_without_format_loads(tmp_path)`, `test_transport_test_moves_forward_then_back` (fake arduino records `[20, -20]`, position back to 0), `test_annotate_returns_rgb_image_of_same_size`, `test_cli_calibrate_format_flag(tmp_path)` (`main(["calibrate","--format","6x6"])` → saved format `6x6`).
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement; rewrite `cli._calibrate`, `_preview`, `_existing` to call `operations`.
- [ ] **Step 4:** `uv run pytest -q` → all pass (existing CLI tests unchanged).
- [ ] **Step 5:** Commit `refactor: share calibrate/test shot/transport test between CLI and app`.

---

### Task 3: Scan hooks for the app

**Files:** Modify `src/film_scanner/centering.py`; Test `tests/test_centering.py`

**Interfaces:**
- Produces:
  - `CenterResult.image: np.ndarray | None = None` (the last analysed preview)
  - `scan_strip(..., should_stop: Callable[[], bool] | None = None, on_frame: Callable[[int, list[Path], CenterResult], None] | None = None)` — `should_stop()` checked at the top of each frame and right after `ask_manual` returns; returning True ends the scan (logged "stopped"). `on_frame(n, files, result)` after each kept frame.

- [ ] **Step 1: Failing tests:** `test_should_stop_ends_scan_between_frames` (stop after 2nd capture → 2 captures), `test_on_frame_reports_each_kept_frame` (3 calls, numbers `[1,2,3]`, `result.image is not None`), `test_center_result_carries_image`.
- [ ] **Step 2–4:** fail → implement → pass (full suite).
- [ ] **Step 5:** Commit `feat: scan_strip stop and per-frame hooks`.

---

### Task 4: Devices and folders

**Files:** Create `src/film_scanner/app/__init__.py`, `app/devices.py`, `app/folders.py`, `tests/test_devices.py`, `tests/test_folders.py`

**Interfaces:**
- Produces (`devices.py`):
  - `@dataclass class Port: device: str; description: str; is_arduino: bool`
  - `list_ports(lister=serial.tools.list_ports.comports) -> list[Port]` — Arduino-like first (VID 0x2341, 0x1A86, or `ttyACM`/`usbmodem` in the name)
  - `detect_camera(runner=subprocess.run) -> str | None` — model name from `gphoto2 --auto-detect` (first data line after the dashes), `None` if none or gphoto2 missing
- Produces (`folders.py`):
  - `list_folders(path: Path) -> dict` → `{"path", "parent", "folders": [names, sorted, hidden excluded]}`
  - `create_folder(parent: Path, name: str) -> Path` (rejects `/`, `..`, empty)
  - `to_local_path(text: str, wsl: bool, runner=subprocess.run) -> Path` — `~` expanded; under WSL2 a `C:\…` path goes through `wslpath -u`
  - `open_folder(path: Path, platform: str, wsl: bool, runner=subprocess.Popen) -> None` — `xdg-open` / `open` / `explorer.exe <wslpath -w>`

- [ ] **Step 1: Failing tests:** `test_arduino_ports_listed_first` (fake comports: a `/dev/ttyS0` and a VID 0x2341 device), `test_detect_camera_parses_model` (stdout of the real X-T5 `--auto-detect` output from the plan's hardware notes → `"Fuji Fujifilm X-T5"`), `test_detect_camera_none_when_gphoto2_missing` (runner raises `FileNotFoundError`), `test_list_folders_hides_dotfiles(tmp_path)`, `test_create_folder_rejects_traversal(tmp_path)`, `test_windows_path_translated_under_wsl` (fake runner returns `/mnt/c/Users/e/Pictures`), `test_open_folder_command_per_platform` (linux→`xdg-open`, darwin→`open`, wsl→`explorer.exe`).
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5:** Commit `feat(app): device detection and folder helpers`.

---

### Task 5: Session

**Files:** Create `src/film_scanner/app/session.py`, `tests/test_session.py`

**Interfaces:**
- Consumes: Tasks 1–4; `scan_strip`, `Gphoto2ShotCamera`, `Arduino`, `ArduinoError`, `CameraError`.
- Produces:
  - `class Busy(Exception)`, `class NotAvailable(Exception)` (message = the reason shown to the user)
  - `class Session:`
    - `__init__(store: SettingsStore, cal_path: Path, make_camera: Callable[[], object], make_arduino: Callable[[str], object], list_ports=..., detect_camera=...)`
    - `state: Literal["idle","calibrating","shooting","testing","moving","scanning","waiting_for_user","error"]`
    - `refresh() -> None` (re-detect camera, (re)connect Arduino on `settings.port` or the first Arduino-like port; clears `error`)
    - `set_port(port: str) -> None`
    - `snapshot() -> dict` (state, message, camera model or None, arduino port or None, ports, settings, calibration `{format, date, matches_selection}` or None, progress `{n, of}`, image_version, waiting reason)
    - `start(op: Literal["calibrate","test_shot","transport_test","scan"]) -> None` — raises `Busy` unless `idle`, `NotAvailable` if a needed device is missing (calibrate/test_shot/scan need camera + Arduino; transport_test needs Arduino); scan also raises `NotAvailable` for no calibration or `existing_files(...)` non-empty. Runs in a daemon thread.
    - `move(size: Literal["small","big"], direction: Literal[1,-1]) -> None` — small = 20 steps, big = format pitch // 5; allowed when `idle` or `waiting_for_user`
    - `shoot() -> None` / `stop() -> None` (resolve a pause; `stop` also sets the scan's `should_stop`)
    - `quit_allowed() -> bool` (False while scanning or paused) ; `close() -> None` (releases devices)
    - `events_after(last_id: int, timeout: float) -> list[dict]` — each event `{"id", "type": "state"|"log"|"frame"|"image", ...}`; blocks up to `timeout` for new ones
    - `latest_jpeg() -> bytes | None`
- Errors from any operation → `state="error"`, `message` = the exception text, devices dropped so `refresh()` reconnects.

- [ ] **Step 1: Failing tests** (Session built on `tests/rig.py` fakes; a `wait_for_state(session, "idle")` helper with timeout):
  `test_starts_without_camera_and_allows_transport_test`, `test_camera_actions_need_camera` (`start("test_shot")` → `NotAvailable("Connect the camera")`), `test_transport_test_sends_nudge_and_back`, `test_scan_runs_and_emits_frame_events` (3 frames, frame events 1..3, back to idle), `test_scan_pause_then_shoot` (undetectable frame → `waiting_for_user`, `move` allowed, `shoot()` → continues), `test_scan_pause_then_stop`, `test_stop_mid_scan`, `test_scan_needs_calibration`, `test_scan_refuses_existing_files`, `test_calibration_mismatch_reported` (cal format `35mm`, settings 120/6x7 → `matches_selection False`), `test_arduino_error_sets_error_state_and_refresh_recovers`.
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5:** Commit `feat(app): session owning the scanner hardware`.

---

### Task 6: HTTP server

**Files:** Create `src/film_scanner/app/server.py`, `tests/test_server.py`; Modify `pyproject.toml` (deps `fastapi`, `uvicorn`; dev `httpx`), `src/film_scanner/cli.py` (`app` subcommand)

**Interfaces:**
- Consumes: `Session` (Task 5), `folders`, `operations.annotate`.
- Produces:
  - `create_app(session: Session, on_quit: Callable[[], None]) -> FastAPI` with routes:
    `GET /api/ping` → `{"app": "film-scanner"}`; `GET /api/state`; `PUT /api/settings`; `POST /api/refresh`; `POST /api/port`; `POST /api/{calibrate|test-shot|transport-test}`; `POST /api/move` `{size, direction}`; `POST /api/scan/{start|stop|shoot}`; `GET /api/image.jpg`; `GET /api/events` (SSE, honours `Last-Event-ID`); `GET /api/folders?path=`; `POST /api/folders`; `POST /api/open-folder`; `POST /api/quit`; `/` and static files.
    `Busy` / `NotAvailable` → HTTP 409 `{"error": reason}`; bad input → 400.
  - `is_running(port: int) -> bool` (GET `/api/ping`, 0.5 s timeout)
  - `run(port: int, open_browser: bool, log_path: Path) -> int` — if `is_running(port)`: open the browser, return 0; else start uvicorn on `127.0.0.1`, open the browser once up.
  - CLI: `film-scanner app [--no-browser] [--listen-port 8765]`.

- [ ] **Step 1: Failing tests** (`fastapi.testclient.TestClient`, Session on rig fakes): `test_ping`, `test_state_snapshot`, `test_settings_put_validates` (bad frame → 400), `test_second_operation_while_busy_is_refused` (409), `test_transport_test_without_camera` (200), `test_test_shot_without_camera_is_409_with_reason`, `test_events_stream_after_scan`, `test_quit_during_scan_is_refused` (409), `test_server_binds_localhost_only` (`run` passes `host="127.0.0.1"` to uvicorn; patched), `test_second_launch_opens_browser_instead_of_starting` (patched `is_running` True → no uvicorn).
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5:** Commit `feat(app): HTTP API and app subcommand`.

---

### Task 7: The page

**Files:** Create `src/film_scanner/app/static/index.html`, `app.js`, `style.css`

**Interfaces:**
- Consumes: Task 6's routes and event types.
- Layout (from the design): status bar (camera, scanner + port dropdown, Refresh); left column settings (film, frame filtered by film, negative/slide, roll name, folder field + Browse + Open folder, frames, start); right column latest shot; below: arrows `◀◀ ◀ ▶ ▶▶`, calibration line ("Calibrated for 35mm standard, 13 Nov" / mismatch warning) + Recalibrate, Test shot, Test motor & servo, Start scan, Stop; bottom progress bar + messages; a pause banner with **Shoot it** / **Stop**; Quit with "closing the tab doesn't stop the app". Disabled buttons show the reason as a tooltip and inline text. The camera line notes "tested with Fujifilm X-T5".
- The transport-test result text (design § transport test) lists what should have moved and what to check if nothing did.
- When the calibration doesn't match the selected format, Start scan first asks "Calibrated for X, you picked Y: scan anyway?" (Recalibrate is the suggested button).

- [ ] **Step 1:** Write the three files (no frameworks, no external fonts or CDNs: the app must work offline).
- [ ] **Step 2: Verify in a browser** with a scratch script serving `create_app` over a Session on the rig fakes; Playwright screenshots of: idle with no camera (camera buttons disabled, transport test enabled), a scan in progress, the pause banner, the folder browser. Expected: no console errors; every button state matches the session state.
- [ ] **Step 3:** Commit `feat(app): the scanner page`.

---

### Task 8: Hardware check of the app (manual, with the real scanner)

- [ ] **Step 1:** `uv run film-scanner app` with the Arduino only → Test motor & servo: plate lifts twice, film returns; arrows move the film.
- [ ] **Step 2:** With the X-T5 connected → camera shows; Test shot shows the photo with overlay.
- [ ] **Step 3:** Launch a second time → the browser opens on the running app, no port error. Quit → port and camera released (`arduino-cli monitor` can open the port).
- [ ] **Step 4:** Record results in the design doc's status; commit `docs: app checked on the real scanner`.

---

### Task 9: Linux installer

**Files:** Create `install.sh`, `tests/test_install_sh.py`

**Interfaces:**
- `./install.sh [--dry-run]` from the unzipped project. Steps, each announced: detect pacman/apt/dnf (else explain and stop) → install `gphoto2` if `command -v gphoto2` fails (sudo) → install uv via `curl -LsSf https://astral.sh/uv/install.sh | sh` if missing → copy the project to `~/.local/share/film-scanner` (replace code; keep nothing else there) → `uv sync` there → add user to `uucp`/`dialout` if not a member (sudo, says to log out and in) → write `~/.local/share/applications/film-scanner.desktop` (`Exec=<install>/.venv/bin/film-scanner app`, `Terminal=false`) → print how to open it. `--dry-run` prints every action and changes nothing. Inside WSL2 (`/proc/version` contains `microsoft`) it skips the `.desktop` file.

- [ ] **Step 1: Failing tests:** `test_dry_run_changes_nothing(tmp_path)` (run with `HOME=tmp_path`, `--dry-run`; tmp_path stays empty; output mentions gphoto2, uv, the install folder and the launcher), `test_shellcheck_clean` (`uvx --from shellcheck-py shellcheck install.sh` exit 0; skipped if uvx unavailable).
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5: Real run on Arch:** `./install.sh` on this machine (everything already installed: only copy, sync and launcher happen) → the "Film Scanner" entry appears in the app menu and opens the app.
- [ ] **Step 6:** Commit `feat: Linux installer`.

---

### Task 10: macOS and Windows installers (untested)

**Files:** Create `install.command`, `install-windows.bat`, `install-windows.ps1`, `launch-windows.ps1`

**Interfaces:**
- `install.command`: banner "untested on macOS"; Homebrew missing → explain and offer to run Homebrew's official installer; `brew install gphoto2 uv` (skips installed); copy to `~/Library/Application Support/film-scanner`; `uv sync`; write `~/Desktop/Film Scanner.command` (kills `PTPCamera`/`ptpcamerad`, runs `<install>/.venv/bin/film-scanner app`, logs to `~/Library/Logs/film-scanner.log`), `chmod +x` both.
- `install-windows.bat`: relaunches `install-windows.ps1` elevated (`powershell -ExecutionPolicy Bypass`).
- `install-windows.ps1`: banner "untested on Windows"; `wsl --install -d Ubuntu` if `wsl -l -q` lacks Ubuntu (then says reboot and run again, exits); `winget install --exact usbipd` if missing; copies the project into Ubuntu (`\\wsl$\Ubuntu\tmp\film-scanner-src`) and runs `bash install.sh` there via `wsl -d Ubuntu`; creates Desktop shortcut "Film Scanner" → `powershell -WindowStyle Hidden -File launch-windows.ps1` (copied to `%LOCALAPPDATA%\film-scanner\`).
- `launch-windows.ps1`: if `http://localhost:8765/api/ping` answers → open browser, exit. Else for each `usbipd list` device whose VID is in `2341 1a86 04cb 04a9 04b0 054c 04da 07b4 25fb 1a98`: `usbipd bind` (needs admin the first time: relaunch elevated if binding fails) and start `usbipd attach --wsl --busid X --auto-attach` hidden; start `wsl -d Ubuntu -- ~/.local/share/film-scanner/.venv/bin/film-scanner app --no-browser`; wait for ping, open browser; when the WSL process ends, stop the attach processes and `usbipd detach --busid X`.

- [ ] **Step 1:** Write the four files.
- [ ] **Step 2: Verify:** `uvx --from shellcheck-py shellcheck install.command` exit 0; read the PowerShell scripts against the interface above (no PowerShell here to run them). Expected: every action listed above present, every elevation announced.
- [ ] **Step 3:** Commit `feat: macOS and Windows installers (untested)`.

---

### Task 11: Docs

**Files:** Modify `README.md`, `docs/installation.md`, `docs/build-guide.md`, `docs/troubleshooting.md`

- [ ] **Step 1:** README: "Install" section leads with the three installers (Linux tested on Arch, macOS/Windows untested) and a screenshot of the app from Task 7; quick start shows the app, CLI as alternative.
- [ ] **Step 2:** installation.md: installers first per platform, manual steps under "If the installer doesn't work"; build-guide step 6 adds "or use Test motor & servo in the app", step 9/10 show the app first; troubleshooting: app won't open (log file paths), port busy because the app is running (Quit it).
- [ ] **Step 3:** Link check (the script used for the docs release) → 0 broken; `uv run pytest -q` → all pass.
- [ ] **Step 4:** Commit `docs: the app and installers`.

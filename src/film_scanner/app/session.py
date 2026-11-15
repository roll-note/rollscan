"""The app's hold on the scanner: one Arduino, one camera, one operation at a time.

Long operations (calibrate, test shot, motor test, scan) run in a background thread and
report through events the page follows live. A scan that can't find a frame pauses and
waits for the user to line it up and press Shoot it (or Stop).
"""
import io
import threading
from dataclasses import asdict
from datetime import datetime
from pathlib import Path
from typing import Callable, Literal

import serial

from film_scanner import operations
from film_scanner.app import devices
from film_scanner.arduino import ArduinoError
from film_scanner.camera import CameraError
from film_scanner.centering import Calibration, scan_strip
from film_scanner.formats import FORMATS
from film_scanner.operations import CalibrationError
from film_scanner.settings import SettingsStore

Operation = Literal["calibrate", "test_shot", "transport_test", "scan"]
RUNNING = {"calibrate": "calibrating", "test_shot": "shooting",
           "transport_test": "testing", "scan": "scanning"}
HARDWARE_ERRORS = (ArduinoError, CameraError, serial.SerialException, OSError)
MAX_EVENTS = 500

TRANSPORT_TEST_DONE = (
    "Motor & servo test done. You should have seen the pressure plate lift twice, and the "
    "film move slightly forward, then back to where it was. Nothing moved? Check every GND "
    "wire first, then that the ULN2003 board's power jumper is on, then that the servo's "
    "signal wire is on D9.")


class Busy(Exception):
    """Another operation is running."""


class NotAvailable(Exception):
    """The operation can't run now; the message says why."""


class Session:
    def __init__(self, store: SettingsStore, cal_path: Path,
                 make_camera: Callable[[], object], make_arduino: Callable[[str], object],
                 list_ports: Callable[[], list] = devices.list_ports,
                 detect_camera: Callable[[], str | None] = devices.detect_camera):
        self.store, self.cal_path = store, Path(cal_path)
        self._make_camera, self._make_arduino = make_camera, make_arduino
        self._list_ports, self._detect_camera = list_ports, detect_camera
        self.state = "idle"
        self.message = ""
        self.camera = None
        self.camera_model: str | None = None
        self.arduino = None
        self.arduino_port: str | None = None
        self.ports: list = []
        self._lock = threading.RLock()
        self._events: list[dict] = []
        self._next_id = 1
        self._cond = threading.Condition()
        self._progress: dict | None = None
        self._jpeg: bytes | None = None
        self._image_version = 0
        self._pause: dict | None = None
        self._stop = threading.Event()

    # ------------------------------------------------------------------ events
    def _emit(self, type_: str, **data) -> None:
        with self._cond:
            self._events.append({"id": self._next_id, "type": type_, **data})
            self._next_id += 1
            del self._events[:-MAX_EVENTS]
            self._cond.notify_all()

    def _log(self, text: str) -> None:
        self._emit("log", text=text)

    def _set_state(self, state: str, message: str = "") -> None:
        self.state, self.message = state, message
        self._emit("state", state=state, message=message)

    def events_after(self, last_id: int, timeout: float) -> list[dict]:
        with self._cond:
            self._cond.wait_for(lambda: self._next_id - 1 > last_id, timeout=timeout)
            return [e for e in self._events if e["id"] > last_id]

    # ------------------------------------------------------------------ devices
    def refresh(self) -> None:
        """Look for the camera and the Arduino again, and connect to them."""
        with self._lock:
            if self.state not in ("idle", "error"):
                raise Busy("Wait for the current operation to finish")
            self.ports = self._list_ports()
            self.camera_model = self._detect_camera()
            if self.camera_model and self.camera is None:
                self.camera = self._make_camera()
                self.camera.setup()
            elif not self.camera_model and self.camera is not None:
                self._close_camera()
            self._connect_arduino()
            self._set_state("idle", "" if self.arduino else self.message)
            self._emit("devices")

    def _connect_arduino(self) -> None:
        wanted = self.store.load().port
        devices_found = [p.device for p in self.ports]
        port = wanted if wanted in devices_found else next(
            (p.device for p in self.ports if p.is_arduino), None)
        if self.arduino is not None and port == self.arduino_port:
            return
        self._close_arduino()
        if port is None:
            self.message = "Scanner not found: is the Arduino plugged in?"
            return
        try:
            self.arduino = self._make_arduino(port)
            self.arduino_port = port
        except HARDWARE_ERRORS as e:
            self.message = f"Couldn't connect to the scanner on {port}: {e}"

    def set_port(self, port: str) -> None:
        with self._lock:
            if self.state not in ("idle", "error"):
                raise Busy("Wait for the current operation to finish")
            self.store.update(port=port)
            self._close_arduino()
        self.refresh()

    def _close_camera(self) -> None:
        if self.camera is not None:
            try:
                self.camera.close()
            finally:
                self.camera = None

    def _close_arduino(self) -> None:
        if self.arduino is not None:
            try:
                self.arduino.close()
            except HARDWARE_ERRORS:
                pass
            finally:
                self.arduino, self.arduino_port = None, None

    def close(self) -> None:
        self._close_camera()
        self._close_arduino()

    # ------------------------------------------------------------------ status
    def _calibration(self) -> Calibration | None:
        try:
            return Calibration.load(self.cal_path) if self.cal_path.exists() else None
        except (OSError, ValueError, TypeError):
            return None

    def snapshot(self) -> dict:
        settings = self.store.load()
        cal = self._calibration()
        cal_info = None
        if cal is not None:
            cal_info = {
                "format": cal.format,
                "date": datetime.fromtimestamp(self.cal_path.stat().st_mtime).isoformat(timespec="minutes"),
                "matches_selection": None if cal.format is None else cal.format == settings.format,
            }
        with self._cond:
            last_id = self._next_id - 1
        return {
            "state": self.state, "message": self.message,
            "camera": self.camera_model if self.camera is not None else None,
            "arduino": self.arduino_port if self.arduino is not None else None,
            "ports": [asdict(p) for p in self.ports],
            "settings": {**asdict(settings), "format": settings.format},
            "calibration": cal_info, "progress": self._progress,
            "image_version": self._image_version,
            "waiting": {"n": self._pause["n"], "reason": self._pause["reason"]} if self._pause else None,
            "last_event_id": last_id,
        }

    def latest_jpeg(self) -> bytes | None:
        return self._jpeg

    def quit_allowed(self) -> bool:
        return self.state in ("idle", "error")

    # ------------------------------------------------------------------ operations
    def _require(self, camera: bool) -> None:
        if self.arduino is None:
            raise NotAvailable("Connect the scanner (Arduino), then press Refresh")
        if camera and self.camera is None:
            raise NotAvailable("Connect the camera, then press Refresh")

    def start(self, op: Operation) -> None:
        if op not in RUNNING:
            raise NotAvailable(f"Unknown action {op!r}")
        with self._lock:
            if self.state not in ("idle", "error"):
                raise Busy("Wait for the current operation to finish")
            self._require(camera=op != "transport_test")
            if op == "scan":
                self._check_scan()
                self._stop.clear()
                self._progress = {"n": 0, "of": self.store.load().frames}
            self._set_state(RUNNING[op])
        threading.Thread(target=self._run, args=(op,), daemon=True).start()

    def _check_scan(self) -> None:
        s = self.store.load()
        if self._calibration() is None:
            raise NotAvailable("Calibrate first")
        clash = operations.existing_files(Path(s.out_dir).expanduser(), s.name, s.start, s.frames)
        if clash:
            raise NotAvailable(f"{clash[0].name} already exists in that folder: change the roll "
                               "name, or the first frame number")

    def _run(self, op: Operation) -> None:
        try:
            getattr(self, f"_op_{op}")()
        except CalibrationError as e:
            self._log(str(e))
            self._set_state("idle", str(e))
            return
        except HARDWARE_ERRORS as e:
            self._fail(f"{e}. Check the connections, then press Refresh.")
            return
        except Exception as e:          # never leave the app stuck in a busy state
            self._fail(f"Something went wrong: {e}. Press Refresh to try again.")
            return
        finally:
            self._pause = None
        if self.state != "error":
            self._set_state("idle")

    def _fail(self, message: str) -> None:
        with self._lock:
            self._stop.set()
            self.close()
        self._log(f"Stopped: {message}")
        self._set_state("error", message)

    def _op_transport_test(self) -> None:
        operations.transport_test(self.arduino)
        self._log(TRANSPORT_TEST_DONE)

    def _op_calibrate(self) -> None:
        s = self.store.load()
        cal = operations.calibrate(self.camera, self.arduino, s.polarity, s.format)
        cal.save(self.cal_path)
        self._log(f"Calibrated for {s.format}: {cal.px_per_step:.3f} px per motor step.")

    def _op_test_shot(self) -> None:
        s = self.store.load()
        img, d = operations.test_shot(self.camera, s.polarity, self._calibration())
        self._show(img, d)
        if d.status == "ok":
            self._log(f"Frame found, {d.offset_px:+.0f} px from the center.")
        elif d.status == "empty":
            self._log("No film in view.")
        else:
            self._log("Frame not found: frame the shot so the gaps on both sides are visible.")

    def _op_scan(self) -> None:
        s = self.store.load()
        out = Path(s.out_dir).expanduser()
        files = scan_strip(self.camera, self.arduino, self._calibration(), FORMATS[s.format],
                           s.frames, out, s.name, s.polarity, self._ask_manual, log=self._log,
                           start=s.start, should_stop=self._stop.is_set,
                           on_frame=self._on_frame)
        self._log(f"Done: {len(files)} file(s) saved in {out}")

    def _show(self, img, detection) -> None:
        buf = io.BytesIO()
        operations.annotate(img, detection).save(buf, "JPEG", quality=85)
        self._jpeg = buf.getvalue()
        self._image_version += 1
        self._emit("image", version=self._image_version)

    def _on_frame(self, n: int, files: list[Path], result) -> None:
        if self._progress is not None:
            self._progress = {**self._progress, "n": self._progress["n"] + 1}
        if result.image is not None:
            self._show(result.image, result.detection)
        self._emit("frame", n=n, of=(self._progress or {}).get("of"),
                   files=[f.name for f in files])

    # ------------------------------------------------------------------ pausing
    def _ask_manual(self, n: int) -> bool:
        pause = {"n": n, "reason": "Frame not found: line it up with the arrows, then press Shoot it",
                 "answer": None, "event": threading.Event()}
        self._pause = pause
        self._set_state("waiting_for_user", pause["reason"])
        while not pause["event"].wait(0.2):
            if self._stop.is_set():
                pause["answer"] = "stop"
                break
        self._pause = None
        if self.state == "waiting_for_user":
            self._set_state("scanning")
        return pause["answer"] == "shoot"

    def shoot(self) -> None:
        with self._lock:                # waits for a nudge still moving the film
            pause = self._pause
            if self.state != "waiting_for_user" or pause is None:
                raise NotAvailable("The scan isn't waiting for you")
            pause["answer"] = "shoot"
            pause["event"].set()

    def stop(self) -> None:
        with self._lock:
            if self.state not in ("scanning", "waiting_for_user"):
                raise NotAvailable("No scan is running")
            self._stop.set()
            pause = self._pause
            if pause is not None:
                pause["answer"] = "stop"
                pause["event"].set()
        self._log("Stopping after the current frame…")

    # ------------------------------------------------------------------ moving the film
    def move(self, size: Literal["small", "big", "frame"], direction: Literal[1, -1]) -> None:
        if size not in ("small", "big", "frame") or direction not in (1, -1):
            raise NotAvailable("Unknown move")
        pitch = FORMATS[self.store.load().format].pitch_steps
        steps = {"small": operations.NUDGE_STEPS, "big": pitch // 5, "frame": pitch}[size]
        with self._lock:
            if self.state not in ("idle", "error", "waiting_for_user"):
                raise Busy("Wait for the current operation to finish")
            self._require(camera=False)
            was = self.state
            if was != "waiting_for_user":
                self._set_state("moving")
            try:
                self.arduino.move(steps * direction)
            except HARDWARE_ERRORS as e:
                self._stop.set()
                pause = self._pause
                if pause is not None:
                    pause["answer"] = "stop"
                    pause["event"].set()
                self.close()
                self._set_state("error", f"{e}. Check the connections, then press Refresh.")
                return
            if was != "waiting_for_user":
                self._set_state("idle")

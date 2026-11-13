"""Center each frame from the camera preview, and learn the camera's frame spacing."""
import json
import statistics
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Callable, Literal

from film_scanner.detect import Detection, detect_frame
from film_scanner.formats import Format


@dataclass
class Calibration:
    px_per_step: float                    # preview pixels the strip moves per motor step (signed)
    frame_width_px: float | None = None   # frame width in the preview, for half-visible frames

    def save(self, path: Path) -> None:
        path = Path(path)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(asdict(self), indent=2))

    @classmethod
    def load(cls, path: Path) -> "Calibration":
        return cls(**json.loads(Path(path).read_text()))


@dataclass
class CenterResult:
    status: Literal["centered", "uncertain", "empty", "failed"]
    detection: Detection
    corrections: int


def center_frame(camera, arduino, cal: Calibration, polarity: str, tolerance_px: float = 4.0,
                 max_iter: int = 4, backlash: int = 30) -> CenterResult:
    corrections = 0
    while True:
        d = detect_frame(camera.preview(), polarity, cal.frame_width_px)
        if d.status == "empty":
            return CenterResult("empty", d, corrections)
        if d.status == "none":
            return CenterResult("failed", d, corrections)
        if abs(d.offset_px) <= tolerance_px:
            return CenterResult("centered" if d.status == "ok" else "uncertain", d, corrections)
        if corrections == max_iter:
            return CenterResult("uncertain", d, corrections)
        arduino.move_settled(round(-d.offset_px / cal.px_per_step), backlash)
        corrections += 1


class PitchTracker:
    """Steps between two centered frames, learned from the strip itself."""

    def __init__(self, initial_steps: int, window: int = 5, max_dev: float = 0.25):
        self.initial, self.window, self.max_dev = initial_steps, window, max_dev
        self._records: list[int] = []

    def record(self, steps: int) -> None:
        if abs(steps - self.initial) <= self.max_dev * self.initial:
            self._records = (self._records + [steps])[-self.window:]

    @property
    def next_steps(self) -> int:
        return round(statistics.median(self._records)) if self._records else self.initial


def scan_strip(camera, arduino, cal: Calibration, fmt: Format, frames: int, out_dir: Path,
               name: str, polarity: str, ask_manual: Callable[[int], bool],
               log: Callable[[str], None] = print, backlash: int = 30,
               tracker: PitchTracker | None = None) -> list[Path]:
    """Center, capture, advance, for up to `frames` frames. Stops at the end of the strip.
    `ask_manual(i)` is called when frame i can't be found: the user lines it up with the
    buttons and returns True to shoot it, False to stop."""
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    tracker = tracker or PitchTracker(fmt.pitch_steps)
    saved: list[Path] = []
    last_pos: int | None = None
    last_centered = False

    for i in range(1, frames + 1):
        if i > 1:
            arduino.move_settled(tracker.next_steps, backlash)
        result = center_frame(camera, arduino, cal, polarity, backlash=backlash)

        if result.status == "empty":
            log(f"frame {i}: no film in view, end of strip")
            break
        if last_pos is not None and arduino.position - last_pos < tracker.next_steps / 2:
            log(f"frame {i}: centering went back to the previous frame, end of strip")
            break
        if result.status == "failed":
            log(f"frame {i}: frame not found")
            if not ask_manual(i):
                log("stopped")
                break
        elif result.status == "uncertain":
            log(f"frame {i}: only roughly centered ({result.detection.offset_px:+.0f} px)")

        centered = result.status == "centered"
        if centered and last_centered:
            tracker.record(arduino.position - last_pos)
        files = camera.capture(out_dir / f"{name}_{i:02d}")
        saved += files
        log(f"frame {i}: saved {', '.join(f.name for f in files)}")
        last_pos, last_centered = arduino.position, centered

    return saved

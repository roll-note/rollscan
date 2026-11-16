"""Center each frame from the camera preview, and learn the camera's frame spacing."""
import json
import statistics
from dataclasses import asdict, dataclass, fields
from pathlib import Path
from typing import Callable, Literal

import numpy as np

from film_scanner.detect import Detection, detect_frame
from film_scanner.formats import Format


@dataclass
class Calibration:
    px_per_step: float                    # preview pixels the strip moves per motor step (signed)
    frame_width_px: float | None = None   # frame width in the preview, for half-visible frames
    format: str | None = None             # the format it was made for (35mm, 6x7...)
    gap_px: float | None = None           # width of the gap between two frames in the preview
    play_steps: int | None = None         # steps the motor turns before the film follows, on reversing
    dead_steps: int | None = None         # ...and at the start of a move in the same direction as the last

    def save(self, path: Path) -> None:
        path = Path(path)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(asdict(self), indent=2))

    @classmethod
    def load(cls, path: Path) -> "Calibration":
        data = json.loads(Path(path).read_text())
        known = {f.name for f in fields(cls)}
        return cls(**{k: v for k, v in data.items() if k in known})


@dataclass
class CenterResult:
    status: Literal["centered", "uncertain", "empty", "failed"]
    detection: Detection
    corrections: int
    image: np.ndarray | None = None       # the last preview analysed


MAX_OFFSET_PX = 4.0       # centering tolerance
MOSTLY_BARE = 0.7         # frame not found and this share of the view is bare film: nothing here
                          # (thin negatives stay under 0.45; past the strip's end is ~0.85)


def _bare_share(result: "CenterResult") -> float:
    if result.image is None:
        return 0.0
    return sum(e - s for s, e in result.detection.gaps) / result.image.shape[1]


def center_frame(camera, arduino, cal: Calibration, polarity: str,
                 tolerance_px: float = MAX_OFFSET_PX,
                 max_iter: int = 4, backlash: int = 30) -> CenterResult:
    corrections = 0
    while True:
        img = camera.preview()
        d = detect_frame(img, polarity, cal.frame_width_px, cal.gap_px)
        if d.status == "empty":
            return CenterResult("empty", d, corrections, img)
        if d.status == "none":
            return CenterResult("failed", d, corrections, img)
        if abs(d.offset_px) <= tolerance_px:
            return CenterResult("centered" if d.status == "ok" else "uncertain", d, corrections, img)
        if corrections == max_iter:
            return CenterResult("uncertain", d, corrections, img)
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
               tracker: PitchTracker | None = None, start: int = 1,
               should_stop: Callable[[], bool] | None = None,
               on_frame: Callable[[int, list[Path], "CenterResult"], None] | None = None,
               ) -> list[Path]:
    """Center, capture, advance, until `frames` frames are saved or the strip ends.
    Files are numbered from `start`. `ask_manual(n)` is called when frame n can't be found
    or won't center: the user lines it up with the buttons and returns True to shoot it,
    False to stop."""
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    tracker = tracker or PitchTracker(fmt.pitch_steps)
    saved: list[Path] = []
    captured = 0
    last_pos: int | None = None        # arduino.position at the previous capture
    last_centered = False
    skipped = 0                        # frame positions with nothing on them since the last capture
    clicks = arduino.clicks

    stop_requested = should_stop or (lambda: False)

    while captured < frames:
        n = start + captured
        if stop_requested():
            log("stopped")
            break
        if last_pos is not None:
            target = last_pos + tracker.next_steps * (1 + skipped)
            arduino.move_settled(target - arduino.position, backlash)
        result = center_frame(camera, arduino, cal, polarity, backlash=backlash)
        if arduino.clicks != clicks:
            clicks = arduino.clicks
            log("FRAME button pressed during the scan: the Arduino advanced a frame by itself, "
                "one frame may have been skipped")

        went_back = last_pos is not None and arduino.position - last_pos < tracker.next_steps / 2
        bare = result.status == "failed" and _bare_share(result) >= MOSTLY_BARE
        if result.status == "empty" or went_back or bare:
            if skipped or last_pos is None:
                log(f"frame {n}: no film in view, end of strip")
                break
            log(f"frame {n}: nothing here (blank frame?), looking one frame further")
            skipped = 1
            continue
        skipped = 0

        if result.status == "failed":
            log(f"frame {n}: frame not found")
            if not ask_manual(n) or stop_requested():
                log("stopped")
                break
            camera.preview()           # the film was moved by hand: the last shot is stale
        elif result.status == "uncertain":
            off = result.detection.offset_px
            if abs(off) > 4 * MAX_OFFSET_PX:
                log(f"frame {n}: won't center ({off:+.0f} px off); calibration may be stale")
                if not ask_manual(n) or stop_requested():
                    log("stopped")
                    break
                camera.preview()       # the film was moved by hand: the last shot is stale
            else:
                log(f"frame {n}: only roughly centered ({off:+.0f} px)")

        centered = result.status == "centered"
        if centered and last_centered:
            tracker.record(arduino.position - last_pos)
        files = camera.capture(out_dir / f"{name}_{n:02d}")
        saved += files
        captured += 1
        log(f"frame {n}: saved {', '.join(f.name for f in files)}")
        if on_frame:
            on_frame(n, files, result)
        last_pos, last_centered = arduino.position, centered

    return saved

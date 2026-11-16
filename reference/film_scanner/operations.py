"""What the scanner can do, shared by the command line and the app."""
import glob
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from film_scanner.centering import Calibration
from film_scanner.detect import Detection, detect_frame, measure_shift
from film_scanner.formats import FORMATS

MIN_CAL_SHIFT_PX = 10
NUDGE_STEPS = 20          # same as the firmware's + / - (about 0.5 mm of film)


class CalibrationError(RuntimeError):
    pass


TAKE_UP_STEPS = 100       # a move forwards longer than any play, to start from a known state


def _shift_between(a: np.ndarray, b: np.ndarray, polarity: str) -> float:
    """How far the picture moved between two shots. Measured on the whole picture; a frame
    found whole in both, at the same width, is the same film seen twice and is more exact
    than that under an uneven backlight."""
    da, db = detect_frame(a, polarity), detect_frame(b, polarity)
    if da.status == "ok" and db.status == "ok" and abs(da.frame_width_px - db.frame_width_px) <= 2:
        return db.offset_px - da.offset_px
    return measure_shift(a, b)


def calibrate(camera, arduino, polarity: str, fmt_key: str | None, steps: int = 200) -> Calibration:
    """Measure how far the picture moves per motor step, for the format being scanned, and
    how much play there is between the motor and the film."""
    # Forwards first, further than any play in the gears and the sprocket: if the film last
    # moved backwards (the motor test ends that way), the first steps forwards move nothing,
    # and the scale would come out too small (5 to 11% on the real scanner).
    arduino.move(TAKE_UP_STEPS)
    a = camera.preview()
    arduino.move(steps)
    b = camera.preview()
    shift = _shift_between(a, b, polarity)
    if abs(shift) < MIN_CAL_SHIFT_PX:
        raise CalibrationError(
            f"The picture only moved {shift:.1f} px for {steps} motor steps. "
            "Is film loaded and the motor turning? Calibration not saved.")
    px_per_step = shift / steps

    # The same distance backwards: what the picture comes back short of it is the play.
    arduino.move(-steps)
    c = camera.preview()
    came_back = abs(_shift_between(b, c, polarity) / px_per_step)
    play_steps = int(min(max(round(steps - came_back), 0), steps))
    # Leave the play taken up, as every move of a scan does.
    arduino.move(-TAKE_UP_STEPS)
    arduino.move(TAKE_UP_STEPS)

    gap_px = None
    if fmt_key in FORMATS:
        # The format says how wide a frame and a gap are; the scale just measured turns that
        # into pixels. A width measured in the picture isn't trusted over it: on a thin
        # negative the two "gaps" it was measured between can be anything bright.
        fmt = FORMATS[fmt_key]
        px_per_mm = abs(px_per_step) * fmt.steps_per_mm
        frame_width_px = px_per_mm * fmt.frame_mm
        gap_px = px_per_mm * (fmt.pitch_mm - fmt.frame_mm)
    else:
        seen = detect_frame(a, polarity)
        frame_width_px = seen.frame_width_px if seen.status == "ok" else None
    return Calibration(px_per_step=px_per_step, frame_width_px=frame_width_px, format=fmt_key,
                       gap_px=gap_px, play_steps=play_steps)


def test_shot(camera, polarity: str, cal: Calibration | None) -> tuple[np.ndarray, Detection]:
    img = camera.preview()
    return img, detect_frame(img, polarity, cal.frame_width_px if cal else None,
                             cal.gap_px if cal else None)


test_shot.__test__ = False    # not a pytest test, despite the name


def annotate(img: np.ndarray, d: Detection) -> Image.Image:
    """The shot with the gaps the frame was placed by (red), other bright bands that were
    looked at and not used (faint), the frame's edges and center (green) and the image
    center (white) drawn on it."""
    rgb = Image.fromarray((np.clip(img, 0, 1) * 255).astype(np.uint8)).convert("RGB")
    draw = ImageDraw.Draw(rgb)
    h, w = img.shape
    edges: tuple[float, float] | None = None
    if d.offset_px is not None and d.frame_width_px:
        c = w / 2 + d.offset_px
        edges = (c - d.frame_width_px / 2, c + d.frame_width_px / 2)
    for x0, x1 in d.gaps:
        # used: one of the frame's edges is at this run's edge, or (a wide run) inside it
        used = edges is not None and any(x0 - 2 <= x <= x1 + 2 for x in edges)
        draw.rectangle([x0, 0, x1 - 1, h - 1], outline=(255, 0, 0) if used else (150, 120, 120),
                       width=2 if used else 1)
    draw.line([w / 2, 0, w / 2, h], fill=(255, 255, 255), width=1)
    if edges is not None:
        for x in edges:
            draw.line([x, 0, x, h], fill=(0, 255, 0), width=1)
        draw.line([w / 2 + d.offset_px, 0, w / 2 + d.offset_px, h], fill=(0, 255, 0), width=2)
    return rgb


def transport_test(arduino, nudge: int = NUDGE_STEPS) -> None:
    """Lift, nudge forward, lower; then the same backwards. The film ends where it started."""
    arduino.move(nudge)
    arduino.move(-nudge)


def existing_files(out: Path, name: str, start: int, frames: int) -> list[Path]:
    return sorted(p for n in range(start, start + frames)
                  for p in Path(out).glob(f"{glob.escape(name)}_{n:02d}.*"))

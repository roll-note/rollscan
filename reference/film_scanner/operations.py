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


def calibrate(camera, arduino, polarity: str, fmt_key: str | None, steps: int = 200,
              backlash: int = 30) -> Calibration:
    """Measure how far the picture moves per motor step, for the format being scanned."""
    a = camera.preview()
    arduino.move_settled(steps, backlash)
    b = camera.preview()
    da, db = detect_frame(a, polarity), detect_frame(b, polarity)
    if da.status == "ok" and db.status == "ok":
        shift = db.offset_px - da.offset_px      # frame edges: not fooled by uneven backlight
    else:
        shift = measure_shift(a, b)
    if abs(shift) < MIN_CAL_SHIFT_PX:
        raise CalibrationError(
            f"The picture only moved {shift:.1f} px for {steps} motor steps. "
            "Is film loaded and the motor turning? Calibration not saved.")
    px_per_step = shift / steps
    if da.status == "ok":
        frame_width_px = da.frame_width_px
    elif fmt_key in FORMATS:
        # No whole frame in view (the mask can hide both gaps): the format's picture width,
        # scaled by what was just measured.
        fmt = FORMATS[fmt_key]
        frame_width_px = abs(px_per_step) * fmt.steps_per_mm * fmt.frame_mm
    else:
        frame_width_px = None
    return Calibration(px_per_step=px_per_step, frame_width_px=frame_width_px, format=fmt_key)


def test_shot(camera, polarity: str, cal: Calibration | None) -> tuple[np.ndarray, Detection]:
    img = camera.preview()
    return img, detect_frame(img, polarity, cal.frame_width_px if cal else None)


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
        used = edges is not None and (abs(x1 - edges[0]) <= 2 or abs(x0 - edges[1]) <= 2)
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

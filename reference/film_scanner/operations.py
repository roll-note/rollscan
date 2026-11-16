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


def calibrate(camera, arduino, polarity: str, fmt_key: str | None, steps: int = 200) -> Calibration:
    """Measure how far the picture moves per motor step, for the format being scanned, and
    what the rig loses between the motor and the film.

    Four shots. Two moves forwards, one of `steps` and one three times as long: a move loses
    the same few steps at its start whatever its length, so the difference between the two
    gives the true scale, and the short one gives what was lost. Then one move back, for the
    play on turning round."""
    def nothing_moved(shift, steps):
        return CalibrationError(
            f"The picture only moved {shift:.1f} px for {steps} motor steps. "
            "Is film loaded and the motor turning? Calibration not saved.")
    far_steps = 3 * steps
    arduino.move(TAKE_UP_STEPS)       # forwards first, further than any play
    a = camera.preview()
    arduino.move(steps)
    b = camera.preview()
    near = measure_shift(a, b)
    if abs(near) < MIN_CAL_SHIFT_PX:
        raise nothing_moved(near, steps)
    arduino.move(far_steps)
    c = camera.preview()
    far = measure_shift(b, c)
    if abs(far - near) < MIN_CAL_SHIFT_PX:
        raise nothing_moved(far, far_steps)
    px_per_step = (far - near) / (far_steps - steps)

    def lost(asked, shift):
        return int(min(max(round(asked - abs(shift / px_per_step)), 0), asked))
    dead_steps = lost(steps, near)
    arduino.move(-steps)              # backwards: what it comes back short is the play
    d = camera.preview()
    play_steps = lost(steps, measure_shift(c, d))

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
    # back to about where it all started, with the play taken up
    arduino.move_settled(-(TAKE_UP_STEPS + far_steps + play_steps), max(30, play_steps * 3 // 2),
                         dead_steps)
    return Calibration(px_per_step=px_per_step, frame_width_px=frame_width_px, format=fmt_key,
                       gap_px=gap_px, play_steps=play_steps, dead_steps=dead_steps)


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

"""film-scanner calibrate | preview | scan"""
import argparse
from pathlib import Path

import numpy as np
import serial
from PIL import Image, ImageDraw

from film_scanner.arduino import ArduinoError
from film_scanner.camera import CameraError

from film_scanner.centering import Calibration, scan_strip
from film_scanner.detect import detect_frame, measure_shift
from film_scanner.formats import FORMATS

DEFAULT_CAL = Path.home() / ".config" / "film-scanner" / "calibration.json"
MIN_CAL_SHIFT_PX = 10


def default_camera():
    # The X-T5's USB live view stops after the first capture, so frames are centered
    # from real shots (see Gphoto2ShotCamera).
    from film_scanner.camera import Gphoto2ShotCamera
    return Gphoto2ShotCamera()


def default_make_rig(port: str):
    from film_scanner.arduino import Arduino
    return default_camera(), Arduino(port)


def _existing(out: Path, name: str, start: int, frames: int) -> list[Path]:
    return sorted(p for n in range(start, start + frames) for p in out.glob(f"{name}_{n:02d}.*"))


def _calibrate(camera, arduino, args, cal_path: Path) -> int:
    a = camera.preview()
    arduino.move_settled(args.steps, args.backlash)
    b = camera.preview()
    da, db = detect_frame(a, args.polarity), detect_frame(b, args.polarity)
    if da.status == "ok" and db.status == "ok":
        shift = db.offset_px - da.offset_px      # frame edges: not fooled by uneven backlight
    else:
        shift = measure_shift(a, b)
    if abs(shift) < MIN_CAL_SHIFT_PX:
        print(f"The picture only moved {shift:.1f} px for {args.steps} steps. "
              "Is film loaded and the motor turning? Calibration not saved.")
        return 1
    cal = Calibration(px_per_step=shift / args.steps,
                      frame_width_px=da.frame_width_px if da.status == "ok" else None)
    cal.save(cal_path)
    print(f"Saved {cal_path}: {cal.px_per_step:.4f} px/step, "
          f"frame width {cal.frame_width_px or 'unknown'} px")
    return 0


def _preview(camera, args, cal_path: Path) -> int:
    width = Calibration.load(cal_path).frame_width_px if cal_path.exists() else None
    img = camera.preview()
    d = detect_frame(img, args.polarity, width)
    rgb = Image.fromarray((np.clip(img, 0, 1) * 255).astype(np.uint8)).convert("RGB")
    draw = ImageDraw.Draw(rgb)
    h, w = img.shape
    for x0, x1 in d.gaps:
        draw.rectangle([x0, 0, x1 - 1, h - 1], outline=(255, 0, 0), width=2)
    draw.line([w / 2, 0, w / 2, h], fill=(255, 255, 255), width=1)
    if d.offset_px is not None:
        x = w / 2 + d.offset_px
        draw.line([x, 0, x, h], fill=(0, 255, 0), width=2)
    rgb.save(args.out)
    offset = f"{d.offset_px:+.1f} px" if d.offset_px is not None else "-"
    print(f"{d.status}: frame offset {offset}, gaps {d.gaps} -> {args.out}")
    return 0


def _scan(camera, arduino, args, cal: Calibration) -> int:
    def ask_manual(i: int) -> bool:
        answer = input(f"Frame {i} not found: line it up with the buttons, "
                       "then press Enter (q to stop) ")
        return answer.strip().lower() != "q"

    files = scan_strip(camera, arduino, cal, FORMATS[args.format], args.frames, Path(args.out),
                       args.name, args.polarity, ask_manual, backlash=args.backlash,
                       start=args.start)
    print(f"{len(files)} file(s) saved in {args.out}")
    return 0


def main(argv: list[str] | None = None, make_rig=default_make_rig,
         cal_path: Path = DEFAULT_CAL) -> int:
    ap = argparse.ArgumentParser(prog="film-scanner")
    ap.add_argument("--port", default="/dev/ttyACM0", help="Arduino serial port")
    ap.add_argument("--polarity", choices=["negative", "positive"], default="negative",
                    help="negative film or slides")
    ap.add_argument("--backlash", type=int, default=30, help="gear backlash take-up, steps")
    sub = ap.add_subparsers(dest="command", required=True)

    c = sub.add_parser("calibrate", help="measure how far the picture moves per motor step")
    c.add_argument("--steps", type=int, default=200)

    p = sub.add_parser("preview", help="take a test shot and save it with the detected frame drawn on it")
    p.add_argument("--out", default="preview.png")

    s = sub.add_parser("scan", help="center, shoot and advance, frame after frame")
    s.add_argument("format", choices=sorted(FORMATS))
    s.add_argument("frames", type=int)
    s.add_argument("--name", default="roll")
    s.add_argument("--out", default=".")
    s.add_argument("--start", type=int, default=1,
                   help="number of the first file, to continue a roll scanned in several strips")

    args = ap.parse_args(argv)
    cal_path = Path(cal_path)

    cal = None
    if args.command == "scan":
        if not cal_path.exists():
            print(f"No calibration at {cal_path}: run film-scanner calibrate first.")
            return 1
        cal = Calibration.load(cal_path)
        clash = _existing(Path(args.out), args.name, args.start, args.frames)
        if clash:
            print(f"{clash[0]} already exists: pick another --name, or --start after "
                  "the last frame you scanned.")
            return 1

    camera = arduino = None
    try:
        camera, arduino = make_rig(args.port)
        camera.setup()
        if args.command == "calibrate":
            return _calibrate(camera, arduino, args, cal_path)
        if args.command == "preview":
            return _preview(camera, args, cal_path)
        return _scan(camera, arduino, args, cal)
    except (ArduinoError, CameraError, serial.SerialException) as e:
        print(f"Stopped: {e}")
        return 1
    finally:
        if camera is not None:
            camera.close()
        if arduino is not None:
            arduino.close()


if __name__ == "__main__":
    raise SystemExit(main())

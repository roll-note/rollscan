"""film-scanner calibrate | preview | scan"""
import argparse
from pathlib import Path

import serial

from film_scanner.arduino import ArduinoError
from film_scanner.camera import CameraError
from film_scanner.centering import Calibration, scan_strip
from film_scanner.formats import FORMATS
from film_scanner.operations import (CalibrationError, annotate, calibrate, existing_files,
                                     test_shot)

DEFAULT_CAL = Path.home() / ".config" / "film-scanner" / "calibration.json"


def default_camera():
    # The X-T5's USB live view stops after the first capture, so frames are centered
    # from real shots (see Gphoto2ShotCamera).
    from film_scanner.camera import Gphoto2ShotCamera
    return Gphoto2ShotCamera()


def default_make_rig(port: str):
    from film_scanner.arduino import Arduino
    return default_camera(), Arduino(port)


def _calibrate(camera, arduino, args, cal_path: Path) -> int:
    try:
        cal = calibrate(camera, arduino, args.polarity, args.format, args.steps, args.backlash)
    except CalibrationError as e:
        print(e)
        return 1
    cal.save(cal_path)
    print(f"Saved {cal_path}: {cal.px_per_step:.4f} px/step, "
          f"frame width {cal.frame_width_px or 'unknown'} px")
    return 0


def _preview(camera, args, cal_path: Path) -> int:
    cal = Calibration.load(cal_path) if cal_path.exists() else None
    img, d = test_shot(camera, args.polarity, cal)
    annotate(img, d).save(args.out)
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
    c.add_argument("--format", choices=sorted(FORMATS),
                   help="the format this calibration is for (recorded in the file)")

    p = sub.add_parser("preview", help="take a test shot and save it with the detected frame drawn on it")
    p.add_argument("--out", default="preview.png")

    s = sub.add_parser("scan", help="center, shoot and advance, frame after frame")
    s.add_argument("format", choices=sorted(FORMATS))
    s.add_argument("frames", type=int)
    s.add_argument("--name", default="roll")
    s.add_argument("--out", default=".")
    s.add_argument("--start", type=int, default=1,
                   help="number of the first file, to continue a roll scanned in several strips")

    a = sub.add_parser("app", help="open the scanner app in your browser")
    a.add_argument("--no-browser", action="store_true", help="don't open the browser")
    a.add_argument("--listen-port", type=int, default=8765, help="local port for the app")

    args = ap.parse_args(argv)
    cal_path = Path(cal_path)

    if args.command == "app":
        from film_scanner.app import server
        return server.run(port=args.listen_port, open_browser=not args.no_browser,
                          log_path=server.default_log_path())

    cal = None
    if args.command == "scan":
        if not cal_path.exists():
            print(f"No calibration at {cal_path}: run film-scanner calibrate first.")
            return 1
        cal = Calibration.load(cal_path)
        clash = existing_files(Path(args.out), args.name, args.start, args.frames)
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

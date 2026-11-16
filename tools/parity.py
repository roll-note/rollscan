"""Does the app see what the Python it was ported from saw?

Runs the app's code and the Python kept in reference/ on the same pictures and compares:

  1. frame detection and shift measurement on identical pixel values (synthetic strips);
  2. the bicubic resize against Pillow's, byte for byte;
  3. reading a camera JPEG (decode at reduced size, luma, resize), then detection on it.

    uv run --no-project --with numpy --with pillow --with pyserial python tools/parity.py \\
        [--jpeg shot.jpg ... --width 758 --gap 40]

--jpeg adds real camera shots to part 3, read with the frame and gap widths given. Exits 1 if any status, gap or resize differs.
"""
import argparse
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "reference"))

from film_scanner.camera import Gphoto2ShotCamera  # noqa: E402
from film_scanner.detect import (BASE_MARGIN, GAP_MAX_STD, _profiles, detect_frame,  # noqa: E402
                                 load_gray, measure_shift)
from tests.rig import Rig  # noqa: E402
from tests.synth import strip  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent


def detection(d) -> dict:
    return {"status": d.status, "offset_px": d.offset_px, "frame_width_px": d.frame_width_px,
            "gaps": [list(g) for g in d.gaps]}


class Cases:
    def __init__(self, folder: Path):
        self.folder, self.manifest, self.python = folder, [], []

    def _save(self, name: str, img: np.ndarray) -> str:
        img.astype("<f4").tofile(self.folder / name)
        return name

    def detect(self, name, img, polarity="negative", expected=None, gap=None):
        h, w = img.shape
        self.manifest.append({"kind": "detect", "name": name, "file": self._save(f"{name}.f32", img),
                              "w": w, "h": h, "polarity": polarity, "expected_width": expected,
                              "gap": gap})
        self.python.append(detection(detect_frame(img, polarity, expected, gap)))

    def shift(self, name, a, b):
        h, w = a.shape
        self.manifest.append({"kind": "shift", "name": name, "w": w, "h": h,
                              "a": self._save(f"{name}.a.f32", a),
                              "b": self._save(f"{name}.b.f32", b)})
        self.python.append({"shift": measure_shift(a, b)})

    def resize(self, name, img: Image.Image, size):
        (self.folder / f"{name}.u8").write_bytes(img.tobytes())
        self.manifest.append({"kind": "resize", "name": name, "file": f"{name}.u8", "w": img.width,
                              "h": img.height, "out_w": size[0], "out_h": size[1]})
        self.python.append({"bytes": img.resize(size).tobytes()})

    def jpeg(self, kind, name, path: Path, polarity="negative", expected=None, gap=None):
        """kind "shot": the way Gphoto2ShotCamera reads its shots. "preview": load_gray."""
        if kind == "shot":
            def gphoto2(argv, **kw):          # stands in for the camera: "downloads" the JPEG
                stem = argv[argv.index("--filename") + 1].removesuffix(".%C")
                shutil.copy(path, f"{stem}.jpg")
                return SimpleNamespace(returncode=0, stdout="", stderr="")
            camera = Gphoto2ShotCamera(runner=gphoto2, tmp_dir=self.folder / f"{name}.shots")
            img = camera.preview()
            camera.close()
        else:
            img = load_gray(path)
        self.manifest.append({"kind": kind, "name": name, "jpeg": str(path), "polarity": polarity,
                              "expected_width": expected, "gap": gap})
        self.python.append({**detection(detect_frame(img, polarity, expected, gap)), "image": img,
                            "polarity": polarity})


# ---------------------------------------------------------------- the pictures

def synthetic_cases(c: Cases) -> None:
    # the strips the detection tests use
    suite = [([(0, 80), (944, 1024)], None), ([(40, 120), (984, 1024)], None), ([(0, 100)], 864),
             ([(170, 400), (812, 850)], 600), ([(600, 640)], 864), ([(60, 100), (900, 940)], 700),
             ([(0, 100)], None), ([(0, 80), (300, 320), (944, 1024)], 864), ([], None), ([], 864),
             ([(0, 1024)], None)]
    for i, (gaps, expected) in enumerate(suite):
        for seed in (0, 1):
            c.detect(f"suite{i}_s{seed}", strip(gaps=gaps, seed=seed), expected=expected)
            if expected:
                c.detect(f"suite{i}_s{seed}_gap", strip(gaps=gaps, seed=seed), expected=expected,
                         gap=expected * 2 / 36)
    c.detect("positive", strip(gaps=[(0, 80), (944, 1024)], polarity="positive"), "positive")
    c.detect("positive_cal", strip(gaps=[(0, 60)], polarity="positive"), "positive", 900)
    # a neighbouring frame's edge; a clear band that fades into the picture; the window's edge
    c.detect("neighbour", strip(gaps=[(100, 300)]), expected=700, gap=40)
    c.detect("neighbour_no_gap", strip(gaps=[(100, 300)]), expected=700)
    faded = strip(gaps=[(130, 150)])
    for x0, x1 in ((100, 130), (150, 180)):
        faded[:460, x0:x1] = 0.9
    c.detect("faded_stripe", faded, expected=700, gap=40)
    window = strip(gaps=[(60, 260)])
    window[:, :60] = 0.0
    window[:, 1000:] = 0.0
    c.detect("window_edge", window, expected=864, gap=40)
    c.detect("no_window", strip(gaps=[(60, 260)]), expected=864, gap=40)

    # thin negatives and skies: columns close to the thresholds
    rng = np.random.default_rng(7)
    r0, r1 = int(0.15 * 768), int(0.85 * 768)
    for i in range(12):
        img = strip(gaps=[(0, 60), (964, 1024)], seed=i)
        key = rng.uniform(0.55, 0.8)
        img[r0:r1, 60:964] = key + rng.uniform(0.15, 0.4) * (img[r0:r1, 60:964] - 0.45)
        x = int(rng.integers(100, 800))
        img[r0:r1, x:x + 40] = rng.normal(rng.uniform(0.84, 0.9), rng.uniform(0.015, 0.04),
                                          (r1 - r0, 40))
        img = np.clip(img, 0, 1).astype(np.float32)
        c.detect(f"thin{i}", img)
        c.detect(f"thin{i}_cal", img, expected=904)
        c.detect(f"thin{i}_gap", img, expected=904, gap=50)
    for i in range(8):
        img = strip(gaps=[(0, 60)], seed=i)
        img[:, 0:60] = 0.73 + rng.normal(0, 0.003, (768, 60))
        img[r0:r1, 60:400] = rng.uniform(0.66, 0.72) + rng.normal(0, rng.uniform(0.008, 0.022),
                                                                 (r1 - r0, 340))
        c.detect(f"sky{i}", img.astype(np.float32), expected=900)

    # the simulated rig, with the film at many positions (two gaps, one gap, none, strip end)
    for frame_px, px_per_step in ((772, 0.5), (600, 0.5), (900, 0.6)):
        rig = Rig(pitch_steps=1660, n_frames=3, frame_px=frame_px, px_per_step=px_per_step)
        for offset in range(-900, 2200, 97):
            rig.film_pos = offset
            img = rig.render()
            c.detect(f"rig{frame_px}_{offset}", img, expected=frame_px)
            c.detect(f"rig{frame_px}_{offset}_gap", img, expected=frame_px, gap=frame_px * 2 / 36)
            if offset % 2 == 0:
                c.detect(f"rig{frame_px}_{offset}_nocal", img)

    a = strip(gaps=[(0, 80), (944, 1024)])
    for shift in (37, -23, 1, -120, 200, 0):
        c.shift(f"roll{shift}", a, np.roll(a, shift, axis=1))
    masked = 0.6 + 0.15 * (a - 0.5)
    moved = np.roll(masked, -120, axis=1)
    for img in (masked, moved):
        img[:, :20] = 0.0
        img[:, 1004:] = 0.0
    c.shift("masked", masked, moved)
    for steps in (200, -200, 91):             # what calibration sees: two different shots
        rig = Rig(pitch_steps=1660, n_frames=3, start_offset_px=-40)
        before = rig.render()
        rig.film_pos += steps
        c.shift(f"rig_move{steps}", before, strip(gaps=[], seed=5) * 0 + rig.render())

    rng = np.random.default_rng(3)
    noise = Image.fromarray(rng.integers(0, 256, (1288, 1932), dtype=np.uint8))
    picture = Image.fromarray((strip(1932, 1288, gaps=[(0, 150), (1780, 1932)]) * 255).astype(np.uint8))
    for name, img, size in (("noise_x-t5", noise, (1024, 683)), ("strip_x-t5", picture, (1024, 683)),
                            ("noise_26mp", noise.crop((0, 0, 1560, 1040)), (1024, 683)),
                            ("noise_1px", noise.crop((0, 0, 1025, 768)), (1024, 767)),
                            ("noise_wide", noise, (1024, 1288)), ("noise_tall", noise, (1932, 683))):
        c.resize(name, img, size)


def camera_jpeg(path: Path, size, gaps, grain: float, tint, polarity="negative", seed=0) -> None:
    """A strip as a camera JPEG: the synthetic strip blown up to sensor size, with film
    grain at the pixel level, 4:2:2 like the X-T5's."""
    w, h = size
    small = strip(1024, round(1024 * h / w), gaps=gaps, polarity=polarity, seed=seed)
    big = np.asarray(Image.fromarray(small, "F").resize(size, Image.Resampling.BICUBIC))
    rng = np.random.default_rng(seed)
    if grain:
        big = big + rng.normal(0, grain, big.shape).astype(np.float32)
    rgb = np.clip(big[:, :, None] * np.array(tint, dtype=np.float32), 0, 1)
    Image.fromarray((rgb * 255).astype(np.uint8)).save(path, quality=95, subsampling=1)


NEUTRAL, ORANGE = (1.0, 1.0, 1.0), (1.0, 0.72, 0.5)     # B&W film; color negative's orange mask


def jpeg_cases(c: Cases, real: list[Path], width: float, gap: float | None) -> None:
    xt5, x26 = (7728, 5152), (6240, 4160)
    shots = [("xt5_clean", xt5, [(0, 80), (944, 1024)], 0.0, NEUTRAL, None),
             ("xt5_grain", xt5, [(0, 80), (944, 1024)], 0.03, NEUTRAL, None),
             ("xt5_grain_orange", xt5, [(0, 80), (944, 1024)], 0.03, ORANGE, 864),
             ("xt5_heavy_grain", xt5, [(40, 120), (984, 1024)], 0.08, ORANGE, 864),
             ("xt5_one_gap", xt5, [(0, 100)], 0.03, ORANGE, 864),
             ("xt5_wide_run", xt5, [(170, 400), (812, 850)], 0.03, NEUTRAL, 600),
             ("xt5_no_gap", xt5, [], 0.03, ORANGE, 864),
             ("26mp_grain", x26, [(0, 80), (944, 1024)], 0.03, ORANGE, 864),
             ("6mp_full_decode", (3000, 2000), [(0, 80), (944, 1024)], 0.03, NEUTRAL, 864)]
    for name, size, gaps, grain, tint, expected in shots:
        path = c.folder / f"{name}.jpg"
        camera_jpeg(path, size, gaps, grain, tint)
        c.jpeg("shot", name, path, expected=expected)
    path = c.folder / "xt5_slide.jpg"
    camera_jpeg(path, xt5, [(0, 80), (944, 1024)], 0.03, NEUTRAL, polarity="positive")
    c.jpeg("shot", "xt5_slide", path, polarity="positive")
    for name, tint in (("liveview_neutral", NEUTRAL), ("liveview_orange", ORANGE)):
        path = c.folder / f"{name}.jpg"
        camera_jpeg(path, (1024, 768), [(0, 80), (944, 1024)], 0.008, tint)
        c.jpeg("preview", name, path)
    for i, path in enumerate(real):
        c.jpeg("shot", f"real{i}_{path.stem}", path.resolve())
        c.jpeg("shot", f"real{i}_{path.stem}_cal", path.resolve(), expected=width, gap=gap)


# ---------------------------------------------------------------- comparing

def same_detection(py: dict, rs: dict) -> bool:
    return py["status"] == rs["status"] and py["gaps"] == rs["gaps"]


def diff(a, b) -> float:
    return 0.0 if a is None and b is None else abs(a - b)


def report(c: Cases, results: list[dict]) -> bool:
    ok = True
    by_kind: dict[str, list] = {}
    for case, py, rs in zip(c.manifest, c.python, results):
        by_kind.setdefault(case["kind"], []).append((case, py, rs))

    print("\n1. Same pixels in, same answer out")
    cases = by_kind["detect"]
    wrong = [case["name"] for case, py, rs in cases if not same_detection(py, rs)]
    statuses = {}
    for _, py, _ in cases:
        statuses[py["status"]] = statuses.get(py["status"], 0) + 1
    print(f"   detect_frame: {len(cases)} pictures ({statuses}); "
          f"status and gaps differ on {len(wrong)} {wrong or ''}")
    print(f"     largest offset difference {max(diff(py['offset_px'], rs['offset_px']) for _, py, rs in cases if same_detection(py, rs)):.2g} px, "
          f"width {max(diff(py['frame_width_px'], rs['frame_width_px']) for _, py, rs in cases if same_detection(py, rs)):.2g} px")
    ok &= not wrong
    shifts = [(case["name"], py["shift"], rs["shift"]) for case, py, rs in by_kind["shift"]]
    worst = max(shifts, key=lambda s: abs(s[1] - s[2]))
    print(f"   measure_shift: {len(shifts)} pairs; largest difference "
          f"{abs(worst[1] - worst[2]):.2g} px ({worst[0]}: {worst[1]:.5f} vs {worst[2]:.5f})")
    ok &= abs(worst[1] - worst[2]) < 0.01

    print("\n2. Bicubic resize against Pillow")
    for case, py, _ in by_kind["resize"]:
        rust = (c.folder / f"{case['name']}.rust").read_bytes()
        same = rust == py["bytes"]
        ok &= same
        print(f"   {case['name']:<12} {case['w']}x{case['h']} -> {case['out_w']}x{case['out_h']}: "
              f"{'identical' if same else 'DIFFERENT'}")

    print("\n3. Reading a camera JPEG (levels are 1/255; thresholds: "
          f"mean within {BASE_MARGIN * 255:.1f} levels of the base, std under {GAP_MAX_STD * 255:.1f})")
    print(f"   {'picture':<22}{'size':>11} {'pixels: max':>12} {'mean':>6} {'bias':>7} "
          f"{'col mean':>9} {'col std':>8}  status py/rust     offset py/rust")
    for case, py, rs in by_kind.get("shot", []) + by_kind.get("preview", []):
        a = py["image"]
        if a.shape != (rs["h"], rs["w"]):
            print(f"   {case['name']:<22} SIZE DIFFERS: {a.shape[::-1]} vs {rs['w']}x{rs['h']}")
            ok = False
            continue
        b = np.fromfile(c.folder / f"{case['name']}.rust", dtype="<f4").reshape(a.shape)
        d = (b.astype(np.float64) - a) * 255
        (ma, sa), (mb, sb) = _profiles(a, py["polarity"]), _profiles(b, py["polarity"])
        same = same_detection(py, rs)
        ok &= same

        def offset(r):
            return "-" if r["offset_px"] is None else f"{r['offset_px']:+.2f}"
        print(f"   {case['name']:<22}{a.shape[1]:>6}x{a.shape[0]:<4} {np.abs(d).max():>12.0f} "
              f"{np.abs(d).mean():>6.3f} {d.mean():>+7.3f} {np.abs(mb - ma).max() * 255:>9.3f} "
              f"{np.abs(sb - sa).max() * 255:>8.3f}  {py['status'] + '/' + rs['status']:<17} "
              f"{offset(py)} / {offset(rs)}{'' if same else '   GAPS OR STATUS DIFFER'}")
    return ok


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--jpeg", type=Path, action="append", default=[],
                    help="a real camera shot to add to part 3 (repeatable)")
    ap.add_argument("--width", type=float, default=864,
                    help="frame width in the 1024 px picture, for the real shots (calibration.json)")
    ap.add_argument("--gap", type=float, help="gap width in the 1024 px picture, for the real shots")
    args = ap.parse_args()
    with tempfile.TemporaryDirectory(prefix="film-scanner-parity-") as tmp:
        cases = Cases(Path(tmp))
        print("making the pictures and running the Python reference on them...")
        synthetic_cases(cases)
        jpeg_cases(cases, args.jpeg, args.width, args.gap)
        (cases.folder / "manifest.json").write_text(json.dumps(cases.manifest))
        print(f"running the app's code on {len(cases.manifest)} cases...")
        subprocess.run(["cargo", "run", "--release", "--quiet", "--example", "parity", "--", tmp],
                       cwd=ROOT, check=True)
        ok = report(cases, json.loads((cases.folder / "results.json").read_text()))
    print("\nSAME" if ok else "\nDIFFERENT")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())

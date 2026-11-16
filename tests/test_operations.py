import json

import numpy as np
import pytest

from film_scanner.centering import Calibration
from film_scanner.detect import detect_frame
from film_scanner.operations import (CalibrationError, annotate, calibrate, test_shot,
                                     transport_test)
from tests.rig import Rig

test_shot.__test__ = False          # an operation named test_*, not a pytest test


def test_calibrate_records_format():
    rig = Rig(px_per_step=0.5)
    cal = calibrate(rig.camera, rig.arduino, "negative", "6x7")
    assert cal.format == "6x7"
    assert cal.px_per_step == pytest.approx(0.5, abs=0.02)


def test_calibrate_refuses_tiny_shift():
    rig = Rig(px_per_step=0.0)
    with pytest.raises(CalibrationError):
        calibrate(rig.camera, rig.arduino, "negative", "35mm")


def test_old_calibration_without_format_loads(tmp_path):
    p = tmp_path / "c.json"
    p.write_text(json.dumps({"px_per_step": 0.5, "frame_width_px": 772}))
    cal = Calibration.load(p)
    assert (cal.px_per_step, cal.format) == (0.5, None)


def test_transport_test_moves_forward_then_back():
    rig = Rig()
    transport_test(rig.arduino)
    assert rig.arduino.moves == [20, -20]
    assert rig.arduino.position == 0


def test_test_shot_returns_image_and_detection():
    rig = Rig()
    img, d = test_shot(rig.camera, "negative", Calibration(0.5, 772))
    assert img.ndim == 2 and d.status == "ok"


def test_annotate_tells_the_gaps_used_from_the_others():
    from tests.synth import strip
    img = strip(gaps=[(0, 80), (300, 320), (944, 1024)])     # (300, 320): a stripe in the picture
    out = annotate(img, detect_frame(img, expected_width_px=864))
    y = img.shape[0] // 2
    assert out.getpixel((0, y)) == (255, 0, 0)               # the frame's gaps: red
    assert out.getpixel((1023, y)) == (255, 0, 0)
    assert out.getpixel((300, y)) == (150, 120, 120)         # the stripe: faint
    assert out.getpixel((80, y)) == (0, 255, 0)              # the frame's edges: green


def test_annotate_returns_rgb_image_of_same_size():
    rig = Rig()
    img = rig.camera.preview()
    out = annotate(img, detect_frame(img))
    assert out.mode == "RGB" and out.size == (img.shape[1], img.shape[0])


def test_existing_files_with_brackets_in_the_name(tmp_path):
    from film_scanner.operations import existing_files
    (tmp_path / "Paris [2024]_01.RAF").write_bytes(b"x")
    assert existing_files(tmp_path, "Paris [2024]", 1, 3) == [tmp_path / "Paris [2024]_01.RAF"]


def test_calibrate_works_out_the_frame_width_when_no_frame_is_whole(tmp_path):
    # The pressure frame hides the gaps of a centered frame: calibration never sees a
    # whole frame, so the width comes from the format and the measured scale instead.
    from film_scanner.formats import FORMATS
    from tests.synth import strip
    a = strip(gaps=[(250, 350)])                      # one gap only: no whole frame
    shots = iter([a, np.roll(a, 100, axis=1)])        # 200 steps later, 100 px further
    camera = type("Cam", (), {"preview": lambda self: next(shots)})()
    cal = calibrate(camera, Rig().arduino, "negative", "35mm")
    fmt = FORMATS["35mm"]
    assert cal.px_per_step == pytest.approx(0.5, abs=0.01)
    assert cal.frame_width_px == pytest.approx(0.5 * fmt.steps_per_mm * fmt.frame_mm, rel=0.02)
    # it must be saveable: measure_shift used to hand back a numpy float32 here
    cal.save(tmp_path / "calibration.json")
    assert json.loads((tmp_path / "calibration.json").read_text())["px_per_step"] == pytest.approx(0.5, abs=0.01)

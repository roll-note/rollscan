import numpy as np
import pytest

from film_scanner.detect import detect_frame, measure_shift
from tests.synth import strip


def test_centered_frame():
    d = detect_frame(strip(gaps=[(0, 80), (944, 1024)]))
    assert d.status == "ok"
    assert abs(d.offset_px) < 2
    assert abs(d.frame_width_px - 864) < 4


def test_frame_shifted_right():
    d = detect_frame(strip(gaps=[(40, 120), (984, 1024)]))
    assert d.status == "ok"
    assert d.offset_px == pytest.approx(40, abs=2)


def test_positive_polarity():
    img = strip(gaps=[(0, 80), (944, 1024)], polarity="positive")
    d = detect_frame(img, polarity="positive")
    assert d.status == "ok"
    assert abs(d.offset_px) < 2


def test_thin_shadow_band_is_not_a_gap():
    img = strip(gaps=[(0, 80), (944, 1024)])
    h = img.shape[0]
    img[int(0.30 * h):int(0.60 * h), 500:560] = 0.88   # thin, bright patch inside the frame
    d = detect_frame(img)
    assert d.status == "ok"
    assert abs(d.offset_px) < 2


def test_single_gap_uses_expected_width():
    d = detect_frame(strip(gaps=[(0, 100)]), expected_width_px=864)
    assert d.status == "partial"
    assert d.offset_px == pytest.approx(20, abs=3)


def test_single_gap_without_expected_width_is_none():
    d = detect_frame(strip(gaps=[(0, 100)]))
    assert d.status == "none"


def test_blank_backlight_is_empty():
    rng = np.random.default_rng(1)
    img = np.clip(0.9 + rng.normal(0, 0.02, (768, 1024)), 0, 1).astype(np.float32)
    assert detect_frame(img).status == "empty"


@pytest.mark.parametrize("shift", [37, -23])
def test_measure_shift(shift):
    a = strip(gaps=[(0, 80), (944, 1024)])
    b = np.roll(a, shift, axis=1)
    assert measure_shift(a, b) == pytest.approx(shift, abs=0.5)


def test_full_height_thin_band_rejected_with_expected_width():
    # A near-base stripe inside the picture (dark doorway, night sky) spanning the rows
    # the detector looks at: bright and even, so it looks like a gap.
    img = strip(gaps=[(0, 80), (944, 1024)])
    img[:, 300:320] = 0.9
    d = detect_frame(img, expected_width_px=864)
    assert d.status == "ok"
    assert abs(d.offset_px) < 2
    assert abs(d.frame_width_px - 864) < 4

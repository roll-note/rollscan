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


def test_bright_run_wider_than_any_gap_is_not_used():
    # Thin negative: the left of the picture is as clear as the base and merges with the gap
    # into one wide run, whose edge is not where the picture starts. The right gap is right.
    d = detect_frame(strip(gaps=[(170, 400), (812, 850)]), expected_width_px=600)
    assert d.status == "partial"
    assert d.offset_px == pytest.approx(0, abs=3)


def test_lone_gap_implying_a_frame_far_off_center_is_not_trusted():
    # More likely a bright stripe in the picture than a gap: say so rather than move the
    # film by a third of a frame.
    d = detect_frame(strip(gaps=[(600, 640)]), expected_width_px=864)
    assert d.status == "none"


def test_lone_gaps_that_disagree_are_ambiguous():
    # not a frame width apart, and each puts the frame somewhere else near the center
    d = detect_frame(strip(gaps=[(60, 100), (900, 940)]), expected_width_px=700)
    assert d.status == "none"


def test_single_gap_without_expected_width_is_none():
    d = detect_frame(strip(gaps=[(0, 100)]))
    assert d.status == "none"


def test_blank_backlight_is_empty():
    rng = np.random.default_rng(1)
    img = np.clip(0.9 + rng.normal(0, 0.008, (768, 1024)), 0, 1).astype(np.float32)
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


def test_measure_shift_returns_a_plain_float():
    # numpy float32 can't be written to JSON (the calibration file)
    a = strip(gaps=[(250, 350)])
    assert type(measure_shift(a, np.roll(a, 37, axis=1))) is float


def test_measure_shift_ignores_the_mask():
    # The pressure frame's window is black and stays put while the film moves under it.
    # On a thin, low-contrast negative its edges outweigh the picture in the profile.
    a = 0.6 + 0.15 * (strip(gaps=[(0, 80), (944, 1024)]) - 0.5)
    b = np.roll(a, -120, axis=1)
    for img in (a, b):
        img[:, :20] = 0.0
        img[:, 1004:] = 0.0
    assert measure_shift(a, b) == pytest.approx(-120, abs=0.5)


def test_bright_low_contrast_negative_has_no_false_gaps():
    # A thin negative (shade, night): the picture is nearly as bright as the bare base,
    # and some of its columns are smooth. Measured on a real X-T5 shot at 1024 px: bare base
    # varies by about 0.01 along a column, the smoothest picture columns by 0.03 or more.
    img = strip(gaps=[(0, 60), (964, 1024)], noise=0.008)
    rng = np.random.default_rng(1)
    r0, r1 = int(0.15 * 768), int(0.85 * 768)
    img[r0:r1, 60:964] = 0.62 + 0.25 * (img[r0:r1, 60:964] - 0.45)    # high-key, flat
    img[r0:r1, 300:340] = rng.normal(0.85, 0.035, (r1 - r0, 40))       # a smooth bright patch
    d = detect_frame(img)
    assert d.gaps == [(0, 60), (964, 1024)]
    assert d.status == "ok" and abs(d.offset_px) < 2


def test_smooth_sky_is_not_a_gap():
    # A clear sky on a negative is dense: smooth like the bare base, but clearly darker.
    # Measured on a real shot: base 0.73, sky 0.66-0.69, both varying by 0.02 or less.
    img = strip(gaps=[(0, 60)], noise=0.008)
    img[:, 0:60] = 0.73 + np.random.default_rng(2).normal(0, 0.003, (768, 60))
    r0, r1 = int(0.15 * 768), int(0.85 * 768)
    img[r0:r1, 60:400] = 0.675 + np.random.default_rng(3).normal(0, 0.012, (r1 - r0, 340))
    d = detect_frame(img, expected_width_px=900)
    assert d.gaps == [(0, 60)]
    assert d.status == "partial" and abs(d.offset_px - (60 + 450 - 512)) < 2

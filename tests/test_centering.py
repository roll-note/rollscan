from film_scanner.centering import Calibration, PitchTracker, center_frame
from tests.rig import Rig

CAL = Calibration(px_per_step=0.5, frame_width_px=772)


def test_centers_offset_frame():
    rig = Rig(start_offset_px=60)
    r = center_frame(rig.camera, rig.arduino, CAL, "negative")
    assert r.status == "centered"
    assert abs(rig.nearest_offset()) <= 4
    assert r.corrections <= 3


def test_backlash_rig_still_converges():
    rig = Rig(start_offset_px=-60)
    r = center_frame(rig.camera, rig.arduino, CAL, "negative")
    assert r.status == "centered"
    assert abs(rig.nearest_offset()) <= 4


def test_empty_preview():
    rig = Rig(start_offset_px=-5000)        # strip is out of view
    r = center_frame(rig.camera, rig.arduino, CAL, "negative")
    assert r.status == "empty"
    assert r.corrections == 0


def test_failed_detection():
    rig = Rig(undetectable={0})
    r = center_frame(rig.camera, rig.arduino, CAL, "negative")
    assert r.status == "failed"


def test_pitch_tracker_median():
    t = PitchTracker(1630)
    for s in (1640, 1650, 1645):
        t.record(s)
    assert t.next_steps == 1645


def test_pitch_tracker_rejects_outlier():
    t = PitchTracker(1630)
    t.record(3260)
    assert t.next_steps == 1630


def test_calibration_roundtrip(tmp_path):
    p = tmp_path / "cal.json"
    CAL.save(p)
    assert Calibration.load(p) == CAL

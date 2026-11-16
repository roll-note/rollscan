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


# --- scan_strip -------------------------------------------------------------------

from film_scanner.centering import scan_strip  # noqa: E402
from film_scanner.formats import FORMATS  # noqa: E402


def run_scan(rig, frames, tmp_path, cal=CAL, ask=None, tracker=None):
    asked = []

    def ask_manual(i):
        asked.append(i)
        return ask(i) if ask else True

    tracker = tracker or PitchTracker(FORMATS["35mm"].pitch_steps)
    paths = scan_strip(rig.camera, rig.arduino, cal, FORMATS["35mm"], frames, tmp_path, "roll",
                       "negative", ask_manual, log=lambda m: None, tracker=tracker)
    return paths, asked, tracker


def test_scan_captures_all_frames(tmp_path):
    rig = Rig(pitch_steps=1660, n_frames=5, start_offset_px=30)
    paths, asked, _ = run_scan(rig, 5, tmp_path)
    assert len(rig.camera.captured) == 5
    assert all(abs(off) <= 4 for _, off in rig.camera.captured)
    assert [p.name for p in paths] == [f"roll_{i:02d}.RAF" for i in range(1, 6)]
    assert asked == []


def test_pitch_adapts(tmp_path):
    rig = Rig(pitch_steps=1660, n_frames=5)
    _, _, tracker = run_scan(rig, 5, tmp_path)
    assert abs(tracker.next_steps - 1660) <= 4


def test_scan_stops_at_empty(tmp_path):
    rig = Rig(pitch_steps=1660, n_frames=3)
    _, asked, _ = run_scan(rig, 6, tmp_path)
    assert len(rig.camera.captured) == 3
    assert asked == []


def test_scan_does_not_recapture_previous_frame(tmp_path):
    # Framed wide: after the last frame a sliver of it is still in view, so the
    # view is not "empty" and detection points back at the frame already shot.
    cal = Calibration(px_per_step=0.4, frame_width_px=600)
    rig = Rig(px_per_step=0.4, pitch_steps=1660, frame_px=600, n_frames=3)
    run_scan(rig, 6, tmp_path, cal=cal)
    assert len(rig.camera.captured) == 3


def test_failed_detection_asks_user(tmp_path):
    rig = Rig(pitch_steps=1660, n_frames=3, undetectable={1})
    _, asked, _ = run_scan(rig, 3, tmp_path)
    assert asked == [2]
    assert len(rig.camera.captured) == 3


def test_manual_abort_stops_scan(tmp_path):
    rig = Rig(pitch_steps=1660, n_frames=3, undetectable={1})
    run_scan(rig, 3, tmp_path, ask=lambda i: False)
    assert len(rig.camera.captured) == 1


def test_large_slip_with_one_gap_in_view_asks_the_user(tmp_path):
    # The film slips 700 steps (~350 px) after the 2nd capture. Only one gap is in view and
    # the frame could be on either side of it; the gap facing the center isn't proof (a bright
    # stripe in a thin negative looks the same), so the scanner asks instead of guessing.
    rig = Rig(pitch_steps=1660, n_frames=6)

    def slip(n):
        if n == 2:
            rig.film_pos += 700
    rig.on_capture = slip

    def line_up(n):                  # the user centers the frame by hand
        rig.film_pos -= rig.nearest_offset() / rig.px_per_step
        return True
    _, asked, tracker = run_scan(rig, 5, tmp_path, ask=line_up)
    assert asked == [3]
    assert all(abs(off) <= 4 for _, off in rig.camera.captured)
    assert abs(tracker.next_steps - 1660) <= 4


def test_large_correction_not_recorded_in_pitch(tmp_path):
    # Both gaps in view: a slip is corrected without help, and not learned as the pitch.
    rig = Rig(pitch_steps=1660, n_frames=6, frame_px=600)

    def slip(n):
        if n == 2:
            rig.film_pos += 400
    rig.on_capture = slip
    cal = Calibration(px_per_step=0.5, frame_width_px=600)
    _, asked, tracker = run_scan(rig, 5, tmp_path, cal=cal)
    assert asked == []
    assert all(abs(off) <= 4 for _, off in rig.camera.captured)
    assert abs(tracker.next_steps - 1660) <= 4


def test_blank_frame_mid_strip_is_skipped(tmp_path):
    # Framed tight enough that a blank frame fills the whole view: detection says "empty".
    cal = Calibration(px_per_step=0.6, frame_width_px=900)
    rig = Rig(px_per_step=0.6, pitch_steps=1660, frame_px=900, n_frames=5, blank={2})
    _, asked, _ = run_scan(rig, 5, tmp_path, cal=cal)
    assert len(rig.camera.captured) == 4
    assert all(abs(off) <= 4 for _, off in rig.camera.captured)
    assert asked == []


def test_unconverged_frame_asks_user(tmp_path):
    # Stale calibration: corrections are a quarter of what's needed, never converges.
    rig = Rig(pitch_steps=1660, n_frames=1, start_offset_px=100)
    _, asked, _ = run_scan(rig, 1, tmp_path, cal=Calibration(px_per_step=2.0, frame_width_px=772))
    assert asked == [1]


def test_frame_button_press_is_warned(tmp_path):
    rig = Rig(pitch_steps=1660, n_frames=3)
    logs = []

    def press(n):
        if n == 1:
            rig.arduino.clicks += 1
    rig.on_capture = press
    tracker = PitchTracker(1630)
    scan_strip(rig.camera, rig.arduino, CAL, FORMATS["35mm"], 3, tmp_path, "roll", "negative",
               lambda i: True, log=logs.append, tracker=tracker)
    assert any("FRAME" in m for m in logs)


def test_start_sets_file_numbering(tmp_path):
    rig = Rig(pitch_steps=1660, n_frames=2)
    paths = scan_strip(rig.camera, rig.arduino, CAL, FORMATS["35mm"], 2, tmp_path, "roll",
                       "negative", lambda i: True, log=lambda m: None, start=7)
    assert [p.name for p in paths] == ["roll_07.RAF", "roll_08.RAF"]



def test_manual_alignment_is_reshot_before_keeping(tmp_path):
    # After the user jogs the film by hand, the last centering shot is stale:
    # a fresh one must be taken before the frame is kept.
    rig = Rig(pitch_steps=1660, n_frames=3, undetectable={1})
    events = []
    preview, capture = rig.camera.preview, rig.camera.capture
    rig.camera.preview = lambda: (events.append("preview"), preview())[1]
    rig.camera.capture = lambda stem: (events.append("capture"), capture(stem))[1]
    scan_strip(rig.camera, rig.arduino, CAL, FORMATS["35mm"], 3, tmp_path, "roll", "negative",
               lambda i: events.append("ask") or True, log=lambda m: None)
    i = events.index("ask")
    assert events[i:i + 3] == ["ask", "preview", "capture"]


def test_center_result_carries_image():
    rig = Rig()
    r = center_frame(rig.camera, rig.arduino, CAL, "negative")
    assert r.image is not None and r.image.ndim == 2


def test_should_stop_ends_scan_between_frames(tmp_path):
    rig = Rig(pitch_steps=1660, n_frames=5)
    scan_strip(rig.camera, rig.arduino, CAL, FORMATS["35mm"], 5, tmp_path, "roll", "negative",
               lambda i: True, log=lambda m: None,
               should_stop=lambda: len(rig.camera.captured) >= 2)
    assert len(rig.camera.captured) == 2


def test_should_stop_after_pause_skips_the_shot(tmp_path):
    rig = Rig(pitch_steps=1660, n_frames=3, undetectable={1})
    stop = []
    scan_strip(rig.camera, rig.arduino, CAL, FORMATS["35mm"], 3, tmp_path, "roll", "negative",
               lambda i: stop.append(True) or True, log=lambda m: None,
               should_stop=lambda: bool(stop))
    assert len(rig.camera.captured) == 1


def test_on_frame_reports_each_kept_frame(tmp_path):
    rig = Rig(pitch_steps=1660, n_frames=3)
    seen = []
    scan_strip(rig.camera, rig.arduino, CAL, FORMATS["35mm"], 3, tmp_path, "roll", "negative",
               lambda i: True, log=lambda m: None,
               on_frame=lambda n, files, result: seen.append((n, len(files), result.image is not None)))
    assert seen == [(1, 1, True), (2, 1, True), (3, 1, True)]

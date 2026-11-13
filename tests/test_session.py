import time

import pytest

from film_scanner.app.devices import Port
from film_scanner.app.session import Busy, NotAvailable, Session
from film_scanner.arduino import ArduinoError
from film_scanner.centering import Calibration
from film_scanner.settings import SettingsStore
from tests.rig import Rig

ARDUINO = [Port("/dev/ttyACM0", "Arduino Uno", True)]


def make_session(tmp_path, rig, camera=True, ports=ARDUINO, calibrated="35mm", **settings):
    store = SettingsStore(tmp_path / "settings.json")
    store.update(out_dir=str(tmp_path / "scans"), **settings)
    cal_path = tmp_path / "calibration.json"
    if calibrated:
        Calibration(0.5, 772, calibrated).save(cal_path)
    s = Session(store, cal_path, make_camera=lambda: rig.camera,
                make_arduino=lambda port: rig.arduino, list_ports=lambda: ports,
                detect_camera=lambda: "Fake camera" if camera else None)
    s.refresh()
    return s


def wait_for_state(s, *states, timeout=10):
    end = time.time() + timeout
    while time.time() < end:
        if s.state in states:
            return
        time.sleep(0.01)
    raise AssertionError(f"state stayed {s.state!r}, expected {states}: {s.message}")


def test_starts_without_camera_and_allows_transport_test(tmp_path):
    rig = Rig()
    s = make_session(tmp_path, rig, camera=False)
    snap = s.snapshot()
    assert snap["camera"] is None and snap["arduino"] == "/dev/ttyACM0"
    s.start("transport_test")
    wait_for_state(s, "idle")
    assert rig.arduino.moves == [20, -20]


def test_camera_actions_need_camera(tmp_path):
    s = make_session(tmp_path, Rig(), camera=False)
    for op in ("test_shot", "calibrate", "scan"):
        with pytest.raises(NotAvailable, match="camera"):
            s.start(op)


def test_transport_test_needs_the_arduino(tmp_path):
    s = make_session(tmp_path, Rig(), ports=[])
    with pytest.raises(NotAvailable, match="scanner"):
        s.start("transport_test")


def test_transport_test_logs_what_to_check(tmp_path):
    s = make_session(tmp_path, Rig())
    s.start("transport_test")
    wait_for_state(s, "idle")
    texts = [e.get("text", "") for e in s.events_after(0, 0)]
    assert any("GND" in t and "jumper" in t for t in texts)


def test_scan_runs_and_emits_frame_events(tmp_path):
    rig = Rig(pitch_steps=1630, n_frames=3)
    s = make_session(tmp_path, rig, frames=3)
    s.start("scan")
    wait_for_state(s, "idle")
    frames = [e["n"] for e in s.events_after(0, 0) if e["type"] == "frame"]
    assert frames == [1, 2, 3]
    assert s.latest_jpeg()[:2] == b"\xff\xd8"


def test_scan_pause_then_shoot(tmp_path):
    rig = Rig(pitch_steps=1630, n_frames=3, undetectable={1})
    s = make_session(tmp_path, rig, frames=3)
    s.start("scan")
    wait_for_state(s, "waiting_for_user")
    assert s.snapshot()["waiting"]["n"] == 2
    s.move("small", 1)                      # jogging is allowed while paused
    s.shoot()
    wait_for_state(s, "idle")
    assert len(rig.camera.captured) == 3


def test_scan_pause_then_stop(tmp_path):
    rig = Rig(pitch_steps=1630, n_frames=3, undetectable={1})
    s = make_session(tmp_path, rig, frames=3)
    s.start("scan")
    wait_for_state(s, "waiting_for_user")
    s.stop()
    wait_for_state(s, "idle")
    assert len(rig.camera.captured) == 1


def test_stop_mid_scan(tmp_path):
    rig = Rig(pitch_steps=1630, n_frames=5)
    s = make_session(tmp_path, rig, frames=5)
    rig.on_capture = lambda n: s.stop() if n == 1 else None
    s.start("scan")
    wait_for_state(s, "idle")
    assert len(rig.camera.captured) == 1


def test_second_start_while_busy_is_refused(tmp_path):
    rig = Rig(pitch_steps=1630, n_frames=3, undetectable={1})
    s = make_session(tmp_path, rig, frames=3)
    s.start("scan")
    wait_for_state(s, "waiting_for_user")
    with pytest.raises(Busy):
        s.start("transport_test")
    assert not s.quit_allowed()
    s.stop()
    wait_for_state(s, "idle")
    assert s.quit_allowed()


def test_scan_needs_calibration(tmp_path):
    s = make_session(tmp_path, Rig(), calibrated=None)
    with pytest.raises(NotAvailable, match="[Cc]alibrate"):
        s.start("scan")


def test_scan_refuses_existing_files(tmp_path):
    s = make_session(tmp_path, Rig(), frames=3)
    (tmp_path / "scans").mkdir()
    (tmp_path / "scans" / "roll_02.RAF").write_bytes(b"earlier")
    with pytest.raises(NotAvailable, match="roll_02"):
        s.start("scan")


def test_calibration_mismatch_reported(tmp_path):
    s = make_session(tmp_path, Rig(), calibrated="35mm", film="120", frame="6x7")
    cal = s.snapshot()["calibration"]
    assert (cal["format"], cal["matches_selection"]) == ("35mm", False)


def test_arduino_error_sets_error_state_and_refresh_recovers(tmp_path):
    rig = Rig()
    s = make_session(tmp_path, rig)
    real_move = type(rig.arduino).move

    def broken(self, steps):
        raise ArduinoError("no answer from the Arduino after M20")
    type(rig.arduino).move = broken
    try:
        s.start("transport_test")
        wait_for_state(s, "error")
        assert "no answer" in s.message
        assert s.snapshot()["arduino"] is None
    finally:
        type(rig.arduino).move = real_move
    s.refresh()
    assert s.state == "idle" and s.snapshot()["arduino"] == "/dev/ttyACM0"

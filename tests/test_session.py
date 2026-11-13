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


# --- final review fixes --------------------------------------------------------

def test_unexpected_error_does_not_leave_app_stuck(tmp_path, monkeypatch):
    import film_scanner.operations as ops
    s = make_session(tmp_path, Rig())
    monkeypatch.setattr(ops, "test_shot", lambda *a, **k: (_ for _ in ()).throw(ValueError("bad calibration")))
    s.start("test_shot")
    wait_for_state(s, "error")
    assert "bad calibration" in s.message and s.quit_allowed()
    monkeypatch.undo()
    s.refresh()
    assert s.state == "idle"


def test_nudge_failure_during_pause_ends_the_scan(tmp_path):
    rig = Rig(pitch_steps=1630, n_frames=3, undetectable={1})
    s = make_session(tmp_path, rig, frames=3)
    s.start("scan")
    wait_for_state(s, "waiting_for_user")
    real_move = type(rig.arduino).move
    type(rig.arduino).move = lambda self, steps: (_ for _ in ()).throw(ArduinoError("unplugged"))
    try:
        s.move("small", 1)
        wait_for_state(s, "error")
        time.sleep(0.5)                     # give the scan thread time to finish
        assert s.state == "error" and s.snapshot()["waiting"] is None
    finally:
        type(rig.arduino).move = real_move
    s.refresh()
    assert s.state == "idle"
    s.start("transport_test")
    wait_for_state(s, "idle")


def test_shoot_waits_for_a_nudge_in_progress(tmp_path):
    import threading
    rig = Rig(pitch_steps=1630, n_frames=3, undetectable={1})
    s = make_session(tmp_path, rig, frames=3)
    s.start("scan")
    wait_for_state(s, "waiting_for_user")
    real_move = type(rig.arduino).move
    done = {}

    def slow_move(self, steps):
        time.sleep(0.4)
        real_move(self, steps)
        done["move"] = time.time()
    type(rig.arduino).move = slow_move
    try:
        t = threading.Thread(target=s.move, args=("small", 1))
        t.start()
        time.sleep(0.05)
        s.shoot()
        done["shoot"] = time.time()
        t.join()
    finally:
        type(rig.arduino).move = real_move
    assert done["shoot"] >= done["move"]
    wait_for_state(s, "idle")


def test_port_change_refused_while_scanning(tmp_path):
    rig = Rig(pitch_steps=1630, n_frames=3, undetectable={1})
    s = make_session(tmp_path, rig, frames=3)
    s.start("scan")
    wait_for_state(s, "waiting_for_user")
    with pytest.raises(Busy):
        s.set_port("/dev/ttyACM1")
    assert s.snapshot()["arduino"] == "/dev/ttyACM0"
    s.stop()
    wait_for_state(s, "idle")


def test_move_a_whole_frame_follows_the_format(tmp_path):
    from film_scanner.formats import FORMATS
    rig = Rig()
    s = make_session(tmp_path, rig, film="120", frame="6x7")
    s.move("frame", 1)
    s.move("frame", -1)
    assert rig.arduino.moves == [FORMATS["6x7"].pitch_steps, -FORMATS["6x7"].pitch_steps]

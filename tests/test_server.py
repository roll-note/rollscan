import json

import pytest
from fastapi.testclient import TestClient

from film_scanner.app.server import build_config, create_app, format_sse, run
from tests.rig import Rig
from tests.test_session import make_session, wait_for_state


@pytest.fixture
def setup(tmp_path):
    def make(rig=None, **kw):
        rig = rig or Rig()
        session = make_session(tmp_path, rig, **kw)
        quits = []
        client = TestClient(create_app(session, on_quit=lambda: quits.append(True)),
                            base_url="http://127.0.0.1:8765")
        return client, session, rig, quits
    return make


def test_ping(setup):
    client, *_ = setup()
    assert client.get("/api/ping").json() == {"app": "film-scanner"}


def test_state_snapshot(setup):
    client, *_ = setup()
    state = client.get("/api/state").json()
    assert state["state"] == "idle" and state["arduino"] == "/dev/ttyACM0"
    assert state["settings"]["format"] == "35mm"


def test_settings_put_validates(setup):
    client, *_ = setup()
    assert client.put("/api/settings", json={"film": "120"}).json()["settings"]["frame"] == "6x45"
    r = client.put("/api/settings", json={"frame": "panoramic"})
    assert r.status_code == 400 and "frame size" in r.json()["error"]


def test_transport_test_without_camera(setup):
    client, session, rig, _ = setup(camera=False)
    assert client.post("/api/transport-test").status_code == 200
    wait_for_state(session, "idle")
    assert rig.arduino.moves == [20, -20]


def test_test_shot_without_camera_is_409_with_reason(setup):
    client, *_ = setup(camera=False)
    r = client.post("/api/test-shot")
    assert r.status_code == 409 and "camera" in r.json()["error"]


def test_second_operation_while_busy_is_refused(setup):
    client, session, rig, _ = setup(Rig(pitch_steps=1630, n_frames=3, undetectable={1}), frames=3)
    assert client.post("/api/scan/start").status_code == 200
    wait_for_state(session, "waiting_for_user")
    r = client.post("/api/transport-test")
    assert r.status_code == 409
    client.post("/api/scan/stop")
    wait_for_state(session, "idle")


def test_quit_during_scan_is_refused(setup):
    client, session, rig, quits = setup(Rig(pitch_steps=1630, n_frames=3, undetectable={1}), frames=3)
    client.post("/api/scan/start")
    wait_for_state(session, "waiting_for_user")
    assert client.post("/api/quit").status_code == 409
    client.post("/api/scan/stop")
    wait_for_state(session, "idle")
    assert client.post("/api/quit").status_code == 200


def test_events_after_scan(setup):
    client, session, *_ = setup(Rig(pitch_steps=1630, n_frames=2), frames=2)
    client.post("/api/scan/start")
    wait_for_state(session, "idle")
    events = client.get("/api/events/poll", params={"after": 0, "timeout": 0}).json()
    assert [e["n"] for e in events if e["type"] == "frame"] == [1, 2]
    assert client.get("/api/image.jpg").headers["content-type"] == "image/jpeg"


def test_move_endpoint(setup):
    client, session, rig, _ = setup()
    assert client.post("/api/move", json={"size": "small", "direction": -1}).status_code == 200
    assert rig.arduino.moves == [-20]
    assert client.post("/api/move", json={"size": "huge", "direction": 1}).status_code == 409


def test_folder_browser(setup, tmp_path):
    client, *_ = setup()
    (tmp_path / "scans").mkdir()
    listing = client.get("/api/folders", params={"path": str(tmp_path)}).json()
    assert "scans" in listing["folders"]
    created = client.post("/api/folders", json={"path": str(tmp_path), "name": "roll42"}).json()
    assert "roll42" in created["folders"]


def test_format_sse():
    assert format_sse({"id": 3, "type": "log", "text": "hi"}) == \
        'id: 3\ndata: {"id": 3, "type": "log", "text": "hi"}\n\n'


def test_page_is_served(setup):
    client, *_ = setup()
    r = client.get("/")
    assert r.status_code == 200 and "Film Scanner" in r.text


def test_server_binds_localhost_only(setup):
    client, session, *_ = setup()
    assert build_config(create_app(session, on_quit=lambda: None), 8765).host == "127.0.0.1"


def test_second_launch_opens_browser_instead_of_starting(tmp_path):
    opened, served = [], []
    code = run(8765, open_browser=True, log_path=tmp_path / "app.log",
               is_running_fn=lambda port: True, open_url=opened.append,
               serve=lambda config: served.append(config), make_session=lambda: None)
    assert code == 0 and opened == ["http://127.0.0.1:8765/"] and served == []


def test_foreign_origin_refused(setup):
    client, session, rig, _ = setup()
    r = client.post("/api/transport-test", headers={"Origin": "http://evil.example"})
    assert r.status_code == 403 and rig.arduino.moves == []


def test_foreign_host_refused(setup):
    client, *_ = setup()
    assert client.get("/api/state", headers={"Host": "evil.example:8765"}).status_code == 403


def test_page_origin_allowed(setup):
    client, session, *_ = setup()
    r = client.post("/api/transport-test", headers={"Origin": "http://localhost:8765"})
    assert r.status_code == 200
    wait_for_state(session, "idle")


def test_quit_does_not_wait_for_open_tabs(setup):
    client, session, *_ = setup()
    assert build_config(create_app(session, on_quit=lambda: None), 8765).timeout_graceful_shutdown <= 3

import pytest

from film_scanner.centering import Calibration
from film_scanner.cli import main
from tests.rig import Rig


def rig_factory(rig):
    return lambda port: (rig.camera, rig.arduino)


def test_scan_without_calibration_exits_1(tmp_path, capsys):
    code = main(["scan", "35mm", "3", "--out", str(tmp_path)],
                make_rig=rig_factory(Rig()), cal_path=tmp_path / "missing.json")
    assert code == 1
    assert "film-scanner calibrate" in capsys.readouterr().out


def test_unknown_format_rejected(tmp_path):
    with pytest.raises(SystemExit) as e:
        main(["scan", "110", "3"], make_rig=rig_factory(Rig()), cal_path=tmp_path / "c.json")
    assert e.value.code == 2


def test_calibrate_refuses_tiny_shift(tmp_path):
    cal = tmp_path / "c.json"
    code = main(["calibrate"], make_rig=rig_factory(Rig(px_per_step=0.0)), cal_path=cal)
    assert code == 1
    assert not cal.exists()


def test_calibrate_saves_px_per_step_and_frame_width(tmp_path):
    cal = tmp_path / "c.json"
    assert main(["calibrate"], make_rig=rig_factory(Rig(px_per_step=0.5)), cal_path=cal) == 0
    c = Calibration.load(cal)
    assert c.px_per_step == pytest.approx(0.5, abs=0.02)
    assert c.frame_width_px == pytest.approx(772, abs=4)


def test_scan_runs_with_calibration(tmp_path):
    cal = tmp_path / "c.json"
    Calibration(0.5, 772).save(cal)
    rig = Rig(pitch_steps=1630, n_frames=3)
    code = main(["scan", "35mm", "3", "--out", str(tmp_path), "--name", "t"],
                make_rig=rig_factory(rig), cal_path=cal)
    assert code == 0
    assert [stem.name for stem, _ in rig.camera.captured] == ["t_01", "t_02", "t_03"]


def test_preview_writes_annotated_png(tmp_path, capsys):
    out = tmp_path / "p.png"
    assert main(["preview", "--out", str(out)], make_rig=rig_factory(Rig()),
                cal_path=tmp_path / "missing.json") == 0
    assert out.exists()
    assert "ok" in capsys.readouterr().out


def test_scan_refuses_to_overwrite(tmp_path, capsys):
    cal = tmp_path / "c.json"
    Calibration(0.5, 772).save(cal)
    (tmp_path / "roll_02.RAF").write_bytes(b"earlier scan")
    rig = Rig(n_frames=3)
    code = main(["scan", "35mm", "3", "--out", str(tmp_path)], make_rig=rig_factory(rig),
                cal_path=cal)
    assert code == 1
    assert "--start" in capsys.readouterr().out
    assert rig.camera.captured == []
    assert (tmp_path / "roll_02.RAF").read_bytes() == b"earlier scan"


def test_hardware_error_is_reported_not_raised(tmp_path, capsys):
    from film_scanner.arduino import ArduinoError
    cal = tmp_path / "c.json"
    Calibration(0.5, 772).save(cal)
    rig = Rig(n_frames=3)

    def fail(steps):
        raise ArduinoError("no answer from the Arduino after M1630")
    rig.arduino.move = fail
    code = main(["scan", "35mm", "3", "--out", str(tmp_path)], make_rig=rig_factory(rig),
                cal_path=cal)
    assert code == 1
    assert "no answer from the Arduino" in capsys.readouterr().out


def test_camera_is_closed_after_a_command(tmp_path):
    rig = Rig()
    closed = []
    rig.camera.close = lambda: closed.append(True)
    main(["preview", "--out", str(tmp_path / "p.png")], make_rig=rig_factory(rig),
         cal_path=tmp_path / "missing.json")
    assert closed == [True]


def test_default_camera_centers_from_shots():
    from film_scanner.camera import Gphoto2ShotCamera
    from film_scanner.cli import default_camera
    assert isinstance(default_camera(), Gphoto2ShotCamera)


def test_cli_calibrate_format_flag(tmp_path):
    cal = tmp_path / "c.json"
    assert main(["calibrate", "--format", "6x6"], make_rig=rig_factory(Rig(px_per_step=0.5)),
                cal_path=cal) == 0
    assert Calibration.load(cal).format == "6x6"


def test_app_subcommand_starts_the_server(monkeypatch):
    import film_scanner.app.server as server
    calls = []
    monkeypatch.setattr(server, "run", lambda **kw: calls.append(kw) or 0)
    assert main(["app", "--no-browser", "--listen-port", "9999"]) == 0
    assert calls[0]["port"] == 9999 and calls[0]["open_browser"] is False

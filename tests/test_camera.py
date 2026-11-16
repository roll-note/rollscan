import subprocess
from pathlib import Path

import numpy as np
import pytest
from PIL import Image

from film_scanner.camera import CameraError, Gphoto2Camera, Gphoto2ShotCamera


class FakeRunner:
    """Stands in for subprocess.run: records argv, writes what gphoto2 would write."""

    def __init__(self, returncode=0, stderr="", outputs=(".jpg",), stdout="", size=(1024, 768),
                 write_on_error=False):
        self.calls, self.returncode, self.stderr, self.outputs = [], returncode, stderr, outputs
        self.stdout, self.size, self.write_on_error = stdout, size, write_on_error

    def __call__(self, argv, **kw):
        self.calls.append(argv)
        if (self.returncode == 0 or self.write_on_error) and "--filename" in argv:
            name = Path(argv[argv.index("--filename") + 1])
            if "--capture-preview" in argv:      # real gphoto2 adds a thumb_ prefix to previews
                name = name.with_name("thumb_" + name.name)
            for ext in self.outputs:
                path = Path(str(name).replace(".%C", ext))
                w, h = self.size
                Image.fromarray(np.full((h, w), 200, np.uint8)).save(path, "JPEG")
        return subprocess.CompletedProcess(argv, self.returncode, self.stdout, self.stderr)


def test_preview_command_and_image(tmp_path):
    run = FakeRunner()
    img = Gphoto2Camera(runner=run, tmp_dir=tmp_path).preview()
    argv = run.calls[-1]
    assert argv[:2] == ["gphoto2", "--capture-preview"]
    assert "--force-overwrite" in argv
    assert img.shape == (768, 1024)
    assert img.dtype == np.float32 and abs(img.mean() - 200 / 255) < 0.01


def test_capture_returns_written_files(tmp_path):
    run = FakeRunner(outputs=(".RAF", ".JPG"))
    files = Gphoto2Camera(runner=run, tmp_dir=tmp_path).capture(tmp_path / "roll_01")
    assert run.calls[-1][:2] == ["gphoto2", "--capture-image-and-download"]
    assert run.calls[-1][run.calls[-1].index("--filename") + 1] == str(tmp_path / "roll_01.%C")
    assert sorted(f.name for f in files) == ["roll_01.JPG", "roll_01.RAF"]


def test_gphoto2_failure_raises_with_stderr(tmp_path):
    run = FakeRunner(returncode=1, stderr="*** Error: No camera found. ***")
    with pytest.raises(CameraError, match="No camera found"):
        Gphoto2Camera(runner=run, tmp_dir=tmp_path).preview()


def test_preview_never_reads_a_stale_image(tmp_path):
    cam = Gphoto2Camera(runner=FakeRunner(), tmp_dir=tmp_path)
    cam.preview()
    cam._run_proc = FakeRunner(outputs=())          # gphoto2 succeeds but writes nothing
    with pytest.raises(CameraError, match="no preview"):
        cam.preview()


def test_capture_deletes_the_shot_from_the_camera(tmp_path):
    # In USB tether mode the X-T5 holds every shot in its own memory until it is deleted,
    # and refuses to shoot (0xa002) once about 12 RAW+JPEG pairs have piled up there.
    run = FakeRunner(outputs=(".raf", ".jpg"))
    Gphoto2Camera(runner=run, tmp_dir=tmp_path).capture(tmp_path / "roll_01")
    assert "--keep" not in run.calls[-1]


def test_capture_keeps_the_download_when_deleting_from_the_camera_fails(tmp_path):
    run = FakeRunner(returncode=1, outputs=(".raf", ".jpg"), write_on_error=True,
                     stderr="*** Error (-1: 'Unspecified error') ***")
    files = Gphoto2Camera(runner=run, tmp_dir=tmp_path).capture(tmp_path / "roll_01")
    assert sorted(f.name for f in files) == ["roll_01.jpg", "roll_01.raf"]


CAPTURE_REFUSED = "*** Error ***\n(null)\nERROR: Could not capture image.\nERROR: Could not capture.\n"


def test_capture_refused_by_the_camera_says_so(tmp_path):
    # gphoto2 exits 0 when the camera refuses to shoot: only its output tells
    run = FakeRunner(outputs=(), stderr=CAPTURE_REFUSED)
    with pytest.raises(CameraError, match="refused to take the picture"):
        Gphoto2Camera(runner=run, tmp_dir=tmp_path).capture(tmp_path / "roll_01")


def test_capture_without_files_raises(tmp_path):
    run = FakeRunner(outputs=())
    with pytest.raises(CameraError, match="no file"):
        Gphoto2Camera(runner=run, tmp_dir=tmp_path).capture(tmp_path / "roll_01")


GET_CONFIG = """Label: Live View Size
Readonly: 0
Type: RADIO
Current: {}
Choice: 0 XGA
Choice: 1 VGA
Choice: 2 QVGA
END
"""


def test_setup_leaves_live_view_size_alone_when_already_set(tmp_path):
    # The X-T5 refuses to set liveviewsize (0xa002) even to its current value.
    run = FakeRunner(stdout=GET_CONFIG.format("XGA"))
    Gphoto2Camera(runner=run, tmp_dir=tmp_path).setup()
    assert run.calls == [["gphoto2", "--get-config", "liveviewsize"]]


def test_setup_changes_live_view_size_when_different(tmp_path):
    run = FakeRunner(stdout=GET_CONFIG.format("VGA"))
    Gphoto2Camera(runner=run, tmp_dir=tmp_path).setup()
    assert run.calls[-1] == ["gphoto2", "--set-config-value", "liveviewsize=XGA"]


# --- shot camera: centers from real photos (X-T5 live view dies after a capture) ---

def shot_camera(tmp_path, **kw):
    run = FakeRunner(outputs=(".raf", ".jpg"), size=(2048, 1365), **kw)
    return Gphoto2ShotCamera(runner=run, tmp_dir=tmp_path / "shots"), run


def test_shot_preview_returns_downscaled_jpeg(tmp_path):
    cam, run = shot_camera(tmp_path)
    img = cam.preview()
    assert run.calls[-1][:2] == ["gphoto2", "--capture-image-and-download"]
    assert img.shape[1] == 1024
    assert abs(img.shape[0] - 683) <= 1


def test_capture_keeps_the_last_shot(tmp_path):
    cam, run = shot_camera(tmp_path)
    cam.preview()
    files = cam.capture(tmp_path / "roll_01")
    assert len(run.calls) == 1                       # no second exposure
    assert sorted(f.name for f in files) == ["roll_01.jpg", "roll_01.raf"]
    assert all(f.exists() for f in files)
    assert list((tmp_path / "shots").glob("*")) == []


def test_new_shot_discards_the_unkept_one(tmp_path):
    cam, _ = shot_camera(tmp_path)
    cam.preview()
    cam.preview()
    assert len(list((tmp_path / "shots").glob("*"))) == 2     # one shot: .raf + .jpg


def test_capture_without_shot_takes_one(tmp_path):
    cam, run = shot_camera(tmp_path)
    files = cam.capture(tmp_path / "roll_01")
    assert len(run.calls) == 1
    assert sorted(f.name for f in files) == ["roll_01.jpg", "roll_01.raf"]


def test_shot_without_jpeg_raises(tmp_path):
    cam = Gphoto2ShotCamera(runner=FakeRunner(outputs=(".raf",)), tmp_dir=tmp_path / "shots")
    with pytest.raises(CameraError, match="JPEG"):
        cam.preview()


def test_close_removes_the_unkept_shot(tmp_path):
    cam, _ = shot_camera(tmp_path)
    cam.preview()
    cam.close()
    assert list((tmp_path / "shots").glob("*")) == []

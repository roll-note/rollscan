import subprocess
from pathlib import Path

import numpy as np
import pytest
from PIL import Image

from film_scanner.camera import CameraError, Gphoto2Camera


class FakeRunner:
    """Stands in for subprocess.run: records argv, writes what gphoto2 would write."""

    def __init__(self, returncode=0, stderr="", outputs=(".jpg",)):
        self.calls, self.returncode, self.stderr, self.outputs = [], returncode, stderr, outputs

    def __call__(self, argv, **kw):
        self.calls.append(argv)
        if self.returncode == 0 and "--filename" in argv:
            name = argv[argv.index("--filename") + 1]
            for ext in self.outputs:
                path = Path(name.replace(".%C", ext))
                Image.fromarray(np.full((768, 1024), 200, np.uint8)).save(path, "JPEG")
        return subprocess.CompletedProcess(argv, self.returncode, "", self.stderr)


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

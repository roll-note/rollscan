"""Fujifilm X-T5 (or any gphoto2 camera) driven through the gphoto2 command line.

Camera setup: USB tether shooting mode, manual focus, manual exposure.
"""
import subprocess
import tempfile
from pathlib import Path

import numpy as np

from film_scanner.detect import load_gray


class CameraError(RuntimeError):
    pass


class Gphoto2Camera:
    def __init__(self, runner=subprocess.run, tmp_dir: Path | None = None,
                 liveview_size: str = "XGA"):
        self._run_proc = runner
        self._tmp = Path(tmp_dir) if tmp_dir else Path(tempfile.mkdtemp(prefix="film-scanner-"))
        self.liveview_size = liveview_size

    def _run(self, *args: str) -> None:
        argv = ["gphoto2", *args]
        p = self._run_proc(argv, capture_output=True, text=True)
        if p.returncode != 0:
            raise CameraError(f"{' '.join(argv)} failed: {(p.stderr or p.stdout).strip()}")

    def setup(self) -> None:
        """Largest live-view size (XGA 1024x768 on the X-T5): more pixels to find gaps with."""
        self._run("--set-config-value", f"liveviewsize={self.liveview_size}")

    def preview(self) -> np.ndarray:
        path = self._tmp / "preview.jpg"
        self._run("--capture-preview", "--filename", str(path), "--force-overwrite")
        return load_gray(path)

    def capture(self, stem: Path) -> list[Path]:
        stem = Path(stem)
        self._run("--capture-image-and-download", "--filename", f"{stem}.%C", "--force-overwrite")
        return sorted(stem.parent.glob(f"{stem.name}.*"))

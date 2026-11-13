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

    def _run(self, *args: str) -> str:
        argv = ["gphoto2", *args]
        p = self._run_proc(argv, capture_output=True, text=True)
        if p.returncode != 0:
            raise CameraError(f"{' '.join(argv)} failed: {(p.stderr or p.stdout).strip()}")
        return p.stdout or ""

    def setup(self) -> None:
        """Largest live-view size (XGA 1024x768 on the X-T5): more pixels to find gaps with.
        Only set when different: the X-T5 refuses the set (0xa002) even to the current value."""
        out = self._run("--get-config", "liveviewsize")
        current = next((line.split(":", 1)[1].strip() for line in out.splitlines()
                        if line.startswith("Current:")), None)
        if current != self.liveview_size:
            self._run("--set-config-value", f"liveviewsize={self.liveview_size}")

    def preview(self) -> np.ndarray:
        path = self._tmp / "preview.jpg"
        written = path.with_name("thumb_" + path.name)   # gphoto2 adds this prefix to previews
        for p in (path, written):
            p.unlink(missing_ok=True)                     # never re-read an old preview
        self._run("--capture-preview", "--filename", str(path), "--force-overwrite")
        for p in (written, path):
            if p.exists():
                return load_gray(p)
        raise CameraError("gphoto2 reported success but saved no preview image")

    def capture(self, stem: Path) -> list[Path]:
        """Shoot and download (RAW + JPEG on the X-T5). --keep leaves a copy on the card:
        without it gphoto2 tries to delete the shot from the card and can fail doing so."""
        stem = Path(stem)
        self._run("--capture-image-and-download", "--keep", "--filename", f"{stem}.%C",
                  "--force-overwrite")
        files = sorted(stem.parent.glob(f"{stem.name}.*"))
        if not files:
            raise CameraError(f"gphoto2 reported success but no file was saved for {stem.name}")
        return files

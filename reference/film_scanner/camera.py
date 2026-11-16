"""Fujifilm X-T5 (or any gphoto2 camera) driven through the gphoto2 command line.

Camera setup: USB tether shooting mode, manual focus, manual exposure.
"""
import shutil
import subprocess
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image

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
        """Shoot, download (RAW + JPEG on the X-T5) and delete the shot from the camera.

        In USB tether mode the X-T5 holds every shot in its own memory until the computer
        deletes it, and refuses to shoot (0xa002) once about 12 RAW+JPEG pairs pile up.
        Unplugging it empties that memory."""
        stem = Path(stem)
        argv = ["gphoto2", "--capture-image-and-download", "--filename", f"{stem}.%C",
                "--force-overwrite"]
        p = self._run_proc(argv, capture_output=True, text=True)
        files = sorted(stem.parent.glob(f"{stem.name}.*"))
        if files:
            return files                  # downloaded: a failed delete afterwards doesn't matter
        output = f"{p.stderr or ''}\n{p.stdout or ''}".strip()
        if "Could not capture" in output:   # gphoto2 still exits 0 when the camera refuses
            raise CameraError("The camera refused to take the picture. Unplug its USB cable for "
                              "a few seconds (that empties its memory), then press Refresh.")
        if p.returncode != 0:
            raise CameraError(f"{' '.join(argv)} failed: {output}")
        raise CameraError(f"gphoto2 reported success but no file was saved for {stem.name}")

    def close(self) -> None:
        pass


class Gphoto2ShotCamera(Gphoto2Camera):
    """Centers from real photos instead of live view.

    On the X-T5, live view over USB stops working after the first capture until the
    camera is unplugged, but captures keep working. So `preview()` takes a real shot and
    returns its JPEG (scaled to `analysis_width`), and `capture()` keeps that last shot,
    with no second exposure. A shot that isn't kept is deleted when the next one is taken.
    Needs RAW+JPEG or JPEG; use the electronic shutter to spare the mechanical one.
    """

    def __init__(self, runner=subprocess.run, tmp_dir: Path | None = None,
                 analysis_width: int = 1024):
        super().__init__(runner=runner, tmp_dir=tmp_dir)
        self._tmp.mkdir(parents=True, exist_ok=True)
        self.analysis_width = analysis_width
        self._shot: list[Path] = []          # files of the last shot, not kept yet
        self._count = 0

    def setup(self) -> None:
        pass                                 # live-view size is irrelevant: shots are analysed

    def _discard(self) -> None:
        for f in self._shot:
            f.unlink(missing_ok=True)
        self._shot = []

    def preview(self) -> np.ndarray:
        self._discard()
        self._count += 1
        self._shot = Gphoto2Camera.capture(self, self._tmp / f"shot_{self._count:04d}")
        jpeg = next((f for f in self._shot if f.suffix.lower() in (".jpg", ".jpeg")), None)
        if jpeg is None:
            raise CameraError("the camera saved no JPEG: set image quality to RAW+JPEG (or JPEG)")
        with Image.open(jpeg) as im:
            im.draft("L", (self.analysis_width, self.analysis_width))   # fast scaled JPEG decode
            im = im.convert("L")
            if im.width > self.analysis_width:
                im = im.resize((self.analysis_width,
                                round(im.height * self.analysis_width / im.width)))
            return np.asarray(im, dtype=np.float32) / 255.0

    def capture(self, stem: Path) -> list[Path]:
        if not self._shot:
            self.preview()
        stem = Path(stem)
        kept = []
        for f in self._shot:
            dest = stem.with_name(stem.name + f.suffix)
            shutil.move(f, dest)
            kept.append(dest)
        self._shot = []
        return sorted(kept)

    def close(self) -> None:
        self._discard()

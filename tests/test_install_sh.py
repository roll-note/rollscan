import os
import shutil
import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]


def test_dry_run_changes_nothing(tmp_path):
    env = {**os.environ, "HOME": str(tmp_path)}
    r = subprocess.run(["bash", str(ROOT / "install.sh"), "--dry-run"], env=env,
                       capture_output=True, text=True, timeout=60)
    assert r.returncode == 0, r.stdout + r.stderr
    assert list(tmp_path.iterdir()) == []                 # nothing written
    out = r.stdout
    assert "gphoto2" in out and "uv" in out
    assert str(tmp_path / ".local" / "share" / "film-scanner") in out
    assert "film-scanner.desktop" in out or "WSL" in out


def test_refuses_to_install_over_home(tmp_path):
    env = {**os.environ, "HOME": str(tmp_path), "FILM_SCANNER_HOME": str(tmp_path)}
    r = subprocess.run(["bash", str(ROOT / "install.sh"), "--dry-run"], env=env,
                       capture_output=True, text=True, timeout=60)
    assert r.returncode != 0 and "refusing" in (r.stdout + r.stderr).lower()


@pytest.mark.skipif(not shutil.which("uvx"), reason="uvx not available")
def test_shellcheck_clean():
    r = subprocess.run(["uvx", "--from", "shellcheck-py", "shellcheck", str(ROOT / "install.sh")],
                       capture_output=True, text=True, timeout=300)
    assert r.returncode == 0, r.stdout + r.stderr


def test_dry_run_under_wsl_adds_camera_access(tmp_path):
    env = {**os.environ, "HOME": str(tmp_path), "FILM_SCANNER_ASSUME_WSL": "1"}
    r = subprocess.run(["bash", str(ROOT / "install.sh"), "--dry-run"], env=env,
                       capture_output=True, text=True, timeout=60)
    assert r.returncode == 0, r.stdout + r.stderr
    assert "udev" in r.stdout and "04cb" in r.stdout

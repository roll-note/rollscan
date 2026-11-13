import subprocess
from pathlib import Path

import pytest

from film_scanner.app.folders import create_folder, list_folders, open_folder, to_local_path


def test_list_folders_hides_dotfiles_and_files(tmp_path):
    for d in ("b", "a", ".hidden"):
        (tmp_path / d).mkdir()
    (tmp_path / "file.txt").write_text("x")
    listing = list_folders(tmp_path)
    assert listing["folders"] == ["a", "b"]
    assert listing["path"] == str(tmp_path)
    assert listing["parent"] == str(tmp_path.parent)


def test_create_folder(tmp_path):
    assert create_folder(tmp_path, "Roll 42") == tmp_path / "Roll 42"
    assert (tmp_path / "Roll 42").is_dir()


@pytest.mark.parametrize("name", ["", "..", "a/b", "."])
def test_create_folder_rejects_bad_names(tmp_path, name):
    with pytest.raises(ValueError):
        create_folder(tmp_path, name)


def test_home_is_expanded():
    assert to_local_path("~/scans", wsl=False) == Path.home() / "scans"


def test_windows_path_translated_under_wsl():
    calls = []

    def run(argv, **kw):
        calls.append(argv)
        return subprocess.CompletedProcess(argv, 0, "/mnt/c/Users/e/Pictures\n", "")
    assert to_local_path(r"C:\Users\e\Pictures", wsl=True, runner=run) == Path("/mnt/c/Users/e/Pictures")
    assert calls[0][:2] == ["wslpath", "-u"]


@pytest.mark.parametrize("platform,wsl,program", [("linux", False, "xdg-open"),
                                                   ("darwin", False, "open"),
                                                   ("linux", True, "explorer.exe")])
def test_open_folder_command_per_platform(tmp_path, platform, wsl, program):
    started = []
    run = lambda argv, **kw: subprocess.CompletedProcess(argv, 0, "C:\\x\n", "")
    open_folder(tmp_path, platform, wsl, popen=lambda argv, **kw: started.append(argv), runner=run)
    assert started[0][0] == program

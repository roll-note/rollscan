"""Choosing the scans folder from a web page, which can't use the system's folder picker."""
import subprocess
from pathlib import Path, PureWindowsPath


def list_folders(path: Path) -> dict:
    path = Path(path).expanduser().resolve()
    folders = sorted(p.name for p in path.iterdir()
                     if p.is_dir() and not p.name.startswith("."))
    parent = path.parent if path.parent != path else None
    return {"path": str(path), "parent": str(parent) if parent else None, "folders": folders}


def create_folder(parent: Path, name: str) -> Path:
    name = name.strip()
    if not name or name in (".", "..") or "/" in name or "\\" in name:
        raise ValueError("a folder name can't be empty or contain / or \\")
    new = Path(parent).expanduser() / name
    new.mkdir(parents=False, exist_ok=True)
    return new


def to_local_path(text: str, wsl: bool, runner=subprocess.run) -> Path:
    """A path typed by the user. Under WSL2, a Windows path (C:\\...) is translated."""
    text = text.strip()
    if wsl and PureWindowsPath(text).drive:
        out = runner(["wslpath", "-u", text], capture_output=True, text=True, timeout=10).stdout
        return Path(out.strip())
    return Path(text).expanduser()


def open_folder(path: Path, platform: str, wsl: bool, popen=subprocess.Popen,
                runner=subprocess.run) -> None:
    """Show the folder in the system's file manager."""
    if wsl:
        win = runner(["wslpath", "-w", str(path)], capture_output=True, text=True,
                     timeout=10).stdout.strip()
        popen(["explorer.exe", win])
    elif platform == "darwin":
        popen(["open", str(path)])
    else:
        popen(["xdg-open", str(path)])

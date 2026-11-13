"""Scan settings the app remembers between sessions (~/.config/film-scanner/settings.json)."""
import json
import subprocess
from dataclasses import asdict, dataclass, field, fields
from pathlib import Path
from typing import Callable

DEFAULT_SETTINGS = Path.home() / ".config" / "film-scanner" / "settings.json"

# film -> frame sizes it can be scanned at, first = default
FILMS: dict[str, list[str]] = {
    "35mm": ["standard", "panoramic"],
    "120": ["6x45", "6x6", "6x7", "6x9"],
}
_KEYS = {("35mm", "standard"): "35mm", ("35mm", "panoramic"): "pano"}
POLARITIES = ("negative", "positive")

# frames on a typical roll, used as the starting frame count for each format.
# Panoramic depends on the camera: 21 is an XPan on a 36-exposure roll.
USUAL_FRAMES = {"35mm": 36, "pano": 21, "6x45": 15, "6x6": 12, "6x7": 10, "6x9": 8}


def format_key(film: str, frame: str) -> str:
    """The format name used by formats.FORMATS and the CLI."""
    if frame not in FILMS.get(film, []):
        raise ValueError(f"{frame!r} is not a frame size for {film!r} film")
    return _KEYS.get((film, frame), frame)


def is_wsl() -> bool:
    try:
        return "microsoft" in Path("/proc/version").read_text().lower()
    except OSError:
        return False


def _windows_pictures() -> Path | None:
    """The Windows user's Pictures folder, seen from WSL2."""
    try:
        profile = subprocess.run(["cmd.exe", "/c", "echo %USERPROFILE%"], capture_output=True,
                                 text=True, timeout=10).stdout.strip()
        unix = subprocess.run(["wslpath", "-u", profile], capture_output=True, text=True,
                              timeout=10).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return None
    return Path(unix) / "Pictures" if unix else None


def default_out_dir(is_wsl: bool | None = None,
                    windows_pictures: Callable[[], Path | None] = _windows_pictures) -> Path:
    if is_wsl is None:
        is_wsl = globals()["is_wsl"]()
    if is_wsl:
        pictures = windows_pictures()
        if pictures is not None:
            return pictures / "Film scans"      # where a Windows user looks for pictures
    return Path.home() / "Pictures" / "film-scans"


@dataclass
class Settings:
    film: str = "35mm"
    frame: str = "standard"
    polarity: str = "negative"
    name: str = "roll"
    out_dir: str = field(default_factory=lambda: str(default_out_dir()))
    frames: int = 36
    start: int = 1
    port: str | None = None

    @property
    def format(self) -> str:
        return format_key(self.film, self.frame)


def _validate(s: Settings) -> None:
    if s.film not in FILMS:
        raise ValueError(f"unknown film {s.film!r}")
    format_key(s.film, s.frame)
    if s.polarity not in POLARITIES:
        raise ValueError(f"unknown film type {s.polarity!r}")
    if not isinstance(s.frames, int) or not 1 <= s.frames <= 99:
        raise ValueError("frames must be a number from 1 to 99")
    if not isinstance(s.start, int) or s.start < 1:
        raise ValueError("the first frame number must be 1 or more")
    if not isinstance(s.name, str) or not s.name.strip() or "/" in s.name:
        raise ValueError("the roll name can't be empty or contain '/'")
    if not isinstance(s.out_dir, str) or not s.out_dir.strip():
        raise ValueError("choose a folder for the scans")
    if s.port is not None and not isinstance(s.port, str):
        raise ValueError("invalid port")


class SettingsStore:
    def __init__(self, path: Path = DEFAULT_SETTINGS):
        self.path = Path(path)

    def load(self) -> Settings:
        """Saved settings; anything missing, unknown or invalid falls back to the default."""
        s = Settings()
        try:
            data = json.loads(self.path.read_text())
        except (OSError, ValueError):
            return s
        if not isinstance(data, dict):
            return s
        # film and frame only make sense together, so they are taken (or dropped) as a pair
        groups = [("film", "frame")] + [(f.name,) for f in fields(Settings)
                                        if f.name not in ("film", "frame")]
        for group in groups:
            present = {k: data[k] for k in group if k in data}
            if not present:
                continue
            trial = Settings(**{**asdict(s), **present})
            try:
                _validate(trial)
            except (ValueError, TypeError):
                continue
            s = trial
        return s

    def save(self, s: Settings) -> None:
        _validate(s)
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.path.write_text(json.dumps(asdict(s), indent=2))

    def update(self, **changes) -> Settings:
        """Apply changes, validate, save. Changing the film picks its first frame size if the
        current one doesn't fit."""
        current = self.load()
        unknown = set(changes) - {f.name for f in fields(Settings)}
        if unknown:
            raise ValueError(f"unknown setting(s): {', '.join(sorted(unknown))}")
        new = Settings(**{**asdict(current), **changes})
        if "film" in changes and "frame" not in changes and new.film in FILMS \
                and new.frame not in FILMS[new.film]:
            new.frame = FILMS[new.film][0]
        # follow the format's usual frame count, unless the user typed their own number
        # (any format's usual count counts as "not typed", e.g. 36 left over on panoramic)
        format_changed = (new.film, new.frame) != (current.film, current.frame)
        if format_changed and "frames" not in changes \
                and current.frames in USUAL_FRAMES.values():
            _validate(new)
            new.frames = USUAL_FRAMES[new.format]
        self.save(new)
        return new

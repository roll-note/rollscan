"""Film formats: how far to advance per frame, in motor steps."""
from dataclasses import dataclass

SPROCKET = 2038 / 47.5   # steps per mm, 35mm sprocket (10 teeth x 4.75 mm)
ROLLER = 2038 / 47.1     # steps per mm, 120 O-ring roller (15 mm across the O-rings)


@dataclass(frozen=True)
class Format:
    name: str
    pitch_mm: float       # advance per frame; the scanner refines it as it learns the camera
    steps_per_mm: float

    @property
    def pitch_steps(self) -> int:
        return round(self.pitch_mm * self.steps_per_mm)


FORMATS: dict[str, Format] = {f.name: f for f in (
    Format("35mm", 38.0, SPROCKET),
    Format("pano", 69.0, SPROCKET),
    Format("6x45", 46.0, ROLLER),
    Format("6x6", 62.0, ROLLER),
    Format("6x7", 75.0, ROLLER),
    Format("6x9", 90.0, ROLLER),
)}

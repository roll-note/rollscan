"""Film formats: how far to advance per frame, in motor steps."""
from dataclasses import dataclass

SPROCKET = 2038 / 47.5   # steps per mm, 35mm sprocket (10 teeth x 4.75 mm)
ROLLER = 2038 / 47.1     # steps per mm, 120 O-ring roller (15 mm across the O-rings)


@dataclass(frozen=True)
class Format:
    name: str
    pitch_mm: float       # advance per frame; the scanner refines it as it learns the camera
    steps_per_mm: float
    frame_mm: float       # picture width along the film (cameras vary by a millimetre or so)

    @property
    def pitch_steps(self) -> int:
        return round(self.pitch_mm * self.steps_per_mm)


FORMATS: dict[str, Format] = {f.name: f for f in (
    Format("35mm", 38.0, SPROCKET, 36.0),
    Format("pano", 69.0, SPROCKET, 65.0),
    Format("6x45", 46.0, ROLLER, 41.5),
    Format("6x6", 62.0, ROLLER, 56.0),
    Format("6x7", 75.0, ROLLER, 69.5),
    Format("6x9", 90.0, ROLLER, 84.0),
)}

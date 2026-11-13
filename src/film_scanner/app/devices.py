"""Finding the scanner's Arduino and the camera."""
import re
import subprocess
from dataclasses import dataclass

from serial.tools import list_ports as _list_ports

ARDUINO_VIDS = {0x2341, 0x2A03, 0x1A86}     # Arduino, Arduino.org, CH340 clones


@dataclass
class Port:
    device: str
    description: str
    is_arduino: bool


def list_ports(lister=_list_ports.comports) -> list[Port]:
    """Serial ports, Arduino-looking ones first."""
    ports = []
    for p in lister():
        if getattr(p, "vid", None) is None and (p.description or "n/a") == "n/a":
            continue          # built-in serial ports Linux always lists (/dev/ttyS0...)
        arduino = (getattr(p, "vid", None) in ARDUINO_VIDS
                   or "ttyACM" in p.device or "usbmodem" in p.device)
        ports.append(Port(p.device, p.description or "", arduino))
    return sorted(ports, key=lambda p: (not p.is_arduino, p.device))


def detect_camera(runner=subprocess.run) -> str | None:
    """The first camera gphoto2 sees, as its model name, or None."""
    try:
        out = runner(["gphoto2", "--auto-detect"], capture_output=True, text=True, timeout=15).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    lines = out.splitlines()
    for i, line in enumerate(lines):
        if line.startswith("---"):
            for row in lines[i + 1:]:
                if row.strip():
                    return re.split(r"\s{2,}", row.strip())[0]
            return None
    return None

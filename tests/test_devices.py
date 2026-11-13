import subprocess
from types import SimpleNamespace as NS

from film_scanner.app.devices import detect_camera, list_ports

AUTO_DETECT = """Model                          Port            
----------------------------------------------------------
Fuji Fujifilm X-T5             usb:008,018     
"""


def test_arduino_ports_listed_first():
    fake = [NS(device="/dev/ttyUSB1", description="FTDI USB serial", vid=0x0403),
            NS(device="/dev/ttyUSB0", description="USB Serial", vid=0x1A86),
            NS(device="/dev/ttyACM0", description="Arduino Uno", vid=0x2341)]
    ports = list_ports(lister=lambda: fake)
    assert [p.device for p in ports][:2] == ["/dev/ttyACM0", "/dev/ttyUSB0"]
    assert [p.is_arduino for p in ports] == [True, True, False]


def test_detect_camera_parses_model():
    run = lambda argv, **kw: subprocess.CompletedProcess(argv, 0, AUTO_DETECT, "")
    assert detect_camera(runner=run) == "Fuji Fujifilm X-T5"


def test_detect_camera_none_when_nothing_connected():
    out = AUTO_DETECT.splitlines()[0] + "\n" + AUTO_DETECT.splitlines()[1] + "\n"
    run = lambda argv, **kw: subprocess.CompletedProcess(argv, 0, out, "")
    assert detect_camera(runner=run) is None


def test_detect_camera_none_when_gphoto2_missing():
    def run(argv, **kw):
        raise FileNotFoundError("gphoto2")
    assert detect_camera(runner=run) is None


def test_legacy_serial_ports_hidden():
    fake = [NS(device=f"/dev/ttyS{i}", description="n/a", vid=None) for i in range(32)]
    fake.append(NS(device="/dev/ttyACM0", description="ttyACM0", vid=None))
    assert [p.device for p in list_ports(lister=lambda: fake)] == ["/dev/ttyACM0"]

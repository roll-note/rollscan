import pytest

from film_scanner.arduino import Arduino, ArduinoError


class FakeSerial:
    def __init__(self, lines=()):
        self.lines = list(lines)
        self.written = []

    def write(self, data):
        self.written.append(data)

    def readline(self):
        return self.lines.pop(0) if self.lines else b""

    def close(self):
        pass


def link(lines=()):
    fake = FakeSerial(lines)
    return Arduino(serial_factory=lambda *a, **k: fake, boot_wait=0), fake


def test_move_sends_command_and_waits_ok():
    a, s = link([b"OK\r\n"])
    a.move(1630)
    assert s.written == [b"M1630\n"]
    assert a.position == 1630


def test_move_ignores_click_lines():
    a, s = link([b"CLICK\r\n", b"OK\r\n"])
    a.move(20)
    assert a.position == 20


def test_move_timeout_raises():
    a, _ = link([])
    with pytest.raises(ArduinoError):
        a.move(20)


def test_backward_correction_finishes_forward():
    a, s = link([b"OK\r\n", b"OK\r\n"])
    a.move_settled(-25, backlash=30)
    assert s.written == [b"M-55\n", b"M30\n"]
    assert a.position == -25


def test_forward_correction_single_move():
    a, s = link([b"OK\r\n"])
    a.move_settled(12, backlash=30)
    assert s.written == [b"M12\n"]


def test_zero_move_sends_nothing():
    a, s = link([])
    a.move(0)
    a.move_settled(0, backlash=30)
    assert s.written == []
    assert a.position == 0


def test_move_counts_click_lines():
    a, _ = link([b"CLICK\r\n", b"OK\r\n"])
    a.move(20)
    assert a.clicks == 1

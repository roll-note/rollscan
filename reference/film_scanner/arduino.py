"""Serial link to the Arduino that moves the film (firmware/film_scanner)."""
import time

import serial


class ArduinoError(RuntimeError):
    pass


class Arduino:
    def __init__(self, port: str = "/dev/ttyACM0", serial_factory=serial.Serial,
                 boot_wait: float = 2.0):
        self._serial = serial_factory(port, 9600, timeout=30)
        time.sleep(boot_wait)          # opening the port restarts the Uno
        self.position = 0              # total steps moved since connecting
        self.clicks = 0                # FRAME button presses seen (each advances a frame by itself)

    def move(self, steps: int) -> None:
        """Lift the plate, move `steps` (negative = backwards), lower it; wait for OK."""
        if steps == 0:
            return
        self._serial.write(f"M{steps}\n".encode())
        while True:
            line = self._serial.readline()
            if not line:
                raise ArduinoError(f"no answer from the Arduino after M{steps}")
            if line.strip() == b"OK":
                break
            if line.strip() == b"CLICK":
                self.clicks += 1
            # anything else is noise: skip it
        self.position += steps

    def move_settled(self, steps: int, backlash: int, dead_start: int = 0) -> None:
        """Move the film by `steps`, so that the last motion is always forwards and what the
        rig loses on the way is made up for. Backwards: go back further by `backlash`, then
        come forwards by as much (what is lost turning round is lost twice and cancels out).
        Forwards: the first `dead_start` steps of a move don't move the film, so that many
        are added. `position` counts what the film was asked to move."""
        target = self.position + steps
        if steps < 0:
            self.move(steps - backlash)
            self.move(backlash)
        elif steps > 0:
            self.move(steps + dead_start)
        self.position = target

    def close(self) -> None:
        self._serial.close()

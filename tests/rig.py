"""A simulated scanner: film strip + motor with gear backlash + camera preview."""
from pathlib import Path

from film_scanner.arduino import Arduino
from tests.synth import strip


class FakeArduino(Arduino):
    """Real Arduino logic (position, move_settled) over a simulated motor that loses
    `slop` steps whenever it reverses, like the 28BYJ-48 gearbox."""

    def __init__(self, rig):
        self.position = 0
        self.clicks = 0
        self.rig = rig
        self.moves = []
        self._last_dir = 0

    def move(self, steps):
        if steps == 0:
            return
        d = 1 if steps > 0 else -1
        true = steps - d * self.rig.slop if self._last_dir and d != self._last_dir else steps
        self._last_dir = d
        self.rig.film_pos += true
        self.position += steps
        self.moves.append(steps)

    def close(self):
        pass


class FakeCamera:
    def __init__(self, rig):
        self.rig = rig
        self.captured = []        # (stem, offset of the frame nearest center at capture)

    def setup(self):
        pass

    def close(self):
        pass

    def preview(self):
        return self.rig.render()

    def capture(self, stem: Path):
        self.captured.append((stem, self.rig.nearest_offset()))
        if self.rig.on_capture:
            self.rig.on_capture(len(self.captured))
        return [Path(f"{stem}.RAF")]


class Rig:
    def __init__(self, px_per_step=0.5, pitch_steps=1630, frame_px=772, n_frames=3,
                 start_offset_px=0.0, slop=6, width=1024, height=768, undetectable=(), blank=()):
        self.px_per_step, self.pitch, self.frame_px = px_per_step, pitch_steps, frame_px
        self.n_frames, self.slop, self.w, self.h = n_frames, slop, width, height
        self.undetectable = set(undetectable)
        self.blank = set(blank)          # unexposed frames: bare base, like a gap
        # frame 0 starts start_offset_px right of center (px_per_step=0: a motor that does nothing)
        self.film_pos = start_offset_px / px_per_step if px_per_step else 0.0
        self.on_capture = None
        self.camera = FakeCamera(self)
        self.arduino = FakeArduino(self)

    def frame_x(self, k):                 # image x of frame k's center
        return self.w / 2 + (self.film_pos - k * self.pitch) * self.px_per_step

    def nearest(self):
        return min(range(self.n_frames), key=lambda k: abs(self.frame_x(k) - self.w / 2))

    def nearest_offset(self):
        return self.frame_x(self.nearest()) - self.w / 2

    def render(self):
        frames = [(self.frame_x(k) - self.frame_px / 2, self.frame_x(k) + self.frame_px / 2)
                  for k in range(self.n_frames) if k not in self.blank]
        visible = [f for f in frames if f[1] > 0 and f[0] < self.w]
        if not visible:
            return strip(self.w, self.h, gaps=[(0, self.w)])           # past the end of the strip
        if self.nearest() in self.undetectable and abs(self.nearest_offset()) < self.frame_px / 2:
            return strip(self.w, self.h, gaps=[])                       # no gap to be seen
        gaps, x = [], 0
        for x0, x1 in sorted(visible):
            if x0 > x:
                gaps.append((int(round(x)), int(round(x0))))
            x = max(x, x1)
        if x < self.w:
            gaps.append((int(round(x)), self.w))
        return strip(self.w, self.h, gaps=gaps)

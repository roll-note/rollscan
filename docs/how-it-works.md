# How it works

The scanner splits the job in two. The **Arduino** only moves film; it knows nothing
about pictures. The **computer** does the thinking: it drives the camera, finds the frame
in each shot, and tells the Arduino how far to move.

## The film transport

A 28BYJ-48 stepper turns a 10-tooth sprocket that engages the film's perforations:
47.5 mm of film per turn, about 2038 motor steps. A full 35mm frame (38 mm, 8
perforations) is about 1630 steps. For 120, which has no perforations, a roller with two
O-rings grips the film's margins instead; under each O-ring a printed leaf spring presses
the film against it.

Before every move, an SG90 servo lifts the pressure frame off the film. After the move
it lowers it again and waits half a second for vibrations to settle. The film is never
dragged under pressure.

The Arduino speaks a tiny serial protocol (9600 baud), each command answered with `OK`:

| Command | Effect |
|---|---|
| `M<steps>` | Lift, move that many steps (negative = backwards), lower |
| `F<steps>` | Set how far the FRAME button advances |
| `+` / `-` | Nudge the film about 0.5 mm |

## Finding the frame

Between two frames, a negative is unexposed: bare film base, the most transparent part
of the strip. In the backlit photo those columns are the **brightest**, and **evenly
bright from top to bottom**. An area inside a picture can be one or the other: a busy
thin shadow is nearly as bright but uneven, a clear sky is even but noticeably darker
(it's dense on the negative). Only the gap is both. For slides it's reversed: the gaps
are the darkest columns.

[`detect.rs`](../src/detect.rs) looks at the middle half of the rows,
away from the sprocket holes, and for each column measures its average brightness and
how much it varies. Columns that are both close to the brightest level and uniform are
gap columns; runs of them are gaps. Two gaps the right distance apart frame a picture.
Its center, minus the image center, is the offset in pixels.

When only one gap is visible, for example at the start of a strip, the calibrated frame
width tells it where the other edge should be. Calibration works that width out, and the
width of a gap, from the format (36 mm and 2 mm for 35mm) and the size of a millimetre in
the picture, which it reads off the height of the film: the pressure frame's window is
exactly as tall as a frame (24 mm for 35mm film). It doesn't measure them between two
gaps: on a thin negative, two bright bands can pass for the gaps on either side of a frame.

Thin (underexposed) negatives are the hard case: large parts of the picture are nearly as
clear and even as the bare base, and a frame edge can be invisible. So the detector is
careful about what it believes:

- Two gaps must be the calibrated frame width apart to within 5%.
- A bright run wider than any real gap (15% of the frame width) is a gap merged with clear
  picture, or blank film. Its edge counts only when another gap sits a frame width away.
- One gap on its own is only believed where dense picture borders it over most of its
  height: that is a frame's edge. A clear band that fades into the picture is not.
- When the edge of the frame itself is clear but the neighbouring frame's is dense, the
  frame is placed a gap's width from the neighbour (2 mm on 35mm film).
- A gap with dense picture on both sides is believed over any other single edge.
- Either way it must put the frame near the center (within 15% of the frame width), which
  is where the frame is after the film was advanced by a frame or lined up by hand. If the
  edges in view point to different places, it says so.

When it can't tell, the scan asks you to line the frame up rather than move the film on a
guess.

How bright "the brightest level" is depends on the film: a colour negative's orange base
is not as clear as a black-and-white one's. So a calibration is made for each film, and
starts by measuring its bare base: in an unexposed frame, or in a gap you draw a rectangle
over on the live view. With neither, the scanner learns it from the first frames it finds.
A scan that meets film clearer than the base it was given stops and asks before it goes
back to guessing.

## Centering

[`calibrate`](build-guide.md#9-calibrate) measures how many pixels the picture moves per
motor step. An offset of +40 px then becomes a correction of `-40 / px_per_step` steps.

Between the motor and the film there is play: in the 28BYJ-48's gearbox, and between the
sprocket's teeth and the perforations. Calibration measures two things about it:

- **On turning round**, the motor turns a while before the film follows (about 50 steps
  on the prototype). So every move backwards goes further back than asked, then comes
  forwards again: what is lost turning round is lost twice, once each way, and cancels out.
  The last movement is always forwards.
- **At the start of any move**, a few steps move nothing (6 to 14 on the prototype). So
  every move forwards has that many steps added.

The arrows in the app move the film the same way.

## Learning the frame spacing

Cameras don't all space their frames exactly 38 mm apart, and a 120 roller can slip. So
the scanner measures it: the distance between two well-centered frames is recorded, and
the next advance uses the median of the last five. A one-off jump (a slip, a frame
advanced by hand) is more than 25% off and is ignored. After a few frames, most frames
are centered on the first shot.

## Shooting: why not live view?

The first version of the scanner couldn't use the live view, and centered every frame
from real shots. Now it does both: the app **shows** the camera's live view, with what the
detector finds in it drawn on top, and frames are **centered** by looking through it.
Only the picture that is kept is a real shot.

For a long time the live view couldn't be used at all. On the Fujifilm X-T5 it stopped
responding after the first capture and only came back when the camera was unplugged. The
cause turned out to be the shot itself: in USB tether mode the camera keeps every shot in
its own temporary memory until the computer deletes it, gphoto2's delete of the RAW file
fails, and the camera refuses the live view while anything is left in there. The app now
empties that memory after each shot (only the camera's temporary memory: a memory card is
never touched), and the live view comes back at once.

Three more things the X-T5 does, which `LiveCamera` in [`camera.rs`](../src/camera.rs)
works around:

- About one request for a live frame in three fails, because the camera has no new frame
  yet. `gphoto2 --capture-movie` gives up on the first failure; the app keeps one
  `gphoto2 --shell` running instead and simply asks again. That gives about 20 frames a
  second.
- A picture can't be taken while that session is open. It is closed for each shot and
  opened again after, so the live view freezes for about five seconds per shot.
- Every gphoto2 session gives the computer priority over the camera's controls, which
  locks its dials and menus until the session ends, and the live view's lasts until the
  next shot. The live view's session gives them back to the camera as soon as it opens
  (`set-config prioritymode=Camera`), so the exposure can be set on the camera while
  looking at the live view.

### Centering through the live view

To look at the film, the scanner waits until it has stopped moving (three live frames in
a row in which nothing changes), then averages the next five. The mean has less noise than
any one frame. The frame is found in that picture, the film is nudged, and so on until
the frame is centered: no shot is taken for any of this.

Then the real shot is taken, and **checked**: the frame is looked for in its JPEG too. If
the shot shows the frame more than 8 px off-center, the film is corrected by what the shot
shows and the shot is taken once more. The scanner also remembers how far the shots come
out from where the live view showed the frame (the median of the last five), and aims
the next frames accordingly, so that one retake at most is needed for a whole roll. A
frame you lined up by hand is never corrected: it is shot where you put it.

A calibration is measured the same way the film will be looked at: through the live view,
or in shots. The app says "Calibrate again" when the two don't match, which happens once,
the first time the live view is used.

What isn't built yet: following the film *while* it moves, to notice a slip at once and
to know frame edges from many viewpoints
([design](development/2026-11-16-live-view-design.md)).

### Without a live view

A camera that gives no live view centers from **real shots**, as before: it takes the
picture, analyses the JPEG (scaled down to 1024 px wide), and if the frame is centered,
that shot *is* the scan. If not, it nudges the film, shoots again and deletes the
off-center attempt. Since the spacing is learned, retakes become rare after the first
frames. With an electronic shutter they cost nothing but a few seconds.

## Safety nets

- **End of strip:** a view with no film in it, twice in a row, ends the scan.
- **Blank frame:** a single empty position is skipped.
- **Lost frame:** if a frame can't be found, or is still more than 16 px off after four
  corrections, the scan pauses and asks you to line it up with the buttons.
- **No overwriting:** a scan refuses to start if its output files already exist.

## Tests

The tests run against a simulated scanner
([`src/testing/rig.rs`](../src/testing/rig.rs)): a film strip, a motor with gear play,
and synthetic backlit previews ([`src/testing/synth.rs`](../src/testing/synth.rs)). Run
them with `cargo test`.

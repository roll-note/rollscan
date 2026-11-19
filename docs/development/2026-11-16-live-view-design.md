# Live view: seeing the film, and centering from it

Design, 2026-11-16. Approved 2026-11-16.

Built so far: the live view in the app (sections 1, 2, 6), and centering and calibrating
through it at rest, with every photo checked (section 4, steps 2 to 4, and the `source`
of section 5). Instead of measuring the difference between the live view and the photos
at calibration, the scan learns it from the photos it takes. Not built: recording, the
tracker of section 3, and what depends on it (the slip check).

## Intent

The app shows what the camera sees, live, and the scanner uses that same stream to find
and center frames. It uses every live frame, not one picture at a time: watching the film
move tells the software more than any single picture can. Using more CPU for this is
accepted.

Today every centering attempt is a real photo (about 100 MB, 4 to 7 s), analysed alone,
and deleted if the frame is off-center. The detector never sees the film move, and the
user never sees the film at all between photos.

## What was measured on the X-T5 (2026-11-16, gphoto2 2.5.32, libgphoto2 2.5.34)

These replace the 2026-11-13 finding that "USB live view dies after the first capture".

- **Why live view died.** After a capture, a copy of the shot stays in the camera's
  temporary memory (`/store_10000001`, "Still", Fixed RAM). While anything is in there the
  camera refuses live view (0xa002 on `PriorityMode`). gphoto2's own delete after download
  fails on the RAF every time ("Could not delete image"). Deleting what is left
  (`gphoto2 --delete-all-files --folder /store_10000001`, 0.1 s) brings live view back at
  once, with no replug. Verified over 4 consecutive live → shot → clean → live rounds.
- **The camera shows two stores, both RAM**: `/store_10000001` ("Still") and
  `/store_10000002` ("Live"). The SD card is not exposed in tether mode. The Live store
  always lists one `LIVE0001.JPG` that can't be deleted and does no harm.
- **`gphoto2 --capture-movie` is not usable as is**: it ends on the first failed frame, and
  a frame fails every 4 to 36 frames ("PTP Invalid Object Handle", the camera had no new
  frame yet).
- **`gphoto2 --shell` with repeated `capture-preview` is**: one process, one camera
  session. About a third of the requests fail the same way, the session survives, and the
  rest give **about 20 frames a second** (1024x768 JPEG, about 325 KB, black bars of about
  44 px top and bottom). Each success prints `Saving file as capture_preview.jpg` and
  rewrites that file in the folder gphoto2 was started in; each failure prints
  `*** Error (-1: 'Unspecified error') ***`.
- **A photo can't be taken inside that session**: the first try answers "I/O in progress",
  the next ones download live frames as if they were photos, without end. The session has
  to be closed (`exit`) before `gphoto2 --capture-image-and-download` runs.
- **A photo takes 4.0 s** (RAW + JPEG), the clean-up 0.1 s, the first live frame comes
  0.2 s after the session starts. So live view freezes for about 4.5 s per photo.
- After a photo that followed live view, gphoto2 prints "ERROR: Could not get image" (it
  trips on `LIVE0001.JPG`) although both files are downloaded. The app already judges a
  capture by the files on disk, not by what gphoto2 says; that stays.

**Not measured, because the Arduino was not plugged in:** what the live view looks like
while the film moves (the pressure plate is lifted during a move), and whether a live
frame and a photo show the film at the same horizontal scale and position. See
[Hardware checks](#hardware-checks).

## Goals

1. The window shows the camera's live view whenever a camera is connected, with what the
   software sees drawn over it (gaps, frame edges, frame center, image center), in color.
2. Centering uses the live view. One real photo per frame in the normal case.
3. The software follows the film across frames: how far it really moved, and where the
   frame edges are on the strip, from many frames rather than one.
4. Calibration uses the live view (no shutter use, faster).
5. Lining a frame up by hand (scan paused) is done while watching the live view.
6. A camera whose live view doesn't work still scans, the way it does today.

## Non-goals

- Smooth video. 20 fps at best, and a freeze of about 4.5 s for each photo.
- Linking libgphoto2. The app keeps driving the `gphoto2` command (it is what the
  installers ship, including through WSL on Windows).
- Focus aids (zoom, peaking), exposure controls, recording the live view.
- Changing the firmware. Moves stay blocking (`M<steps>` then `OK`).
- A Python reference for the new code. `reference/` stays what it is, the reference for
  finding a frame in one picture; `tools/parity.py` must keep passing.

## Anti-goals

- **Deleting anything from a memory card.** The clean-up only empties stores the camera
  reports as `Fixed RAM`, and only after the photo's files are on the computer's disk.
- **Saving a photo the live view was wrong about without saying so.** The photo itself is
  still checked.
- **A scan that depends on the live view staying up.** If frames stop coming, the scan
  says so and falls back or pauses; it never hangs and never moves film on stale frames.

## Approaches

1. **One `gphoto2 --shell` session for live view, closed around each photo (chosen).**
   No new dependency, same tool as today, 20 fps, survives the camera's failed frames.
   Costs a 4.5 s freeze per photo and some care in talking to a long-running process.
2. **`gphoto2 --capture-movie --stdout`, restarted whenever it dies.** Simpler to read, but
   it dies several times a second on this camera, so the view would stutter and frames
   would have no reliable timing.
3. **libgphoto2 through Rust bindings.** One session for everything might avoid the
   restarts, but the "live frames downloaded as photos" behaviour seen in the shell is the
   library's, so it may not; and it adds a native library to package on three systems.
4. **HDMI capture dongle.** No longer needed, costs hardware.

Chosen by the user on 2026-11-16: approach 1 ("Go" on the proposal).

## Design

### 1. The camera: `LiveCamera` (camera.rs)

A third `Camera`, next to `Gphoto2Camera` and `Gphoto2ShotCamera`.

- **Live session.** A `gphoto2 --shell --force-overwrite` child started in the camera's
  private temporary folder. A reader thread sends `capture-preview`, reads the output up to
  `Saving file as` (then reads the JPEG file) or an error line (then asks again), and
  publishes each frame. A frame is: a sequence number, the time it arrived, the JPEG bytes
  as they came, and its brightness as a `Gray`.
- **Publishing.** Frames go to a `Live` handle (cheap to clone, shared): `latest()`,
  `next_after(seq, timeout)`, and a state: `Running`, `Paused` (a photo is being taken) or
  `Down(reason)`. Only the newest frame is kept; a slow reader skips frames.
- **`Camera` gains `fn live(&self) -> Option<Live>`**, `None` by default.
- **`preview()`** waits until the film is at rest (3 frames in a row that moved less than
  0.5 px from the one before), then returns the average of the next 5 frames. So
  `calibrate` and anything else that calls `preview()` works from live view unchanged.
- **`capture(stem)`**: mark `Paused`, send `exit` and wait for the child (kill it after
  3 s), shoot with the existing `shoot()`, clean up, start a new session, mark `Running`.
- **Clean-up.** `gphoto2 --storage-info` once per connection gives the stores whose type is
  `Fixed RAM`. After a photo whose files are on disk, `--delete-all-files --folder <store>`
  on each of those except ones described as `Live`. Also run once when the camera is
  set up, so shots left by an earlier crash don't block live view. A photo whose files
  did not arrive is an error as today, and nothing is deleted.
- **Failures.** No frame for 3 s: restart the session, up to 3 times, then `Down`. The
  child is always stopped when the camera is dropped.
- **Injection for tests.** The child process sits behind a small trait (start, write a
  line, read a line with a timeout, stop), as `Runner` does for one-shot commands, so
  tests can script a fake gphoto2 shell including its failed frames.

### 2. Which camera is used

`Devices::real()` and `cli::default_make_rig` make a `LiveCamera`. Its `setup()` cleans the
camera's memory and waits up to 5 s for a first frame. If none comes, the app logs why and
uses `Gphoto2ShotCamera` instead, exactly as today. No setting for this. The choice is made
once per connection (Refresh makes it again). A calibration made with the other kind of
camera is refused with "Calibrate again: the camera is being used without its live view"
(or "with"), see section 5.

### 3. Following the film: `track.rs` (new, pure, no hardware)

`FilmTracker` is fed every frame and keeps three things.

- **Position.** How far the film has moved, in pixels, since tracking started. Measured by
  matching each frame's column profile against a **keyframe** (not the previous frame, so
  errors don't add up); a new keyframe is taken when the overlap drops under half the lit
  width. **The picture is believed first**: the film also moves without the app asking (the
  Arduino's own jog and FRAME buttons, a hand on the film), and a small correction moves
  far less than the steps sent (dead steps, play). Only when a match is weak (a low or
  double peak: blur, bare film, a periodic picture) is the position carried on from the
  film steps the app intended (`Arduino::position`, not motor steps) until a later match is
  good. `measure_shift` in `detect.rs` is the starting point; it needs to give its match
  quality too.
- **A map of the strip.** `detect.rs` is split so that the edges a picture shows (places
  where a frame may start or end, section 7 of `docs/frame-detection.md`) can be asked for
  on their own; `detect_frame` keeps giving exactly what it gives today. Each frame's
  edges are placed on the strip (position + x) and gathered into clusters 3 px wide. An
  edge is **trusted** when it was seen in at least 5 frames and in at least 60% of the
  frames where its place was in the lit part of the view. Things that don't move with the
  film (the mask, dust on the light or the lens) land somewhere else on the strip in every
  frame and never gather. Clusters more than two views behind are dropped.
- **Frames on the strip.** A trusted start and a trusted end one frame width apart (within
  5%) are a frame. A frame with only one trusted edge is placed from it when the frame
  before is known and the result is one pitch from it within 2% of the frame width.

At rest (no movement over the last 3 frames) the tracker reports the frame nearest the
image center and its offset, averaged over the frames seen at rest: status `ok` (both
edges trusted), `partial` (placed from one edge and its neighbour), `none`, or `empty`
(90% of the view is gap columns, as today).

**When the film hasn't moved under the tracker's watch** (the first frame of a scan, Check
framing just after connecting) nothing has been voted on, and dust would gather sightings
as fast as an edge. The tracker then reports what `detect_frame` finds in the average of
the frames at rest, exactly today's single-picture answer. Map edges only count once the
film has moved at least one gap width since they were first seen.

Before calibration there is no frame width: the tracker then only follows the position,
and the overlay shows what `detect_frame` finds in each frame.

### 4. Centering and scanning (centering.rs)

`center_frame` and `scan_strip` take what the tracker says when the camera has a live
view, and keep today's path (one picture at a time through `preview()`) when it has not.

With live view, for each frame:

1. Advance by the learned pitch (`move_settled`). The tracker watches the move.
2. Wait for rest, read the tracker's offset. If it is more than 4 px, move by
   `-offset / px_per_step` and read again; up to 4 corrections, as today.
3. Take the photo (live view pauses, comes back).
4. **Check the photo**: run `detect_frame` on its JPEG as today. If it finds the frame
   (`ok`) more than 8 px off, correct by the photo's offset and take it once more,
   deleting the first; log it. If it doesn't find the frame, keep the photo: the live
   view's answer stands. A frame the user lined up by hand is never corrected: it is shot
   where they put it, as today.
5. Pitch learning, blank frames, end of strip, "FRAME button pressed" and the pause for
   lining up by hand keep their rules. Two additions:
   - after each advance (not after corrections, which are too short to judge), the film's
     measured movement is compared with the film steps intended, when the tracker's matches
     were good throughout. Under half: log "the film didn't follow the motor" and treat the frame as not found
     (pause for the user) rather than hunting for it;
   - while paused for the user, nothing stale is kept: on "Shoot it", the photo is taken
     straight away (the extra `preview()` after a manual line-up is only for the
     shot-based camera).

The tracker lives with the camera connection (see 5), so a scan starts with whatever the
tracker has already seen.

**If the live view goes down during a scan** (after the camera's own 3 restarts), the scan
ends with an error, like any camera failure today: "The live view stopped. Check the
camera, then press Refresh." It does not switch to photos mid-scan. Refresh drops the
camera and makes it again, live view first.

### 5. The session (session.rs)

- On connecting a camera with a live view, the session starts a **watcher** thread: it
  takes frames from `Live`, feeds the `FilmTracker` (shared with the scan through a mutex),
  and publishes for the page the newest frame's JPEG plus an **overlay**: gap runs, frame
  edges and center when known, status, offset in px, live state. It stops when the camera
  is disconnected.
- The Arduino tells the watcher what it was asked to move (steps, when) so the tracker can
  bound its search. This goes through a small shared record, not through the `Arduino`
  type's callers.
- **Check framing** stays. With live view it reads the tracker at rest and logs the same
  sentences; no shutter. The annotated still it produced is no longer shown when live view
  is running.
- Calibration is saved with what it was measured on (`"source": "live"` or `"shot"`). A
  calibration from the other source is reported like a format mismatch is today: scan
  refused, "Calibrate first". Existing files have no source and count as `shot`.

### 6. The page (server.rs, ui/)

- `GET /api/live/frame?after=<seq>` waits up to 2 s for a frame newer than `seq` and
  answers with the camera's JPEG untouched, the sequence number and the overlay (JSON) in
  headers. 204 when none came; 404 when the camera has no live view.
- The page draws each frame on a `<canvas>` in the place of today's picture, then the
  overlay on top, then asks for the next one. Same colors as `annotate`: red for the gaps
  used, faint for bright bands not used, green for the frame, white for the image center.
- While a photo is taken the last frame stays, dimmed, with "Taking the picture…". When
  live view is down: the reason, and the still picture as today.
- Without live view (fallback camera) the page behaves as it does today.

```
┌──────────────────────────────────────────────┐
│ ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓ │
│ ░░┃▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒┆▒║▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒┃░░ │   ┃ frame edges (green)
│ ░░┃▒▒▒▒▒ the film, live, in color ▒▒▒▒▒┃░░ │   ║ frame center (green)
│ ░░┃▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒┆▒║▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒┃░░ │   ┆ image center (white)
│ ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓ │   ░ gaps (red outline)
│ Frame found, +6 px from the center   20 fps  │
└──────────────────────────────────────────────┘
```

### 7. The test rig (testing/)

- `FakeCamera` gets a `Live` fed on demand from the rig's state, with the same noise as its
  stills, so tests are deterministic.
- `FakeSerial` publishes intermediate frames during a move (the film at several places on
  the way) before it answers `OK`.
- New rig options: a static blemish (dust that doesn't move with the film), a live view
  that fails every nth frame, a live view that goes down, a photo that is shifted from the
  live view.
- Tests wanted, at least: the tracker follows a move to within 1 px over a full frame
  advance; a static blemish never becomes an edge; a thin frame with one visible edge is
  placed from its neighbour; a slip is noticed; a scan takes one photo per frame; a photo
  found off-center is retaken once; a live view that goes down mid-scan ends in the
  fallback or a pause, never a hang; clean-up never names a store that isn't Fixed RAM.

### 8. Docs

`docs/how-it-works.md` ("why not live view" becomes how live view is used, and what made it
work), `docs/frame-detection.md` (a section on following the film), `docs/troubleshooting.md`,
the camera settings in `docs/build-guide.md`, the status table in `README.md`.

## Hardware checks

To do with the camera **and the Arduino** plugged in, before the design is called proven.
Each has a fallback already in the design.

| Check | If it fails |
|---|---|
| Live frames stay usable while the film moves (plate lifted) | the tracker carries the position from the motor steps during moves and only trusts frames at rest |
| A live frame and a photo show the film at the same horizontal scale and position | calibration measures the difference with one photo and the photo check uses it |
| The live view's brightness follows the exposure settings (camera menu: preview exposure in manual mode) | the build guide says to turn it on; the app warns when the live view is clipped |
| 20 fps holds on a slower computer | the watcher skips frames; nothing depends on the rate |

## Order of the work

1. **Record first.** Before any of `track.rs` is written: a small throwaway tool that saves
   live frames to a folder, at rest, during a full frame advance, during small corrections,
   and one live frame paired with a photo of the same position. Needs the camera, the
   Arduino and a strip of film. The recordings answer the first two hardware checks and
   become test data (a few kept in the repo, scaled down).
2. Then the camera and the page (sections 1, 2, 5, 6): live view on screen, photos still
   taken as today. Useful on its own.
3. Then the tracker, centering and calibration (sections 3, 4), built against the
   recordings and the rig, in the main form or the fallback form the recordings call for.

## Left to the builder

- How to read the shell's output reliably (the prompt has no newline; commands are echoed).
- The numbers: rest threshold, frames averaged, cluster width, shares. The values above are
  starting points, to be tuned on the rig and then on real film.
- Whether the overlay travels in headers or the frame and overlay are fetched as two
  requests keyed by sequence number.
- How the session and the CLI share the watcher.

# Live view in the app window: implementation plan (part 1)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The app window shows the camera's live view, with what the detector finds drawn over it, while photos, centering and calibration keep working exactly as they do today.

**Architecture:** A `LiveCamera` keeps one `gphoto2 --shell` session open and publishes its frames to a shared `Live` handle. For every real photo it closes that session, shoots through the existing `Gphoto2ShotCamera`, empties the camera's temporary memory and reopens the session. The session runs a watcher thread that pairs each frame with an overlay; the page long-polls frames and draws them on a canvas.

**Tech Stack:** Rust (std threads, axum, zune-jpeg), the `gphoto2` command line, plain JS canvas.

**Spec:** `docs/development/2026-11-16-live-view-design.md`. This plan covers its sections 1, 2, 5 (without the tracker), 6 and the camera part of 7. Recording, `track.rs`, centering and calibration from live view (sections 3, 4, the `source` field) are part 2 and need the Arduino.

## Global Constraints

- No new dependency. The camera is driven through the `gphoto2` command only.
- Clean-up deletes only in stores that `gphoto2 --storage-info` reports as `type=3 Fixed RAM` and whose description is not `Live`, and only after the photo's files are on disk.
- `preview()` and `capture()` of `LiveCamera` keep `Gphoto2ShotCamera`'s meaning: a preview is a real shot, capture keeps the last one. Scans must behave as before.
- A camera with no working live view falls back to `Gphoto2ShotCamera`; a live view that stops never hangs anything (every wait has a timeout).
- `tools/parity.py` and all existing tests keep passing. `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` clean.
- No commits unless the user asks.

## Review Focus

1. gphoto2 says `Saving file as` before the preview file is complete: a truncated JPEG must be skipped, not shown or crash the reader.
2. The shell child dies or hangs while a photo is wanted: `capture()` must still shoot (kill after 3 s).
3. The camera is unplugged during live view: state becomes `Down` with a reason within about 10 s; the page shows it; Refresh recovers.
4. A photo whose files did not arrive: nothing is deleted from the camera, live view is restarted anyway, the error is today's.
5. Two readers of `Live` (page and watcher) at different speeds: neither blocks the other or the camera thread.

---

### Task 1: A long-running command (`src/process.rs`)

**Produces:**

```rust
/// A command that stays running and is talked to line by line (gphoto2's shell).
pub trait Talk: Send {
    fn say(&mut self, line: &str) -> io::Result<()>;                 // line + '\n', flushed
    fn hear(&mut self, timeout: Duration) -> io::Result<Option<String>>; // next line of stdout or stderr; None on timeout; Err(UnexpectedEof) once it has exited and all is read
    fn stop(&mut self, grace: Duration);                             // wait `grace` for it to exit, then kill; idempotent
}
pub type Starter = dyn Fn(&[&str]) -> io::Result<Box<dyn Talk>> + Send + Sync;
pub fn talk_in(folder: Option<&Path>, argv: &[&str]) -> io::Result<Box<dyn Talk>>;
```

`talk_in` uses `command()`, pipes all three streams, and one thread per output pipe sends lines (split on `\n`, lossy UTF-8) down one `mpsc` channel. Dropping the value stops the child.

- [ ] Tests: `sh -c 'read a; echo got $a; echo err >&2'` answers `say("x")` with both lines; `hear` returns `None` on timeout while `sleep 5` runs; `stop` ends a `sleep 30` within the grace + 1 s; `hear` gives `UnexpectedEof` after exit.
- [ ] Implement, run `cargo test process::`.

### Task 2: `Live`, the frame feed (`src/camera.rs`)

**Produces:**

```rust
#[derive(Clone)]
pub struct Frame { pub seq: u64, pub jpeg: Arc<Vec<u8>>, pub gray: Arc<Gray> }
#[derive(Clone, Debug, PartialEq)]
pub enum LiveState { Running, Paused, Down(String) }
#[derive(Clone, Default)]
pub struct Live(/* Arc<(Mutex<..>, Condvar)> */);
impl Live {
    pub fn publish(&self, jpeg: Vec<u8>, gray: Gray) -> u64; // seq starts at 1
    pub fn set_state(&self, state: LiveState);                // wakes waiters
    pub fn state(&self) -> LiveState;                         // Paused until the first publish/set
    pub fn latest(&self) -> Option<Frame>;
    pub fn next_after(&self, seq: u64, timeout: Duration) -> Option<Frame>; // newest frame with seq > `seq`
}
pub trait Camera { /* ... */ fn live(&self) -> Option<Live> { None } }
```

- [ ] Tests: `next_after(0, ..)` returns at once when a frame exists; times out to `None`; a waiter in another thread is woken by `publish`; only the newest frame is kept (`publish` x3 then `next_after(0)` gives seq 3).

### Task 3: `LiveCamera` (`src/camera.rs`)

**Consumes:** `Talk`, `Starter`, `Live`, `Gphoto2ShotCamera`, `image::jpeg_luma`.

**Produces:**

```rust
pub struct LiveCamera { /* shot: Gphoto2ShotCamera, start: Arc<Starter>, live: Live, reader: Option<..>, ram_stores: Vec<String> */ }
impl LiveCamera {
    pub fn new() -> Result<Self>;                                   // real gphoto2, own tmp folder
    pub fn with(shot: Gphoto2ShotCamera, start: Box<Starter>) -> Self;
}
pub fn ram_stores(storage_info: &str) -> Vec<String>;   // basedirs with type "Fixed RAM", description not "Live"
/// The camera the app uses: with live view when it works, else the shot camera.
pub fn connect(log: &mut dyn FnMut(&str)) -> Result<Box<dyn Camera>>;
```

Behaviour (values from the spec):

- Reader thread: start `gphoto2 --shell --force-overwrite` in the tmp folder. Loop: `say("capture-preview")`, `hear` (1 s timeout each) until a line containing `Saving file as` (read `capture_preview.jpg` or `thumb_capture_preview.jpg` from the tmp folder, decode; a file that doesn't decode is retried up to 5 times 10 ms apart, then skipped) or containing `Error` (ask again). No frame published for 3 s: stop the child and start a new one; after 3 restarts in a row without a frame, `Down("the camera sends no live view")` and the thread ends. A stop flag ends it with `say("exit")` and `stop(3 s)`.
- `setup()`: read the stores (`--storage-info`), clean them, start the reader, wait up to 5 s for a first frame; none → `Err(Error::Camera(..))` (this is what makes `connect` fall back).
- `preview()`: when no unkept shot is pending → pause (state `Paused`, stop reader), `shot.preview()`, clean, resume (start reader, state `Running` on its first frame) — resume also when the shot failed. `capture(stem)`: pause/shoot/clean/resume only if no shot is pending, then `shot.capture(stem)`.
- Clean: for each of `ram_stores`, `gphoto2 --delete-all-files --folder <store>`; failures are ignored. Skipped when the shot produced no file.
- `live()` returns the handle. `Drop` stops the reader.
- `connect`: `LiveCamera::new()` then `setup()`; on error, log `Live view not available (<why>): framing is checked with real shots.` and return `Gphoto2ShotCamera::new()`.

`Gphoto2ShotCamera` needs a way to say whether a shot is pending (`pub(crate) fn has_shot(&self) -> bool`) and to run a one-shot gphoto2 command (`pub(crate) fn command(&self, args: &[&str]) -> Result<String>`).

- [ ] Tests, with a scripted fake `Talk` and the existing `Fake` runner:
  - `ram_stores` on the X-T5's real output (two Fixed RAM stores, "Still" and "Live") gives `["/store_10000001"]`; a `type=4 Removable RAM` store is never returned.
  - frames are published although every third `capture-preview` answers `*** Error (-1: 'Unspecified error') ***`;
  - a truncated preview file is skipped and the next good one published;
  - `capture` sends `exit` before the runner sees `--capture-image-and-download`, then `--delete-all-files --folder /store_10000001`, then a new shell is started (order asserted on one shared call log);
  - a capture that saves no file: no `--delete-all-files`, error returned, shell restarted;
  - a shell that never answers: state `Down` after the restarts (use short test timeouts through a `#[cfg(test)]`-settable field);
  - `setup` errors when no frame comes; dropping the camera stops the child.

### Task 4: Use it (`src/session.rs`, `src/cli.rs`)

- [ ] `Devices::real().make_camera` and `cli::default_make_rig` call `camera::connect` (the session logs through `Session::log`... the factory has no session: `make_camera` returns the note to log, see below; the CLI prints to stderr).
- [ ] `Devices::make_camera` becomes `Box<dyn Fn() -> Result<(Box<dyn Camera>, Option<String>)> + Send + Sync>`; the session logs the note when there is one. Update `Rig::devices`.
- [ ] Replace the two "live view stops after the first capture" comments with what is true now.

### Task 5: The watcher and the overlay (`src/session.rs`)

**Produces:**

```rust
pub struct LiveShot { pub seq: u64, pub jpeg: Arc<Vec<u8>>, pub overlay: Value }
impl Session {
    /// The newest live frame after `seq`, waiting up to `timeout`. Err when the camera has no live view.
    pub fn live_frame(&self, seq: u64, timeout: Duration) -> std::result::Result<Option<LiveShot>, Refused>;
}
```

- The session keeps `live: Mutex<Option<Live>>`, set when a camera is connected (`camera.live()`), cleared on disconnect. No extra thread is needed for part 1: `live_frame` waits on `Live::next_after` and computes the overlay for the frame it returns (`detect_frame` with the saved calibration's `frame_width_px` and `gap_px`, the settings' polarity).
- Overlay JSON: `{"w","h","status","offset_px","frame_width_px","gaps":[[x0,x1],..],"state":"running"|"paused"|"down","reason"}`.
- `snapshot()` gains `"live": true|false` and `"live_state"`.
- When the state is `Paused` or `Down` and no newer frame comes, `live_frame` returns `Ok(None)`; the page reads the state from the snapshot. `set_state` changes emit an event (`"live"`) so the page reloads its snapshot: the camera can't emit, so `live_frame` compares the state with the last one it saw and emits on change.

- [ ] Tests (rig with a live camera, Task 6): `live_frame(0)` gives a frame whose overlay has the rig's gaps and `status == "ok"`; a session whose camera has no live view answers `Refused`; `snapshot()["live"]` follows.

### Task 6: The rig (`src/testing/rig.rs`)

- [ ] `FakeCamera` holds a `Live`; `RigSpec` gains `live: bool` (default `false`, so every existing test keeps its camera). With `live`, `FakeCamera::live()` returns the handle and a frame of the current state is published on `preview()`, `capture()`, after every serial move, and once at creation. JPEG bytes: the rendered `Gray` through `jpeg_encoder` (Luma, quality 85).

### Task 7: The route (`src/server.rs`)

- [ ] `GET /api/live/frame?after=<seq>`: `session.live_frame(after, 2 s)` on a blocking thread (as `poll` does). `200` `image/jpeg`, `Cache-Control: no-store`, `X-Seq`, `X-Overlay` (the JSON, ASCII) when there is a frame; `204` when none came; `404` with today's error JSON when there is no live view.
- [ ] Tests: 200 with both headers and a body starting `FF D8` on a live rig; 404 on a plain rig; 204 when asked `after` the newest seq (short timeout injected).

### Task 8: The page (`ui/index.html`, `ui/app.js`, `ui/style.css`)

- [ ] A `<canvas id="live">` beside `#shot` in `.canvas`, hidden by default, with an `aria-label`. A `<p id="live-note">` over it for "Taking the picture…" and the down reason.
- [ ] `app.js`: when `snap.live` is true, hide `#shot` and `#empty`, show the canvas and run one loop: `fetch(/api/live/frame?after=seq)` → `createImageBitmap(blob)` → draw → overlay (gaps: red outline 2 px when an edge of the frame is on them, faint 1 px otherwise; frame edges and center green; image center white; same rule as `operations::annotate`) → next. 204: ask again. Error or 404: wait 1 s, and stop when `snap.live` is false. `live_state` `paused` dims the canvas and shows the note; `down` shows the reason.
- [ ] Under the canvas, the status text (`Frame found, +6 px from the center` / `Frame not found` / `No film in view`) from the overlay.
- [ ] `server.rs` `PAGE` list and its test stay complete if a file is added.
- [ ] Check in the real window with the camera plugged in: live picture visible, overlay drawn, Check framing still takes a photo and the view comes back.

### Task 9: Docs

- [ ] `docs/how-it-works.md` "why not live view", `docs/troubleshooting.md`, `README.md` status table and app paragraph: what is true after part 1 (live view shown; centering still from real shots until part 2), and the cause of the old failure (shots left in the camera's memory).

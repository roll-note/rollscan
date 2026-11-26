# RollNote integration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rollscan sends each picture to its frame of a RollNote shoot: scans as they are shot, or positives from Convert's **Send to RollNote**.

**Architecture:** A new `src/rollnote.rs` holds everything RollNote: the key file, the HTTP client (`ureq`), the shoot and frames as last read, the "make frame n exist, then upload" step, the 1600 px JPEG, and the pure helpers for the warning. `Session` owns one `Arc<RollNote>`, shows it in the snapshot, and during a scan feeds a scoped sender thread from `ScanReport::on_frame`. The Scan view gets a RollNote group and a checklist line; Convert gets a button that calls the same send step per positive.

**Tech Stack:** Rust 2024, GPUI via `gpui-kit` 0.11, `ureq` 3 (rustls, json), `image` 0.25 (+ `tiff` feature), `zune-jpeg`, `jpeg-encoder`.

**Spec:** `docs/development/2026-11-26-rollnote-integration-design.md`

## Global Constraints

- API address `https://api.roll-note.com`, replaced by the env var `ROLLSCAN_ROLLNOTE_URL`.
- Header `x-api-key`. Routes: `GET /shoot?all=true`, `GET /shoot/:id/frames`, `POST /frame` `{ "shoot": id }`, `PUT /frame/:id/image` (multipart, one part named `image`).
- Key file `rollnote.json` in `config_dir()`, mode 600 on Unix; never in `settings.json`, the snapshot (only `rn_abc…`, its first 6 characters + `…`), or a log line.
- Pictures sent: long edge at most 1600 px, JPEG quality 90.
- One upload at a time; 429/503 retried after `Retry-After` (5 s if absent), 3 retries; 401 stops sending for the rest of that batch.
- A scan never fails, pauses or loses a frame because of RollNote.
- UI copy in English, as in the design (exact strings below).
- Commits: `feat(app): …`, Conventional Commits, scope from CLAUDE.md.

## Review Focus

- A shoot list read while offline at start-up: the group says why, the scan still starts. (Task 6 test `rollnote_line_when_unreachable`.)
- A key pasted with spaces or a newline around it: trimmed before it is checked and saved. (Task 2 test `key_is_trimmed`.)
- File names whose stem has no `_<number>`, or another roll's stem, in Convert: skipped, never sent to frame 0 or a wrong frame. (Task 1 test `frame_number_of_stems`.)
- `First number` > 1 with a shoot of fewer frames than `First number - 1`: frames are added up to the first, the warning range starts at the shoot's count + 1, not at `First number`. (Task 1 test `outlook_second_strip_on_short_shoot`.)
- Frame added on the web mid-batch: `POST /frame` answers a number past `n`; the sender re-reads the frames and uploads to the frame numbered `n`. (Task 2 test `send_rereads_when_frames_moved`.)

---

### Task 1: RollNote pure helpers and the key file

**Files:**
- Create: `src/rollnote.rs` (module doc, types, helpers, key file; client comes in Task 2)
- Modify: `src/lib.rs` (add `pub mod rollnote;`)

**Interfaces:**
- Produces:
  - `pub struct Shoot { pub id: String, pub name: String, pub frame_count: u32, pub done: bool, pub film: Option<String> }` (serde, from the API's `id`, `name`, `frameCount`, `doneAt` non-null, `film.name`); `Serialize` for the snapshot.
  - `pub struct Frame { pub id: String, pub number: u32, pub has_picture: bool }` (from `id`, `number`, `imageId` non-null).
  - `pub fn base_url() -> String`
  - `pub fn frame_number(stem: &str, file_stem: &str) -> Option<u32>`: `Some(7)` for (`paris_07`, `paris`); `None` for another stem, no digits, or 0.
  - `pub struct Outlook { pub added: Option<(u32, u32)>, pub replaced: Vec<u32>, pub done: bool }`
  - `pub fn outlook(shoot: &Shoot, frames: &[Frame], numbers: &[u32]) -> Outlook`: `added` = (count+1, max) when max > count; `replaced` = the numbers whose frame has a picture.
  - `pub fn numbers_text(numbers: &[u32]) -> String`: runs of 3 or more collapse to `a to b`, the rest are listed, joined with `, ` and a final ` and `.
  - `pub fn key_shown(key: &str) -> String`: first 6 chars + `…`.
  - `pub fn load_key(dir: &Path) -> Option<String>`, `pub fn save_key(dir: &Path, key: &str) -> Result<()>`, `pub fn remove_key(dir: &Path) -> Result<()>`: `{"key": "…"}`, mode 600 on Unix (`std::os::unix::fs::OpenOptionsExt::mode`).

- [ ] **Step 1: Write the failing tests** in `src/rollnote.rs` `mod tests`:
  - `frame_number_of_stems`: `("paris_07","paris")→Some(7)`, `("paris_100","paris")→Some(100)`, `("paris_7b","paris")→None`, `("rome_07","paris")→None`, `("paris_00","paris")→None`, `("paris","paris")→None`, `("my_roll_03","my_roll")→Some(3)`.
  - `outlook_adds_past_the_shoot`: 30 frames, none with a picture, numbers 1..=36 → `added == Some((31,36))`, `replaced` empty.
  - `outlook_second_strip_on_short_shoot`: 3 frames, numbers 7..=12 → `added == Some((4,12))`.
  - `outlook_lists_pictures_replaced`: frames 1..=12 with pictures on 7,8,9,11 → numbers 1..=12 → `replaced == [7,8,9,11]`, `added == None`.
  - `numbers_text_collapses_runs`: `[7]`→`"7"`, `[7,8,9]`→`"7 to 9"`, `[1,2,5]`→`"1, 2 and 5"`, `[1,2,3,5,7,8,9]`→`"1 to 3, 5 and 7 to 9"`.
  - `key_file_round_trip`: save in `testing::tmp_dir()`, load back equal; on Unix mode `& 0o777 == 0o600`; remove → `None`.
  - `shoot_from_api_json`: a `GET /shoot` item with `doneAt` set and `film: {id, name: "Portra 400"}` → `done`, `film == Some("Portra 400")`; `film: null` → `None`.
- [ ] **Step 2:** `cargo test rollnote::` → fails (module missing).
- [ ] **Step 3:** Implement the items above.
- [ ] **Step 4:** `cargo test rollnote::` → pass.
- [ ] **Step 5:** Commit `feat(app): rollnote's frames, numbers and key file`.

### Task 2: The client and the send step

**Files:**
- Modify: `src/rollnote.rs`

**Interfaces:**
- Consumes: Task 1 types.
- Produces:
  - `pub enum ApiError { Refused, Unreachable(String), Said(String) }` with `Display`: Refused → `"RollNote refused the key: make a new one in RollNote, Profile, Rollscan"`; Said → the body's `message` (string or list joined with `". "`), else `"RollNote answered <status>"`.
  - `pub struct RollNote` (all `&self`, `Send + Sync`): `pub fn new(dir: PathBuf, base: String) -> RollNote` (reads the key file); `pub fn key_shown(&self) -> Option<String>`; `pub fn set_key(&self, key: &str) -> Result<Vec<Shoot>, ApiError>` (trims, checks with `GET /shoot?all=true`, saves only when accepted, keeps the list); `pub fn remove_key(&self)`; `pub fn shoots(&self) -> Result<Vec<Shoot>, ApiError>` (reads and keeps); `pub fn read_frames(&self, shoot: &str) -> Result<Vec<Frame>, ApiError>` (reads and keeps, per shoot); `pub fn send(&self, shoot: &str, n: u32, jpeg: Vec<u8>) -> Result<(), ApiError>`; `pub fn shown(&self) -> serde_json::Value` = `{ "key": key_shown, "shoots": [...], "frames": { "shoot": id, "list": [...] } | null, "error": text | null }`.
  - `send`: while the kept list's highest number < n: `POST /frame`, push the answer; if an answer's number > n or frame n is absent after, `read_frames` again; then `PUT /frame/<id>/image` with the multipart body built by hand (`ureq` 3 has no multipart: boundary, `Content-Disposition: form-data; name="image"; filename="frame.jpg"`, `Content-Type: image/jpeg`); 429/503 → sleep `Retry-After` or 5 s, up to 3 retries; mark the frame `has_picture`.
  - Every request: `timeout_global` 30 s, user agent `rollscan/<version>`, header `x-api-key`; `http_status_as_error(false)` to read error bodies.
  - A missing key → `ApiError::Refused`.
- [ ] **Step 1: Write the failing tests**, with a fake API: `fn fake_api(answers: Vec<(u16, &str, Value)>) -> (String, Arc<Mutex<Vec<String>>>)` on `TcpListener::bind("127.0.0.1:0")`, one thread answering requests in order with `HTTP/1.1 <status>\r\nContent-Type: application/json\r\nContent-Length: …\r\nConnection: close\r\n\r\n<body>`, recording `"<METHOD> <path>"` and whether `x-api-key` was present.
  - `key_is_trimmed`: `set_key("  rn_abc123\n")` against a 200 `[]` → key file holds `rn_abc123`, request had the header.
  - `refused_key_is_not_kept`: 401 → `Err(Refused)`, no key file.
  - `send_adds_missing_frames_then_uploads`: frames read = 1..=2, `send(_, 4, …)` → requests `POST /frame`, `POST /frame`, `PUT /frame/<id of 4>/image` in that order.
  - `send_rereads_when_frames_moved`: kept 1..=2, POST answers number 4 (someone added 3), then `GET /shoot/s/frames` answers 1..=4 → PUT goes to frame 3's id for `send(_, 3, …)`.
  - `send_retries_when_busy`: PUT answers 503 with `Retry-After: 0`, then 200 → `Ok`, two PUTs.
  - `error_message_is_read`: PUT 400 `{"message":"The file is not a JPEG, PNG, WebP or AVIF image."}` → `Err(Said(that text))`.
- [ ] **Step 2:** `cargo test rollnote::` → fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo test rollnote::` → pass.
- [ ] **Step 5:** Commit `feat(app): rollnote client that puts a picture on frame n`.

### Task 3: The 1600 px JPEG

**Files:**
- Modify: `src/rollnote.rs`, `Cargo.toml` (`image = { version = "0.25", default-features = false, features = ["tiff"] }`)

**Interfaces:**
- Produces: `pub fn small_jpeg_of_jpeg(bytes: &[u8]) -> Result<Vec<u8>>` (decode with `zune-jpeg` as `image.rs` does, RGB), `pub fn small_jpeg_of_tiff(path: &Path) -> Result<Vec<u8>>` (`image::open`, 16-bit to 8-bit), both through `fn small_jpeg(rgb: image::RgbImage) -> Result<Vec<u8>>`: long edge ≤ 1600 (`imageops::resize`, `FilterType::Triangle`), never enlarged, `jpeg_encoder` quality 90.
- [ ] **Step 1: Tests:** `small_jpeg_shrinks_long_edge` (a 4000×2000 JPEG made with `jpeg_encoder` → decoded 1600×800); `small_jpeg_keeps_small_pictures` (800×600 → 800×600); `small_jpeg_of_a_saved_positive` (write a 16-bit TIFF with `negative::Positive::save` or `write_tiff` of 2000×3000 → 1067×1600 ±1).
- [ ] **Step 2:** fail. **Step 3:** implement. **Step 4:** pass.
- [ ] **Step 5:** Commit `feat(app): pictures for rollnote shrunk to 1600 px`.

### Task 4: Settings

**Files:**
- Modify: `src/settings.rs`

**Interfaces:**
- Produces on `Settings`, each `#[serde(default)]`-safe through `Default`: `pub rollnote_shoot: Option<String>` (id, default None), `pub rollnote_shoot_name: String` (default empty), `pub rollnote_send: bool` (default true), `pub rollnote_sends: Sends` with `#[serde(rename_all = "snake_case")] pub enum Sends { Scans, Positives }` (default Scans).
  - `from_map` checks: shoot null or string; send a bool; sends `"scans"`/`"positives"`. `load`'s groups gain `&["rollnote_shoot", "rollnote_shoot_name"]`, `&["rollnote_send"]`, `&["rollnote_sends"]` (array length 11).
  - `pub fn sends_now(&self) -> Option<&str>`: the shoot id when a shoot is picked and sending is on. `pub fn sends_scans(&self) -> bool`: slides, or negatives with `Sends::Scans`.
- [ ] **Step 1: Tests** in `settings.rs` tests: defaults (`rollnote_send` true, Scans, no shoot); `update` with `{"rollnote_shoot":"s1","rollnote_shoot_name":"Paris"}` round-trips; a bad `rollnote_sends` value in the file falls back to Scans; `sends_scans` true for a slide in Positives mode.
- [ ] **Step 2–4:** fail, implement, pass (`cargo test settings::`).
- [ ] **Step 5:** Commit `feat(app): the rollnote shoot and what is sent, kept with the settings`.

### Task 5: The session sends during a scan

**Files:**
- Modify: `src/session.rs`, `src/app/mod.rs` (`default_session`, `simulated_session`: pass the `RollNote`)

**Interfaces:**
- Consumes: `RollNote`, `Settings::sends_now`, `Settings::sends_scans`, `small_jpeg_of_jpeg`.
- Produces:
  - `Session::new(store, cal_path, devices, rollnote: Arc<RollNote>)` (all callers, tests included: `RollNote::new(tmp, "http://127.0.0.1:9".into())`, a dead address).
  - `pub fn rollnote(&self) -> &Arc<RollNote>`.
  - snapshot gains `"rollnote": self.rollnote.shown()`.
  - Scan: when `sends_now()` and `sends_scans()`, before `scan_strip` read the frames (failure: one log line `"RollNote: can't reach it, pictures will be sent if it comes back"`), then `std::thread::scope`: a sender thread takes `(n, Option<PathBuf>)` from an `mpsc` channel that `ScanReport` holds (`Option<mpsc::Sender<…>>`); per item log `"frame {n}: sent to RollNote"`, `"frame {n}: not sent to RollNote: {e}"`, `"frame {n}: no JPEG, not sent to RollNote: set the camera to RAW+JPEG"`; after a `Refused`, one line and drain the rest unsent; a done shoot skips the numbers past its count with one line `"RollNote: {name} is marked done: frames {a to b} were not added"`. After the scan's `Done` line, `"RollNote: {k} pictures sent to {name}"` or `"RollNote: {k} of {m} pictures sent to {name}, see above"`. The scan's operation ends when the sender has drained (the scope).
- [ ] **Step 1: Tests** (`session.rs` tests, with the simulated rig and Task 2's fake API moved to `src/testing/mod.rs` as `pub fn fake_api`):
  - `scan_sends_each_frame_to_rollnote`: settings with a shoot and Scans, fake API answering frames `[]`, then POST/PUT pairs → after the scan, the log holds `frame 1: sent to RollNote` … and the final count line; the PUT count equals the frames scanned.
  - `scan_goes_on_when_rollnote_is_down`: dead address → the scan saves every frame, the log says `can't reach it`, state ends Idle.
  - `positives_mode_sends_nothing_during_the_scan`: Positives, negatives → no request made.
- [ ] **Step 2–4:** fail, implement, pass (`cargo test session::`).
- [ ] **Step 5:** Commit `feat(app): each scanned frame is sent to its rollnote frame`.

### Task 6: The RollNote group and the checklist line

**Files:**
- Modify: `src/app/status.rs` (`Snapshot` gains `#[serde(default)] pub rollnote: RollNoteShown { key: Option<String>, shoots: Vec<Shoot>, frames: Option<FramesShown { shoot: String, list: Vec<Frame> }>, error: Option<String> }`), `src/app/scan/left.rs` (`render_rollnote`), `src/app/scan/mod.rs` (`key` input, shoot `SelectState`, actions), `src/app/scan/texts.rs` (`rollnote_line`), `src/app/scan/right.rs` (fourth line), `src/app/root.rs` (Refresh also reloads shoots and frames).

**Interfaces:**
- Consumes: `Session::rollnote()`, `RollNote::{set_key, remove_key, shoots, read_frames}`, `outlook`, `numbers_text`.
- Produces: `pub fn rollnote_line(snap: &Snapshot) -> Option<(bool, String)>` in `texts.rs`, `ready_items` returning `Vec<(bool, String)>`. Exact copy:
  - none when no shoot or sending off;
  - unreachable: `(false, "RollNote: can't reach it, pictures will be sent if it comes back")`;
  - done and added: `(false, "RollNote: {name} is marked done: frames {a} to {b} can't be added, their pictures won't be sent.")`;
  - added: `(false, "RollNote: {name} has {count} frames. This scan goes up to {last}: frames {a} to {b} will be added.")`;
  - replaced (Scans only): `(false, "RollNote: frames {numbers_text} already have a picture: the scan replaces it.")`; with added too, both sentences in one line;
  - all fine: `(true, "RollNote: sent to {name}, frames {first} to {last}")`;
  - Positives mode, negatives: `(true, "RollNote: positives are sent from Convert, to {name}")`.
- Group (under Roll, `.disabled(locked)`): label `API key`; without a key a masked `Input` and hint `Make a key in RollNote: Profile, Connected apps, Rollscan.` with Enter/Blur calling `set_key`; with a key, `rn_abc…` and a `Remove` button. `Shoot` select (`"{name} · {film}"`, `" (done)"` suffix) → saves `rollnote_shoot`, `rollnote_shoot_name`, then `read_frames`. Checkbox `Send pictures to this shoot` → `rollnote_send`. For negatives, `segmented("rollnote-sends", "rollnote_sends", [("scans","Scans"),("positives","Positives")], …)`. Errors show in the group as a hint in the warning colour (`shown().error`).
- At start-up (root, once): `shoots()` and, with a shoot picked, `read_frames()`, off the window thread, then reload the status.
- [ ] **Step 1: Tests** in `texts.rs` tests: one per copy line above, with `Snapshot` JSON built as in `scan/mod.rs` tests, including `rollnote_line_when_unreachable` (frames null, error set) and `rollnote_line_second_strip` (start 7, frames 6, shoot of 3 → `frames 4 to 12 will be added`).
- [ ] **Step 2–4:** fail, implement, pass (`cargo test app::scan`).
- [ ] **Step 5:** `cargo clippy --all-targets -- -D warnings` clean; commit `feat(app): a rollnote group to pick the shoot pictures go to`.

### Task 7: Send to RollNote in Convert

**Files:**
- Modify: `src/app/convert/strip.rs` (button beside `Save all`), `src/app/convert/mod.rs` (`send_to_rollnote`), confirm dialog as `root.rs:283` opens one.

**Interfaces:**
- Consumes: `frame_number`, `outlook`, `numbers_text`, `small_jpeg_of_tiff`, `RollNote::{read_frames, send}`.
- Produces: `fn send_to_rollnote(&mut self, window, cx)`, shown when `sends_now()` and polarity negative and `Sends::Positives`; acts on picked ids or all, like `save_all`.
  - Sort the negatives: by `frame_number(raw stem, file_stem)`; `None` → "not from this roll"; positive file `<out_dir>/<stem>_positive.tif` absent → "not converted yet".
  - Off-thread `read_frames`; `outlook` over the numbers kept; replaced non-empty → dialog `"Frames {numbers_text} already have a picture in RollNote. Replace them?"` with `Replace` / `Cancel`.
  - Then one `backend.run` per picture, in number order: `small_jpeg_of_tiff` + `send`; save-log lines `"{file}: sent to RollNote, frame {n}"` / `"{file}: not sent to RollNote: {e}"`; status line at the end: `"{k} sent to {name}."` plus `" {j} not converted yet: save them first."` and `" {i} not from this roll ({roll}): not sent."` when non-zero. A `Refused` stops the rest.
- [ ] **Step 1:** No GPUI test harness exists; pure part tested: move the sorting into `rollnote.rs` as `pub fn sort_positives(raws: &[(u64, String)], file_stem: &str, positive_exists: impl Fn(&str) -> bool) -> Sorted { send: Vec<(u64, u32, String)>, not_converted: usize, not_this_roll: usize }`, tests `sort_positives_by_roll_and_conversion`.
- [ ] **Step 2–4:** fail, implement, pass.
- [ ] **Step 5:** clippy clean; commit `feat(app): convert sends the saved positives to rollnote`.

### Task 8: Docs

**Files:**
- Modify: `docs/using-the-app.md` (new section "Send to RollNote" after Name the roll, and a paragraph in Convert negatives; window table's Left row), `README.md` (The app), `docs/how-it-works.md` (a RollNote paragraph: what is sent, when, and that the scan never waits for it).
- [ ] **Step 1:** Write them. **Step 2:** `cargo test` (whole suite, once) and `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check`.
- [ ] **Step 3:** Commit `docs: sending pictures to rollnote`.

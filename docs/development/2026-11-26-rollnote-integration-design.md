# RollNote integration: design

Status: draft, 2026-11-26. Issue: #14. Needs RollNote/rollnote-api#91 (API keys) and
RollNote/rollnote-front#92 (the page that makes them).

## Intent

RollNote is the notebook a photographer fills while shooting a roll: one shoot per roll, one
frame per picture taken, with its settings. Rollscan scans that roll. Today the scans stay in
a folder; the person has to put each one on its frame in RollNote by hand.

With this, the person picks the roll's shoot in Rollscan once, and each picture lands on its
frame in RollNote by itself: the scan of a slide as soon as it is shot, a negative either as
shot or once converted, as they choose.

## Goals

- Connect Rollscan to a RollNote account with an API key made in RollNote
  (Profile > Connected apps > Rollscan), pasted once in Rollscan.
- Pick the shoot the roll belongs to from the account's shoots.
- Send each picture to the frame of the same number: `paris_07.jpg` goes on frame 7.
- Choose, for negatives, what is sent:
  - **Scans**: each picture as shot, sent as soon as it is saved, during the scan.
  - **Positives**: nothing during the scan; a **Send to RollNote** button in Convert sends
    the positives saved from this roll's negatives.
- Slides are always sent as shot: their scan is already the positive, and Convert takes
  negatives only.
- Sending is on by default once a shoot is picked, and can be turned off.
- Before a scan, warn when the scan goes past the frames the shoot has. Frames missing in
  RollNote are then added when their picture is sent.
- Never stop or slow a scan because of RollNote: no network, a refused key or the API down
  costs a line in the Activity log, never a frame.

## Non-goals

- A queue that survives quitting the app. What failed is said in the log; in Positives mode
  the button sends again, in Scans mode it is not re-sent (see "Not done").
- Sending from the command line (`cli.rs`).
- Editing anything else in RollNote: frame settings, notes, creating a shoot.
- Any RollNote server other than the one the app talks to (`https://api.roll-note.com`).
- Keeping the key in the system's keychain.

## Anti-goals (failure even if it "works")

- A picture on the wrong frame, or in the wrong shoot.
- A picture already in RollNote replaced without the person having been told it would be.
- A scan that pauses, fails or loses a frame because of the network.
- The key shown in full anywhere after it is pasted, or written to the log.
- Full-size camera files (15 to 20 MB on an X-T5) uploaded for a picture RollNote stores
  at 1600 px and 200 KB.

## Constraints

- The API (RollNote/rollnote-api#91), with the header `x-api-key: rn_…`, allows only:
  - `GET /shoot` (paginated, `search`, `all=true` up to 500, pinned first then newest; each
    shoot has `id`, `name`, `frameCount`, `doneAt`, `film`);
  - `GET /shoot/:id`, `GET /shoot/:id/frames` (every frame, ascending `number`, 1..N
    without gaps, `imageId` null when it has no picture);
  - `POST /frame` with `{ "shoot": "<id>" }`: adds frame N+1, the number is the server's;
    201 with the new frame (`id`, `number`, …); 400 on a shoot marked done;
  - `PUT /frame/:id/image`: multipart, one file in field `image`, JPEG/PNG/WebP/AVIF (no
    TIFF), at most 25 MiB and 50 MP. It replaces the frame's picture without asking. It
    works on a done shoot's frames: only adding frames is refused there.
- Errors: 401 for a bad, expired or deleted key; 404 for a shoot or frame not the key's;
  429 and 503 with `Retry-After` when uploads pile up (3 per user, 4 for the API at once);
  100 requests a minute per IP on the other routes.
- Error bodies are Nest's JSON, `{ "statusCode", "message" }`, `message` a string or a list
  of strings: that is the "why" the log lines quote.
- The app is Rust + GPUI (`gpui-kit`). The only HTTP client is `ureq` 3 (rustls, json),
  already a dependency, used in `updates.rs`.
- Settings live in `settings.json` in the config folder (`settings.rs`); every field goes
  through `from_map`, `to_map`, the `groups` array and `update`.
- Convert saves `<raw stem>_positive.tif`, a 16-bit TIFF; nothing in the app reads a TIFF
  back today.

## Approaches considered

1. **Send what the person chose, at the moment it exists** (picked). Scans mode hooks the
   scan's `on_frame`; Positives mode is a button in Convert over the positives already
   saved. Mirrors the two ways a roll is finished: kept as shot, or converted.
2. **Send on Convert's Save only.** One place to hook, every picture converted and cropped.
   Rejected: slides never go through Convert, and someone who keeps negatives as shot would
   have nothing sent.
3. **Send the camera JPEG at scan time, always.** Simplest. Rejected for negatives on its
   own: a negative in RollNote is rarely what the person wants to look at; kept as the
   Scans mode.

For frames the shoot does not have: they are added (`POST /frame` until the number exists),
and the checklist says so before the scan starts. Rejected: not sending them (the picture is
lost to RollNote), asking during the scan (a window in the middle of an unattended scan).

## Design

### 1. The RollNote group

A fourth group in the Scan view's left panel, under **Roll**, locked while a scan runs like
the others:

```
RollNote
  API key     [rn_abc… ············]  (Remove)
  Shoot       [Paris, May 2026 ▾]     36 frames · Portra 400
  [x] Send pictures to this shoot
  Send        ( Scans | Positives )   ← negatives only
```

- **API key**: a masked field. Once accepted it shows only its start (`rn_abc…`) and a
  **Remove** button. Pasting a key checks it with `GET /shoot?pageSize=1`; 401 says "RollNote
  refused this key: make a new one in RollNote, Profile, Rollscan". A hint under the empty
  field says where keys are made.
- **Shoot**: a select of the account's shoots (`GET /shoot?all=true`), in the API's order,
  each "name · film", done shoots marked "(done)". Loaded when the key is accepted, at
  start-up when a key is kept, and on **Refresh** in the top bar. None picked: nothing is
  sent. Under it, the shoot's frame count and film.
- **Send pictures to this shoot**: on by default when a shoot is picked.
- **Send**: shown for negatives only. Default **Scans**.

Kept between runs: the shoot's id and name, the switch, the mode, in `settings.json` like the
Roll fields. The key is kept in a file of its own, `rollnote.json` in the config folder,
readable by the user only on Linux and macOS (mode 600); it never goes into `settings.json`,
the snapshot the page reads, or the log.

The API's address is `https://api.roll-note.com`; the `ROLLSCAN_ROLLNOTE_URL` environment
variable replaces it, to develop against a local API.

### 2. The warning before a scan

With a shoot picked and sending on, the scan's last number is `First number + Frames - 1`.
The app reads the shoot's frames (`GET /shoot/:id/frames`) when the shoot is picked, on
Refresh, and again at **Start scan**, so the scan starts from RollNote as it is then. A change
of Frames or First number only recomputes the line from the list already read. The checklist
over **Start scan** gets a fourth line, a warning that never greys out Start scan:

- the scan goes past the shoot's frames: "RollNote: Paris has 30 frames. This scan goes up
  to 36: frames 31 to 36 will be added.";
- the shoot is done and the scan goes past it: "RollNote: Paris is marked done: frames 31
  to 36 can't be added, their pictures won't be sent.";
- frames in the scan's range already have a picture: "RollNote: frames 7 to 12 already have
  a picture: the scan replaces it." (Scans mode; in Positives mode the button says it
  before sending, section 4);
- everything matches: a green line "RollNote: sent to Paris, frames 1 to 36".

When the frames can't be read (offline), the line says "RollNote: can't reach it, pictures
will be sent if it comes back" and the scan still starts.

### 3. Sending during a scan (Scans mode, and slides)

`ScanReport::on_frame(n, files, …)` hands `n` and the JPEG among `files` to a sender: one
background thread with its own queue, so the scan never waits on it. `n` is the file's
number (`First number` plus the frames shot), and the RollNote frame number: the second
strip of a roll cut in sixes, First number 7, lands on frames 7 to 12. A shot with no JPEG
(the camera set to RAW only) is not sent: one log line, "frame 7: no JPEG, not sent to
RollNote: set the camera to RAW+JPEG". For each picture, in order:

1. Make the frame exist: while the shoot's highest number is under `n`, `POST /frame`; each
   answer gives the new frame's `id` and `number`, added to the frames list read at Start
   scan. Frame `n` is always found by its number. When an answer's number is past `n`, or
   frame `n` is missing from a list that should hold it, frames were added on the web
   meanwhile: the sender reads `GET /shoot/:id/frames` again and takes frame `n` from it.
2. Read the JPEG, make it at most 1600 px on its long edge, encode it as a JPEG
   (`image` resize, `jpeg-encoder`, quality about 90): a few hundred KB.
3. `PUT /frame/<id of the frame numbered n>/image`.

One upload at a time. A 429 or 503 is retried after its `Retry-After` (5 s if none), three
times. Anything else is a log line, "frame 7: not sent to RollNote: <why>"; a 401 stops the
sender for the rest of the scan with one line saying the key was refused. A shoot marked
done skips the frames it doesn't have, one line for all of them. Each picture sent is a log
line too ("frame 7: sent to RollNote"), so the Activity log tells the whole story.

The scan's "Done" line stays the scan's; when the sender finishes after it, it adds
"RollNote: 36 pictures sent to Paris" (or "34 of 36 …, see above").

### 4. Sending positives (Positives mode)

Convert gets a **Send to RollNote** button beside **Save**, shown when a shoot is picked,
sending is on and the mode is Positives. It acts on the negatives selected, or all of them,
like Save:

- A negative belongs to the roll when its RAW file's stem is `<Roll's file name>_<number>`.
  Others are skipped, said once: "3 not from this roll (Paris): not sent".
- A negative is sent when its positive, `<stem>_positive.tif`, is in the scans' folder.
  Those without are counted: "6 not converted yet: save them first".
- Before sending, the shoot's frames are read fresh, then the same checks as section 2 for
  the numbers about to be sent: frames to add, frames that already have a picture. When
  some would be replaced, the button asks first: "Frames 7 to 12 already have a picture in
  RollNote. Replace them?"
- Then section 3's steps, from the TIFF: read it back (the `image` crate's `tiff` feature),
  make it 8-bit and 1600 px, encode as JPEG, send. Said in Convert's save log, one line per
  picture, and a status line at the end.

### 5. What changes in the code

- `src/rollnote.rs`: the API client (key, address, shoots, frames, add frame, upload) and
  the 1600 px JPEG, with pure helpers for the frame number of a file, the frames to add and
  the warning's numbers.
- `settings.rs`: the shoot (id and name), the switch, the mode.
- `session.rs`: the sender thread, fed by `ScanReport::on_frame`; its lines go through
  `Session::log`.
- `app/scan/`: the RollNote group, the checklist line, Refresh reloading the shoots.
- `app/convert/`: the button and its lines.
- `Cargo.toml`: `image` gains the `tiff` feature.
- Docs: `docs/using-the-app.md` (a RollNote section; Convert), `README.md` (The app),
  `docs/how-it-works.md` (what is sent, and that the scan never waits for it).

### 6. Tests

`cargo test`, no network: the pure helpers (numbers from file names, frames to add, the
warning in each case, the 1600 px resize), the client against a small HTTP server in the
test (`std::net::TcpListener`) answering like the API (frames list, 201 on add, 401, 429
then 200), and `on_frame` handing pictures to the sender. Nothing against the real API.

## Not done

- In Scans mode, a picture that failed to send is not sent again by the app; the person
  uploads it in RollNote by hand, or scans again. A "Send again" can come later if it is
  missed.
- No progress bar for sending; the log is the progress.
- A RollNote frame deleted or renumbered on the web during a scan is not noticed until the
  next Refresh.

## Left to the builder

- The exact gpui-kit widgets for the masked field and the select, following `left.rs` and
  `root.rs`.
- How the sender's thread and queue are built (`async-channel` is already there), as long as
  `on_frame` never blocks.
- The resize filter and the JPEG quality, within "about 1600 px, a few hundred KB".

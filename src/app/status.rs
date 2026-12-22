//! What the session is doing, as the window shows it: read again each time the session
//! says something happened, and after each thing the window asks of it.
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use serde::Deserialize;
use serde_json::Value;

use super::{Backend, alert, pump};
use crate::devices::Port;
use crate::rollnote::{Cause, Frame, Shoot};
use crate::session::State;
use crate::settings::Settings;

/// How long the session is waited on for news before asking again.
const WAIT: Duration = Duration::from_secs(15);

/// The session's `snapshot()`, read into types.
#[derive(Clone, Debug, Deserialize)]
pub struct Snapshot {
    pub state: State,
    /// What went wrong, or what the state is about.
    pub message: String,
    /// The camera's model, when one is connected.
    pub camera: Option<String>,
    /// Cameras plugged in that need setting up before they can be used (Windows only).
    pub cameras_to_set_up: Vec<String>,
    /// The port the scanner is connected on.
    pub arduino: Option<String>,
    pub ports: Vec<Port>,
    pub settings: Settings,
    pub calibration: Option<CalibrationShown>,
    pub progress: Option<Progress>,
    /// How many RAW files of the latest scan are waiting for the Convert tab.
    pub scanned_negatives: usize,
    /// Goes up with each picture checked (`Session::latest_jpeg`).
    pub image_version: u64,
    /// The camera has a live view.
    pub live: bool,
    pub waiting: Option<Waiting>,
    /// The film's base as just measured, for the next calibration.
    pub measured_base: Option<BaseShown>,
    #[serde(default)]
    pub rollnote: RollNoteShown,
    /// The newest event it takes in: tells which of two snapshots is the older.
    pub last_event_id: u64,
}

impl Snapshot {
    /// Nothing running: the window may start something.
    pub fn idle(&self) -> bool {
        matches!(self.state, State::Idle | State::Error)
    }
}

/// RollNote as the session last read it (`RollNote::shown`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct RollNoteShown {
    /// The key's start, when one is kept.
    pub key: Option<String>,
    /// The server the key goes to.
    #[serde(default)]
    pub server: String,
    pub shoots: Vec<Shoot>,
    pub frames: Option<FramesShown>,
    /// Why the shoots or the frames couldn't be read, last time, and which kind of reason.
    pub error: Option<String>,
    pub cause: Option<Cause>,
}

/// The frames of one shoot: the one picked.
#[derive(Clone, Debug, Deserialize)]
pub struct FramesShown {
    pub shoot: String,
    pub list: Vec<Frame>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CalibrationShown {
    /// The format it was made for ("35mm", "6x7"...).
    pub format: Option<String>,
    /// When, ISO 8601 UTC.
    pub date: String,
    /// It was made for the format chosen now (None: not said when it was made).
    pub matches_selection: Option<bool>,
    /// It was made the way the camera connected now shoots (live view or not).
    pub matches_camera: bool,
    /// It was made for the roll named now.
    pub matches_film: bool,
    pub film_base: Option<BaseShown>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct BaseShown {
    pub level: f32,
    pub grain: f32,
    /// Measured on a whole blank frame, not on a gap drawn by hand.
    pub whole_frame: bool,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Progress {
    /// Frames saved.
    pub n: u32,
    /// Frames asked for.
    pub of: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Waiting {
    /// The frame waited on.
    pub n: u32,
    pub kind: WaitingFor,
    /// Bare film: the scanner guesses it is the end of the roll.
    #[serde(default)]
    pub end: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitingFor {
    /// A frame to line up by hand, then Shoot it.
    LineUp,
    /// The base measured is out of date: go on with a guess, or stop.
    FilmBase,
    /// Only bare film where a frame should be: end of the roll, skip it, or shoot it.
    BareFilm,
}

/// A line the session wrote for the activity log.
#[derive(Clone, Debug)]
pub struct Logged(pub String);

impl Logged {
    fn from_event(event: &Value) -> Option<Logged> {
        (event["type"] == "log").then_some(Logged(event["text"].as_str()?.to_string()))
    }
}

/// The session as the window knows it. Observe it to follow its snapshot, subscribe to
/// it for the activity log.
pub struct Status {
    backend: Backend,
    snap: Arc<Snapshot>,
    /// The first look for the camera and the scanner is over.
    looked: bool,
    /// A look asked for by the window is under way (`refresh`).
    refreshing: bool,
    reading_rollnote: bool,
}

impl EventEmitter<Logged> for Status {}

fn read(backend: &Backend) -> Arc<Snapshot> {
    Arc::new(serde_json::from_value(backend.session.snapshot()).expect("the session's snapshot"))
}

impl Status {
    pub fn new(backend: Backend, window: &mut Window, cx: &mut Context<Self>) -> Status {
        let snap = read(&backend);
        let session = backend.session.clone();
        let reader = backend.clone();
        let mut last = 0;
        pump(
            window,
            cx,
            move || {
                let events = session.events_after(last, WAIT);
                let newest = events.last()?["id"].as_u64()?;
                last = newest;
                Some((events, read(&reader)))
            },
            |status: &mut Status, (events, snap), _, cx| {
                status.take(snap);
                status.looked |= events.iter().any(|event| event["type"] == "devices");
                for line in events.iter().filter_map(Logged::from_event) {
                    cx.emit(line);
                }
                cx.notify();
                true
            },
        );
        Status {
            backend,
            snap,
            looked: false,
            refreshing: false,
            reading_rollnote: false,
        }
    }

    /// The camera and the scanner were looked for at least once.
    pub fn looked(&self) -> bool {
        self.looked
    }

    /// The camera and the scanner are being looked for, at the start or again.
    pub fn refreshing(&self) -> bool {
        self.refreshing || !self.looked
    }

    /// Looks for the camera and the scanner again, and reads RollNote again. One look at a
    /// time: a key held down, or pressed again, doesn't queue them up.
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.refreshing() || !self.snap.idle() {
            return;
        }
        self.refreshing = true;
        cx.notify();
        let refreshed = self.backend.run(cx, |backend| backend.session.refresh());
        cx.spawn_in(window, async move |status, cx| {
            let done = refreshed.await;
            let _ = status.update_in(cx, |status, window, cx| {
                status.refreshing = false;
                if let Err(e) = done {
                    alert::error(e, window, cx);
                }
                status.reload(cx);
                cx.notify();
            });
        })
        .detach();
        self.read_rollnote(cx);
    }

    /// Reads RollNote again, apart: the camera and the scanner never wait on it. What went
    /// wrong is in the snapshot.
    pub fn read_rollnote(&mut self, cx: &mut Context<Self>) {
        if self.reading_rollnote {
            return;
        }
        self.reading_rollnote = true;
        let read = self.backend.run(cx, |backend| {
            backend.session.read_rollnote();
            Ok(())
        });
        cx.spawn(async move |status, cx| {
            let _ = read.await;
            let _ = status.update(cx, |status, cx| {
                status.reading_rollnote = false;
                status.reload(cx);
            });
        })
        .detach();
    }

    pub fn snap(&self) -> &Arc<Snapshot> {
        &self.snap
    }

    /// Two reads can end in the other order: one older than what is held is dropped.
    fn take(&mut self, snap: Arc<Snapshot>) {
        if snap.last_event_id >= self.snap.last_event_id {
            self.snap = snap;
        }
    }

    /// Reads the session again: after the window asked something of it.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let read = self.backend.run(cx, |backend| Ok(read(backend)));
        cx.spawn(async move |status, cx| {
            if let Ok(snap) = read.await {
                let _ = status.update(cx, |status, cx| {
                    status.take(snap);
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

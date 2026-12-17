//! What the session is doing, as the window shows it: read again each time the session
//! says something happened, and after each thing the window asks of it.
use std::time::Duration;

use gpui_kit::*;
use serde::Deserialize;
use serde_json::Value;

use super::{Backend, pump};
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

/// What the session said happened, beyond its new state.
#[derive(Clone, Debug)]
pub enum Happened {
    /// A line for the activity log.
    Log(String),
    /// A new picture was checked: `Session::latest_jpeg`.
    Image,
}

impl Happened {
    fn from_event(event: &Value) -> Option<Happened> {
        Some(match event["type"].as_str()? {
            "log" => Happened::Log(event["text"].as_str()?.to_string()),
            "image" => Happened::Image,
            _ => return None,
        })
    }
}

/// The session as the window knows it. Observe it to follow its snapshot, subscribe to
/// it for what happened.
pub struct Status {
    backend: Backend,
    snap: Snapshot,
}

impl EventEmitter<Happened> for Status {}

fn read(backend: &Backend) -> Snapshot {
    serde_json::from_value(backend.session.snapshot()).expect("the session's snapshot")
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
                status.snap = snap;
                for happened in events.iter().filter_map(Happened::from_event) {
                    cx.emit(happened);
                }
                cx.notify();
                true
            },
        );
        Status { backend, snap }
    }

    pub fn snap(&self) -> &Snapshot {
        &self.snap
    }

    /// Reads the session again: after the window asked something of it.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let read = self.backend.run(cx, |backend| Ok(read(backend)));
        cx.spawn(async move |status, cx| {
            if let Ok(snap) = read.await {
                let _ = status.update(cx, |status, cx| {
                    status.snap = snap;
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

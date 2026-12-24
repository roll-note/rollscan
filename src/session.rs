//! The app's hold on the scanner: one Arduino, one camera, one operation at a time.
//!
//! Long operations (calibrate, test shot, motor test, scan) run in a background thread and
//! report through events the page follows live. A scan that can't find a frame pauses and
//! waits for the user to line it up and press Shoot it (or Stop).
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::arduino::{Arduino, Play};
use crate::camera::{AVERAGE_FRAMES, Camera, Live, LiveState, TetheredCamera, has_extension};
use crate::centering::{
    Bare, Calibration, CenterResult, PitchTracker, ScanEvents, ScanJob, scan_strip,
};
use crate::detect::{Detection, FilmBase, Polarity, Status, base_out_of_date, detect_frame_with};
use crate::devices::{self, Port};
use crate::operations::{self, CAL_STEPS, NUDGE_STEPS};
use crate::rollnote::{self, ApiError, RollNote};
use crate::settings::{Kept, Settings, SettingsStore, expand_user};
use crate::winusb::{self, UsbCamera};
use crate::{Error, Gray, Result, formats, process};

pub const MAX_EVENTS: usize = 500;
/// The longest move by hand asked for in millimetres: a little more than the longest frame.
pub const MAX_MOVE_MM: f64 = 100.0;

const TRANSPORT_TEST_DONE: &str = "Motor & servo test done. You should have seen the pressure plate lift twice, and the \
     film move slightly forward, then back to where it was. Nothing moved? Check every GND \
     wire first, then that the ULN2003 board's power jumper is on, then that the servo's \
     signal wire is on D9.";
const PAUSE_REASON: &str = "Frame not found: line it up with the arrows, then press Shoot it";
const BASE_REASON: &str = "This film is clearer than the base measured at the calibration: that \
    measure is not this film's. Go on with a guess of the base from each picture, or stop and \
    calibrate again";
const BARE_REASON: &str = "Only bare film where a frame should be: the end of the roll, or a \
    blank or failed frame. End the scan, skip it, or shoot it";
/// What the log and the checklist say when RollNote can't be reached.
pub const CANT_REACH: &str = "RollNote: can't reach it, pictures will be sent if it comes back";

/// What a scan is waiting for the user to say.
#[derive(Clone, Copy, PartialEq)]
enum PauseKind {
    LineUp,   // a frame to line up by hand, then shoot
    FilmBase, // the measured base is out of date: go on with a guess?
    BareFilm, // only bare film where a frame should be: the end, skip it, or shoot it?
}

impl PauseKind {
    fn as_str(self) -> &'static str {
        match self {
            PauseKind::LineUp => "line_up",
            PauseKind::FilmBase => "film_base",
            PauseKind::BareFilm => "bare_film",
        }
    }

    fn reason(self) -> &'static str {
        match self {
            PauseKind::LineUp => PAUSE_REASON,
            PauseKind::FilmBase => BASE_REASON,
            PauseKind::BareFilm => BARE_REASON,
        }
    }
}

/// The film's base as the page is told of it.
fn shown_base(base: &FilmBase) -> Value {
    json!({ "level": base.level, "grain": base.grain, "whole_frame": base.profile.is_some() })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Idle,
    Error,
    Calibrating,
    Shooting,
    Testing,
    Scanning,
    WaitingForUser,
    Moving,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Idle => "idle",
            State::Error => "error",
            State::Calibrating => "calibrating",
            State::Shooting => "shooting",
            State::Testing => "testing",
            State::Scanning => "scanning",
            State::WaitingForUser => "waiting_for_user",
            State::Moving => "moving",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Operation {
    FilmBase,
    Calibrate,
    TestShot,
    TransportTest,
    Scan,
}

impl Operation {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "film_base" => Operation::FilmBase,
            "calibrate" => Operation::Calibrate,
            "test_shot" => Operation::TestShot,
            "transport_test" => Operation::TransportTest,
            "scan" => Operation::Scan,
            _ => return None,
        })
    }

    fn running(self) -> State {
        match self {
            Operation::FilmBase | Operation::Calibrate => State::Calibrating,
            Operation::TestShot => State::Shooting,
            Operation::TransportTest => State::Testing,
            Operation::Scan => State::Scanning,
        }
    }
}

/// Why the session didn't do what it was asked.
#[derive(Debug)]
pub enum Refused {
    /// Another operation is running.
    Busy(String),
    /// The operation can't run now; the message says why.
    NotAvailable(String),
    Failed(Error),
}

impl From<Error> for Refused {
    fn from(e: Error) -> Self {
        Refused::Failed(e)
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Refused::Busy(m) | Refused::NotAvailable(m) => f.write_str(m),
            Refused::Failed(e) => e.fmt(f),
        }
    }
}

fn not_available<T>(message: &str) -> std::result::Result<T, Refused> {
    Err(Refused::NotAvailable(message.to_string()))
}

/// How the session finds and connects to the hardware. Tests put a simulated rig here.
#[allow(clippy::type_complexity)]
pub struct Devices {
    pub make_camera: Box<dyn Fn() -> Result<Box<dyn Camera>> + Send + Sync>,
    pub make_arduino: Box<dyn Fn(&str) -> Result<Arduino> + Send + Sync>,
    pub list_ports: Box<dyn Fn() -> Vec<Port> + Send + Sync>,
    pub detect_camera: Box<dyn Fn() -> Option<String> + Send + Sync>,
    /// Cameras plugged in that gphoto2 can't open until they are set up (Windows only).
    pub cameras_to_set_up: Box<dyn Fn() -> Vec<UsbCamera> + Send + Sync>,
    pub set_up_camera: Box<dyn Fn(&UsbCamera) -> Result<()> + Send + Sync>,
}

impl Devices {
    pub fn real() -> Self {
        Devices {
            // With its live view on screen when the camera has one. Frames are still
            // centered from real shots (see LiveCamera).
            make_camera: Box::new(|| Ok(Box::new(TetheredCamera::new()?))),
            make_arduino: Box::new(Arduino::open),
            list_ports: Box::new(devices::list_ports),
            detect_camera: Box::new(|| {
                if cfg!(target_os = "macos") {
                    // macOS grabs cameras for Photos / Image Capture; stop that so gphoto2
                    // can use the camera.
                    let _ = process::run(
                        &["killall", "PTPCamera", "ptpcamerad"],
                        Some(Duration::from_secs(5)),
                    );
                }
                devices::detect_camera(&process::run)
            }),
            cameras_to_set_up: Box::new(|| {
                if cfg!(windows) {
                    winusb::cameras_needing_driver(&process::run)
                } else {
                    Vec::new()
                }
            }),
            set_up_camera: Box::new(|camera| winusb::install(camera, &process::run)),
        }
    }
}

/// What the page is told about: read at any time, changed in short steps.
struct Shown {
    state: State,
    message: String,
    camera_model: Option<String>,
    cameras_to_set_up: Vec<UsbCamera>,
    camera: bool,            // connected
    arduino: Option<String>, // the port it is connected on
    ports: Vec<Port>,
    progress: Option<(u32, u32)>, // frames saved, frames asked for
    /// The RAW files the latest scan of negatives saved, until the Convert tab takes them.
    scanned: Vec<PathBuf>,
    /// The frames the latest scan saved, in order, for the window's filmstrip.
    saved: Vec<Saved>,
    jpeg: Option<Arc<Vec<u8>>>,
    image_version: u64,
    pause: Option<Pause>,
}

/// A frame a scan saved: its number, its files, and a small picture of it.
#[derive(Clone, Debug)]
pub struct Saved {
    pub n: u32,
    pub files: Vec<PathBuf>,
    /// A JPEG about `THUMB_WIDTH` wide, of what the scanner last looked at for it.
    pub thumb: Option<Arc<Vec<u8>>>,
}

/// How wide the filmstrip's pictures are made.
const THUMB_WIDTH: usize = 320;

/// How often a wait for a live frame looks at whether the live view is still running.
const LIVE_STATE_CHECK: Duration = Duration::from_millis(100);

/// How long quitting waits for a look for the devices to let go of them.
const CLOSE_WAIT: Duration = Duration::from_millis(500);

/// What the page is given when it asks for the live view.
pub struct LiveShot {
    /// The frame's number, the camera's JPEG, and what was found in it: the picture's size
    /// (`w`, `h`), `status`, `offset_px`, `frame_width_px` and `gaps`, as for a shot.
    pub frame: Option<(u64, Arc<Vec<u8>>, Value)>,
    /// "running", "paused" (a picture is being taken), "off" (switched off, or starting
    /// again) or "down".
    pub state: &'static str,
    /// Why it is down.
    pub reason: Option<String>,
}

/// A scan waiting for the user. The scan's thread has the Arduino, so the page's arrow
/// buttons send their moves to it through here.
struct Pause {
    n: u32,
    answer: mpsc::Sender<PauseAnswer>,
    kind: PauseKind,
    /// Bare film: the scanner guesses it is the end of the roll.
    end: bool,
}

enum PauseAnswer {
    Shoot,
    /// Bare film: nothing to keep here, look one frame further.
    Skip,
    /// Bare film: the end of the roll, the scan ends.
    End,
    Stop,
    Nudge(i64, mpsc::Sender<()>), // steps; a word back once the film has moved (or failed to)
}

#[derive(Default)]
struct Hardware {
    camera: Option<Box<dyn Camera>>,
    arduino: Option<Arduino>,
}

struct Events {
    log: VecDeque<Value>,
    next_id: u64,
}

pub struct Session {
    pub store: SettingsStore,
    cal_path: PathBuf,
    /// The calibration as last read from there.
    cal: Mutex<Kept<Calibration>>,
    devices: Devices,
    /// Held by each command from the page for as long as it takes, so they run one at a time.
    control: Mutex<()>,
    status: Mutex<Shown>,
    /// Held by the running operation from start to end, and by a command that uses the
    /// hardware when none is running.
    hardware: Mutex<Hardware>,
    /// The connected camera's live view, if it has one. Read without waiting for the
    /// hardware: the page shows it while an operation runs.
    live: Mutex<Option<Live>>,
    /// The window shows the live view: it is off otherwise (`watch_live`).
    watched: AtomicBool,
    events: Mutex<Events>,
    new_event: Condvar,
    stop: AtomicBool,
    /// The part of the picture the film's base is to be measured in, picked by hand
    /// (`None`: the whole of a blank frame). Read by the measure when it starts.
    base_area: Mutex<Option<Area>>,
    /// The film's base as just measured: the next calibration is made with it.
    measured_base: Mutex<Option<FilmBase>>,
    /// RollNote's API, with the key and the shoots and frames last read from it.
    rollnote: Arc<RollNote>,
}

/// Columns `x0..x1` of rows `y0..y1` of the picture the frame is looked for in.
pub type Area = (usize, usize, usize, usize);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The same, given up when it isn't free within `limit`.
fn lock_within<T>(mutex: &Mutex<T>, limit: Duration) -> Option<MutexGuard<'_, T>> {
    let deadline = std::time::Instant::now() + limit;
    loop {
        match mutex.try_lock() {
            Ok(held) => return Some(held),
            Err(TryLockError::Poisoned(held)) => return Some(held.into_inner()),
            Err(TryLockError::WouldBlock) if std::time::Instant::now() >= deadline => return None,
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

/// A time as the page reads it (ISO 8601, UTC).
pub(crate) fn iso_utc(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (days, rest) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // days since 1970 to a date: Howard Hinnant's civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Whether `e` came of writing the scan's files: a full disk, a folder it can't write in.
/// The serial port's errors are of other kinds.
fn written_wrong(e: &std::io::Error) -> bool {
    use std::io::ErrorKind::*;
    matches!(
        e.kind(),
        StorageFull
            | QuotaExceeded
            | FileTooLarge
            | PermissionDenied
            | ReadOnlyFilesystem
            | NotFound
            | AlreadyExists
            | IsADirectory
            | NotADirectory
    )
}

impl Session {
    pub fn new(
        store: SettingsStore,
        cal_path: impl Into<PathBuf>,
        devices: Devices,
        rollnote: Arc<RollNote>,
    ) -> Arc<Session> {
        let session = Arc::new(Session {
            store,
            cal_path: cal_path.into(),
            cal: Mutex::new(Kept::new()),
            devices,
            control: Mutex::new(()),
            status: Mutex::new(Shown {
                state: State::Idle,
                message: String::new(),
                camera_model: None,
                cameras_to_set_up: Vec::new(),
                camera: false,
                arduino: None,
                ports: Vec::new(),
                progress: None,
                scanned: Vec::new(),
                saved: Vec::new(),
                jpeg: None,
                image_version: 0,
                pause: None,
            }),
            hardware: Mutex::new(Hardware::default()),
            base_area: Mutex::new(None),
            measured_base: Mutex::new(None),
            live: Mutex::new(None),
            watched: AtomicBool::new(true),
            events: Mutex::new(Events {
                log: VecDeque::new(),
                next_id: 1,
            }),
            new_event: Condvar::new(),
            stop: AtomicBool::new(false),
            rollnote,
        });
        session.warn_in_clear();
        session
    }

    /// Keeps a RollNote key, checked with RollNote at `server` (typed; nothing is the
    /// default one). See `RollNote::set_key`.
    pub fn set_rollnote_key(
        &self,
        server: &str,
        key: &str,
    ) -> std::result::Result<Vec<rollnote::Shoot>, ApiError> {
        let shoots = self.rollnote.set_key(server, key)?;
        self.warn_in_clear();
        Ok(shoots)
    }

    /// Says so when the key goes to a server over the network without https.
    fn warn_in_clear(&self) {
        if let Some(server) = self.rollnote.server_in_clear() {
            self.log(&format!(
                "RollNote: {server} is not reached over https: the key travels in clear. Use \
                 https:// unless the server is on this computer or your own network."
            ));
        }
    }

    /// RollNote's API, which the scan sends its pictures to.
    pub fn rollnote(&self) -> &Arc<RollNote> {
        &self.rollnote
    }

    /// Reads RollNote's shoots again, and the picked shoot's frames. What went wrong is
    /// kept, for the window to show.
    pub fn read_rollnote(&self) {
        if self.rollnote.key_shown().is_some()
            && self.rollnote.shoots().is_ok()
            && let Some(shoot) = self.store.load().rollnote_shoot
        {
            let _ = self.rollnote.read_frames(&shoot);
        }
    }

    // ------------------------------------------------------------------ events
    fn emit(&self, kind: &str, mut event: Value) {
        let mut events = lock(&self.events);
        event["id"] = json!(events.next_id);
        event["type"] = json!(kind);
        events.next_id += 1;
        events.log.push_back(event);
        if events.log.len() > MAX_EVENTS {
            events.log.pop_front();
        }
        self.new_event.notify_all();
    }

    fn log(&self, text: &str) {
        self.emit("log", json!({ "text": text }));
    }

    fn set_state(&self, state: State, message: &str) {
        let mut status = lock(&self.status);
        status.state = state;
        status.message = message.to_string();
        drop(status);
        self.emit(
            "state",
            json!({ "state": state.as_str(), "message": message }),
        );
    }

    /// The events after number `last_id`, waiting up to `timeout` for one to come.
    pub fn events_after(&self, last_id: u64, timeout: Duration) -> Vec<Value> {
        let events = lock(&self.events);
        let (events, _) = self
            .new_event
            .wait_timeout_while(events, timeout, |events| events.next_id - 1 <= last_id)
            .unwrap_or_else(PoisonError::into_inner);
        events
            .log
            .iter()
            .filter(|e| e["id"].as_u64() > Some(last_id))
            .cloned()
            .collect()
    }

    // ------------------------------------------------------------------ devices
    pub fn state(&self) -> State {
        lock(&self.status).state
    }

    pub fn message(&self) -> String {
        lock(&self.status).message.clone()
    }

    fn require_idle(&self) -> std::result::Result<(), Refused> {
        match self.state() {
            State::Idle | State::Error => Ok(()),
            _ => Err(Refused::Busy(
                "Wait for the current operation to finish".into(),
            )),
        }
    }

    /// Look for the camera and the Arduino again, and connect to them.
    pub fn refresh(&self) -> std::result::Result<(), Refused> {
        let _control = lock(&self.control);
        self.refresh_devices()
    }

    fn refresh_devices(&self) -> std::result::Result<(), Refused> {
        self.require_idle()?;
        let connected = self.connect_devices();
        self.emit("devices", json!({})); // the look is over, whatever came of it
        connected
    }

    fn connect_devices(&self) -> std::result::Result<(), Refused> {
        let ports = (self.devices.list_ports)();
        let to_set_up = (self.devices.cameras_to_set_up)();
        // gphoto2 may list a camera it can't open: it isn't tried until it is set up
        let model = if to_set_up.is_empty() {
            (self.devices.detect_camera)()
        } else {
            None
        };
        let mut hardware = lock(&self.hardware);
        {
            let mut status = lock(&self.status);
            status.ports = ports.clone();
            status.camera_model = model.clone();
            status.cameras_to_set_up = to_set_up;
        }
        // a live view that has stopped for good is started again with a new hold on the camera
        let live_down = lock(&self.live)
            .as_ref()
            .is_some_and(|live| matches!(live.state(), LiveState::Down(_)));
        if live_down {
            hardware.camera = None;
            *lock(&self.live) = None;
        }
        // a camera that fails to set up is said once the Arduino is connected: the motor
        // can still be tested
        let mut camera_failed = None;
        if model.is_some() && hardware.camera.is_none() {
            match (self.devices.make_camera)()
                .and_then(|mut camera| camera.setup().map(|()| camera))
            {
                Ok(mut camera) => {
                    if let Some(notice) = camera.notice() {
                        self.log(&notice);
                    }
                    *lock(&self.live) = camera.live();
                    hardware.camera = Some(camera);
                }
                Err(e) => camera_failed = Some(e),
            }
        } else if model.is_none() {
            hardware.camera = None;
            *lock(&self.live) = None;
        }
        lock(&self.status).camera = hardware.camera.is_some();
        let trouble = self.connect_arduino(&mut hardware, &ports);
        if let Some(e) = camera_failed {
            return Err(e.into());
        }
        let message = match (&hardware.arduino, trouble) {
            (Some(_), _) => String::new(),
            (None, Some(trouble)) => trouble,
            (None, None) => self.message(),
        };
        self.set_state(State::Idle, &message);
        self.follow_watched(&mut hardware);
        Ok(())
    }

    /// Turns the live view on or off: the window shows it, or no longer does. Off, the
    /// camera sends nothing until it is shown again, or until something that runs looks at
    /// the film through it. May wait for the camera.
    pub fn watch_live(&self, on: bool) {
        self.watched.store(on, Ordering::SeqCst); // before the state is read: see below
        if self.quit_allowed() {
            self.follow_watched(&mut lock(&self.hardware));
        }
    }

    /// Turns the live view on or off as last asked. An operation does it as it ends, once
    /// the state says idle and with the hardware still held. That order leaves no gap: a
    /// `watch_live` that saw the operation running stored its answer before the state
    /// changed, so it is read here; one that comes later sees idle, and does it itself.
    fn follow_watched(&self, hardware: &mut Hardware) {
        if let Some(camera) = &mut hardware.camera {
            camera.watch(self.watched.load(Ordering::SeqCst));
        }
    }

    /// Switches the cameras that need it to the driver gphoto2 can use (Windows asks the
    /// user for administrator rights), then looks for the devices again.
    pub fn set_up_camera(&self) -> std::result::Result<(), Refused> {
        let _control = lock(&self.control);
        self.require_idle()?;
        let cameras = lock(&self.status).cameras_to_set_up.clone();
        if cameras.is_empty() {
            return not_available("No camera needs setting up");
        }
        for camera in &cameras {
            (self.devices.set_up_camera)(camera)?;
            self.log(&format!("{} set up for Rollscan", camera.name));
        }
        self.refresh_devices()
    }

    /// Connects to the port chosen in the settings, or else the first that looks like an
    /// Arduino. What went wrong, if something did.
    fn connect_arduino(&self, hardware: &mut Hardware, ports: &[Port]) -> Option<String> {
        let wanted = self.store.load().port;
        let port = wanted
            .filter(|wanted| ports.iter().any(|p| p.device == *wanted))
            .or_else(|| {
                ports
                    .iter()
                    .find(|p| p.is_arduino)
                    .map(|p| p.device.clone())
            });
        if hardware.arduino.is_some() && port == lock(&self.status).arduino {
            return None;
        }
        hardware.arduino = None;
        lock(&self.status).arduino = None;
        let Some(port) = port else {
            return Some("Scanner not found: is the Arduino plugged in?".into());
        };
        match (self.devices.make_arduino)(&port) {
            Ok(arduino) => {
                hardware.arduino = Some(arduino);
                lock(&self.status).arduino = Some(port);
                None
            }
            Err(e) => Some(format!("Couldn't connect to the scanner on {port}: {e}")),
        }
    }

    pub fn set_port(&self, port: &str) -> std::result::Result<(), Refused> {
        let _control = lock(&self.control);
        self.require_idle()?;
        self.store
            .update(json!({ "port": port }).as_object().expect("an object"))?;
        lock(&self.hardware).arduino = None;
        lock(&self.status).arduino = None;
        self.refresh_devices()
    }

    /// Changes settings as the window asks: a folder typed with `~` or spaces around it is
    /// tidied, and a new port connects to the scanner on it.
    pub fn update_settings(
        &self,
        mut changes: serde_json::Map<String, Value>,
    ) -> std::result::Result<(), Refused> {
        if let Some(out_dir) = changes.get("out_dir") {
            let typed = out_dir
                .as_str()
                .map_or_else(|| out_dir.to_string(), String::from);
            changes.insert("out_dir".into(), json!(expand_user(typed.trim())));
        }
        let port = changes.remove("port").filter(|port| !port.is_null());
        if !changes.is_empty() {
            self.store.update(&changes)?;
        }
        match port {
            Some(port) => self.set_port(port.as_str().unwrap_or(&port.to_string())),
            None => Ok(()),
        }
    }

    /// Lets go of the camera and the Arduino. `hardware` is the caller's hold on them.
    fn disconnect(&self, hardware: &mut Hardware) {
        *hardware = Hardware::default();
        *lock(&self.live) = None;
        let mut status = lock(&self.status);
        status.camera = false;
        status.arduino = None;
    }

    /// Before quitting: a scan under way stops after its current frame, then the camera
    /// and the Arduino are let go of. With nothing running, a look for the devices may still
    /// hold them, for up to a minute: the window doesn't wait for it, and they are let go of
    /// as the app ends.
    pub fn close(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(pause) = &lock(&self.status).pause {
            let _ = pause.answer.send(PauseAnswer::Stop);
        }
        let hardware = if self.quit_allowed() {
            lock_within(&self.hardware, CLOSE_WAIT)
        } else {
            Some(lock(&self.hardware))
        };
        if let Some(mut hardware) = hardware {
            self.disconnect(&mut hardware);
        }
    }

    // ------------------------------------------------------------------ status
    /// When the calibration was made, and the calibration as it was saved.
    fn saved_calibration(&self) -> Option<(SystemTime, Calibration)> {
        lock(&self.cal).get(&self.cal_path, Calibration::load).ok()
    }

    /// The calibration, for the motor turning the way the settings `s` say.
    fn calibration(&self, s: &Settings) -> Option<Calibration> {
        let (_, cal) = self.saved_calibration()?;
        Some(cal.facing(s.reverse_motor))
    }

    /// What this rig loses between the motor and the film, if it was calibrated.
    fn play(&self) -> Play {
        self.saved_calibration()
            .map_or(Play::UNMEASURED, |(_, cal)| cal.play())
    }

    pub fn snapshot(&self) -> Value {
        // read first: everything up to that event is in what is read after it
        let last_event_id = lock(&self.events).next_id - 1;
        let settings = self.store.load();
        let format = settings.format();
        let calibration = self.saved_calibration().map(|(made, cal)| {
            json!({
                "format": cal.format,
                "date": iso_utc(made),
                "matches_selection": cal.format.as_ref().map(|f| *f == format),
                "matches_camera": cal.fits(lock(&self.live).is_some()),
                "matches_film": cal.is_for(&settings.name),
                "film_base": cal.film_base.as_ref().map(shown_base),
            })
        });
        let mut settings = serde_json::to_value(&settings).expect("settings are a JSON object");
        settings["format"] = json!(format);
        let status = lock(&self.status);
        json!({
            "state": status.state.as_str(),
            "message": status.message,
            "camera": if status.camera { status.camera_model.clone() } else { None },
            "cameras_to_set_up": status.cameras_to_set_up.iter().map(|c| &c.name).collect::<Vec<_>>(),
            "arduino": status.arduino,
            "ports": status.ports,
            "settings": settings,
            "calibration": calibration,
            "progress": status.progress.map(|(n, of)| json!({ "n": n, "of": of })),
            "scanned_negatives": status.scanned.len(),
            "image_version": status.image_version,
            "live": lock(&self.live).is_some(),
            "waiting": status.pause.as_ref().map(|p| json!({ "n": p.n, "reason": p.kind.reason(), "kind": p.kind.as_str(), "end": p.end })),
            "measured_base": lock(&self.measured_base).as_ref().map(shown_base),
            "rollnote": self.rollnote.shown(),
            "last_event_id": last_event_id,
        })
    }

    pub fn latest_jpeg(&self) -> Option<Arc<Vec<u8>>> {
        lock(&self.status).jpeg.clone()
    }

    /// The RAW files the latest scan of negatives saved since they were last taken: each
    /// is handed over once, so that one taken out of the Convert tab stays out.
    pub fn take_scanned(&self) -> Vec<PathBuf> {
        std::mem::take(&mut lock(&self.status).scanned)
    }

    /// The frames the latest scan saved, in order: kept until the next scan starts.
    pub fn saved(&self) -> Vec<Saved> {
        lock(&self.status).saved.clone()
    }

    /// The live view's newest frame after number `seq`, with what is found in it, waiting
    /// up to `timeout` for one. No frame when none came, or the live view isn't running:
    /// the state says which. Refused when the camera has no live view.
    pub fn live_frame(
        &self,
        seq: u64,
        timeout: Duration,
    ) -> std::result::Result<LiveShot, Refused> {
        let Some(live) = lock(&self.live).clone() else {
            return not_available("The camera has no live view");
        };
        // a camera that was connected again counts its frames from 1 again
        let seq = match live.latest() {
            Some(latest) if latest.seq < seq => 0,
            _ => seq,
        };
        let deadline = std::time::Instant::now() + timeout;
        let frame = loop {
            // in short waits: a live view that stops is told to the page at once
            if let Some(frame) = live.next_after(seq, timeout.min(LIVE_STATE_CHECK)) {
                break Some(frame);
            }
            if live.state() != LiveState::Running || std::time::Instant::now() >= deadline {
                break None;
            }
        };
        let (state, reason) = match live.state() {
            LiveState::Running => ("running", None),
            LiveState::Paused => ("paused", None),
            LiveState::Off => ("off", None),
            LiveState::Down(reason) => ("down", Some(reason)),
        };
        let frame = frame.map(|frame| {
            let settings = self.store.load();
            let cal = self.calibration(&settings);
            let polarity = settings.polarity;
            // The base was measured in the mean of a few frames at rest: one frame alone
            // is grainier by the square root of their number.
            let base = cal
                .as_ref()
                .and_then(|c| c.film_base.as_ref())
                .map(|b| FilmBase {
                    grain: b.grain * (AVERAGE_FRAMES as f32).sqrt(),
                    ..b.clone()
                });
            let d = detect_frame_with(
                &frame.gray,
                polarity,
                cal.as_ref().and_then(|c| c.frame_width_px),
                cal.as_ref().and_then(|c| c.gap_px),
                base.as_ref(),
            );
            let out_of_date = d.status != Status::Empty
                && base
                    .as_ref()
                    .is_some_and(|b| base_out_of_date(&frame.gray, polarity, b));
            let overlay = json!({
                "w": frame.gray.w,
                "h": frame.gray.h,
                "status": d.status.as_str(),
                "offset_px": d.offset_px,
                "frame_width_px": d.frame_width_px,
                "gaps": d.gaps,
                "base_out_of_date": out_of_date,
            });
            (frame.seq, frame.jpeg, overlay)
        });
        Ok(LiveShot {
            frame,
            state,
            reason,
        })
    }

    pub fn quit_allowed(&self) -> bool {
        matches!(self.state(), State::Idle | State::Error)
    }

    // ------------------------------------------------------------------ operations
    fn require(&self, camera: bool) -> std::result::Result<(), Refused> {
        let status = lock(&self.status);
        if status.arduino.is_none() {
            return not_available("Connect the scanner (Arduino), then press Refresh");
        }
        if camera && !status.camera {
            return not_available("Connect the camera, then press Refresh");
        }
        Ok(())
    }

    /// Starts calibrate, test_shot, transport_test or scan in the background.
    pub fn start(self: &Arc<Self>, operation: &str) -> std::result::Result<(), Refused> {
        let Some(op) = Operation::parse(operation) else {
            return not_available(&format!("Unknown action '{operation}'"));
        };
        let _control = lock(&self.control);
        self.require_idle()?;
        self.require(op != Operation::TransportTest)?;
        // read once: a change saved from here on is for the next operation, so that a scan
        // never writes where nobody checked
        let settings = self.store.load();
        if op == Operation::Scan {
            self.check_scan(&settings)?;
            self.stop.store(false, Ordering::SeqCst);
            let mut status = lock(&self.status);
            status.progress = Some((0, settings.frames));
            status.scanned.clear();
            status.saved.clear();
        }
        self.set_state(op.running(), "");
        let session = self.clone();
        std::thread::spawn(move || session.run(op, &settings));
        Ok(())
    }

    /// Measures the film's base in the picture as it is now: in `area` of it, picked by
    /// hand, or in the whole of it (a blank frame). The next calibration is made with it.
    pub fn measure_film_base(
        self: &Arc<Self>,
        area: Option<Area>,
    ) -> std::result::Result<(), Refused> {
        *lock(&self.base_area) = area;
        self.start("film_base")
    }

    /// The film's base won't be measured: the next calibration is made without, and the
    /// base learned as the scan goes.
    pub fn forget_film_base(&self) -> std::result::Result<(), Refused> {
        let _control = lock(&self.control);
        self.require_idle()?;
        *lock(&self.measured_base) = None;
        Ok(())
    }

    fn check_scan(&self, s: &Settings) -> std::result::Result<(), Refused> {
        let Some(cal) = self.calibration(s) else {
            return not_available("Calibrate first");
        };
        let live = lock(&self.live).is_some();
        if !cal.fits(live) {
            return not_available(&Calibration::misfit(live));
        }
        if !cal.is_for(&s.name) {
            return not_available(&format!(
                "Calibrate for this film first: a calibration is made for each roll, and the \
                 last one was {}",
                cal.film
                    .map_or("made before that".into(), |film| format!("for '{film}'"))
            ));
        }
        let clash =
            operations::existing_files(&expand_user(&s.out_dir), s.file_stem(), s.start, s.frames);
        if let Some(name) = clash.first().and_then(|f| f.file_name()) {
            return not_available(&format!(
                "{} already exists in that folder: change the file name, or the first frame number",
                name.to_string_lossy()
            ));
        }
        Ok(())
    }

    fn run(&self, op: Operation, s: &Settings) {
        let mut hardware = lock(&self.hardware);
        // a bug in there must never leave the app stuck in a busy state
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            self.run_operation(op, s, &mut hardware)
        }));
        lock(&self.status).pause = None;
        let wrong = |what: &dyn std::fmt::Display| {
            format!("Something went wrong: {what}. Press Refresh to try again.")
        };
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(Error::Calibration(message))) => {
                self.log(&message);
                self.set_state(State::Idle, &message);
                return self.follow_watched(&mut hardware);
            }
            Ok(Err(Error::Invalid(message))) => self.fail(&wrong(&message)),
            // a full disk or a folder it can't write in: the camera and the Arduino are fine
            Ok(Err(Error::Io(e))) if written_wrong(&e) => {
                let message = format!(
                    "Couldn't write in {}: {e}",
                    expand_user(&s.out_dir).display()
                );
                self.stop.store(true, Ordering::SeqCst);
                self.log(&format!("Stopped: {message}"));
                self.set_state(State::Idle, &message);
                return self.follow_watched(&mut hardware);
            }
            Ok(Err(e)) => self.fail(&format!("{e}. Check the connections, then press Refresh.")),
            Err(panic) => {
                let what = panic
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or(panic.downcast_ref::<&str>().copied());
                self.fail(&wrong(&what.unwrap_or("a bug in the app")));
            }
        }
        if self.state() == State::Error {
            self.disconnect(&mut hardware);
        } else {
            self.set_state(State::Idle, "");
            self.follow_watched(&mut hardware);
        }
    }

    fn fail(&self, message: &str) {
        self.stop.store(true, Ordering::SeqCst);
        self.log(&format!("Stopped: {message}"));
        self.set_state(State::Error, message);
    }

    fn run_operation(&self, op: Operation, s: &Settings, hardware: &mut Hardware) -> Result<()> {
        let missing = |what: &str| Error::Camera(format!("the {what} is not connected"));
        let arduino = hardware
            .arduino
            .as_mut()
            .ok_or_else(|| Error::Arduino("the scanner is not connected".into()))?;
        arduino.reversed = s.reverse_motor;
        if op == Operation::TransportTest {
            operations::transport_test(arduino)?;
            self.log(TRANSPORT_TEST_DONE);
            return Ok(());
        }
        let camera = hardware
            .camera
            .as_deref_mut()
            .ok_or_else(|| missing("camera"))?;
        camera.watch(true); // the film is looked at through it, whatever the window shows
        match op {
            Operation::FilmBase => {
                let area = lock(&self.base_area).take();
                let base = operations::film_base(camera, s.polarity, area)?;
                self.log(&format!(
                    "Film base measured in {}: level {:.3}, grain {:.3}.",
                    if area.is_some() {
                        "the part you picked"
                    } else {
                        "a blank frame"
                    },
                    base.level,
                    base.grain
                ));
                *lock(&self.measured_base) = Some(base);
            }
            Operation::Calibrate => {
                let format = s.format();
                let (mut cal, warning) =
                    operations::calibrate(camera, arduino, s.polarity, Some(&format), CAL_STEPS)?;
                cal.film = Some(s.name.clone());
                cal.film_base = lock(&self.measured_base).take();
                if cal.film_base.is_none() {
                    self.log(
                        "The film's base was not measured: it will be learned from the frames \
                         found as the scan goes.",
                    );
                }
                cal.save(&self.cal_path)?;
                lock(&self.cal).forget();
                let width = cal
                    .frame_width_px
                    .map_or(String::new(), |w| format!(", frames {w:.0} px wide"));
                self.log(&format!(
                    "Calibrated for {format}: {:.3} px per motor step{width}. \
                     The rig loses {} steps at the start of a move and {} on turning round.",
                    cal.px_per_step,
                    cal.dead_steps.unwrap_or(0),
                    cal.play_steps.unwrap_or(0)
                ));
                if let Some(warning) = warning {
                    self.log(&warning);
                }
            }
            Operation::TestShot => {
                let (img, d) =
                    operations::test_shot(camera, s.polarity, self.calibration(s).as_ref())?;
                self.show(&img, &d)?;
                match (d.status, d.offset_px) {
                    (Status::Ok, Some(off)) => {
                        self.log(&format!("Frame found, {off:+.0} px from the center."))
                    }
                    (Status::Empty, _) => self.log("No film in view."),
                    _ => self.log(
                        "Frame not found: frame the shot so the gaps on both sides are visible.",
                    ),
                }
            }
            Operation::Scan => {
                let cal = self
                    .calibration(s)
                    .ok_or_else(|| Error::Calibration("Calibrate first".into()))?;
                let format =
                    formats::by_name(&s.format()).expect("every setting's format is a known one");
                let out = expand_user(&s.out_dir);
                let job = ScanJob {
                    cal: &cal,
                    format,
                    frames: s.frames,
                    out_dir: &out,
                    name: s.file_stem(),
                    polarity: s.polarity,
                    play: cal.play(),
                    start: s.start,
                };
                let mut tracker = PitchTracker::new(format.pitch_steps());
                let sending = s.sends_now().filter(|_| s.sends_scans());
                if let Some(shoot) = sending {
                    match self.rollnote.read_frames(shoot) {
                        Ok(_) => {}
                        Err(ApiError::Unreachable(_)) => self.log(CANT_REACH),
                        Err(e @ ApiError::Said(_)) => self.log(&format!("RollNote: {e}")),
                        Err(e) => self.log(&e.to_string()), // says RollNote itself
                    }
                }
                // the pictures are sent while the scan goes on; it ends once they all are
                let (files, sent) = std::thread::scope(|scope| {
                    let (to_send, frames) = mpsc::channel();
                    let name = s.rollnote_shoot_name.as_str();
                    let sender = sending
                        .map(|shoot| scope.spawn(move || self.send_scans(shoot, name, frames)));
                    let mut report = ScanReport {
                        session: self,
                        negatives: s.polarity == Polarity::Negative,
                        rollnote: sender.as_ref().map(|_| to_send),
                    };
                    let files = scan_strip(camera, arduino, &job, &mut tracker, &mut report);
                    drop(report);
                    // said before the pictures still being sent are done
                    if let Ok(files) = &files {
                        self.log(&format!(
                            "Done: {} file(s) saved in {}",
                            files.len(),
                            out.display()
                        ));
                    }
                    let sent = sender.and_then(|sender| sender.join().ok().flatten());
                    (files, sent)
                });
                if let Some(sent) = sent {
                    self.log(&sent);
                }
                files?;
            }
            Operation::TransportTest => unreachable!("handled above"),
        }
        Ok(())
    }

    /// Sends to RollNote each frame the scan hands over, one at a time, as they come, each
    /// to the next frame without a picture of the shoot, called `name`. The line the log
    /// ends the scan with, when the scan handed over any frame.
    ///
    /// Sending stops at the first picture that fails, as Convert does: the pictures after
    /// it would take its frame, and every one after would land one frame early.
    fn send_scans(
        &self,
        shoot: &str,
        name: &str,
        frames: mpsc::Receiver<(u32, Option<PathBuf>)>,
    ) -> Option<String> {
        let (mut sent, mut tried) = (0, 0);
        // the frame that failed, and the scan's frames not tried after it
        let mut failed = None;
        let mut held_back = Vec::new();
        // the scan's frames past the shoot's last frame without a picture
        let mut left_over = Vec::new();
        for (n, jpeg) in frames {
            tried += 1;
            if failed.is_some() || self.stop.load(Ordering::SeqCst) {
                held_back.push(n);
                continue;
            }
            if !left_over.is_empty() {
                left_over.push(n);
                continue;
            }
            let Some(jpeg) = jpeg else {
                self.log(&format!(
                    "frame {n}: no JPEG, not sent to RollNote: set the camera to RAW+JPEG"
                ));
                failed = Some(n);
                continue;
            };
            let small = std::fs::read(&jpeg)
                .map_err(Error::from)
                .and_then(|bytes| rollnote::small_jpeg_of_jpeg(&bytes));
            let result = match small {
                Ok(small) => self.rollnote.send(shoot, small).map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            match result {
                Ok(Some(on)) => {
                    sent += 1;
                    self.log(&format!(
                        "frame {n}: sent to RollNote, frame {on} of {name}"
                    ));
                }
                Ok(None) => left_over.push(n),
                Err(e) => {
                    self.log(&format!("frame {n}: not sent to RollNote: {e}"));
                    failed = Some(n);
                }
            }
        }
        if !held_back.is_empty() {
            let (frames, were) = if held_back.len() == 1 {
                ("frame", "was")
            } else {
                ("frames", "were")
            };
            let numbers = rollnote::numbers_text(&held_back);
            self.log(&match failed {
                Some(f) => format!(
                    "RollNote: {frames} {numbers} {were} not sent: frame {f} failed, and the \
                     ones after it would have taken its frame. Send them from Convert, \
                     starting from frame {f}."
                ),
                None => {
                    format!("RollNote: {frames} {numbers} {were} not sent: the scan was stopped.")
                }
            });
        }
        if !left_over.is_empty() {
            let (frames, were) = if left_over.len() == 1 {
                ("frame", "was")
            } else {
                ("frames", "were")
            };
            self.log(&format!(
                "RollNote: every frame of {name} has a picture: {frames} {} {were} not sent. \
                 Add frames in RollNote to send them by hand.",
                rollnote::numbers_text(&left_over)
            ));
        }
        if tried == 0 {
            return None; // the scan stopped before its first frame
        }
        let pictures = if tried == 1 { "picture" } else { "pictures" };
        Some(if sent == tried {
            format!("RollNote: {sent} {pictures} sent to {name}")
        } else {
            format!("RollNote: {sent} of {tried} {pictures} sent to {name}, see above")
        })
    }

    /// Puts the shot, with what was found in it drawn on, where the page can fetch it.
    fn show(&self, img: &Gray, detection: &Detection) -> Result<()> {
        let jpeg = operations::annotate(img, detection).to_jpeg(85)?;
        let version = {
            let mut status = lock(&self.status);
            status.jpeg = Some(Arc::new(jpeg));
            status.image_version += 1;
            status.image_version
        };
        self.emit("image", json!({ "version": version }));
        Ok(())
    }

    // ------------------------------------------------------------------ pausing
    /// Shoot the frame the paused scan is waiting on.
    pub fn shoot(&self) -> std::result::Result<(), Refused> {
        self.answer(PauseAnswer::Shoot, false)
    }

    /// Bare film where a frame should be: skip it, the scan looks one frame further.
    pub fn skip(&self) -> std::result::Result<(), Refused> {
        self.answer(PauseAnswer::Skip, true)
    }

    /// Bare film where a frame should be: the end of the roll, the scan ends.
    pub fn end_roll(&self) -> std::result::Result<(), Refused> {
        self.answer(PauseAnswer::End, true)
    }

    /// Answers the paused scan; `bare` answers only a question about bare film.
    fn answer(&self, said: PauseAnswer, bare: bool) -> std::result::Result<(), Refused> {
        let _control = lock(&self.control); // waits for a nudge still moving the film
        let status = lock(&self.status);
        match (&status.pause, status.state) {
            (Some(pause), State::WaitingForUser) if !bare || pause.kind == PauseKind::BareFilm => {
                let _ = pause.answer.send(said);
                Ok(())
            }
            _ => not_available("The scan isn't waiting for you"),
        }
    }

    pub fn stop(&self) -> std::result::Result<(), Refused> {
        let _control = lock(&self.control);
        {
            let status = lock(&self.status);
            if !matches!(status.state, State::Scanning | State::WaitingForUser) {
                return not_available("No scan is running");
            }
            self.stop.store(true, Ordering::SeqCst);
            if let Some(pause) = &status.pause {
                let _ = pause.answer.send(PauseAnswer::Stop);
            }
        }
        self.log("Stopping after the current frame…");
        Ok(())
    }

    // ------------------------------------------------------------------ moving the film
    /// Move the film by hand: `size` is small, big or frame; `direction` 1 or -1. Moved as a
    /// scan moves it, so the film goes as far as asked whatever the rig loses on the way.
    pub fn move_film(&self, size: &str, direction: i64) -> std::result::Result<(), Refused> {
        let pitch = formats::by_name(&self.store.load().format()).map_or(0, |f| f.pitch_steps());
        let steps = match (size, direction) {
            ("small", 1 | -1) => NUDGE_STEPS,
            ("big", 1 | -1) => pitch / 5,
            ("frame", 1 | -1) => pitch,
            _ => return not_available("Unknown move"),
        } * direction;
        self.move_by_hand(steps)
    }

    /// Move the film by hand by a length of film, in millimetres: `direction` 1 or -1.
    pub fn move_film_mm(&self, mm: f64, direction: i64) -> std::result::Result<(), Refused> {
        if !(mm > 0.0 && mm <= MAX_MOVE_MM) || !matches!(direction, 1 | -1) {
            return not_available("Unknown move");
        }
        let per_mm = formats::by_name(&self.store.load().format()).map_or(0.0, |f| f.steps_per_mm);
        let steps = ((mm * per_mm).round() as i64).max(1);
        self.move_by_hand(steps * direction)
    }

    fn move_by_hand(&self, steps: i64) -> std::result::Result<(), Refused> {
        let _control = lock(&self.control);
        let state = self.state();
        if !matches!(state, State::Idle | State::Error | State::WaitingForUser) {
            return Err(Refused::Busy(
                "Wait for the current operation to finish".into(),
            ));
        }
        self.require(false)?;
        if state == State::WaitingForUser {
            // the paused scan has the Arduino: it makes the move, and deals with a failure
            let (done, wait) = mpsc::channel();
            let asked = lock(&self.status)
                .pause
                .as_ref()
                .map(|p| p.answer.send(PauseAnswer::Nudge(steps, done)));
            if asked.is_some() {
                let _ = wait.recv();
            }
            return Ok(());
        }
        let play = self.play();
        let reversed = self.store.load().reverse_motor;
        self.set_state(State::Moving, "");
        let mut hardware = lock(&self.hardware);
        match hardware.arduino.as_mut().map(|arduino| {
            arduino.reversed = reversed;
            arduino.move_settled(steps, play)
        }) {
            Some(Err(e)) => {
                self.stop.store(true, Ordering::SeqCst);
                self.disconnect(&mut hardware);
                self.set_state(
                    State::Error,
                    &format!("{e}. Check the connections, then press Refresh."),
                );
            }
            _ => {
                self.set_state(State::Idle, "");
                self.follow_watched(&mut hardware);
            }
        }
        Ok(())
    }
}

/// A scan's line back to the session.
struct ScanReport<'a> {
    session: &'a Session,
    /// The film is negative: its RAW files are kept for the Convert tab.
    negatives: bool,
    /// Where each frame's number and JPEG go, to be sent to RollNote.
    rollnote: Option<mpsc::Sender<(u32, Option<PathBuf>)>>,
}

impl ScanReport<'_> {
    /// Waits for the user's answer to a question of the scan at frame `n`: shoot, skip or
    /// end (the last two only for bare film), or `None` to stop. Meanwhile the page's
    /// arrow buttons move the film, through here.
    fn ask(&mut self, n: u32, kind: PauseKind, end: bool, arduino: &mut Arduino) -> Option<Bare> {
        let session = self.session;
        let (answer, answers) = mpsc::channel();
        lock(&session.status).pause = Some(Pause {
            n,
            answer,
            kind,
            end,
        });
        session.set_state(State::WaitingForUser, kind.reason());
        let said = loop {
            match answers.recv_timeout(Duration::from_millis(200)) {
                Ok(PauseAnswer::Shoot) => break Some(Bare::Shoot),
                Ok(PauseAnswer::Skip) => break Some(Bare::Skip),
                Ok(PauseAnswer::End) => break Some(Bare::End),
                Ok(PauseAnswer::Stop) | Err(RecvTimeoutError::Disconnected) => break None,
                Ok(PauseAnswer::Nudge(steps, done)) => {
                    let moved = arduino.move_settled(steps, session.play());
                    if let Err(e) = &moved {
                        // the scan ends here; the page is told before the button's request returns
                        session.stop.store(true, Ordering::SeqCst);
                        {
                            let mut status = lock(&session.status);
                            status.pause = None;
                            status.camera = false;
                            status.arduino = None;
                        }
                        session.set_state(
                            State::Error,
                            &format!("{e}. Check the connections, then press Refresh."),
                        );
                    }
                    let _ = done.send(());
                    if moved.is_err() {
                        break None;
                    }
                }
                Err(RecvTimeoutError::Timeout) if session.stop.load(Ordering::SeqCst) => {
                    break None;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        lock(&session.status).pause = None;
        if session.state() == State::WaitingForUser {
            session.set_state(State::Scanning, "");
        }
        said
    }
}

impl ScanEvents for ScanReport<'_> {
    fn ask_manual(&mut self, n: u32, arduino: &mut Arduino) -> bool {
        self.ask(n, PauseKind::LineUp, false, arduino) == Some(Bare::Shoot)
    }

    fn confirm_guess(&mut self, n: u32, arduino: &mut Arduino) -> bool {
        self.ask(n, PauseKind::FilmBase, false, arduino) == Some(Bare::Shoot)
    }

    /// Stopped, the scan ends as at the end of the roll, and says it was stopped.
    fn ask_bare(&mut self, n: u32, end: bool, arduino: &mut Arduino) -> Bare {
        self.ask(n, PauseKind::BareFilm, end, arduino)
            .unwrap_or(Bare::End)
    }

    fn log(&mut self, text: &str) {
        self.session.log(text);
    }

    fn should_stop(&self) -> bool {
        self.session.stop.load(Ordering::SeqCst)
    }

    fn on_frame(&mut self, n: u32, files: &[PathBuf], result: &CenterResult) {
        // made before the lock: the window reads the status meanwhile
        let thumb = operations::thumbnail(&result.image, THUMB_WIDTH)
            .ok()
            .map(Arc::new);
        let of = {
            let mut status = lock(&self.session.status);
            status.progress = status.progress.map(|(saved, of)| (saved + 1, of));
            if self.negatives {
                let raws = files.iter().filter(|f| !has_extension(f, &["jpg", "jpeg"]));
                status.scanned.extend(raws.cloned());
            }
            status.saved.push(Saved {
                n,
                files: files.to_vec(),
                thumb,
            });
            status.progress.map(|(_, of)| of)
        };
        if let Some(rollnote) = &self.rollnote {
            let jpeg = files.iter().find(|f| has_extension(f, &["jpg", "jpeg"]));
            let _ = rollnote.send((n, jpeg.cloned())); // the sender lasts as long as the scan
        }
        let _ = self.session.show(&result.image, &result.detection); // the scan matters more than its picture
        let names: Vec<_> = files
            .iter()
            .filter_map(|f| f.file_name())
            .map(|f| f.to_string_lossy())
            .collect();
        self.session
            .emit("frame", json!({ "n": n, "of": of, "files": names }));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Instant;

    use super::*;
    use crate::testing::rig::{Rig, RigSpec};
    use crate::testing::tmp_dir;

    pub(crate) fn arduino_port() -> Vec<Port> {
        vec![Port {
            device: "/dev/ttyACM0".into(),
            description: "Arduino Uno".into(),
            is_arduino: true,
        }]
    }

    pub(crate) struct Setup {
        pub camera: bool,
        pub ports: Vec<Port>,
        pub calibrated: Option<&'static str>,
        pub settings: Value,
        /// RollNote's API, with a key kept: a scan with a shoot picked sends to it.
        pub rollnote: Option<String>,
    }

    impl Default for Setup {
        fn default() -> Self {
            Setup {
                camera: true,
                ports: arduino_port(),
                calibrated: Some("35mm"),
                settings: json!({}),
                rollnote: None,
            }
        }
    }

    /// An address nothing answers on.
    pub(crate) const NO_ROLLNOTE: &str = "http://127.0.0.1:9";

    /// RollNote as it is with no key: the scan sends nothing to it.
    pub(crate) fn no_rollnote(dir: &std::path::Path) -> Arc<RollNote> {
        Arc::new(RollNote::new(dir.join("rollnote"), NO_ROLLNOTE.into()))
    }

    pub(crate) fn session_with(rig: &Rig, setup: Setup) -> (Arc<Session>, PathBuf) {
        let dir = tmp_dir();
        let store = SettingsStore::new(dir.join("settings.json"));
        let mut settings = setup.settings;
        settings["out_dir"] = json!(dir.join("scans"));
        store.update(settings.as_object().unwrap()).unwrap();
        let cal_path = dir.join("calibration.json");
        if let Some(format) = setup.calibrated {
            let cal = Calibration {
                px_per_step: 0.5,
                frame_width_px: Some(772.0),
                format: Some(format.into()),
                gap_px: None,
                play_steps: None,
                dead_steps: None,
                source: None,
                film_base: None,
                film: Some(store.load().name), // for the roll about to be scanned
                reversed: false,
            };
            cal.save(&cal_path).unwrap();
        }
        let rollnote = match setup.rollnote {
            Some(api) => {
                rollnote::save_key(&dir, "rn_test", None).unwrap();
                Arc::new(RollNote::new(dir.clone(), api))
            }
            None => no_rollnote(&dir),
        };
        let devices = rig.devices(setup.camera, setup.ports);
        let session = Session::new(store, cal_path, devices, rollnote);
        session.refresh().unwrap();
        (session, dir)
    }

    pub(crate) fn session(rig: &Rig) -> Arc<Session> {
        session_with(rig, Setup::default()).0
    }

    /// A session about to scan `frames` frames.
    pub(crate) fn scan_session(rig: &Rig, frames: u32) -> Arc<Session> {
        session_with(
            rig,
            Setup {
                settings: json!({ "frames": frames }),
                ..Default::default()
            },
        )
        .0
    }

    pub(crate) fn strip_of(n_frames: usize, undetectable: &'static [usize]) -> Rig {
        Rig::new(RigSpec {
            n_frames,
            undetectable,
            ..Default::default()
        })
    }

    pub(crate) fn wait_for(s: &Session, state: State) {
        let end = Instant::now() + Duration::from_secs(10);
        while s.state() != state {
            assert!(
                Instant::now() < end,
                "state stayed {:?}, expected {state:?}: {}",
                s.state(),
                s.message()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn refusal<T: std::fmt::Debug>(result: std::result::Result<T, Refused>) -> (bool, String) {
        match result.unwrap_err() {
            Refused::Busy(m) => (true, m),
            Refused::NotAvailable(m) => (false, m),
            Refused::Failed(e) => panic!("failed: {e}"),
        }
    }

    pub(crate) fn captured(rig: &Rig) -> usize {
        rig.state().captured.len()
    }

    #[test]
    fn starts_without_camera_and_allows_transport_test() {
        let rig = Rig::new(RigSpec::default());
        let (s, _) = session_with(
            &rig,
            Setup {
                camera: false,
                ..Default::default()
            },
        );
        let snap = s.snapshot();
        assert_eq!(
            (&snap["camera"], &snap["arduino"]),
            (&Value::Null, &json!("/dev/ttyACM0"))
        );
        s.start("transport_test").unwrap();
        wait_for(&s, State::Idle);
        assert_eq!(rig.state().moves, [20, -20]);
    }

    // --- the film's base ---

    #[test]
    fn film_base_measured_in_a_gap_goes_into_the_next_calibration() {
        let rig = Rig::new(RigSpec::default());
        let (s, dir) = session_with(
            &rig,
            Setup {
                calibrated: None,
                ..Default::default()
            },
        );
        // right of the frame, which ends at 898: the gap
        s.measure_film_base(Some((900, 920, 200, 560))).unwrap();
        wait_for(&s, State::Idle);
        let measured = &s.snapshot()["measured_base"];
        assert!((measured["level"].as_f64().unwrap() - 0.9).abs() < 0.01);
        assert_eq!(measured["whole_frame"], false);
        s.start("calibrate").unwrap();
        wait_for(&s, State::Idle);
        let cal = Calibration::load(&dir.join("calibration.json")).unwrap();
        assert!((cal.film_base.unwrap().level - 0.9).abs() < 0.01);
        assert_eq!(cal.film.as_deref(), Some("roll"));
        let snap = s.snapshot();
        assert_eq!(snap["measured_base"], Value::Null); // used: the next film gets its own
        assert_eq!(snap["calibration"]["film_base"]["whole_frame"], false);
        assert_eq!(snap["calibration"]["matches_film"], true);
    }

    #[test]
    fn film_base_is_not_measured_in_a_picture() {
        let rig = Rig::new(RigSpec::default());
        let s = session(&rig);
        s.measure_film_base(None).unwrap(); // the whole frame, and it is not blank
        wait_for(&s, State::Idle);
        let snap = s.snapshot();
        assert_eq!(snap["measured_base"], Value::Null);
        assert!(
            snap["message"]
                .as_str()
                .unwrap()
                .contains("not a blank frame")
        );
    }

    #[test]
    fn calibration_without_a_measured_base_says_it_will_be_learned() {
        let rig = Rig::new(RigSpec::default());
        let (s, dir) = session_with(&rig, Setup::default());
        s.measure_film_base(Some((900, 920, 200, 560))).unwrap();
        wait_for(&s, State::Idle);
        s.forget_film_base().unwrap(); // "I have no blank film, and won't pick a gap"
        s.start("calibrate").unwrap();
        wait_for(&s, State::Idle);
        let cal = Calibration::load(&dir.join("calibration.json")).unwrap();
        assert_eq!(cal.film_base, None);
        let logs: Vec<String> = s
            .events_after(0, Duration::ZERO)
            .iter()
            .filter_map(|e| e["text"].as_str().map(String::from))
            .collect();
        assert!(
            logs.iter().any(|l| l.contains("will be learned")),
            "{logs:?}"
        );
    }

    #[test]
    fn scan_asks_for_a_calibration_made_for_this_film() {
        let rig = strip_of(3, &[]);
        let s = scan_session(&rig, 3);
        s.store
            .update(json!({ "name": "another roll" }).as_object().unwrap())
            .unwrap();
        assert_eq!(
            refusal(s.start("scan")).1,
            "Calibrate for this film first: a calibration is made for each roll, and the last \
             one was for 'roll'"
        );
    }

    #[test]
    fn scan_waits_for_a_yes_before_guessing_a_base_that_is_out_of_date() {
        let rig = strip_of(3, &[]);
        let s = scan_session(&rig, 3);
        // the calibration's base was measured on a denser film: 0.6, where this one is 0.9
        let cal_path = s.cal_path.clone();
        let mut cal = Calibration::load(&cal_path).unwrap();
        cal.film_base = Some(FilmBase {
            level: 0.6,
            grain: 0.008,
            profile: None,
        });
        cal.save(&cal_path).unwrap();
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser);
        let waiting = &s.snapshot()["waiting"];
        assert_eq!(
            (&waiting["n"], &waiting["kind"]),
            (&json!(1), &json!("film_base"))
        );
        assert_eq!(captured(&rig), 0); // nothing shot on a guess nobody agreed to
        s.shoot().unwrap(); // "go on with a guess"
        wait_for(&s, State::Idle);
        assert_eq!(captured(&rig), 3);
    }

    #[test]
    fn snapshot_has_what_the_page_reads() {
        let rig = Rig::new(RigSpec::default());
        let (s, dir) = session_with(&rig, Setup::default());
        let snap = s.snapshot();
        let date = snap["calibration"]["date"].as_str().unwrap().to_string();
        assert_eq!(
            snap,
            json!({
                "state": "idle", "message": "", "camera": "Fake camera", "cameras_to_set_up": [], "arduino": "/dev/ttyACM0",
                "ports": [{ "device": "/dev/ttyACM0", "description": "Arduino Uno", "is_arduino": true }],
                "settings": {
                    "film": "35mm", "frame": "standard", "polarity": "negative", "name": "roll", "file_name": "",
                    "out_dir": dir.join("scans"), "frames": 36, "start": 1, "port": null, "format": "35mm",
                    "rollnote_shoot": null, "rollnote_shoot_name": "", "rollnote_send": true,
                    "rollnote_sends": "scans", "reverse_motor": false,
                },
                "calibration": {
                    "format": "35mm", "date": date, "matches_selection": true,
                    "matches_camera": true, "matches_film": true, "film_base": null,
                },
                "progress": null, "scanned_negatives": 0, "image_version": 0,
                "rollnote": {
                    "key": null, "server": NO_ROLLNOTE, "shoots": [], "frames": null,
                    "error": null, "cause": null,
                },
                "live": false, "waiting": null, "measured_base": null,
                "last_event_id": snap["last_event_id"],
            })
        );
        assert_eq!(
            (date.len(), &date[4..5], &date[10..11], &date[19..]),
            (20, "-", "T", "Z")
        );
        let events = s.events_after(0, Duration::ZERO);
        assert_eq!(
            events[0],
            json!({ "id": 1, "type": "state", "state": "idle", "message": "" })
        );
        assert_eq!(events[1], json!({ "id": 2, "type": "devices" }));
        assert_eq!(snap["last_event_id"], 2);
    }

    fn live_rig() -> Rig {
        Rig::new(RigSpec {
            live: true,
            ..Default::default()
        })
    }

    #[test]
    fn the_live_view_follows_the_film_and_says_where_the_frame_is() {
        let rig = live_rig();
        let s = session(&rig);
        let wait = Duration::from_millis(50);
        let (seq, jpeg, overlay) = s.live_frame(0, wait).unwrap().frame.unwrap();
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        assert_eq!(overlay["status"], "ok");
        assert!(overlay["offset_px"].as_f64().unwrap().abs() < 2.0);
        assert!(s.live_frame(seq, wait).unwrap().frame.is_none());

        s.move_film("small", 1).unwrap(); // 20 steps: 10 px
        let (_, _, moved) = s.live_frame(seq, wait).unwrap().frame.unwrap();
        let shift = moved["offset_px"].as_f64().unwrap() - overlay["offset_px"].as_f64().unwrap();
        assert!((shift.abs() - 10.0).abs() < 2.0, "{shift}");
    }

    #[test]
    fn a_live_view_that_stops_is_told_at_once() {
        let rig = live_rig();
        let s = session(&rig);
        let live = rig.state().live.clone().unwrap();
        let seq = live.latest().unwrap().seq;

        live.set_state(LiveState::Paused);
        let asked = Instant::now();
        let shot = s.live_frame(seq, Duration::from_secs(30)).unwrap();
        assert!(shot.frame.is_none() && shot.state == "paused");
        assert!(asked.elapsed() < Duration::from_secs(2));

        live.set_state(LiveState::Down("the camera sends no live view".into()));
        let shot = s.live_frame(seq, Duration::from_secs(30)).unwrap();
        assert_eq!(shot.state, "down");
        assert_eq!(
            shot.reason.as_deref(),
            Some("the camera sends no live view")
        );
    }

    #[test]
    fn refresh_starts_a_live_view_that_had_stopped_again() {
        let rig = live_rig();
        let s = session(&rig);
        let live = rig.state().live.clone().unwrap();
        for _ in 0..3 {
            rig.state().show_live();
        }
        let seen = live.latest().unwrap().seq; // the last frame the page was given
        live.set_state(LiveState::Down("the camera sends no live view".into()));
        // the rig's camera is asked for a new live view, as a real one would start a new one
        rig.state().live = Some(Live::default());
        s.refresh().unwrap();
        rig.state().show_live();
        // its frames are counted from 1 again: the page, still at the old count, gets them
        let shot = s.live_frame(seen, Duration::from_millis(50)).unwrap();
        assert!(shot.frame.is_some() && shot.state == "running");
    }

    #[test]
    fn the_live_view_is_switched_off_and_on_while_nothing_runs() {
        let rig = live_rig();
        let s = session(&rig);
        let calibrated = s.snapshot()["calibration"].clone();
        s.watch_live(false);
        s.watch_live(false);
        let shot = s.live_frame(0, Duration::from_secs(30)).unwrap();
        assert!(shot.frame.is_none() && shot.state == "off");
        // the camera still has a live view
        let snap = s.snapshot();
        assert_eq!(
            (&snap["live"], &snap["calibration"]),
            (&json!(true), &calibrated)
        );
        s.watch_live(true);
        assert_eq!(rig.state().events, ["live off", "live on"]);
        let shot = s.live_frame(0, Duration::from_millis(50)).unwrap();
        assert!(shot.frame.is_some() && shot.state == "running");
    }

    #[test]
    fn a_live_view_switched_off_during_a_scan_goes_off_once_it_ends() {
        let rig = live_rig();
        let s = scan_session(&rig, 3);
        s.start("calibrate").unwrap();
        wait_for(&s, State::Idle);
        let leaving = s.clone();
        rig.on_capture(move |n, _| {
            if n == 1 {
                leaving.watch_live(false);
            }
        });
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        drop(lock(&s.hardware)); // held until the live view is off
        assert_eq!(captured(&rig), 3);
        let events = rig.state().events.clone();
        assert_eq!(events.last(), Some(&"live off"));
        assert_eq!(events.iter().filter(|&&e| e == "live off").count(), 1);
    }

    #[test]
    fn what_looks_at_the_film_switches_the_live_view_on_and_off_again() {
        let rig = live_rig();
        let s = session(&rig);
        s.watch_live(false);
        s.start("test_shot").unwrap();
        wait_for(&s, State::Idle);
        drop(lock(&s.hardware));
        assert_eq!(
            rig.state().events,
            ["live off", "live on", "preview", "live off"]
        );
    }

    #[test]
    fn a_camera_connected_while_nobody_watches_has_its_live_view_off() {
        let rig = live_rig();
        let s = session(&rig);
        s.close();
        s.watch_live(false);
        s.refresh().unwrap();
        assert_eq!(rig.state().events, ["live off"]);
    }

    #[test]
    fn a_live_frame_is_waited_for_as_long_as_asked() {
        let rig = live_rig();
        let s = session(&rig);
        let seq = rig.state().live.clone().unwrap().latest().unwrap().seq;
        let state = rig.state.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            state.lock().unwrap().show_live();
        });
        let shot = s.live_frame(seq, Duration::from_secs(5)).unwrap();
        assert!(shot.frame.is_some());
    }

    /// What the live view says of `picture`, the base measured at the calibration being
    /// `level` and as grainy as `grain`, its frames 300 px wide.
    fn live_overlay(level: f32, grain: f32, picture: Gray) -> Value {
        let rig = live_rig();
        let (s, dir) = session_with(&rig, Setup::default());
        Calibration {
            px_per_step: 0.5,
            frame_width_px: Some(300.0),
            format: Some("35mm".into()),
            gap_px: None,
            play_steps: None,
            dead_steps: None,
            source: Some("live".into()),
            film_base: Some(FilmBase {
                level,
                grain,
                profile: None,
            }),
            film: None,
            reversed: false,
        }
        .save(&dir.join("calibration.json"))
        .unwrap();
        let live = rig.state().live.clone().unwrap();
        let seq = live.publish(Vec::new(), picture) - 1;
        let shot = s.live_frame(seq, Duration::from_secs(1)).unwrap();
        shot.frame.unwrap().2
    }

    #[test]
    fn one_live_frame_is_allowed_the_grain_of_one_frame_not_of_the_mean() {
        // The base was measured grainy (0.01) in a mean of five frames: a single frame of
        // the live view is grainier still, its gaps 0.026 uneven, and they are still gaps.
        let gaps = [(0, 20), (320, 360), (660, 1024)];
        let mut picture = crate::testing::synth::strip_1024(&gaps);
        let mut grain = crate::testing::synth::Rng::new(7);
        for (x0, x1) in gaps {
            picture.fill(0..picture.h, x0 as usize..x1 as usize, |v| {
                (v + grain.normal(0.0, 0.025)).clamp(0.0, 1.0)
            });
        }
        // and a bright stripe in the picture, as bright as the base but far from even
        // (0.1): still the picture, not a gap
        for y in 0..picture.h {
            let v = if y % 2 == 0 { 0.79 } else { 0.99 };
            picture.fill(y..y + 1, 480..500, |_| v);
        }
        let overlay = live_overlay(0.9, 0.01, picture);
        assert_eq!(overlay["status"], "ok", "{overlay}");
        assert_eq!(overlay["gaps"], json!(gaps), "{overlay}");
        assert_eq!(overlay["base_out_of_date"], false, "{overlay}");
    }

    #[test]
    fn the_live_view_says_when_the_base_measured_is_not_this_film_s() {
        // measured at 0.6: this film's gaps, at 0.9, are clearer than its "base"
        let frame = crate::testing::synth::strip_1024(&[(0, 20), (320, 360), (660, 1024)]);
        assert_eq!(live_overlay(0.6, 0.008, frame)["base_out_of_date"], true);
        // with no film in view, there is nothing to tell
        let bare = crate::testing::synth::strip_1024(&[(0, 1024)]);
        let overlay = live_overlay(0.6, 0.008, bare);
        assert_eq!(overlay["status"], "empty", "{overlay}");
        assert_eq!(overlay["base_out_of_date"], false);
    }

    #[test]
    fn a_calibration_made_in_shots_is_not_used_through_the_live_view() {
        let rig = live_rig();
        let s = scan_session(&rig, 3); // its calibration was made before there was a live view
        assert_eq!(s.snapshot()["calibration"]["matches_camera"], false);
        assert_eq!(
            refusal(s.start("scan")),
            (
                false,
                "Calibrate again: the camera is now used with its live view".into()
            )
        );

        s.start("calibrate").unwrap();
        wait_for(&s, State::Idle);
        let (_, cal) = s.saved_calibration().unwrap();
        assert_eq!(cal.source.as_deref(), Some("live"));
        assert_eq!(s.snapshot()["calibration"]["matches_camera"], true);
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        assert_eq!(captured(&rig), 3);
    }

    #[test]
    fn the_live_view_goes_with_the_camera() {
        let rig = live_rig();
        let s = session(&rig);
        assert_eq!(s.snapshot()["live"], true);
        s.close();
        assert_eq!(s.snapshot()["live"], false);
        let (_, message) = refusal(s.live_frame(0, Duration::ZERO).map(|_| ()));
        assert_eq!(message, "The camera has no live view");
    }

    #[test]
    fn dates_are_written_as_the_page_reads_them() {
        let at = |secs| iso_utc(UNIX_EPOCH + Duration::from_secs(secs));
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
        assert_eq!(at(951_782_399), "2000-02-28T23:59:59Z");
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(at(1_794_839_130), "2026-11-16T14:25:30Z");
        // 2100 has no 29 February, 2400 has one: the last day of a 400-year cycle
        assert_eq!(at(4_107_542_399), "2100-02-28T23:59:59Z");
        assert_eq!(at(4_107_542_400), "2100-03-01T00:00:00Z");
        assert_eq!(at(13_574_606_400), "2400-02-29T12:00:00Z");
        assert_eq!(at(13_574_649_600), "2400-03-01T00:00:00Z");
    }

    #[test]
    fn camera_actions_need_camera() {
        let (s, _) = session_with(
            &Rig::new(RigSpec::default()),
            Setup {
                camera: false,
                ..Default::default()
            },
        );
        for op in ["test_shot", "calibrate", "scan"] {
            assert_eq!(
                refusal(s.start(op)),
                (false, "Connect the camera, then press Refresh".into())
            );
        }
    }

    #[test]
    fn transport_test_needs_the_arduino() {
        let (s, _) = session_with(
            &Rig::new(RigSpec::default()),
            Setup {
                ports: vec![],
                ..Default::default()
            },
        );
        assert_eq!(s.message(), "Scanner not found: is the Arduino plugged in?");
        let (busy, message) = refusal(s.start("transport_test"));
        assert_eq!(
            (busy, message.as_str()),
            (false, "Connect the scanner (Arduino), then press Refresh")
        );
        assert_eq!(refusal(s.start("defrost")).1, "Unknown action 'defrost'");
    }

    #[test]
    fn transport_test_logs_what_to_check() {
        let s = session(&Rig::new(RigSpec::default()));
        s.start("transport_test").unwrap();
        wait_for(&s, State::Idle);
        let events = s.events_after(0, Duration::ZERO);
        assert!(events.iter().any(|e| {
            let text = e["text"].as_str().unwrap_or("");
            text.contains("GND") && text.contains("jumper")
        }));
    }

    #[test]
    fn calibrate_saves_and_test_shot_shows_the_frame() {
        let rig = Rig::new(RigSpec::default());
        let (s, dir) = session_with(
            &rig,
            Setup {
                calibrated: None,
                ..Default::default()
            },
        );
        assert_eq!(s.snapshot()["calibration"], Value::Null);
        s.start("calibrate").unwrap();
        wait_for(&s, State::Idle);
        let cal = Calibration::load(&dir.join("calibration.json")).unwrap();
        assert!((cal.px_per_step - 0.5).abs() < 0.02);
        assert_eq!(cal.format.as_deref(), Some("35mm"));
        s.start("test_shot").unwrap();
        wait_for(&s, State::Idle);
        let texts: Vec<Value> = s
            .events_after(0, Duration::ZERO)
            .iter()
            .map(|e| e["text"].clone())
            .collect();
        assert!(
            texts.contains(&json!(
                "Calibrated for 35mm: 0.500 px per motor step, frames 772 px wide. The rig loses 0 steps at the start of a move and 6 on turning round."
            )),
            "{texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|t| t.as_str().is_some_and(|t| t.starts_with("Frame found, "))),
            "{texts:?}"
        );
        assert_eq!(s.snapshot()["image_version"], 1);
        assert_eq!(s.latest_jpeg().unwrap()[..2], [0xff, 0xd8]);
    }

    #[test]
    fn calibration_that_measures_nothing_is_explained_not_an_error() {
        let rig = Rig::new(RigSpec {
            px_per_step: 0.0,
            ..Default::default()
        });
        let s = session(&rig);
        s.start("calibrate").unwrap();
        wait_for(&s, State::Idle);
        assert!(s.message().starts_with("The picture only moved 0.0 px"));
        assert_eq!(s.snapshot()["arduino"], "/dev/ttyACM0");
    }

    #[test]
    fn scan_runs_and_emits_frame_events() {
        let rig = strip_of(3, &[]);
        let (s, dir) = session_with(
            &rig,
            Setup {
                settings: json!({ "frames": 3 }),
                ..Default::default()
            },
        );
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        let events = s.events_after(0, Duration::ZERO);
        let frames: Vec<&Value> = events.iter().filter(|e| e["type"] == "frame").collect();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[1]["n"], 2);
        assert_eq!(
            (&frames[2]["of"], &frames[2]["files"]),
            (&json!(3), &json!(["roll_03.RAF"]))
        );
        assert_eq!(s.latest_jpeg().unwrap()[..2], [0xff, 0xd8]);
        assert_eq!(s.snapshot()["progress"], json!({ "n": 3, "of": 3 }));
        let done = format!("Done: 3 file(s) saved in {}", dir.join("scans").display());
        assert!(events.iter().any(|e| e["text"] == done.as_str()));
    }

    #[test]
    fn a_strip_fed_from_the_other_end_is_scanned_with_the_motor_reversed() {
        // its last frame in view first: the film has to go the motor's backwards way
        let rig = Rig::new(RigSpec {
            start_offset_px: 1630.0,
            ..Default::default()
        });
        let (s, _) = session_with(
            &rig,
            Setup {
                // calibrated with the motor turning the usual way
                settings: json!({ "frames": 3, "reverse_motor": true }),
                ..Default::default()
            },
        );
        s.move_film("small", 1).unwrap();
        assert_eq!(rig.state().moves, [-20]);
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        let state = rig.state();
        assert_eq!(state.captured.len(), 3, "{:?}", s.message());
        assert!(state.captured.iter().all(|(_, off)| off.abs() <= 4.0));
        assert!(state.film_pos < 100.0, "ended at {}", state.film_pos);
    }

    #[test]
    fn a_calibration_made_with_the_motor_reversed_holds_once_it_turns_the_usual_way() {
        let rig = Rig::new(RigSpec {
            start_offset_px: 1630.0,
            ..Default::default()
        });
        let (s, dir) = session_with(
            &rig,
            Setup {
                calibrated: None,
                settings: json!({ "reverse_motor": true }),
                ..Default::default()
            },
        );
        s.start("calibrate").unwrap();
        wait_for(&s, State::Idle);
        let saved = Calibration::load(&dir.join("calibration.json")).unwrap();
        assert!(
            saved.reversed && (saved.px_per_step + 0.5).abs() < 0.02,
            "{saved:?}"
        );
        s.update_settings(
            json!({ "reverse_motor": false })
                .as_object()
                .unwrap()
                .clone(),
        )
        .unwrap();
        let cal = s.calibration(&s.store.load()).unwrap();
        assert!((cal.px_per_step - 0.5).abs() < 0.02);
    }

    #[test]
    fn a_scan_keeps_the_settings_it_was_started_with() {
        let rig = strip_of(3, &[]);
        let s = scan_session(&rig, 3);
        let held = lock(&s.hardware); // the scan's thread waits for it
        s.start("scan").unwrap();
        let changes = json!({ "file_name": "other", "frames": 1 });
        s.update_settings(changes.as_object().unwrap().clone())
            .unwrap();
        drop(held);
        wait_for(&s, State::Idle);
        let state = rig.state();
        assert_eq!(state.captured.len(), 3);
        assert!(state.captured.iter().all(|(stem, _)| {
            let name = stem.file_name().unwrap().to_string_lossy();
            name.starts_with("roll_")
        }));
    }

    #[test]
    fn scan_pause_then_shoot() {
        let rig = strip_of(3, &[1]);
        let s = scan_session(&rig, 3);
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser);
        assert_eq!(
            s.snapshot()["waiting"],
            json!({ "n": 2, "reason": PAUSE_REASON, "kind": "line_up", "end": false })
        );
        s.move_film("small", 1).unwrap(); // jogging is allowed while paused
        assert_eq!(rig.state().moves.last(), Some(&20));
        s.shoot().unwrap();
        wait_for(&s, State::Idle);
        assert_eq!(captured(&rig), 3);
    }

    #[test]
    fn scan_pause_then_stop() {
        let rig = strip_of(3, &[1]);
        let s = scan_session(&rig, 3);
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser);
        s.stop().unwrap();
        wait_for(&s, State::Idle);
        assert_eq!(captured(&rig), 1);
    }

    #[test]
    fn stop_mid_scan() {
        let rig = strip_of(5, &[]);
        let s = scan_session(&rig, 5);
        let stopper = s.clone();
        rig.on_capture(move |n, _| {
            if n == 1 {
                stopper.stop().unwrap();
            }
        });
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        assert_eq!(captured(&rig), 1);
    }

    #[test]
    fn second_start_while_busy_is_refused() {
        let rig = strip_of(3, &[1]);
        let s = scan_session(&rig, 3);
        assert_eq!(refusal(s.stop()), (false, "No scan is running".into()));
        assert_eq!(
            refusal(s.shoot()),
            (false, "The scan isn't waiting for you".into())
        );
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser);
        assert_eq!(
            refusal(s.start("transport_test")),
            (true, "Wait for the current operation to finish".into())
        );
        assert!(refusal(s.refresh()).0);
        assert!(!s.quit_allowed());
        s.stop().unwrap();
        wait_for(&s, State::Idle);
        assert!(s.quit_allowed());
    }

    #[test]
    fn scan_needs_calibration() {
        let rig = Rig::new(RigSpec::default());
        let (s, _) = session_with(
            &rig,
            Setup {
                calibrated: None,
                ..Default::default()
            },
        );
        assert_eq!(refusal(s.start("scan")), (false, "Calibrate first".into()));
    }

    #[test]
    fn move_by_millimetres_follows_the_format() {
        let rig = Rig::new(RigSpec::default());
        let (s, _) = session_with(&rig, Setup::default());
        s.move_film_mm(1.0, 1).unwrap(); // 35mm: 42.9 steps per mm
        s.move_film_mm(5.0, 1).unwrap();
        s.move_film_mm(0.001, 1).unwrap(); // never less than a step
        assert_eq!(rig.state().moves, [43, 215, 1]);
        for (mm, direction) in [(0.0, 1), (-1.0, 1), (f64::NAN, 1), (500.0, 1), (1.0, 0)] {
            assert_eq!(refusal(s.move_film_mm(mm, direction)).1, "Unknown move");
        }
    }

    #[test]
    fn scan_refuses_existing_files() {
        let rig = Rig::new(RigSpec::default());
        let (s, dir) = session_with(
            &rig,
            Setup {
                settings: json!({ "frames": 3 }),
                ..Default::default()
            },
        );
        std::fs::create_dir(dir.join("scans")).unwrap();
        std::fs::write(dir.join("scans").join("roll_02.RAF"), b"earlier").unwrap();
        let (_, message) = refusal(s.start("scan"));
        assert!(
            message.starts_with("roll_02.RAF already exists in that folder"),
            "{message}"
        );
    }

    #[test]
    fn scan_refuses_existing_files_under_the_custom_file_name() {
        let rig = Rig::new(RigSpec::default());
        let (s, dir) = session_with(
            &rig,
            Setup {
                settings: json!({ "frames": 3, "file_name": "paris" }),
                ..Default::default()
            },
        );
        std::fs::create_dir(dir.join("scans")).unwrap();
        std::fs::write(dir.join("scans").join("roll_02.RAF"), b"another roll").unwrap();
        std::fs::write(dir.join("scans").join("paris_03.RAF"), b"earlier").unwrap();
        let (_, message) = refusal(s.start("scan"));
        assert!(
            message.starts_with("paris_03.RAF already exists in that folder"),
            "{message}"
        );
    }

    #[test]
    fn calibration_mismatch_reported() {
        let settings = json!({ "film": "120", "frame": "6x7" });
        let (s, _) = session_with(
            &Rig::new(RigSpec::default()),
            Setup {
                settings,
                ..Default::default()
            },
        );
        let cal = &s.snapshot()["calibration"];
        assert_eq!(
            (&cal["format"], &cal["matches_selection"]),
            (&json!("35mm"), &json!(false))
        );
    }

    #[test]
    fn arduino_error_sets_error_state_and_refresh_recovers() {
        let rig = Rig::new(RigSpec::default());
        let s = session(&rig);
        rig.state().unplugged = true;
        s.start("transport_test").unwrap();
        wait_for(&s, State::Error);
        assert_eq!(
            s.message(),
            "no answer from the Arduino after M20. Check the connections, then press Refresh."
        );
        let snap = s.snapshot();
        assert_eq!(
            (&snap["arduino"], &snap["camera"]),
            (&Value::Null, &Value::Null)
        );
        rig.state().unplugged = false;
        s.refresh().unwrap();
        assert_eq!(
            (s.state(), &s.snapshot()["arduino"]),
            (State::Idle, &json!("/dev/ttyACM0"))
        );
    }

    #[test]
    fn a_port_that_will_not_open_is_explained() {
        let rig = Rig::new(RigSpec::default());
        let mut devices = rig.devices(true, arduino_port());
        devices.make_arduino =
            Box::new(|port| Err(Error::Arduino(format!("could not open port {port}: busy"))));
        let dir = tmp_dir();
        let s = Session::new(
            SettingsStore::new(dir.join("settings.json")),
            dir.join("calibration.json"),
            devices,
            no_rollnote(&dir),
        );
        s.refresh().unwrap();
        assert_eq!(s.state(), State::Idle);
        assert_eq!(
            s.message(),
            "Couldn't connect to the scanner on /dev/ttyACM0: could not open port /dev/ttyACM0: busy"
        );
        assert_eq!(s.snapshot()["arduino"], Value::Null);
    }

    #[test]
    fn a_look_for_the_devices_that_fails_is_over_too() {
        let mut devices = Rig::new(RigSpec::default()).devices(true, arduino_port());
        devices.make_camera = Box::new(|| Err(Error::Camera("couldn't run gphoto2".into())));
        let dir = tmp_dir();
        let s = Session::new(
            SettingsStore::new(dir.join("settings.json")),
            dir.join("calibration.json"),
            devices,
            no_rollnote(&dir),
        );
        assert!(s.refresh().is_err());
        let events = s.events_after(0, Duration::ZERO);
        assert_eq!(events.last().unwrap()["type"], "devices");
    }

    #[test]
    fn a_camera_on_windows_driver_is_set_up_then_connected() {
        let rig = Rig::new(RigSpec::default());
        let mut devices = rig.devices(true, arduino_port());
        let switched = Arc::new(AtomicBool::new(false));
        let camera = UsbCamera {
            name: "X-T5".into(),
            vid: 0x04CB,
            pid: 0x02FC,
            interface: None,
        };
        let (listed, installed) = (switched.clone(), switched.clone());
        devices.cameras_to_set_up = Box::new(move || {
            if listed.load(Ordering::SeqCst) {
                Vec::new()
            } else {
                vec![camera.clone()]
            }
        });
        devices.set_up_camera = Box::new(move |_| {
            installed.store(true, Ordering::SeqCst);
            Ok(())
        });
        let dir = tmp_dir();
        let s = Session::new(
            SettingsStore::new(dir.join("settings.json")),
            dir.join("calibration.json"),
            devices,
            no_rollnote(&dir),
        );
        s.refresh().unwrap();
        let snap = s.snapshot();
        assert_eq!(
            (&snap["camera"], &snap["cameras_to_set_up"]),
            (&Value::Null, &json!(["X-T5"]))
        );
        s.set_up_camera().unwrap();
        let snap = s.snapshot();
        assert_eq!(
            (&snap["camera"], &snap["cameras_to_set_up"]),
            (&json!("Fake camera"), &json!([]))
        );
        assert!(matches!(s.set_up_camera(), Err(Refused::NotAvailable(_))));
    }

    #[test]
    fn a_camera_set_up_refused_by_the_user_is_explained() {
        let rig = Rig::new(RigSpec::default());
        let mut devices = rig.devices(true, arduino_port());
        devices.cameras_to_set_up = Box::new(|| {
            vec![UsbCamera {
                name: "X-T5".into(),
                vid: 0x04CB,
                pid: 0x02FC,
                interface: None,
            }]
        });
        devices.set_up_camera = Box::new(|_| {
            Err(Error::Camera(
                "the camera wasn't set up: The operation was canceled by the user.".into(),
            ))
        });
        let dir = tmp_dir();
        let s = Session::new(
            SettingsStore::new(dir.join("settings.json")),
            dir.join("calibration.json"),
            devices,
            no_rollnote(&dir),
        );
        s.refresh().unwrap();
        let refused = s.set_up_camera().unwrap_err();
        assert!(matches!(refused, Refused::Failed(Error::Camera(_))));
        assert_eq!(s.state(), State::Idle);
        assert_eq!(s.snapshot()["cameras_to_set_up"], json!(["X-T5"]));
    }

    #[test]
    fn unexpected_error_does_not_leave_app_stuck() {
        let rig = Rig::new(RigSpec::default());
        let s = session(&rig);
        rig.state().camera_bug = Some("bad calibration");
        s.start("test_shot").unwrap();
        wait_for(&s, State::Error);
        assert_eq!(
            s.message(),
            "Something went wrong: bad calibration. Press Refresh to try again."
        );
        assert!(s.quit_allowed());
        rig.state().camera_bug = None;
        s.refresh().unwrap();
        assert_eq!(s.state(), State::Idle);
    }

    #[test]
    fn a_test_shot_with_no_film_in_view_says_so() {
        let rig = Rig::new(RigSpec {
            start_offset_px: -5000.0, // the strip is out of view
            ..Default::default()
        });
        let s = session(&rig);
        s.start("test_shot").unwrap();
        wait_for(&s, State::Idle);
        assert_eq!(
            logged(&s).last().map(String::as_str),
            Some("No film in view.")
        );
    }

    #[test]
    fn nudge_failure_during_pause_ends_the_scan() {
        let rig = strip_of(3, &[1]);
        let s = scan_session(&rig, 3);
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser);
        rig.state().unplugged = true;
        s.move_film("small", 1).unwrap();
        assert_eq!(s.state(), State::Error); // already, when the button's request returns
        std::thread::sleep(Duration::from_millis(500)); // give the scan thread time to finish
        assert_eq!(
            (s.state(), &s.snapshot()["waiting"]),
            (State::Error, &Value::Null)
        );
        assert!(
            s.message()
                .starts_with("no answer from the Arduino after M20.")
        );
        rig.state().unplugged = false;
        s.refresh().unwrap();
        assert_eq!(s.state(), State::Idle);
        s.start("transport_test").unwrap();
        wait_for(&s, State::Idle);
    }

    #[test]
    fn nudge_failure_when_idle_is_an_error_too() {
        let rig = Rig::new(RigSpec::default());
        let s = session(&rig);
        rig.state().unplugged = true;
        s.move_film("big", -1).unwrap();
        assert_eq!(s.state(), State::Error);
        assert_eq!(s.snapshot()["arduino"], Value::Null);
        assert_eq!(
            refusal(s.move_film("big", -1)).1,
            "Connect the scanner (Arduino), then press Refresh"
        );
    }

    #[test]
    fn shoot_waits_for_a_nudge_in_progress() {
        let rig = strip_of(3, &[1]);
        let s = scan_session(&rig, 3);
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser);
        rig.state().move_takes = Duration::from_millis(400);
        let nudging = s.clone();
        let nudge = std::thread::spawn(move || nudging.move_film("small", 1).unwrap());
        std::thread::sleep(Duration::from_millis(50));
        s.shoot().unwrap();
        let shot_at = Instant::now();
        nudge.join().unwrap();
        let moved_at = rig.state().last_move_at.unwrap();
        rig.state().move_takes = Duration::ZERO;
        assert!(shot_at >= moved_at);
        wait_for(&s, State::Idle);
        assert_eq!(captured(&rig), 3);
    }

    #[test]
    fn a_scan_waits_for_the_user_as_long_as_it_takes() {
        let rig = strip_of(3, &[1]);
        let s = scan_session(&rig, 3);
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser);
        std::thread::sleep(Duration::from_millis(600)); // the user lines the frame up
        s.shoot().unwrap();
        wait_for(&s, State::Idle);
        assert_eq!(captured(&rig), 3);
        // the scan's own lines are in the log
        assert!(logged(&s).iter().any(|l| l.starts_with("frame 1: saved")));
    }

    #[test]
    fn a_scan_waiting_for_the_user_ends_when_told_to_stop_without_an_answer() {
        // what a failure elsewhere does: the stop is set, and no answer comes
        let rig = strip_of(3, &[1]);
        let s = scan_session(&rig, 3);
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser);
        s.stop.store(true, Ordering::SeqCst);
        wait_for(&s, State::Idle);
        assert_eq!(captured(&rig), 1);
    }

    #[test]
    fn port_change_refused_while_scanning() {
        let rig = strip_of(3, &[1]);
        let s = scan_session(&rig, 3);
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser);
        assert!(refusal(s.set_port("/dev/ttyACM1")).0);
        assert_eq!(s.snapshot()["arduino"], "/dev/ttyACM0");
        s.stop().unwrap();
        wait_for(&s, State::Idle);
    }

    #[test]
    fn port_chosen_in_the_settings_is_the_one_connected() {
        let rig = Rig::new(RigSpec::default());
        let mut ports = arduino_port();
        ports.push(Port {
            device: "/dev/ttyUSB0".into(),
            description: "USB Serial".into(),
            is_arduino: false,
        });
        let (s, _) = session_with(
            &rig,
            Setup {
                ports,
                ..Default::default()
            },
        );
        assert_eq!(s.snapshot()["arduino"], "/dev/ttyACM0");
        s.set_port("/dev/ttyUSB0").unwrap();
        assert_eq!(s.snapshot()["arduino"], "/dev/ttyUSB0");
        assert_eq!(s.store.load().port.as_deref(), Some("/dev/ttyUSB0"));
    }

    #[test]
    fn a_port_in_the_settings_that_is_gone_gives_way_to_the_arduino() {
        let rig = Rig::new(RigSpec::default());
        let settings = json!({ "port": "/dev/ttyUSB9" }); // unplugged since
        let (s, _) = session_with(
            &rig,
            Setup {
                settings,
                ..Default::default()
            },
        );
        assert_eq!(s.snapshot()["arduino"], "/dev/ttyACM0");
    }

    #[test]
    fn looking_again_keeps_the_arduino_already_connected() {
        // opening its port restarts the Uno: once is enough
        let rig = Rig::new(RigSpec::default());
        let opened = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut devices = rig.devices(true, arduino_port());
        let open = devices.make_arduino;
        let count = opened.clone();
        devices.make_arduino = Box::new(move |port| {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            open(port)
        });
        let dir = tmp_dir();
        let store = SettingsStore::new(dir.join("settings.json"));
        let s = Session::new(store, dir.join("c.json"), devices, no_rollnote(&dir));
        s.refresh().unwrap();
        s.refresh().unwrap();
        assert_eq!(s.snapshot()["arduino"], "/dev/ttyACM0");
        assert_eq!(opened.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn move_a_whole_frame_follows_the_format() {
        let rig = Rig::new(RigSpec::default());
        let settings = json!({ "film": "120", "frame": "6x7" });
        let (s, _) = session_with(
            &rig,
            Setup {
                settings,
                ..Default::default()
            },
        );
        s.move_film("frame", 1).unwrap();
        s.move_film("frame", -1).unwrap();
        s.move_film("big", 1).unwrap();
        let pitch = formats::by_name("6x7").unwrap().pitch_steps();
        // backwards: further back by the take-up, then forwards again by as much
        assert_eq!(rig.state().moves, [pitch, -pitch - 30, 30, pitch / 5]);
        assert_eq!(refusal(s.move_film("huge", 1)).1, "Unknown move");
        assert_eq!(refusal(s.move_film("small", 2)).1, "Unknown move");
    }

    #[test]
    fn arrows_move_the_film_as_far_as_asked_on_a_rig_that_loses_steps() {
        // Measured on the real scanner: 53 steps lost on turning round, 6 at the start of a
        // move. A nudge of 20 steps backwards used to move nothing.
        let rig = Rig::new(RigSpec {
            slop: 53,
            dead: 6,
            ..Default::default()
        });
        let (s, dir) = session_with(&rig, Setup::default());
        let measured = Calibration {
            px_per_step: 0.5,
            frame_width_px: Some(772.0),
            format: Some("35mm".into()),
            gap_px: None,
            play_steps: Some(53),
            dead_steps: Some(6),
            source: None,
            film_base: None,
            film: None,
            reversed: false,
        };
        measured.save(&dir.join("calibration.json")).unwrap();
        s.move_film("big", 1).unwrap(); // the play is taken up forwards
        let start = rig.state().film_pos;
        s.move_film("small", -1).unwrap();
        assert_eq!(rig.state().film_pos - start, -20.0);
        s.move_film("small", 1).unwrap();
        assert_eq!(rig.state().film_pos - start, 0.0);
        assert_eq!(rig.state().moves[1..], [-20 - 79, 79, 20 + 6]);
    }

    #[test]
    fn only_the_last_events_are_kept_and_a_wait_ends_when_one_comes() {
        let s = session(&Rig::new(RigSpec::default()));
        for i in 0..MAX_EVENTS + 10 {
            s.log(&format!("line {i}"));
        }
        let events = s.events_after(0, Duration::ZERO);
        assert_eq!(events.len(), MAX_EVENTS);
        let last = events.last().unwrap()["id"].as_u64().unwrap();
        assert!(s.events_after(last, Duration::from_millis(30)).is_empty());
        let waiting = s.clone();
        let waiter =
            std::thread::spawn(move || waiting.events_after(last, Duration::from_secs(10)));
        std::thread::sleep(Duration::from_millis(30));
        s.log("news");
        assert_eq!(waiter.join().unwrap()[0]["text"], "news");
    }

    #[test]
    fn closing_stops_a_paused_scan_and_lets_go_of_the_hardware() {
        let rig = strip_of(3, &[1]);
        let s = scan_session(&rig, 3);
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser);
        s.close();
        let snap = s.snapshot();
        assert_eq!(
            (&snap["arduino"], &snap["camera"]),
            (&Value::Null, &Value::Null)
        );
        assert_eq!(captured(&rig), 1);
    }

    #[test]
    fn closing_during_a_look_for_the_devices_does_not_wait_for_it() {
        let s = session(&Rig::new(RigSpec::default()));
        let looking = lock(&s.hardware); // as a look that takes its time holds it
        s.close(); // comes back
        drop(looking);
        s.close();
        assert_eq!(s.snapshot()["camera"], Value::Null);
    }

    #[test]
    fn settings_are_checked_and_a_folder_typed_is_tidied() {
        let s = session(&Rig::new(RigSpec::default()));
        let update = |changes: Value| s.update_settings(changes.as_object().unwrap().clone());
        update(json!({ "film": "120" })).unwrap();
        assert_eq!(s.store.load().frame, "6x45");
        let refused = update(json!({ "frame": "panoramic" })).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "'panoramic' is not a frame size for '120' film"
        );
        update(json!({ "out_dir": " ~/somewhere ", "name": "trip" })).unwrap();
        let settings = s.store.load();
        assert_eq!(
            (
                std::path::Path::new(&settings.out_dir),
                settings.name.as_str()
            ),
            (crate::settings::home().join("somewhere").as_path(), "trip")
        );
        assert!(update(json!({ "zoom": 2 })).is_err());
    }

    #[test]
    fn a_port_set_with_other_settings_is_connected() {
        let s = session(&Rig::new(RigSpec::default()));
        let changes = json!({ "port": "/dev/ttyACM0", "frames": 12 });
        s.update_settings(changes.as_object().unwrap().clone())
            .unwrap();
        let snap = s.snapshot();
        assert_eq!(snap["settings"]["port"], "/dev/ttyACM0");
        assert_eq!(snap["settings"]["frames"], 12);
        assert_eq!(snap["arduino"], "/dev/ttyACM0");
    }

    #[test]
    fn the_raw_files_a_scan_saved_are_handed_over_once() {
        let rig = strip_of(3, &[]);
        let s = scan_session(&rig, 3);
        assert!(s.take_scanned().is_empty());
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        assert_eq!(s.snapshot()["scanned_negatives"], 3);
        let names: Vec<_> = s
            .take_scanned()
            .iter()
            .map(|path| path.file_name().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["roll_01.RAF", "roll_02.RAF", "roll_03.RAF"]);
        assert_eq!(s.snapshot()["scanned_negatives"], 0);
        assert!(s.take_scanned().is_empty());
    }

    #[test]
    fn the_frames_a_scan_saved_stay_listed_with_their_pictures_until_the_next_scan() {
        let rig = strip_of(3, &[]);
        let s = scan_session(&rig, 3);
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        let _ = s.take_scanned(); // Convert taking the files leaves the strip as it is
        let saved = s.saved();
        assert_eq!(saved.iter().map(|f| f.n).collect::<Vec<_>>(), [1, 2, 3]);
        assert!(saved.iter().all(|f| f.thumb.is_some()));
        assert!(saved[0].files.iter().any(|f| f.ends_with("roll_01.RAF")));
        s.start("scan").unwrap();
        assert!(s.saved().is_empty());
        // past the strip's end there is only bare film: the scan asks
        wait_for(&s, State::WaitingForUser);
        let waiting = &s.snapshot()["waiting"];
        assert_eq!(
            (&waiting["kind"], &waiting["reason"]),
            (&json!("bare_film"), &json!(BARE_REASON))
        );
        s.end_roll().unwrap();
        wait_for(&s, State::Idle);
    }

    #[test]
    fn only_a_question_about_bare_film_is_answered_with_skip_or_end() {
        let rig = strip_of(3, &[1]);
        let s = scan_session(&rig, 3);
        s.start("scan").unwrap();
        wait_for(&s, State::WaitingForUser); // frame 2 not found: to line up
        assert!(s.skip().is_err());
        assert!(s.end_roll().is_err());
        s.shoot().unwrap();
        wait_for(&s, State::Idle);
    }

    /// A scan whose camera saves JPEGs, of a session sending to the shoot `s` ("Paris")
    /// of RollNote at `api`, as `rollnote_sends` says.
    fn rollnote_scan(api: &str, sends: &str) -> (Rig, Arc<Session>) {
        let rig = Rig::new(RigSpec {
            shot_shift_px: Some(0.0),
            ..Default::default()
        });
        let settings = json!({
            "frames": 3, "rollnote_shoot": "s", "rollnote_shoot_name": "Paris",
            "rollnote_sends": sends,
        });
        let (s, _) = session_with(
            &rig,
            Setup {
                settings,
                rollnote: Some(api.into()),
                ..Default::default()
            },
        );
        (rig, s)
    }

    fn logged(s: &Session) -> Vec<String> {
        s.events_after(0, Duration::ZERO)
            .iter()
            .filter_map(|e| e["text"].as_str().map(String::from))
            .collect()
    }

    /// The frames of the shoot `s`, those in `pictured` with a picture, as the API lists them.
    fn shoot_frames(count: u32, pictured: &[u32]) -> Value {
        (1..=count)
            .map(|n| {
                let image = pictured.contains(&n).then_some("i");
                json!({ "id": format!("f{n}"), "number": n, "imageId": image })
            })
            .collect()
    }

    #[test]
    fn scan_sends_each_frame_to_a_frame_without_a_picture() {
        let uploaded = |n: u32| json!({ "id": format!("f{n}"), "number": n, "imageId": "i" });
        let (api, seen) = crate::testing::fake_api(vec![
            (200, "", shoot_frames(5, &[1, 3])),
            (200, "", uploaded(2)),
            (200, "", uploaded(4)),
            (200, "", uploaded(5)),
        ]);
        let (_rig, s) = rollnote_scan(&api, "scans");
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        let logged = logged(&s);
        for line in [
            "frame 1: sent to RollNote, frame 2 of Paris",
            "frame 2: sent to RollNote, frame 4 of Paris",
            "frame 3: sent to RollNote, frame 5 of Paris",
        ] {
            assert!(logged.contains(&line.to_string()), "{logged:?}");
        }
        assert_eq!(
            logged.last().map(String::as_str),
            Some("RollNote: 3 pictures sent to Paris")
        );
        let requests: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.line.clone())
            .collect();
        assert_eq!(
            requests,
            [
                "GET /shoot/s/frames",
                "PUT /frame/f2/image",
                "PUT /frame/f4/image",
                "PUT /frame/f5/image"
            ]
        );
    }

    #[test]
    fn scan_goes_on_when_rollnote_is_down() {
        let (rig, s) = rollnote_scan(NO_ROLLNOTE, "scans");
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        assert_eq!(captured(&rig), 3);
        let logged = logged(&s);
        assert!(logged.contains(&CANT_REACH.to_string()), "{logged:?}");
        // once the first picture failed, the others aren't tried
        let line = "RollNote: frames 2 and 3 were not sent: frame 1 failed, and the ones after \
                    it would have taken its frame. Send them from Convert, starting from frame 1.";
        assert!(logged.contains(&line.to_string()), "{logged:?}");
        assert!(
            logged
                .iter()
                .any(|l| l.starts_with("frame 1: not sent to RollNote: Can't reach RollNote")),
            "{logged:?}"
        );
        assert_eq!(
            logged.last().map(String::as_str),
            Some("RollNote: 0 of 3 pictures sent to Paris, see above")
        );
    }

    #[test]
    fn positives_mode_sends_nothing_during_the_scan() {
        let (api, seen) = crate::testing::fake_api(vec![]);
        let (rig, s) = rollnote_scan(&api, "positives");
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        assert_eq!(captured(&rig), 3);
        assert!(seen.lock().unwrap().is_empty());
        assert!(!logged(&s).iter().any(|l| l.contains("RollNote")));
    }

    #[test]
    fn no_picture_after_a_failed_one_lands_on_a_later_frame() {
        let uploaded = |n: u32| json!({ "id": format!("f{n}"), "number": n, "imageId": "i" });
        let (api, seen) = crate::testing::fake_api(vec![
            (200, "", shoot_frames(5, &[])),
            (200, "", uploaded(1)),
            (500, "", json!({ "message": "Something broke" })),
            // what frame 3 would have got, on the frame planned for frame 2
            (200, "", uploaded(2)),
        ]);
        let (_rig, s) = rollnote_scan(&api, "scans");
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        let logged = logged(&s);
        for line in [
            "frame 1: sent to RollNote, frame 1 of Paris",
            "frame 2: not sent to RollNote: Something broke",
            "RollNote: frame 3 was not sent: frame 2 failed, and the ones after it would have \
             taken its frame. Send them from Convert, starting from frame 2.",
        ] {
            assert!(logged.contains(&line.to_string()), "{logged:?}");
        }
        assert_eq!(
            logged.last().map(String::as_str),
            Some("RollNote: 1 of 3 pictures sent to Paris, see above")
        );
        let requests: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.line.clone())
            .collect();
        assert_eq!(
            requests,
            [
                "GET /shoot/s/frames",
                "PUT /frame/f1/image",
                "PUT /frame/f2/image"
            ]
        );
    }

    #[test]
    fn scan_stops_sending_once_every_frame_has_a_picture() {
        let (api, seen) = crate::testing::fake_api(vec![
            (200, "", shoot_frames(2, &[1])),
            (200, "", json!({ "id": "f2", "number": 2, "imageId": "i" })),
        ]);
        let (_rig, s) = rollnote_scan(&api, "scans");
        s.start("scan").unwrap();
        wait_for(&s, State::Idle);
        let logged = logged(&s);
        for line in [
            "frame 1: sent to RollNote, frame 2 of Paris",
            "RollNote: every frame of Paris has a picture: frames 2 and 3 were not sent. Add \
             frames in RollNote to send them by hand.",
        ] {
            assert!(logged.contains(&line.to_string()), "{logged:?}");
        }
        assert_eq!(
            logged.last().map(String::as_str),
            Some("RollNote: 1 of 3 pictures sent to Paris, see above")
        );
        // no frame is added, no picture replaced
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_scan_that_stops_before_its_first_frame_says_nothing_was_sent() {
        let (rig, s) = rollnote_scan(NO_ROLLNOTE, "scans");
        rig.state().unplugged = true;
        s.start("scan").unwrap();
        wait_for(&s, State::Error);
        let logged = logged(&s);
        assert!(
            !logged.iter().any(|l| l.contains("pictures sent")),
            "{logged:?}"
        );
    }

    #[test]
    fn reading_rollnote_reads_its_shoots_and_the_frames_of_the_one_picked() {
        let shoots = json!([{
            "id": "s", "name": "Paris", "frameCount": 3, "doneAt": null,
            "film": null, "isPinned": false,
        }]);
        let (api, seen) =
            crate::testing::fake_api(vec![(200, "", shoots), (200, "", shoot_frames(3, &[1]))]);
        let (_rig, s) = rollnote_scan(&api, "scans");
        s.read_rollnote();
        let requests: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.line.clone())
            .collect();
        assert_eq!(requests, ["GET /shoot?all=true", "GET /shoot/s/frames"]);
        assert_eq!(s.rollnote().frames("s").map(|frames| frames.len()), Some(3));
    }
}

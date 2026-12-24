//! Scan: what is being scanned and where it goes (left), the picture with its toolbar
//! and the strip of frames saved under it (middle), the scan itself and what it did
//! (right). The side panels are dragged wider or narrower, and hidden with Tab.
mod left;
mod overlay;
mod right;
mod stage;
mod strip;
mod texts;

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::app::alert;
use gpui_kit::component::input::{InputEvent, InputState, NumberInputEvent, StepAction};
use gpui_kit::component::resizable::{ResizableState, h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::select::{SelectEvent, SelectItem, SelectState};
use gpui_kit::component::{IndexPath, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use serde_json::{Map, Value, json};

use super::picture::Zoom;
use super::pixels::{self, Picture};
use super::status::{Logged, Snapshot, Status};
use super::{Backend, panels, prefs, pump};
use crate::rollnote::Shoot;
use crate::session::{Area, Refused};
use crate::settings::expand_user;
use overlay::Found;
use texts::{BaseStep, Reply};

actions!(
    scan,
    [
        Back,
        Forward,
        FrameBack,
        FrameForward,
        LongerStep,
        ShorterStep,
        ZoomIn,
        ZoomOut,
        ZoomFit,
        StartScan,
        StopScan,
        ShootFrame,
        CheckFraming,
        Refresh,
        ToggleMarks
    ]
);

const CONTEXT: &str = "Scan";

pub fn init(cx: &mut App) {
    let keys = Some("Scan && !Input");
    // the last of an action's keys is the one its tooltip shows
    cx.bind_keys([
        KeyBinding::new("left", Back, keys),
        KeyBinding::new("right", Forward, keys),
        KeyBinding::new("shift-left", FrameBack, keys),
        KeyBinding::new("shift-right", FrameForward, keys),
        KeyBinding::new("up", LongerStep, keys),
        KeyBinding::new("down", ShorterStep, keys),
        KeyBinding::new("=", ZoomIn, keys),
        KeyBinding::new("shift-=", ZoomIn, keys),
        KeyBinding::new("+", ZoomIn, keys),
        KeyBinding::new("-", ZoomOut, keys),
        // "0" unshifted on a French keyboard, named after its keysym on Linux
        KeyBinding::new("agrave", ZoomFit, keys),
        KeyBinding::new("à", ZoomFit, keys),
        KeyBinding::new("0", ZoomFit, keys),
        KeyBinding::new("shift-s", StartScan, keys),
        KeyBinding::new("s", StartScan, keys),
        KeyBinding::new("escape", StopScan, keys),
        KeyBinding::new("enter", ShootFrame, keys),
        KeyBinding::new("shift-f", CheckFraming, keys),
        KeyBinding::new("f", CheckFraming, keys),
        KeyBinding::new("shift-r", Refresh, keys),
        KeyBinding::new("r", Refresh, keys),
        KeyBinding::new("m", ToggleMarks, keys),
    ]);
}

/// The Shortcuts dialog's list while Scan is shown: keys, what they do.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("← →", "Move the film back or forward by the chosen length"),
    ("↑ ↓", "Choose a longer or shorter length"),
    ("Shift + ← →", "Move the film by one frame"),
    ("+ -", "Zoom in or out of the picture"),
    ("0 (à)", "Show the whole picture"),
    ("S", "Start the scan"),
    ("Esc", "Stop the scan"),
    ("Enter", "Shoot the frame a paused scan is waiting for"),
    ("F", "Check the framing (cameras without a live view)"),
    ("R", "Refresh: look for the camera and the scanner again"),
    ("M", "Show or hide the marks of what the scanner found"),
    ("Tab", "Hide or show both side panels"),
    ("Shift + Tab", "Hide or show every panel, the strip too"),
    ("F7, F8", "Hide or show the left panel, or the right one"),
    ("F6", "Hide or show the strip under the picture"),
    ("?", "Show this list"),
];

pub enum ScanEvent {
    /// Show Convert, with the RAW files of this scan.
    OpenConvert,
    /// Show Convert, with this RAW file shown.
    OpenFrame(PathBuf),
}

/// What can be done now, as the buttons show it (hidden, greyed) and the keys follow it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Controls {
    /// The settings can't change: a scan is under way.
    locked: bool,
    move_film: bool,
    transport_test: bool,
    calibrate: bool,
    /// Check framing: cameras without a live view (the live view already shows it).
    test_shot_shown: bool,
    test_shot: bool,
    /// Start scan, or Stop scan in its place while a scan runs.
    scan_shown: bool,
    scan: bool,
    refresh: bool,
}

impl Controls {
    fn of(snap: &Snapshot) -> Controls {
        let busy = texts::busy(snap);
        let scanning = texts::scanning(snap);
        let need = |camera: bool| {
            snap.arduino.is_some() && !(camera && snap.camera.is_none()) && !busy && !scanning
        };
        Controls {
            locked: scanning,
            move_film: snap.arduino.is_some() && !busy,
            transport_test: need(false),
            calibrate: need(true),
            test_shot_shown: !snap.live,
            test_shot: need(true),
            scan_shown: !scanning,
            scan: need(true) && snap.calibration.is_some(),
            refresh: snap.idle(),
        }
    }
}

/// How a press of the film's buttons moves it.
#[derive(Clone, Copy)]
enum Move {
    /// The chosen length, back (-1) or forward (1).
    Step(i64),
    /// A frame, back or forward.
    Frame(i64),
}

/// A press on the picture, while the button is held.
#[derive(Clone, Copy)]
enum Drag {
    /// Moving the zoomed picture: where the pointer was.
    Pan(Point<Pixels>),
    /// Drawing a rectangle on the live view: where it started, in the detector's pixels.
    Draw((usize, usize)),
}

/// A frame of the live view, as the live view's thread hands it over.
struct LiveFrame {
    frame: Option<(Picture, Option<Found>)>,
    state: &'static str,
    reason: Option<String>,
}

/// The settings typed in a field rather than picked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    FileName,
    OutDir,
    Frames,
    Start,
}

pub struct ScanView {
    backend: Backend,
    status: Entity<Status>,
    focus_handle: FocusHandle,
    name: Entity<InputState>,
    file_name: Entity<InputState>,
    out_dir: Entity<InputState>,
    frames: Entity<InputState>,
    start: Entity<InputState>,
    /// Setup unfolded; `setup_touched` once the user folded or unfolded it, after which
    /// it stays as they left it.
    setup_open: bool,
    setup_touched: bool,
    /// The other groups of the left panel, open or folded as last left: kept between
    /// runs.
    folds: HashMap<String, bool>,
    /// The frames the latest scan saved, for the strip under the picture.
    strip: Vec<strip::Shot>,
    strip_scroll: ScrollHandle,
    /// A read of the strip is under way; `strip_again` when another is wanted after it.
    strip_reading: bool,
    strip_again: bool,
    /// The scan's progress when the strip was last read: read again when it changes.
    strip_at: Option<(u32, u32)>,
    /// The marks of what the scanner found drawn over the picture.
    marks_shown: bool,
    /// Which panels show (Tab, F6, F7, F8, the toolbar's buttons), and their sizes as
    /// dragged: the sides' widths, the strip's height.
    shown: panels::Shown,
    panel_sizes: Entity<ResizableState>,
    strip_sizes: Entity<ResizableState>,
    step_mm: f64,
    /// One move at a time: a key held down doesn't queue them up.
    moving: bool,
    setting_up_camera: bool,
    /// The picture shown: the live view's newest frame, or the latest still.
    picture: Option<Picture>,
    /// The picture is the live view's (not a still).
    showing_live: bool,
    /// Scan is shown, not Convert: the live view is only followed then.
    on_screen: Arc<AtomicBool>,
    /// Tells the live view's thread to start again from the newest frame: frames handed
    /// over before the window knew of the live view were not shown.
    live_from_newest: Arc<AtomicBool>,
    /// The still shown, by the session's `image_version`.
    still_version: u64,
    /// What was found in the live view's frame shown.
    found: Option<Found>,
    /// The live view shows no new frames: why, over the picture.
    live_note: Option<String>,
    /// Where the frame is, under the picture.
    live_status: Option<String>,
    zoom: Zoom,
    /// Where the picture was drawn last: zooming and pointing are worked out in it.
    place: Rc<Cell<Bounds<Pixels>>>,
    drag: Option<Drag>,
    base_step: Option<BaseStep>,
    /// The rectangle drawn on the live view, in the detector's pixels.
    picked: Option<Area>,
    log: Vec<SharedString>,
    log_scroll: ScrollHandle,
    /// RollNote's server, typed with the key: empty for RollNote's own.
    rollnote_server: Entity<InputState>,
    /// RollNote's API key, while one is typed: a key kept is never shown again.
    rollnote_key: Entity<InputState>,
    /// The server and the key last sent to RollNote from the fields.
    key_tried: String,
    rollnote_shoot: Entity<SelectState<Vec<ShootItem>>>,
    /// The shoots in `rollnote_shoot`'s list.
    shoots_shown: Vec<Shoot>,
    _subscriptions: Vec<Subscription>,
}

/// A shoot in the Shoot list: what it is called there, and its id when picked.
#[derive(Clone)]
struct ShootItem {
    id: String,
    title: SharedString,
}

impl ShootItem {
    fn of(shoot: &Shoot) -> ShootItem {
        ShootItem {
            id: shoot.id.clone(),
            title: texts::shoot_title(shoot).into(),
        }
    }
}

impl SelectItem for ShootItem {
    type Value = String;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &String {
        &self.id
    }
}

impl EventEmitter<ScanEvent> for ScanView {}

impl ScanView {
    pub fn new(
        backend: Backend,
        status: Entity<Status>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field =
            |window: &mut Window, cx: &mut Context<Self>| cx.new(|cx| InputState::new(window, cx));
        let name = field(window, cx);
        let file_name = field(window, cx);
        let out_dir = field(window, cx);
        let frames = field(window, cx);
        let start = field(window, cx);

        let mut subscriptions = vec![
            cx.observe_in(&status, window, |this, _, window, cx| {
                this.follow(window, cx)
            }),
            cx.subscribe(&status, |this, _, Logged(text): &Logged, cx| {
                this.log.push(texts::log_line(text).into());
                this.log_scroll.scroll_to_bottom();
                cx.notify();
            }),
        ];
        for (state, which) in [
            (&name, Field::Name),
            (&file_name, Field::FileName),
            (&out_dir, Field::OutDir),
            (&frames, Field::Frames),
            (&start, Field::Start),
        ] {
            // saved when done with, as a form's field is: on leaving it or on Enter
            subscriptions.push(cx.subscribe_in(
                state,
                window,
                move |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        this.save_field(which, window, cx);
                    }
                },
            ));
        }
        for (state, which) in [(&frames, Field::Frames), (&start, Field::Start)] {
            subscriptions.push(cx.subscribe_in(
                state,
                window,
                move |this, _, NumberInputEvent::Step(action): &NumberInputEvent, window, cx| {
                    this.step_number(which, *action, window, cx);
                },
            ));
        }
        let rollnote_server =
            cx.new(|cx| InputState::new(window, cx).placeholder(crate::rollnote::base_url()));
        let rollnote_key =
            cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("rn_…"));
        let rollnote_shoot = cx.new(|cx| SelectState::new(Vec::new(), None, window, cx));
        // Enter in either field checks the key with the server typed; leaving the key's
        // field does too
        for (field, on_blur) in [(&rollnote_server, false), (&rollnote_key, true)] {
            subscriptions.push(cx.subscribe_in(
                field,
                window,
                move |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.save_key(true, window, cx),
                    InputEvent::Blur if on_blur => this.save_key(false, window, cx),
                    _ => {}
                },
            ));
        }
        subscriptions.push(cx.subscribe_in(
            &rollnote_shoot,
            window,
            |this, _, event: &SelectEvent<Vec<ShootItem>>, window, cx| {
                if let SelectEvent::Confirm(Some(id)) = event {
                    this.pick_shoot(id.clone(), window, cx);
                }
            },
        ));

        // The live view, for as long as the camera has one and Scan is shown: the frame
        // after the last one shown, waited for, read, handed over; again.
        let session = backend.session.clone();
        let on_screen = Arc::new(AtomicBool::new(true));
        let looked_at = on_screen.clone();
        let live_from_newest = Arc::new(AtomicBool::new(false));
        let from_newest = live_from_newest.clone();
        let mut seq = 0;
        let mut rest = Duration::ZERO;
        pump(
            window,
            cx,
            move || {
                std::thread::sleep(std::mem::take(&mut rest));
                if !looked_at.load(Ordering::SeqCst) {
                    rest = Duration::from_millis(200); // nobody to find frames for
                    return None;
                }
                if from_newest.swap(false, Ordering::Relaxed) {
                    seq = 0;
                }
                let Ok(shot) = session.live_frame(seq, Duration::from_secs(2)) else {
                    rest = Duration::from_secs(1); // no live view: the snapshot says so
                    return None;
                };
                // no frames are coming: don't ask over and over
                rest = match shot.state {
                    "down" => Duration::from_secs(1),
                    "paused" | "off" => Duration::from_millis(200),
                    _ => Duration::ZERO,
                };
                let frame = shot.frame.and_then(|(n, jpeg, found)| {
                    seq = n;
                    let picture = Picture::from_jpeg(&jpeg).ok()?;
                    Some((picture, serde_json::from_value(found).ok()))
                });
                Some(LiveFrame {
                    frame,
                    state: shot.state,
                    reason: shot.reason,
                })
            },
            |this: &mut ScanView, live, window, cx| {
                this.show_live(live, window, cx);
                true
            },
        );

        let step_mm = prefs::get("step")
            .and_then(|step| step.as_f64())
            .filter(|step| texts::STEPS_MM.contains(step))
            .unwrap_or(texts::DEFAULT_STEP_MM);
        let mut view = ScanView {
            backend,
            status,
            focus_handle: cx.focus_handle(),
            name,
            file_name,
            out_dir,
            frames,
            start,
            setup_open: false,
            setup_touched: false,
            folds: prefs::get("scan_folds")
                .and_then(|folds| serde_json::from_value(folds).ok())
                .unwrap_or_default(),
            strip: Vec::new(),
            strip_scroll: ScrollHandle::new(),
            strip_reading: false,
            strip_again: false,
            strip_at: None,
            marks_shown: prefs::get("marks")
                .and_then(|on| on.as_bool())
                .unwrap_or(true),
            shown: panels::Shown::of(VIEW),
            panel_sizes: cx.new(|_| ResizableState::default()),
            strip_sizes: cx.new(|_| ResizableState::default()),
            step_mm,
            moving: false,
            setting_up_camera: false,
            picture: None,
            showing_live: false,
            on_screen,
            live_from_newest,
            still_version: 0,
            found: None,
            live_note: None,
            live_status: None,
            zoom: Zoom::FIT,
            place: Rc::default(),
            drag: None,
            base_step: None,
            picked: None,
            log: Vec::new(),
            log_scroll: ScrollHandle::new(),
            rollnote_server,
            rollnote_key,
            key_tried: String::new(),
            rollnote_shoot,
            shoots_shown: Vec::new(),
            _subscriptions: subscriptions,
        };
        view.follow(window, cx);
        view.read_strip(window, cx);
        // the strip's pictures follow its edge as it is dragged
        let strip_sizes = view.strip_sizes.clone();
        view._subscriptions
            .push(cx.observe(&strip_sizes, |_, _, cx| cx.notify()));
        view
    }

    fn snap<'a>(&self, cx: &'a App) -> &'a Arc<Snapshot> {
        self.status.read(cx).snap()
    }

    /// The session changed: the fields, the picture and the steps follow it.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let snap = self.snap(cx).clone();
        self.sync_fields(&snap, window, cx);
        if self.base_step == Some(BaseStep::Base) && snap.measured_base.is_some() {
            self.base_step = Some(BaseStep::Frame);
        }
        if snap.live != self.showing_live {
            // the live view came or went: what was shown is not what will be
            self.showing_live = snap.live;
            self.live_from_newest.store(true, Ordering::Relaxed);
            pixels::replace(&mut self.picture, None, window);
            self.still_version = 0;
            self.found = None;
            self.live_note = None;
            self.live_status = None;
            self.zoom = Zoom::FIT;
            self.drag = None;
        }
        if !snap.live && snap.image_version != 0 && snap.image_version != self.still_version {
            self.load_still(snap.image_version, window, cx);
        }
        // each frame saved moves the progress on: the strip shows it
        let at = snap.progress.map(|p| (p.n, p.of));
        if at != self.strip_at {
            self.strip_at = at;
            self.read_strip(window, cx);
        }
        if !texts::calibration_info(&snap).ok && !self.setup_touched {
            self.setup_open = true;
        }
        window.set_window_title(&texts::window_title(&snap));
        cx.notify();
    }

    /// Scan is shown, or Convert in its place. While it isn't, the camera's live view is
    /// off, and what it last showed is let go of. A still stays: nothing would bring it back.
    pub fn set_on_screen(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.on_screen.swap(on, Ordering::SeqCst) == on {
            return;
        }
        let (session, wanted) = (self.backend.session.clone(), self.on_screen.clone());
        cx.background_spawn(async move {
            // It may wait for the camera, and two of these may overtake each other: each
            // looks again once done, so that what is shown last has the last word.
            loop {
                let on = wanted.load(Ordering::SeqCst);
                session.watch_live(on);
                if wanted.load(Ordering::SeqCst) == on {
                    break;
                }
            }
        })
        .detach();
        if !self.showing_live {
            return;
        }
        pixels::replace(&mut self.picture, None, window);
        self.found = None;
        self.live_status = None;
        self.drag = None;
        self.live_note = texts::live_note("off", None);
        self.live_from_newest.store(true, Ordering::Relaxed);
        cx.notify();
    }

    /// The settings as saved, in the fields not being typed in.
    fn sync_fields(&mut self, snap: &Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        let s = &snap.settings;
        for (state, wanted) in [
            (&self.name, s.name.clone()),
            (&self.file_name, s.file_name.clone()),
            (&self.out_dir, s.out_dir.clone()),
            (&self.frames, s.frames.to_string()),
            (&self.start, s.start.to_string()),
        ] {
            state.update(cx, |state, cx| {
                if !state.focus_handle(cx).is_focused(window) && state.value() != wanted {
                    state.set_value(wanted, window, cx);
                }
            });
        }
        // left empty, the files are named after the roll
        let roll = s.name.clone();
        self.file_name
            .update(cx, |state, cx| state.set_placeholder(roll, window, cx));
        let shoots = &snap.rollnote.shoots;
        if *shoots != self.shoots_shown {
            self.shoots_shown = shoots.clone();
            let items = shoots.iter().map(ShootItem::of).collect();
            self.rollnote_shoot
                .update(cx, |select, cx| select.set_items(items, window, cx));
        }
        self.rollnote_shoot
            .update(cx, |select, cx| match &s.rollnote_shoot {
                Some(id) => select.set_selected_value(id, window, cx),
                None => select.set_selected_index(None::<IndexPath>, window, cx),
            });
    }

    /// Runs `work` on the session off the window's thread; then says what went wrong, if
    /// something did, reads the session again, and hands the answer to `then`.
    fn act<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&Backend) -> Result<T, Refused> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Option<T>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let task = self.backend.run(cx, work);
        cx.spawn_in(window, async move |this, cx| {
            let done = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let answer = match done {
                    Ok(answer) => Some(answer),
                    Err(e) => {
                        alert::error(e, window, cx);
                        None
                    }
                };
                this.status.update(cx, |status, cx| status.reload(cx));
                then(this, answer, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks the session something, with nothing to do after but show it.
    fn ask(
        &mut self,
        work: impl FnOnce(&Backend) -> Result<(), Refused> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.act(work, window, cx, |_, _, _, _| {});
    }

    fn save(&mut self, changes: Value, window: &mut Window, cx: &mut Context<Self>) {
        let Value::Object(changes) = changes else {
            unreachable!("settings are changed by name")
        };
        self.ask(
            move |backend| backend.session.update_settings(changes),
            window,
            cx,
        );
    }

    /// A field done with: saved if it says something else than the settings.
    fn save_field(&mut self, which: Field, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.snap(cx).settings.clone();
        let (key, value, saved) = match which {
            Field::Name => ("name", json!(self.name.read(cx).value()), json!(s.name)),
            Field::FileName => (
                "file_name",
                json!(self.file_name.read(cx).value().trim()),
                json!(s.file_name),
            ),
            Field::OutDir => (
                "out_dir",
                json!(self.out_dir.read(cx).value()),
                json!(s.out_dir),
            ),
            Field::Frames => (
                "frames",
                number(&self.frames.read(cx).value()),
                json!(s.frames),
            ),
            Field::Start => (
                "start",
                number(&self.start.read(cx).value()),
                json!(s.start),
            ),
        };
        if value != saved {
            let mut changes = Map::new();
            changes.insert(key.into(), value);
            self.save(Value::Object(changes), window, cx);
        }
    }

    /// A key typed: checked with RollNote at the server typed, and kept with it when
    /// RollNote takes it. Enter asks again; leaving the field again doesn't ask about the
    /// key last tried.
    fn save_key(&mut self, again: bool, window: &mut Window, cx: &mut Context<Self>) {
        let server = self.rollnote_server.read(cx).value().trim().to_string();
        let typed = self.rollnote_key.read(cx).value().trim().to_string();
        let tried = format!("{server}\n{typed}");
        if typed.is_empty() || (!again && tried == self.key_tried) {
            return;
        }
        self.key_tried = tried;
        self.act(
            move |backend| {
                backend
                    .session
                    .set_rollnote_key(&server, &typed)
                    .map_err(|e| Refused::NotAvailable(e.to_string()))?;
                if let Some(shoot) = backend.session.store.load().rollnote_shoot {
                    // what went wrong shows in the group
                    let _ = backend.session.rollnote().read_frames(&shoot);
                }
                Ok(())
            },
            window,
            cx,
            |this, kept, window, cx| {
                if kept.is_some() {
                    this.key_tried.clear();
                    for field in [&this.rollnote_server, &this.rollnote_key] {
                        field.update(cx, |state, cx| state.set_value("", window, cx));
                    }
                }
            },
        );
    }

    fn remove_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(
            |backend| Ok(backend.session.rollnote().remove_key()?),
            window,
            cx,
        );
    }

    /// A shoot picked: the pictures go to it, and its frames are read for the checklist.
    fn pick_shoot(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let snap = self.snap(cx);
        if snap.settings.rollnote_shoot.as_ref() == Some(&id) {
            return;
        }
        let Some(name) = snap
            .rollnote
            .shoots
            .iter()
            .find(|shoot| shoot.id == id)
            .map(|shoot| shoot.name.clone())
        else {
            return;
        };
        let mut changes = Map::new();
        changes.insert("rollnote_shoot".into(), json!(id));
        changes.insert("rollnote_shoot_name".into(), json!(name));
        self.ask(
            move |backend| {
                backend.session.update_settings(changes)?;
                let _ = backend.session.rollnote().read_frames(&id); // shown in the group
                Ok(())
            },
            window,
            cx,
        );
    }

    /// The arrows of Frames or First number: one more or one less, saved at once.
    fn step_number(
        &mut self,
        which: Field,
        action: StepAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (state, max) = match which {
            Field::Frames => (self.frames.clone(), 99),
            _ => (self.start.clone(), u32::MAX as i64),
        };
        let now = state.read(cx).value().trim().parse::<i64>().unwrap_or(1);
        let next = match action {
            StepAction::Increment => now + 1,
            StepAction::Decrement => now - 1,
        }
        .clamp(1, max);
        state.update(cx, |state, cx| {
            state.set_value(next.to_string(), window, cx)
        });
        self.save_field(which, window, cx);
    }

    fn open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act(
            |backend| {
                let out = expand_user(&backend.session.store.load().out_dir);
                std::fs::create_dir_all(&out).map_err(crate::Error::Io)?;
                Ok(out)
            },
            window,
            cx,
            |_, out: Option<PathBuf>, _, cx| {
                if let Some(out) = out {
                    cx.open_with_system(&out);
                }
            },
        );
    }

    /// The folder the scans go to, picked in the system's own dialog.
    fn pick_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Save scans here".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = picked.await;
            let _ = this.update_in(cx, |this, window, cx| match picked {
                Ok(Ok(Some(paths))) => {
                    if let Some(folder) = paths.first() {
                        let folder = folder.to_string_lossy().into_owned();
                        this.save(json!({ "out_dir": folder }), window, cx);
                    }
                }
                Ok(Err(e)) => alert::error(
                    format!("Can't open the folder picker: {e}. Type the folder's path instead."),
                    window,
                    cx,
                ),
                Ok(Ok(None)) | Err(_) => {} // put away without a folder
            });
        })
        .detach();
    }

    fn pick_step(&mut self, mm: f64, cx: &mut Context<Self>) {
        self.step_mm = mm;
        prefs::set("step", json!(mm));
        cx.notify();
    }

    fn move_film(&mut self, how: Move, window: &mut Window, cx: &mut Context<Self>) {
        if self.moving || !Controls::of(self.snap(cx)).move_film {
            return;
        }
        self.moving = true;
        let mm = self.step_mm;
        self.act(
            move |backend| match how {
                Move::Step(direction) => backend.session.move_film_mm(mm, direction),
                Move::Frame(direction) => backend.session.move_film("frame", direction),
            },
            window,
            cx,
            |this, _, _, _| this.moving = false,
        );
    }

    fn start(&mut self, operation: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(move |backend| backend.session.start(operation), window, cx);
    }

    /// Calibrate starts with the film's base: what was measured for another film is
    /// forgotten.
    fn calibrate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act(
            |backend| backend.session.forget_film_base(),
            window,
            cx,
            |this, done, _, _| {
                if done.is_some() {
                    this.base_step = Some(BaseStep::Base);
                    this.picked = None;
                }
            },
        );
    }

    fn close_base_step(&mut self) {
        self.base_step = None;
        self.picked = None;
        if matches!(self.drag, Some(Drag::Draw(_))) {
            self.drag = None;
        }
    }

    /// Start scan: asked first when the calibration was made for another format.
    fn scan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let snap = self.snap(cx);
        if !Controls::of(snap).scan_shown || !Controls::of(snap).scan {
            return;
        }
        let other = snap
            .calibration
            .as_ref()
            .filter(|cal| cal.matches_selection == Some(false));
        let Some(cal) = other else {
            return self.start_scan(window, cx);
        };
        let text = format!(
            "The scanner is calibrated for {}, but you picked {}. Frames may not center well.\n\n\
             To fix it, cancel, then Calibrate again in Setup.",
            texts::format_name(cal.format.as_deref().unwrap_or_default()),
            texts::format_name(&snap.settings.format()),
        );
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let view = view.clone();
            alert
                .title("Scan with another format's calibration?")
                .description(text.clone())
                .ok_text("Scan anyway")
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| this.start_scan(window, cx));
                    true
                })
        });
    }

    fn start_scan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act(
            |backend| backend.session.start("scan"),
            window,
            cx,
            |this, started, _, _| {
                if started.is_some() {
                    this.log.clear();
                }
            },
        );
    }

    fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if texts::scanning(self.snap(cx)) {
            self.ask(|backend| backend.session.stop(), window, cx);
        }
    }

    fn shoot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.snap(cx).waiting.is_some() {
            self.ask(|backend| backend.session.shoot(), window, cx);
        }
    }

    /// A button of the banner over a paused scan.
    pub(super) fn reply(&mut self, reply: Reply, window: &mut Window, cx: &mut Context<Self>) {
        match reply {
            Reply::Shoot => self.shoot(window, cx),
            Reply::Stop => self.stop(window, cx),
            Reply::Skip => self.ask(|backend| backend.session.skip(), window, cx),
            Reply::End => self.ask(|backend| backend.session.end_roll(), window, cx),
        }
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status
            .update(cx, |status, cx| status.refresh(window, cx));
    }

    fn set_up_camera(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.setting_up_camera = true;
        self.act(
            |backend| backend.session.set_up_camera(),
            window,
            cx,
            |this, _, _, _| this.setting_up_camera = false,
        );
    }

    /// The latest picture checked, for cameras without a live view.
    fn load_still(&mut self, version: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.still_version = version;
        let read = self.backend.run(cx, |backend| {
            Ok(backend
                .session
                .latest_jpeg()
                .and_then(|jpeg| Picture::from_jpeg(&jpeg).ok()))
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Some(still)) = read.await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.showing_live && this.still_version == version {
                    pixels::replace(&mut this.picture, Some(still), window);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn show_live(&mut self, live: LiveFrame, window: &mut Window, cx: &mut Context<Self>) {
        if !self.showing_live || !self.on_screen.load(Ordering::SeqCst) {
            return; // a frame from before the live view went
        }
        if let Some((picture, found)) = live.frame {
            pixels::replace(&mut self.picture, Some(picture), window);
            if let Some(found) = &found {
                self.live_status = Some(texts::live_text(found));
            }
            self.found = found;
        }
        self.live_note = texts::live_note(live.state, live.reason.as_deref());
        cx.notify();
    }

    /// A rectangle is being drawn on the live view: dragging draws, it doesn't move the
    /// picture.
    fn drawing(&self, cx: &App) -> bool {
        self.base_step == Some(BaseStep::Base) && self.snap(cx).live
    }

    fn zoom_by(&mut self, how: fn(&mut Zoom, Bounds<Pixels>), cx: &mut Context<Self>) {
        if self.picture.is_some() {
            how(&mut self.zoom, self.place.get());
            cx.notify();
        }
    }
}

/// A number typed in a field, for the settings: what isn't one is refused by them.
fn number(text: &str) -> Value {
    match text.trim().parse::<i64>() {
        Ok(n) => json!(n),
        Err(_) => json!(text),
    }
}

impl Focusable for ScanView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ScanView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = self.snap(cx).clone();
        let mut controls = Controls::of(&snap);
        controls.refresh &= !self.status.read(cx).refreshing();
        h_flex()
            .id("scan")
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .items_stretch()
            .on_action(
                cx.listener(|this, _: &Back, window, cx| {
                    this.move_film(Move::Step(-1), window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Forward, window, cx| {
                this.move_film(Move::Step(1), window, cx)
            }))
            .on_action(cx.listener(|this, _: &FrameBack, window, cx| {
                this.move_film(Move::Frame(-1), window, cx)
            }))
            .on_action(cx.listener(|this, _: &FrameForward, window, cx| {
                this.move_film(Move::Frame(1), window, cx)
            }))
            .on_action(cx.listener(|this, _: &LongerStep, _, cx| {
                if let Some(mm) = texts::next_step(this.step_mm, true) {
                    this.pick_step(mm, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ShorterStep, _, cx| {
                if let Some(mm) = texts::next_step(this.step_mm, false) {
                    this.pick_step(mm, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom_by(Zoom::zoom_in, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom_by(Zoom::zoom_out, cx)))
            .on_action(cx.listener(|this, _: &ZoomFit, _, cx| {
                this.zoom_by(|zoom, place| zoom.to(1.0, None, place), cx)
            }))
            .on_action(cx.listener(|this, _: &StartScan, window, cx| this.scan(window, cx)))
            .on_action(cx.listener(|this, _: &StopScan, window, cx| this.stop(window, cx)))
            .on_action(cx.listener(|this, _: &ShootFrame, window, cx| this.shoot(window, cx)))
            .on_action(cx.listener(|this, _: &CheckFraming, window, cx| {
                let controls = Controls::of(this.snap(cx));
                if controls.test_shot_shown && controls.test_shot {
                    this.start("test_shot", window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Refresh, window, cx| this.refresh(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleMarks, _, cx| this.toggle_marks(cx)))
            .on_action(cx.listener(|this, _: &panels::ToggleSides, _, cx| {
                this.toggle_panel(panels::Which::Sides, cx)
            }))
            .on_action(cx.listener(|this, _: &panels::ToggleAll, _, cx| {
                this.toggle_panel(panels::Which::All, cx)
            }))
            .on_action(cx.listener(|this, _: &panels::ToggleLeft, _, cx| {
                this.toggle_panel(panels::Which::Left, cx)
            }))
            .on_action(cx.listener(|this, _: &panels::ToggleRight, _, cx| {
                this.toggle_panel(panels::Which::Right, cx)
            }))
            .on_action(cx.listener(|this, _: &panels::ToggleStrip, _, cx| {
                this.toggle_panel(panels::Which::Strip, cx)
            }))
            .child(self.render_panels(&snap, controls, window, cx))
    }
}

impl ScanView {
    fn toggle_marks(&mut self, cx: &mut Context<Self>) {
        self.marks_shown = !self.marks_shown;
        prefs::set("marks", json!(self.marks_shown));
        cx.notify();
    }

    pub(super) fn toggle_panel(&mut self, which: panels::Which, cx: &mut Context<Self>) {
        self.shown.toggle(which, VIEW);
        cx.notify();
    }

    /// The strip's height: as being dragged, else as it was left.
    fn strip_height(&self, cx: &App) -> f32 {
        self.strip_sizes
            .read(cx)
            .sizes()
            .get(1)
            .map(|&h| f32::from(h))
            .filter(|&h| h > 0.0)
            .unwrap_or_else(|| {
                panels::size(STRIP, STRIP_HEIGHT, panels::STRIP_MIN, panels::STRIP_MAX)
            })
    }

    /// The two side panels and the strip, their inner edges dragged, around the picture.
    fn render_panels(
        &mut self,
        snap: &Snapshot,
        controls: Controls,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let shown = self.shown;
        let side = |key: &str, on: bool| {
            resizable_panel()
                .size(px(panels::size(key, 300., panels::MIN, panels::MAX)))
                .size_range(px(panels::MIN)..px(panels::MAX))
                .fixed()
                .visible(on)
        };
        let left = side(LEFT, shown.left).child(self.render_left(snap, controls, cx));
        let height = self.strip_height(cx);
        let middle = v_resizable("scan-middle")
            .with_state(&self.strip_sizes)
            .child(
                resizable_panel().child(
                    div()
                        .size_full()
                        .bg(rgb(super::theme::STAGE))
                        .child(self.render_stage(snap, controls, window, cx)),
                ),
            )
            .child(
                resizable_panel()
                    .size(px(height))
                    .size_range(px(panels::STRIP_MIN)..px(panels::STRIP_MAX))
                    .fixed()
                    .visible(shown.strip)
                    .child(self.render_strip(snap.settings.polarity, height, cx)),
            )
            .on_resize(|state, _, cx| {
                if let Some(&h) = state
                    .read(cx)
                    .sizes()
                    .get(1)
                    .filter(|h| f32::from(**h) > 0.0)
                {
                    panels::keep(STRIP, h);
                }
            });
        let right = side(RIGHT, shown.right).child(self.render_right(snap, controls, cx));
        let edge =
            |which, on, what| panels::edge(which, on, what, CONTEXT, cx, ScanView::toggle_panel);
        let middle = v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().child(middle))
            .child(edge(
                panels::Which::Strip,
                shown.strip,
                "the strip of the frames scanned",
            ));
        let sides = h_resizable("scan-panels")
            .with_state(&self.panel_sizes)
            .child(left)
            .child(resizable_panel().child(middle))
            .child(right)
            .on_resize(|state, _, cx| {
                // a hidden panel takes no room: its width stays as it was
                let sizes = state.read(cx).sizes();
                for (at, key) in [(0, LEFT), (2, RIGHT)] {
                    if let Some(&w) = sizes.get(at).filter(|w| f32::from(**w) > 0.0) {
                        panels::keep(key, w);
                    }
                }
            });
        // a handle along each edge hides its panel, and stays to bring it back
        h_flex()
            .size_full()
            .child(edge(panels::Which::Left, shown.left, "the settings"))
            .child(div().flex_1().min_w_0().h_full().child(sides))
            .child(edge(panels::Which::Right, shown.right, "the scan's panel"))
    }
}

/// The panels' names, for their sizes kept and which show.
const VIEW: &str = "scan";
const LEFT: &str = "scan-left";
const RIGHT: &str = "scan-right";
const STRIP: &str = "scan-strip";
/// The strip's height at first.
const STRIP_HEIGHT: f32 = 140.;

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Controls, Snapshot, number};
    use crate::settings::Settings;

    fn snap(state: &str, camera: bool, calibrated: bool, live: bool) -> Snapshot {
        serde_json::from_value(json!({
            "state": state,
            "message": "",
            "camera": camera.then_some("X-T5"),
            "cameras_to_set_up": [],
            "arduino": "/dev/ttyACM0",
            "ports": [],
            "settings": serde_json::to_value(Settings::default()).unwrap(),
            "calibration": calibrated.then(|| json!({
                "format": "35mm", "date": "2026-11-03T21:14:00Z", "matches_selection": true,
                "matches_camera": true, "matches_film": true, "film_base": null,
            })),
            "progress": null,
            "scanned_negatives": 0,
            "image_version": 0,
            "live": live,
            "waiting": null,
            "measured_base": null,
            "last_event_id": 0,
        }))
        .unwrap()
    }

    #[test]
    fn a_scan_needs_the_camera_and_a_calibration_and_the_film_moves_while_it_waits() {
        let ready = Controls::of(&snap("idle", true, true, true));
        assert!(ready.scan && ready.calibrate && ready.move_film && ready.scan_shown);
        assert!(
            !ready.test_shot_shown,
            "the live view already shows the framing"
        );
        let uncalibrated = Controls::of(&snap("idle", true, false, false));
        assert!(!uncalibrated.scan && uncalibrated.calibrate && uncalibrated.test_shot_shown);
        let no_camera = Controls::of(&snap("idle", false, true, false));
        assert!(!no_camera.scan && !no_camera.test_shot && no_camera.transport_test);
        let waiting = Controls::of(&snap("waiting_for_user", true, true, true));
        assert!(waiting.move_film && waiting.locked && !waiting.scan_shown);
        assert!(!waiting.calibrate && !waiting.refresh);
        let moving = Controls::of(&snap("moving", true, true, true));
        assert!(!moving.move_film && !moving.locked && !moving.scan);
        assert!(Controls::of(&snap("error", true, true, true)).refresh);
    }

    #[test]
    fn a_number_that_isnt_one_is_left_for_the_settings_to_refuse() {
        assert_eq!(number(" 12 "), json!(12));
        assert_eq!(number("twelve"), json!("twelve"));
    }
}

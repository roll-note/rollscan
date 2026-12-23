//! Convert: RAW files of colour negatives in, positives out. The picture with its tools and
//! its toolbar, the negatives in a strip under it, presets at the left, and a panel at the
//! right with two tabs: the negative shown, and what serves the whole roll. What is drawn
//! on one negative (the film's base, the frame) serves for all of them.
mod copy;
mod curves;
mod geometry;
mod grid;
mod histogram;
mod inspector;
mod picture;
mod presets;
mod room;
mod save;
mod strip;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::app::alert;
use gpui_kit::component::input::{InputEvent, InputState, NumberInputEvent, StepAction};
use gpui_kit::component::resizable::{ResizableState, h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::component::{IndexPath, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use serde_json::{Value, json};

use self::curves::Channel;
use self::geometry::{Area, SHAPES, Shown, area_in_picture, turned};
use self::histogram::Histogram;
use self::room::{
    Adjusted, CopyPart, Layers, LayersHow, Pick, Room, Slider, ThumbKey, Tool, plural,
};
use super::Backend;
use super::picture::Zoom;
use super::pixels::{self, Picture};
use super::status::Status;
use super::{panels, prefs};
use crate::darkroom::Added;
use crate::negative::{FileType, Report};
use crate::operations::Rgb;
use crate::rollnote;
use crate::session::Refused;

actions!(
    convert,
    [
        Previous,
        Next,
        SelectAll,
        ToggleConverted,
        ConvertSelected,
        CropView,
        HoldShot,
        SaveShown,
        PictureOnly,
        PickGrey,
        PickBlack,
        PickWhite,
        TurnLeft,
        TurnRight,
        StraightenLeft,
        StraightenRight,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        Back,
        MoveTool,
        DrawBase,
        DrawFrame,
        DrawGreys,
        HoldSpace,
        SplitView,
        ShowClipping,
        CopySettings,
        PasteSettings,
        ToggleGrid,
        NextGrid,
        TurnGrid,
        GridClockwise,
        GridMirrored,
        GridFitFrame,
    ]
);

/// The grid's menu: show this kind of grid.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = convert, no_json)]
pub struct PickGrid(pub grid::Kind);

/// The grid's menu: draw it in this colour.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = convert, no_json)]
pub struct GridColour(pub grid::Colour);

const CONTEXT: &str = "Convert";
/// The keys, in a field and anywhere else in Convert.
const KEYS: &str = "Convert && !Input";
/// The arrows belong to a slider or the tabs when one has the keyboard.
const ARROWS: &str = "Convert && !Input && !Slider && !Tabs";

pub fn init(cx: &mut App) {
    let keys = Some(KEYS);
    // Cmd on a Mac, Ctrl elsewhere
    let command = |mac: &'static str, other: &'static str| {
        if cfg!(target_os = "macos") {
            mac
        } else {
            other
        }
    };
    cx.bind_keys([
        KeyBinding::new("left", Previous, Some(ARROWS)),
        KeyBinding::new("right", Next, Some(ARROWS)),
        KeyBinding::new(command("cmd-a", "ctrl-a"), SelectAll, keys),
        KeyBinding::new(command("cmd-c", "ctrl-c"), CopySettings, keys),
        KeyBinding::new(command("cmd-v", "ctrl-v"), PasteSettings, keys),
        KeyBinding::new("y", ToggleConverted, keys),
        KeyBinding::new("shift-y", ConvertSelected, keys),
        KeyBinding::new("c", CropView, keys),
        KeyBinding::new("f", PictureOnly, keys),
        KeyBinding::new("f11", PictureOnly, keys),
        KeyBinding::new("b", HoldShot, keys),
        KeyBinding::new("s", SaveShown, keys),
        KeyBinding::new("g", PickGrey, keys),
        KeyBinding::new("k", PickBlack, keys),
        KeyBinding::new("w", PickWhite, keys),
        KeyBinding::new("[", TurnLeft, keys),
        KeyBinding::new("]", TurnRight, keys),
        // a tenth of a degree: Alt and the arrows on any keyboard; "{" and "}" (Shift and
        // the same keys) where "[" and "]" need no AltGr
        KeyBinding::new("alt-left", StraightenLeft, keys),
        KeyBinding::new("alt-right", StraightenRight, keys),
        KeyBinding::new("{", StraightenLeft, keys),
        KeyBinding::new("shift-[", StraightenLeft, keys),
        KeyBinding::new("}", StraightenRight, keys),
        KeyBinding::new("shift-]", StraightenRight, keys),
        KeyBinding::new("+", ZoomIn, keys),
        KeyBinding::new("shift-=", ZoomIn, keys),
        KeyBinding::new("=", ZoomIn, keys),
        KeyBinding::new("-", ZoomOut, keys),
        // The number row unshifted on a French keyboard: & é " … à. Linux names a key
        // after its keysym when it types no ASCII ("eacute", "agrave"); the others after
        // the character. Bound before the digits, whose keys the tooltips show.
        KeyBinding::new("agrave", ZoomReset, keys),
        KeyBinding::new("à", ZoomReset, keys),
        KeyBinding::new("0", ZoomReset, keys),
        KeyBinding::new("escape", Back, keys),
        KeyBinding::new("h", MoveTool, keys),
        KeyBinding::new("&", DrawBase, keys),
        KeyBinding::new("eacute", DrawFrame, keys),
        KeyBinding::new("é", DrawFrame, keys),
        KeyBinding::new("\"", DrawGreys, keys),
        KeyBinding::new("1", DrawBase, keys),
        KeyBinding::new("2", DrawFrame, keys),
        KeyBinding::new("3", DrawGreys, keys),
        KeyBinding::new("space", HoldSpace, keys),
        KeyBinding::new("v", SplitView, keys),
        KeyBinding::new("j", ShowClipping, keys),
        KeyBinding::new(command("cmd-g", "ctrl-g"), ToggleGrid, keys),
        KeyBinding::new("o", NextGrid, keys),
        KeyBinding::new("shift-o", TurnGrid, keys),
    ]);
}

/// The Shortcuts dialog's list while Convert is shown: keys, what they do.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("← →", "Show the previous or the next negative"),
    (
        "Ctrl + click",
        "Select a negative in the strip, or take it out of the selection",
    ),
    (
        "Shift + click",
        "Select the negatives from the last one clicked to this one",
    ),
    ("Ctrl + A", "Select every negative; Esc selects none"),
    ("Y", "Convert the negative shown, or show it as shot again"),
    (
        "Shift + Y",
        "Convert the negatives selected, or show them all as shot again",
    ),
    ("C", "Show only the frame, or the whole picture again"),
    (
        "F",
        "Show the picture alone, full screen; F or Esc brings the panels back",
    ),
    ("B, held", "Show the negative as shot, to compare"),
    (
        "V",
        "Before and after side by side, the line between them dragged; V or Esc leaves",
    ),
    (
        "J",
        "Show the clipped highlights red and the clipped shadows blue on the picture",
    ),
    ("Ctrl + G", "Show or hide the grid over the picture"),
    (
        "O",
        "Show the next grid: thirds, golden ratio, golden spiral, golden triangles, diagonals, fine grid",
    ),
    ("Shift + O", "Turn or mirror the golden spiral or triangles"),
    (
        "Ctrl + C",
        "Copy the tone, colour and curves of the negative shown",
    ),
    (
        "Ctrl + V",
        "Paste them on the negatives selected, or on the one shown",
    ),
    ("Tab", "Hide or show both side panels"),
    ("Shift + Tab", "Hide or show every panel, the strip too"),
    (
        "F7, F8",
        "Hide or show the presets, or the panel at the right",
    ),
    ("F6", "Hide or show the strip of negatives"),
    ("S", "Save the positive shown"),
    (
        "H",
        "Move: a click draws nothing, a drag moves the picture once zoomed in",
    ),
    (
        "1 2 3 (& é \")",
        "Draw the film base, the frame or greys; Esc goes back to Move",
    ),
    ("G", "Pick a grey; Esc stops"),
    (
        "K W",
        "Pick the black or the white point of each channel; Esc stops",
    ),
    ("[ ]", "Turn the negative shown a quarter left or right"),
    (
        "Alt + ← → ({ })",
        "Rotate the negative shown a tenth of a degree left or right",
    ),
    ("+ -", "Zoom in or out of the picture"),
    ("0 (à)", "Show the whole picture"),
    ("?", "Show this list"),
];

/// The longest side of a negative's small picture in the strip.
const THUMB_SIDE: f32 = 240.0;

/// What the line over the bottom of the picture says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Say {
    /// Goes away by itself.
    Info,
    /// Something under way: said only when it takes a moment.
    Busy,
    Error,
}

/// The panel's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    This,
    Roll,
}

/// The negative shown as it was last made: its picture, its frame's histogram, and what
/// its conversion found when it is a positive. `seq` tells one making from the next.
struct Made {
    id: u64,
    seq: u64,
    rgb: Arc<Rgb>,
    report: Option<Report>,
    histogram: Histogram,
}

/// A picture made off the window's thread, with what it is.
struct Developed {
    rgb: Arc<Rgb>,
    report: Option<Report>,
    histogram: Histogram,
    display: Picture,
    turns: u8,
    thumb: Picture,
}

/// What a press on the picture draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Base,
    Frame,
    Greys,
    /// Something picked on a positive: a grey for the mid-tones, or a black or a white
    /// point.
    Picked(Pick),
}

/// A rectangle being drawn, or one taken hold of.
struct Drawing {
    kind: Kind,
    from: (usize, usize),
    area: Option<Area>,
    grip: Option<geometry::Grip>,
}

/// An adjustment's slider and its field.
struct AdjustWidgets {
    slider: Slider,
    state: Entity<SliderState>,
    field: Entity<InputState>,
}

/// The groups that fold, open or not.
const FOLDS: [(&str, bool); 9] = [
    ("presets", true),
    ("tone", true),
    ("colour", true),
    ("curves", false),
    ("details", false),
    ("drawn", true),
    ("layers", true),
    ("clipping", true),
    ("saving", true),
];

/// The side panels' widths at first (the presets, the panel at the right) and the
/// strip's height, and their names for the sizes kept and which show.
const LEFT_WIDTH: f32 = 260.;
const RIGHT_WIDTH: f32 = 360.;
const STRIP_HEIGHT: f32 = 170.;
const VIEW: &str = "convert";
const LEFT: &str = "convert-left";
const RIGHT: &str = "convert-right";
const STRIP: &str = "convert-strip";

pub struct ConvertView {
    backend: Backend,
    status: Entity<Status>,
    focus_handle: FocusHandle,
    room: Room,
    /// The negative shown as last made, and its picture as drawn (turned) with the
    /// negative and the turn it was made for.
    made: Option<Made>,
    display: Option<Picture>,
    display_key: Option<(u64, u8)>,
    /// The negative as shot, drawn over its positive while B is held, and beside it in
    /// the before and after; the one being made.
    shot: Option<Picture>,
    shot_key: Option<(u64, u8, i32)>,
    shot_making: Option<(u64, u8, i32)>,
    before: bool,
    /// Before and after side by side, and where the line between them is, as a share
    /// of the picture's place from its left; the line being dragged.
    split: bool,
    split_at: f32,
    split_drag: bool,
    /// The clipped pixels shown over the picture, made for the picture made `seq` and
    /// turned so.
    clipping: bool,
    overlay: Option<Picture>,
    overlay_key: Option<(u64, u8)>,
    overlay_making: bool,
    /// The grid over the picture, kept for the next run.
    grid: grid::Grid,
    /// The small pictures in the strip, with what they show.
    thumbs: HashMap<u64, (ThumbKey, Option<Picture>)>,
    thumbing: bool,
    remaking: bool,
    /// Only the last picture asked for is shown.
    seq: u64,
    in_flight: usize,
    develop_again: bool,
    /// Files waiting to be read, one at a time in the order they came, the one being
    /// read, and the file each negative was read from.
    adding: Vec<PathBuf>,
    reading: Option<PathBuf>,
    paths: HashMap<u64, PathBuf>,
    /// A file to show as soon as it is read.
    show_when_read: Option<PathBuf>,
    zoom: Zoom,
    place: Bounds<Pixels>,
    drawing: Option<Drawing>,
    panning: Option<Point<Pixels>>,
    space_held: bool,
    /// The picture alone: no panels, no strip, no tools beside it.
    picture_only: bool,
    /// Which panels show (Tab, F6, F7, F8, the toolbar's buttons), and their sizes as
    /// dragged: the sides' widths, the strip's height.
    pub(super) shown: panels::Shown,
    panel_widths: Entity<ResizableState>,
    strip_sizes: Entity<ResizableState>,
    /// The window was put full screen with the picture alone, and leaves it with it.
    made_fullscreen: bool,
    cursor: CursorStyle,
    said: Option<(SharedString, Say)>,
    say_timer: Option<Task<()>>,
    save_log: Vec<String>,
    tab: Tab,
    folds: HashMap<&'static str, bool>,
    curve_channel: Channel,
    curve_drag: Option<(Channel, usize, Vec<[f32; 2]>)>,
    copy_parts: Vec<CopyPart>,
    /// The tone, colour and curves copied (Ctrl + C), with the name of their negative.
    copied: Option<(String, Adjusted)>,
    /// The presets saved.
    presets: Vec<presets::Preset>,
    adjusts: Vec<AdjustWidgets>,
    /// The angle the negative shown is straightened by: its slider and its field.
    angle_bar: Entity<SliderState>,
    angle_field: Entity<InputState>,
    clip_shadows: Entity<InputState>,
    clip_highlights: Entity<InputState>,
    layer_red: Entity<InputState>,
    layer_blue: Entity<InputState>,
    shape: Entity<SelectState<Vec<SharedString>>>,
    strip_scroll: ScrollHandle,
    /// The layers measured the fields' placeholders show.
    placeholders_of: Option<Option<[f32; 3]>>,
    _subscriptions: Vec<Subscription>,
}

impl ConvertView {
    pub fn new(
        backend: Backend,
        status: Entity<Status>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = vec![cx.observe(&status, |_, _, cx| cx.notify())];
        let mut adjusts = Vec::new();
        for slider in Slider::ALL {
            let state = cx.new(|_| {
                SliderState::new()
                    .min(-100.)
                    .max(100.)
                    .step(1.)
                    .default_value(0.)
            });
            // ↑ ↓ in the field: one at a time
            let field = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value("0")
                    .step(1.)
                    .min(-100.)
                    .max(100.)
            });
            subscriptions.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, event: &SliderEvent, window, cx| {
                    if let SliderEvent::Change(value) = event {
                        this.adjust_to(slider, value.start() as f64, window, cx);
                    }
                },
            ));
            subscriptions.push(cx.subscribe_in(
                &field,
                window,
                move |this, field, event: &InputEvent, window, cx| {
                    let text = field.read(cx).value().trim().to_string();
                    match event {
                        // "-" or an empty field are on the way to a number
                        InputEvent::Change if text.is_empty() || text == "-" => {}
                        InputEvent::Change => this.adjust_to(slider, typed(&text), window, cx),
                        // leaving the field shows what was kept: a value out of range
                        // held, an empty one as 0
                        InputEvent::Blur | InputEvent::PressEnter { .. } => {
                            this.adjust_to(slider, typed(&text), window, cx);
                            this.sync_fields(true, window, cx);
                        }
                        InputEvent::Focus => {}
                    }
                },
            ));
            adjusts.push(AdjustWidgets {
                slider,
                state,
                field,
            });
        }

        let max = crate::negative::MAX_ANGLE;
        let angle_bar = cx.new(|_| {
            SliderState::new()
                .min(-max)
                .max(max)
                .step(0.1)
                .default_value(0.)
        });
        let angle_field = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("0")
                .step(0.1)
                .min(-max as f64)
                .max(max as f64)
        });
        subscriptions.push(cx.subscribe_in(
            &angle_bar,
            window,
            |this, _, event: &SliderEvent, window, cx| {
                if let SliderEvent::Change(value) = event {
                    this.straighten_to(tenths(value.start() as f64), window, cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &angle_field,
            window,
            |this, field, event: &InputEvent, window, cx| {
                let text = field.read(cx).value().trim().to_string();
                match event {
                    // "-", "1." or an empty field are on the way to a number
                    InputEvent::Change if text.is_empty() || text == "-" || text.ends_with('.') => {
                    }
                    InputEvent::Change => this.straighten_to(tenths(typed(&text)), window, cx),
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        this.straighten_to(tenths(typed(&text)), window, cx);
                        this.sync_fields(true, window, cx);
                    }
                    InputEvent::Focus => {}
                }
            },
        ));

        let clip_shadows = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("0.5")
                .step(0.1)
                .min(0.)
        });
        let clip_highlights = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("0.001")
                .step(0.001)
                .min(0.)
        });
        for (field, shadows) in [(&clip_shadows, true), (&clip_highlights, false)] {
            subscriptions.push(cx.subscribe_in(
                field,
                window,
                move |this, field, event: &InputEvent, window, cx| {
                    if let InputEvent::Change = event {
                        let value = typed(field.read(cx).value().trim()) as f32;
                        if shadows {
                            this.room.clip_shadows = value;
                        } else {
                            this.room.clip_highlights = value;
                        }
                        this.changed(window, cx);
                        if this.room.is_converted(this.room.current) {
                            this.develop_soon(window, cx);
                        }
                    }
                },
            ));
        }
        // stepped here, not by the field: an empty one starts from what was measured
        let layer_field = |window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut field = InputState::new(window, cx).placeholder("auto");
                field.set_step(None, window, cx);
                field
            })
        };
        let (layer_red, layer_blue) = (layer_field(window, cx), layer_field(window, cx));
        for (field, red) in [(&layer_red, true), (&layer_blue, false)] {
            subscriptions.push(cx.subscribe_in(
                field,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        this.layers_typed(window, cx);
                    }
                },
            ));
            subscriptions.push(cx.subscribe_in(
                field,
                window,
                move |this, _, NumberInputEvent::Step(action): &NumberInputEvent, window, cx| {
                    this.step_layer(red, *action, window, cx);
                },
            ));
        }

        let frame_shape = prefs::get("frame-shape")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32)
            .filter(|v| SHAPES.iter().any(|(ratio, _)| ratio == v))
            .unwrap_or(0.0);
        let shape_index = SHAPES.iter().position(|(r, _)| *r == frame_shape);
        let shape = cx.new(|cx| {
            SelectState::new(
                SHAPES
                    .iter()
                    .map(|(_, name)| SharedString::from(*name))
                    .collect(),
                shape_index.map(IndexPath::new),
                window,
                cx,
            )
        });
        subscriptions.push(cx.subscribe_in(
            &shape,
            window,
            |this, _, event: &SelectEvent<Vec<SharedString>>, window, cx| {
                let SelectEvent::Confirm(Some(name)) = event else {
                    return;
                };
                let Some(&(ratio, _)) = SHAPES.iter().find(|(_, n)| *n == name.as_ref()) else {
                    return;
                };
                prefs::set("frame-shape", json!(ratio));
                this.room.set_frame_shape(ratio);
                this.changed(window, cx);
                this.develop_if_converted(window, cx);
            },
        ));
        // the window left with a key held: it is not held any more
        subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.space_held = false;
                if this.before {
                    this.hold_shot(false, window, cx);
                }
            }
        }));

        let kept = prefs::get("folds");
        let folds = FOLDS
            .into_iter()
            .map(|(name, open)| {
                let kept = kept.as_ref().and_then(|k| k[name].as_bool());
                (name, kept.unwrap_or(open))
            })
            .collect();
        let copy_parts = prefs::get("copy")
            .and_then(|v| {
                v.as_array().map(|parts| {
                    parts
                        .iter()
                        .filter_map(|p| p.as_str().and_then(CopyPart::from_key))
                        .collect()
                })
            })
            .unwrap_or_else(|| CopyPart::FIRST.to_vec());
        let mut room = Room::default();
        room.frame_shape = frame_shape;
        // the strip's pictures follow its edge as it is dragged
        let strip_sizes = cx.new(|_| ResizableState::default());
        subscriptions.push(cx.observe(&strip_sizes, |_, _, cx| cx.notify()));

        ConvertView {
            backend,
            status,
            focus_handle: cx.focus_handle(),
            room,
            made: None,
            display: None,
            display_key: None,
            shot: None,
            shot_key: None,
            shot_making: None,
            before: false,
            split: false,
            split_at: 0.5,
            split_drag: false,
            clipping: false,
            overlay: None,
            overlay_key: None,
            overlay_making: false,
            grid: grid::Grid::kept(),
            thumbs: HashMap::new(),
            thumbing: false,
            remaking: false,
            seq: 0,
            in_flight: 0,
            develop_again: false,
            adding: Vec::new(),
            reading: None,
            paths: HashMap::new(),
            show_when_read: None,
            zoom: Zoom::FIT,
            place: Bounds::default(),
            drawing: None,
            panning: None,
            space_held: false,
            picture_only: false,
            shown: panels::Shown::of(VIEW),
            panel_widths: cx.new(|_| ResizableState::default()),
            strip_sizes,
            made_fullscreen: false,
            cursor: CursorStyle::Arrow,
            said: None,
            say_timer: None,
            save_log: Vec::new(),
            tab: Tab::This,
            folds,
            curve_channel: Channel::Master,
            curve_drag: None,
            copy_parts,
            copied: None,
            presets: presets::kept(),
            adjusts,
            angle_bar,
            angle_field,
            clip_shadows,
            clip_highlights,
            layer_red,
            layer_blue,
            shape,
            strip_scroll: ScrollHandle::new(),
            placeholders_of: None,
            _subscriptions: subscriptions,
        }
    }

    /// Positives are being saved or sent, or the shoot's frames read before sending.
    pub fn busy(&self) -> bool {
        self.room.busy
    }

    /// RAW files dropped on the window, picked, or saved by the latest scan: each taken
    /// in where it lies, the ones that can't be read said so. A file already in the list,
    /// or on its way there, is not taken twice.
    pub fn add_paths(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        for path in paths {
            if self.listed(&path) {
                continue;
            }
            self.room.loading.push(file_name(&path));
            self.adding.push(path);
        }
        self.read_next(window, cx);
        cx.notify();
    }

    /// The RAW file `path` shown: at once when it is in the list, else as soon as it is
    /// read, taken in first if it is not on its way.
    pub fn show_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let listed = self
            .paths
            .iter()
            .find(|(_, p)| **p == path)
            .map(|(&id, _)| id);
        if let Some(id) = listed {
            self.show_when_read = None;
            if self.room.current != Some(id) {
                self.select(Some(id), window, cx);
            }
            self.bring_into_view();
            return;
        }
        self.show_when_read = Some(path.clone());
        self.add_paths(vec![path], window, cx);
    }

    /// Whether a file is in the list, being read, or waiting to be.
    fn listed(&self, path: &Path) -> bool {
        self.paths
            .values()
            .chain(self.reading.as_ref())
            .chain(&self.adding)
            .any(|p| p == path)
    }

    /// The next file waiting read, off the window's thread.
    fn read_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reading.is_some() || self.adding.is_empty() {
            return;
        }
        let path = self.adding.remove(0);
        self.reading = Some(path.clone());
        let name = file_name(&path);
        let read = self
            .backend
            .run(cx, move |backend| Ok(backend.darkroom.add_path(&path)?));
        cx.spawn_in(window, async move |this, cx| {
            let done = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let path = this.reading.take().unwrap_or_default();
                if let Some(at) = this.room.loading.iter().position(|n| *n == name) {
                    this.room.loading.remove(at);
                }
                let wanted = this.show_when_read.as_ref() == Some(&path);
                if wanted {
                    this.show_when_read = None;
                }
                match done {
                    Ok(added) => {
                        let id = added.id;
                        this.room.negatives.push(added);
                        this.paths.insert(id, path);
                        if this.room.current.is_none() || wanted {
                            this.select(Some(id), window, cx);
                        }
                        if wanted {
                            this.bring_into_view();
                        }
                    }
                    Err(e) => {
                        let said = if e.contains(name.as_str()) {
                            e.to_string()
                        } else {
                            format!("{name}: {e}")
                        };
                        alert::error(said, window, cx);
                    }
                }
                this.changed(window, cx);
                this.read_next(window, cx);
            });
        })
        .detach();
    }

    /// RAW files picked in the system's file picker.
    fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.room.busy {
            return;
        }
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = picked.await;
            let _ = this.update_in(cx, |this, window, cx| match picked {
                Ok(Ok(Some(paths))) => this.add_paths(paths, window, cx),
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(e)) => alert::error(format!("Can't open the file picker: {e}"), window, cx),
            });
        })
        .detach();
    }

    /// The scans' folder: where the positives go until another is picked to save them.
    fn out_dir(&self, cx: &App) -> String {
        self.status.read(cx).snap().settings.out_dir.clone()
    }

    // ---- what is shown

    /// Says what the app is doing or what went wrong, over the bottom of the picture.
    /// Making a positive again takes a moment as a slider moves: said only when it takes
    /// longer.
    fn say(&mut self, text: impl Into<SharedString>, kind: Say, cx: &mut Context<Self>) {
        let text: SharedString = text.into();
        self.say_timer = None;
        if text.is_empty() {
            self.said = None;
            cx.notify();
            return;
        }
        if kind == Say::Busy && self.said.is_none() {
            self.say_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.said = Some((text, kind));
                    cx.notify();
                });
            }));
            return;
        }
        self.said = Some((text, kind));
        if kind == Say::Info {
            self.say_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(6)).await;
                let _ = this.update(cx, |this, cx| {
                    this.said = None;
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    /// Shows the negative `id` (none: nothing), as shot or converted as set now.
    fn select(&mut self, id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        if self.room.current != id {
            pixels::replace(&mut self.display, None, window);
            self.display_key = None;
            self.made = None;
        }
        if self.shot_key.is_some_and(|(of, _, _)| Some(of) != id) {
            pixels::replace(&mut self.shot, None, window);
            self.shot_key = None;
        }
        self.room.current = id;
        self.changed(window, cx);
        if id.is_none() {
            self.say("", Say::Info, cx);
        } else {
            // an arrow key held passes over many: only the one it stops on is made
            self.develop_soon(window, cx);
        }
    }

    /// The negative before or after the one shown, brought into sight in the strip.
    fn step(&mut self, by: i64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.room.step(by) {
            self.select(Some(next), window, cx);
        }
        self.bring_into_view();
    }

    /// The negative shown brought into sight in the strip.
    fn bring_into_view(&mut self) {
        if let Some(at) = self
            .room
            .current
            .and_then(|id| self.room.negatives.iter().position(|n| n.id == id))
        {
            // the strip starts with the button that adds files
            self.strip_scroll.scroll_to_item(at + 1);
        }
    }

    /// Shows the negative shown again: as shot, or converted with what is set now.
    fn develop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(negative) = self.room.current_negative().cloned() else {
            return;
        };
        self.seq += 1;
        let seq = self.seq;
        let id = negative.id;
        let converted = self.room.converted.contains(&id);
        let recipe = self.room.recipe_for(id);
        let key = self.room.thumb_key(id);
        let turns = self.room.turns_of(id);
        let frame = self.room.frame_of(id);
        self.say(if converted { "Converting…" } else { "" }, Say::Busy, cx);
        self.in_flight += 1;
        let job = self.backend.run(cx, move |backend| {
            let (rgb, report) = if converted {
                let (rgb, report) = backend.darkroom.preview(id, &recipe)?;
                (rgb, Some(report))
            } else {
                (backend.darkroom.negative(id, recipe.angle)?, None)
            };
            let histogram = Histogram::of(&rgb, frame_part(&rgb, &negative, frame));
            Ok(Developed {
                display: display_of(&rgb, turns),
                thumb: thumb_of(&rgb, &negative, frame, turns),
                rgb: Arc::new(rgb),
                report,
                histogram,
                turns,
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.developed(id, seq, key, done, window, cx)
            });
        })
        .detach();
    }

    fn developed(
        &mut self,
        id: u64,
        seq: u64,
        key: ThumbKey,
        done: Result<Developed, SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // kept even when another negative is shown by now: the others wait for it. Before
        // this one is counted out, so that what it changes is made again once, below.
        if let (
            Ok(Developed {
                report: Some(report),
                ..
            }),
            ThumbKey::Positive(recipe),
        ) = (&done, &key)
            && let Some(area) = recipe.base_area
        {
            self.base_measured(id, area, report.base, seq == self.seq, window, cx);
        }
        self.in_flight -= 1;
        if seq == self.seq && self.room.current == Some(id) {
            match done {
                Ok(made) => {
                    pixels::replace(&mut self.display, Some(made.display), window);
                    self.display_key = Some((id, made.turns));
                    self.made = Some(Made {
                        id,
                        seq,
                        rgb: made.rgb,
                        report: made.report,
                        histogram: made.histogram,
                    });
                    self.set_thumb(id, key, Some(made.thumb), window);
                    // a note on a change (a paste, a preset) goes by itself
                    if !matches!(self.said, Some((_, Say::Info))) {
                        self.say("", Say::Info, cx);
                    }
                }
                Err(e) => self.say(e, Say::Error, cx),
            }
        }
        if self.in_flight == 0 && self.develop_again {
            self.develop_again = false;
            self.develop(window, cx);
        }
        self.changed(window, cx);
    }

    /// While a slider moves, the positive follows it: made again as soon as the last one
    /// is shown, with the values set by then. One at a time, so the app never falls
    /// behind.
    fn develop_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_flight > 0 {
            self.develop_again = true;
        } else {
            self.develop(window, cx);
        }
    }

    /// The settings change what a converted negative looks like: one shown as shot stays
    /// as it is.
    fn develop_if_converted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.room.is_converted(self.room.current) {
            self.develop(window, cx);
        }
    }

    /// The negative shown, as shot or as a positive.
    fn show_converted(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.room.current else {
            return;
        };
        if self.room.busy {
            return;
        }
        if on {
            self.room.converted.insert(id);
        } else {
            self.room.converted.remove(&id);
        }
        self.changed(window, cx);
        self.develop(window, cx);
    }

    /// The negatives selected: all into positives, or all back as shot.
    fn convert_many(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = self.room.picked_ids();
        let back = picked.iter().all(|id| self.room.converted.contains(id));
        for id in &picked {
            if back {
                self.room.converted.remove(id);
            } else {
                self.room.converted.insert(*id);
            }
        }
        self.changed(window, cx);
        if self.room.current.is_some_and(|id| picked.contains(&id)) {
            self.develop(window, cx);
        }
    }

    /// The base drawn on a negative still shown as shot: measured now, without converting
    /// what is shown, so that it serves for the other negatives.
    fn measure_base(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let recipe = self.room.recipe_for(id);
        let Some(area) = recipe.base_area else {
            return;
        };
        let job = self
            .backend
            .run(cx, move |backend| Ok(backend.darkroom.base(id, &recipe)?));
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match done {
                    Ok(rgb) => this.base_measured(id, area, rgb, false, window, cx),
                    Err(e) => alert::error(e, window, cx),
                }
                this.changed(window, cx);
            });
        })
        .detach();
    }

    /// The base drawn at `area` on the negative `id` measured: another one shown converted
    /// is made again with it. `latest`: by the last conversion asked for.
    fn base_measured(
        &mut self,
        id: u64,
        area: Area,
        rgb: [f32; 3],
        latest: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.room.base_measured(id, area, rgb, latest)
            && self.room.current != Some(id)
            && self.room.is_converted(self.room.current)
        {
            self.develop_soon(window, cx);
        }
    }

    /// The colour layers' contrasts, solved from the greys picked: set for every
    /// negative. A pick the app refuses (bare film, say) is taken back.
    fn solve_layers(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(greys) = self.room.greys.as_ref().map(|g| g.areas.clone()) else {
            return;
        };
        let recipe = self.room.recipe_for(id);
        let job = self.backend.run(cx, move |backend| {
            Ok(backend.darkroom.layers_from(id, &recipe, &greys)?)
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match done {
                    Ok(rgb) => {
                        let from = this.room.negative(id).map(|n| n.name.clone());
                        this.room.layers = Some(Layers {
                            rgb,
                            how: LayersHow::Greys,
                            from,
                        });
                    }
                    Err(e) => {
                        this.room.grey_refused();
                        alert::error(e, window, cx);
                    }
                }
                this.changed(window, cx);
                this.develop_if_converted(window, cx);
            });
        })
        .detach();
    }

    /// The grey picker: what is under the click comes out grey, warmth and tint set so.
    fn pick_neutral(&mut self, id: u64, area: Area, window: &mut Window, cx: &mut Context<Self>) {
        self.room.picking = None;
        let recipe = self.room.recipe_for(id);
        let job = self.backend.run(cx, move |backend| {
            Ok(backend.darkroom.neutral(id, &recipe, area)?)
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match done {
                    Ok((warmth, tint)) => {
                        let mut mine = this.room.adjusted(id);
                        mine.set(Slider::Warmth, (warmth * 100.0).round() as i32);
                        mine.set(Slider::Tint, (tint * 100.0).round() as i32);
                        this.room.set_adjusted(id, mine);
                    }
                    Err(e) => alert::error(e, window, cx),
                }
                this.changed(window, cx);
                this.develop_if_converted(window, cx);
            });
        })
        .detach();
    }

    /// The black or the white point picked: what is under the click becomes black, or
    /// white, in each channel. A pick that would leave black above white is refused.
    fn pick_point(
        &mut self,
        id: u64,
        area: Area,
        white: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.room.picking = None;
        let recipe = self.room.recipe_for(id);
        let job = self.backend.run(cx, move |backend| {
            Ok(backend.darkroom.point_at(id, &recipe, area, white)?)
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match done {
                    Ok(colour) => {
                        let mut mine = this.room.adjusted(id);
                        if white {
                            mine.white_point = Some(colour);
                        } else {
                            mine.black_point = Some(colour);
                        }
                        this.room.set_adjusted(id, mine);
                    }
                    Err(e) => alert::error(e, window, cx),
                }
                this.changed(window, cx);
                this.develop_if_converted(window, cx);
            });
        })
        .detach();
    }

    /// The black or the white point of the negative shown measured again.
    fn clear_point(&mut self, white: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.room.current else {
            return;
        };
        let mut mine = self.room.adjusted(id);
        if white {
            mine.white_point = None;
        } else {
            mine.black_point = None;
        }
        self.room.set_adjusted(id, mine);
        self.changed(window, cx);
        self.develop_if_converted(window, cx);
    }

    // ---- what is set on the negative shown

    /// One adjustment of the negative shown set to a value, from its slider, typed, or
    /// put back to none: kept with the negative, and the positive made again.
    fn adjust_to(
        &mut self,
        slider: Slider,
        value: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self
            .room
            .current
            .filter(|id| self.room.converted.contains(id))
        else {
            return;
        };
        let mut mine = self.room.adjusted(id);
        let value = if value.is_finite() {
            value.round() as i32
        } else {
            0
        };
        if mine.get(slider) == value.clamp(-100, 100) {
            return;
        }
        mine.set(slider, value);
        self.room.set_adjusted(id, mine);
        self.changed(window, cx);
        self.develop_soon(window, cx);
    }

    /// Black and white, on or off.
    fn set_black_and_white(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self
            .room
            .current
            .filter(|id| self.room.converted.contains(id))
        else {
            return;
        };
        let mut mine = self.room.adjusted(id);
        mine.black_and_white = on;
        self.room.set_adjusted(id, mine);
        self.changed(window, cx);
        self.develop_soon(window, cx);
    }

    /// Every adjustment and curve of the negative shown back to none.
    fn reset_adjustments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.room.current {
            self.room.adjust.remove(&id);
        }
        self.changed(window, cx);
        self.develop_if_converted(window, cx);
    }

    /// The curve of a channel set for the negative shown, and the positive made again.
    fn set_curve(
        &mut self,
        channel: Channel,
        points: Vec<[f32; 2]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self
            .room
            .current
            .filter(|id| self.room.converted.contains(id))
        else {
            return;
        };
        let mut mine = self.room.adjusted(id);
        mine.set_curve(channel, points);
        self.room.set_adjusted(id, mine);
        self.changed(window, cx);
        self.develop_soon(window, cx);
    }

    /// The negative shown turned a quarter, left or right: on the screen now, in the
    /// file saved.
    fn turn(&mut self, by: i8, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.room.current else {
            return;
        };
        if self.room.busy {
            return;
        }
        self.room.turn(id, by);
        self.changed(window, cx);
    }

    /// The negative shown straightened, in tenths of a degree clockwise: shown and drawn
    /// on turned so, and saved so. As shot or as a positive.
    fn straighten_to(&mut self, tenths: i32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.room.current else {
            return;
        };
        if self.room.busy || self.room.angle_of(id) == tenths.clamp(-450, 450) {
            return;
        }
        self.room.set_angle(id, tenths);
        self.changed(window, cx);
        self.develop_soon(window, cx);
    }

    /// The negative shown straightened a tenth of a degree further, left (-1) or right.
    fn straighten(&mut self, by: i32, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.room.current {
            self.straighten_to(self.room.angle_of(id) + by, window, cx);
        }
    }

    fn toggle_crop_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.room.current else {
            return;
        };
        if self.room.frame_of(id).is_none() {
            return;
        }
        self.room.crop_view = !self.room.crop_view;
        self.zoom = Zoom::FIT;
        self.changed(window, cx);
    }

    /// The next click on the positive picks `pick`; picking it again stops.
    fn start_pick(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        if !self.room.is_converted(self.room.current) || self.room.busy {
            return;
        }
        if self.room.picking == Some(pick) {
            self.room.picking = None;
        } else {
            self.room.picking = Some(pick);
            let what = match pick {
                Pick::Grey => {
                    "Click on something that was grey in the scene: warmth and tint are set to make it grey. Esc stops."
                }
                Pick::Black => {
                    "Click on the darkest part of the picture, which should be black: each channel's black point is set from it. Esc stops."
                }
                Pick::White => {
                    "Click on the brightest part of the picture, which should be white: each channel's white point is set from it. Esc stops."
                }
            };
            self.say(what, Say::Info, cx);
        }
        self.changed(window, cx);
    }

    fn use_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        if self.room.current.is_none() || self.room.tool == tool {
            return;
        }
        self.room.tool = tool;
        self.changed(window, cx);
    }

    /// B held shows the negative as shot over its positive; the picture is made once.
    fn hold_shot(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.before = on;
        cx.notify();
        if on {
            self.want_shot(window, cx);
        }
    }

    /// The negative shown as shot, made once for a positive and its turn, to show over it
    /// or beside it.
    fn want_shot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self
            .room
            .current
            .filter(|id| self.room.converted.contains(id))
        else {
            return;
        };
        let key = (id, self.room.turns_of(id), self.room.angle_of(id));
        if self.shot_key == Some(key) || self.shot_making == Some(key) {
            return;
        }
        self.shot_making = Some(key);
        let job = self.backend.run(cx, move |backend| {
            let shot = backend.darkroom.negative(id, key.2 as f32 / 10.0)?;
            Ok(display_of(&shot, key.1))
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.shot_making == Some(key) {
                    this.shot_making = None;
                }
                match done {
                    Ok(picture) if this.room.current == Some(id) => {
                        pixels::replace(&mut this.shot, Some(picture), window);
                        this.shot_key = Some(key);
                    }
                    Ok(_) => {}
                    Err(e) => alert::error(e, window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Before and after side by side, for a positive, or the positive alone again.
    fn toggle_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.split && !self.room.is_converted(self.room.current) {
            if self.room.current.is_some() {
                self.say(
                    "Convert the negative first (Y): before and after shows it as shot beside its positive.",
                    Say::Info,
                    cx,
                );
            }
            return;
        }
        self.split = !self.split;
        self.split_drag = false;
        self.changed(window, cx);
    }

    /// Before and after are shown: asked for, on a positive, and B not held.
    fn split_shown(&self) -> bool {
        self.split && !self.before && self.room.is_converted(self.room.current)
    }

    /// The clipped pixels shown over the picture, or no longer.
    fn toggle_clipping(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clipping = !self.clipping;
        if !self.clipping {
            pixels::replace(&mut self.overlay, None, window);
            self.overlay_key = None;
        }
        self.changed(window, cx);
    }

    /// The clipped pixels of the picture last made, found once for it and its turn, off
    /// the window's thread.
    fn overlay_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.clipping || self.overlay_making {
            return;
        }
        let Some(made) = self
            .made
            .as_ref()
            .filter(|m| Some(m.id) == self.room.current)
        else {
            return;
        };
        let turns = self.room.turns_of(made.id);
        let key = (made.seq, turns);
        if self.overlay_key == Some(key) {
            return;
        }
        self.overlay_making = true;
        let rgb = made.rgb.clone();
        let job = self
            .backend
            .run(cx, move |_| Ok(histogram::overlay(&rgb, turns)));
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.overlay_making = false;
                if let Ok(picture) = done
                    && this.clipping
                {
                    pixels::replace(&mut this.overlay, Some(picture), window);
                    this.overlay_key = Some(key);
                }
                // the picture may have been made again meanwhile
                this.overlay_soon(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The clipped pixels to paint over the picture drawn now, when they are shown.
    fn overlay_shown(&self) -> Option<&Picture> {
        let made = self
            .made
            .as_ref()
            .filter(|m| self.clipping && !self.before && Some(m.id) == self.room.current)?;
        let (_, turns, _) = self.drawn_picture()?;
        (self.overlay_key == Some((made.seq, turns)))
            .then_some(())
            .and(self.overlay.as_ref())
    }

    /// The grid changed as asked, kept for the next run, and drawn again.
    pub(super) fn set_grid(
        &mut self,
        change: impl FnOnce(&mut grid::Grid),
        cx: &mut Context<Self>,
    ) {
        let was = self.grid;
        change(&mut self.grid);
        if self.grid != was {
            self.grid.keep();
            cx.notify();
        }
    }

    /// The next kind of grid, shown, and said by its name.
    fn next_grid(&mut self, cx: &mut Context<Self>) {
        self.set_grid(
            |g| {
                g.kind = g.kind.next();
                g.shown = true;
            },
            cx,
        );
        self.say(format!("Grid: {}", self.grid.kind.name()), Say::Info, cx);
    }

    /// The tone, colour and curves of the negative shown kept, for Ctrl + V.
    fn copy_settings(&mut self, cx: &mut Context<Self>) {
        let Some(negative) = self.room.current_negative() else {
            return;
        };
        let name = negative.name.clone();
        self.copied = Some((name.clone(), self.room.adjusted(negative.id)));
        self.say(
            format!(
                "The tone, colour and curves of {name} copied: Ctrl + V pastes them on the negatives selected, or on the one shown."
            ),
            Say::Info,
            cx,
        );
    }

    /// What Ctrl + C copied put on the negatives selected, or on the one shown.
    fn paste_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.room.busy {
            return;
        }
        let Some((from, copied)) = self.copied.clone() else {
            self.say(
                "Nothing copied yet: Ctrl + C copies the tone, colour and curves of the negative shown.",
                Say::Info,
                cx,
            );
            return;
        };
        let to = self.room.chosen();
        if to.is_empty() {
            return;
        }
        self.room.paste(&copied, &to);
        let on = match to.as_slice() {
            [id] => self
                .room
                .negative(*id)
                .map_or_else(String::new, |n| n.name.clone()),
            _ => plural(to.len(), "negative"),
        };
        self.changed(window, cx);
        if self.room.current.is_some_and(|id| to.contains(&id)) {
            self.develop_if_converted(window, cx);
        }
        // said once the positive is on its way, which would say it is being made
        self.say(
            format!("The tone, colour and curves of {from} pasted on {on}."),
            Say::Info,
            cx,
        );
    }

    /// A panel, or the sides, or all of them, hidden or shown again.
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

    /// ↑ ↓ in a layer's field: a hundredth more or less, from what is typed or else from what
    /// was measured, held between 0.5 and 2.
    fn step_layer(
        &mut self,
        red: bool,
        action: StepAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (field, c) = if red {
            (self.layer_red.clone(), 0)
        } else {
            (self.layer_blue.clone(), 2)
        };
        let now = field.read(cx).value().trim().parse::<f32>().ok();
        let now = now.unwrap_or_else(|| self.measured_layers().map_or(1.0, |m| m[c]));
        let step = match action {
            StepAction::Increment => 0.01,
            StepAction::Decrement => -0.01,
        };
        let next = ((now + step) * 100.0).round() / 100.0;
        field.update(cx, |field, cx| {
            field.set_value(format!("{:.2}", next.clamp(0.5, 2.0)), window, cx)
        });
        self.layers_typed(window, cx);
    }

    /// The layers typed: both fields empty measures them on each negative again; one
    /// left empty keeps what was measured for it.
    fn layers_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let red = self.layer_red.read(cx).value().to_string();
        let blue = self.layer_blue.read(cx).value().to_string();
        let measured = self.measured_layers();
        self.room.layers_typed(&red, &blue, measured);
        self.sync_fields(true, window, cx);
        self.changed(window, cx);
        self.develop_if_converted(window, cx);
    }

    /// The layers measured on the negative shown, when its conversion measured them.
    fn measured_layers(&self) -> Option<[f32; 3]> {
        self.report()
            .filter(|r| r.layers_measured)
            .map(|r| r.layers)
    }

    /// What the conversion of the negative shown found, when it is shown converted.
    fn report(&self) -> Option<&Report> {
        self.made
            .as_ref()
            .filter(|m| Some(m.id) == self.room.current)
            .and_then(|m| m.report.as_ref())
    }

    fn remove_negative(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let job = self
            .backend
            .run(cx, move |backend| Ok(backend.darkroom.remove(id)?));
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Err(e) = done {
                    alert::error(e, window, cx);
                    return;
                }
                if let Some((_, Some(picture))) = this.thumbs.remove(&id) {
                    let _ = window.drop_image(picture.image);
                }
                this.paths.remove(&id);
                let shown = this.room.remove(id);
                if this.room.negatives.is_empty() {
                    this.roll_forgotten(window, cx);
                }
                match shown {
                    Some(next) => this.select(next, window, cx),
                    None => this.changed(window, cx),
                }
            });
        })
        .detach();
    }

    /// The list emptied and the room started afresh: the fields that serve the whole roll
    /// show it, and the frame's shape is free again, for this run and the next.
    fn roll_forgotten(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (field, value) in [
            (&self.clip_shadows, self.room.clip_shadows),
            (&self.clip_highlights, self.room.clip_highlights),
        ] {
            set_field(field, &value.to_string(), true, window, cx);
        }
        prefs::set("frame-shape", json!(self.room.frame_shape));
        let free = SHAPES
            .iter()
            .position(|(ratio, _)| *ratio == self.room.frame_shape)
            .map(IndexPath::new);
        self.shape
            .update(cx, |shape, cx| shape.set_selected_index(free, window, cx));
    }

    /// Saves each negative at its path in `folder` as `kind`, one after the other, said in
    /// the log.
    fn save(
        &mut self,
        files: Vec<(u64, PathBuf)>,
        folder: &Path,
        kind: FileType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.room.busy || files.is_empty() {
            return;
        }
        self.room.busy = true;
        self.changed(window, cx);
        let shown_folder = short_path(&folder.to_string_lossy());
        let count = files.len();
        cx.spawn_in(window, async move |this, cx| {
            let mut failed = 0;
            for (i, (id, path)) in files.into_iter().enumerate() {
                let Ok(Some((name, recipe, job))) = this.update(cx, |this, cx| {
                    let name = this.room.negative(id)?.name.clone();
                    let said = if count > 1 {
                        format!("Saving {name} ({} of {count})…", i + 1)
                    } else {
                        format!("Saving {name}…")
                    };
                    this.say(said, Say::Busy, cx);
                    let recipe = this.room.recipe_for(id);
                    let given = recipe.clone();
                    let job = this.backend.run(cx, move |backend| {
                        Ok(backend.darkroom.save(id, &given, &path, kind)?)
                    });
                    Some((name, recipe, job))
                }) else {
                    continue;
                };
                let done = job.await;
                let _ = this.update(cx, |this, cx| {
                    let line = match done {
                        Ok(saved) => {
                            this.room.saved.insert(id, recipe);
                            let file = saved
                                .path
                                .file_name()
                                .map(|f| f.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let told = saved.report.warnings.len();
                            let check = if told > 0 {
                                format!(" ({} to check)", plural(told, "thing"))
                            } else {
                                String::new()
                            };
                            format!("{file}, {} × {}{check}", saved.w, saved.h)
                        }
                        Err(e) => {
                            failed += 1;
                            format!("{name} was not saved: {e}")
                        }
                    };
                    this.save_log.push(line);
                    cx.notify();
                });
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.room.busy = false;
                let saved = count - failed;
                if failed > 0 {
                    this.say(
                        format!("{failed} of {count} not saved: see All negatives, Saved."),
                        Say::Error,
                        cx,
                    );
                } else {
                    this.say(
                        format!("{} saved in {}.", plural(saved, "positive"), shown_folder),
                        Say::Info,
                        cx,
                    );
                }
                this.changed(window, cx);
            });
        })
        .detach();
    }

    fn save_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.room.current {
            self.open_save(vec![id], window, cx);
        }
    }

    /// What the right panel's buttons act on: the negatives selected, or the one shown.
    pub(super) fn chosen(&self) -> Vec<u64> {
        self.room.chosen()
    }

    /// RollNote gets the saved positives rather than the camera's pictures.
    fn sends_positives(&self, cx: &App) -> bool {
        let s = &self.status.read(cx).snap().settings;
        s.sends_now().is_some() && !s.sends_scans()
    }

    pub(super) fn send_chosen_to_rollnote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_send(self.chosen(), window, cx);
    }

    /// Asks before sending `ids` to the shoot picked: how many, and where they go.
    fn confirm_send(&mut self, ids: Vec<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.status.read(cx).snap().settings.clone();
        if s.sends_now().is_none() || self.room.busy || ids.is_empty() {
            return;
        }
        let shoot = s.rollnote_shoot_name.clone();
        let title: SharedString = match ids.as_slice() {
            [id] => match self.room.negative(*id) {
                Some(n) => format!("Send the positive of {} to {shoot}?", n.name),
                None => return,
            },
            _ => format!("Send {} to {shoot}?", plural(ids.len(), "positive")),
        }
        .into();
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let view = view.clone();
            let ids = ids.clone();
            alert
                .title(title.clone())
                .description(
                    "Converted as set on the screen, they go in file order to the shoot's frames without a picture. Nothing is saved, and no picture in RollNote is replaced.",
                )
                .ok_text("Send")
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let ids = ids.clone();
                    let _ = view.update(cx, |this, cx| this.send_to_rollnote(ids, window, cx));
                    true
                })
        });
    }

    /// Converts the negatives `ids` as they are set on the screen and sends them, without
    /// saving them, in file order, to the shoot's frames without a picture. Those past its
    /// last such frame are not sent: no frame is added, and no picture replaced.
    fn send_to_rollnote(&mut self, ids: Vec<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.status.read(cx).snap().settings.clone();
        let Some(shoot) = s.sends_now().map(String::from) else {
            return;
        };
        if self.room.busy || ids.is_empty() {
            return;
        }
        let mut negatives: Vec<(u64, String)> = self
            .room
            .negatives
            .iter()
            .filter(|n| ids.contains(&n.id))
            .map(|n| (n.id, raw_stem(&n.name)))
            .collect();
        rollnote::in_file_order(&mut negatives, s.file_stem());
        self.room.busy = true;
        self.changed(window, cx);
        self.say("Reading the shoot's frames in RollNote…", Say::Busy, cx);
        let read = self.backend.run(cx, move |backend| {
            let frames = backend
                .session
                .rollnote()
                .read_frames(&shoot)
                .map_err(|e| Refused::NotAvailable(e.to_string()))?;
            Ok(rollnote::free_frames(&frames))
        });
        let name = s.rollnote_shoot_name.clone();
        let roll = s.file_stem().to_string();
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.room.busy = false;
                this.changed(window, cx);
                let free = match read {
                    Ok(free) => free,
                    Err(e) => return this.say(e, Say::Error, cx),
                };
                if free.is_empty() {
                    let line = format!(
                        "Every frame of {name} has a picture: add frames in RollNote first."
                    );
                    return this.say(line, Say::Error, cx);
                }
                let left_over = negatives.split_off(free.len().min(negatives.len())).len();
                let placed: Vec<(&str, u32)> = negatives
                    .iter()
                    .zip(&free)
                    .map(|((_, stem), &frame)| (stem.as_str(), frame))
                    .collect();
                let Some(question) = mismatch_question(&placed, &roll) else {
                    return this.send_positives(negatives, left_over, window, cx);
                };
                let view = cx.entity().downgrade();
                window.open_alert_dialog(cx, move |alert, _, _| {
                    let view = view.clone();
                    let negatives = negatives.clone();
                    alert
                        .title("Numbers don't match")
                        .description(question.clone())
                        .ok_text("Send anyway")
                        .show_cancel(true)
                        .on_ok(move |_, window, cx| {
                            let negatives = negatives.clone();
                            let _ = view.update(cx, |this, cx| {
                                this.send_positives(negatives, left_over, window, cx)
                            });
                            true
                        })
                });
            });
        })
        .detach();
    }

    /// Converts and sends each of `negatives` (id, file stem), in order, said in the save
    /// log; `left_over` more found no frame. The first that fails stops the rest.
    fn send_positives(
        &mut self,
        negatives: Vec<(u64, String)>,
        left_over: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = self.status.read(cx).snap().settings.clone();
        let Some(shoot) = s.sends_now().map(String::from) else {
            return;
        };
        if self.room.busy {
            return;
        }
        self.room.busy = true;
        self.changed(window, cx);
        let count = negatives.len();
        cx.spawn_in(window, async move |this, cx| {
            let mut batch = Batch {
                left_over,
                ..Batch::default()
            };
            for (i, (id, stem)) in negatives.iter().enumerate() {
                let id = *id;
                let shoot = shoot.clone();
                let Ok(job) = this.update(cx, |this, cx| {
                    let said = format!("Sending {stem} to RollNote ({} of {count})…", i + 1);
                    this.say(said, Say::Busy, cx);
                    let recipe = this.room.recipe_for(id);
                    this.backend.run(cx, move |backend| {
                        let long_edge = rollnote::LONG_EDGE as usize;
                        let (positive, _) =
                            backend.darkroom.positive_for(id, &recipe, long_edge)?;
                        let jpeg = rollnote::small_jpeg_of_positive(&positive)?;
                        backend
                            .session
                            .rollnote()
                            .send(&shoot, jpeg)
                            .map_err(|e| Refused::NotAvailable(e.to_string()))
                    })
                }) else {
                    return;
                };
                let (line, go_on) = batch.answered(stem, count - i, job.await);
                let _ = this.update(cx, |this, cx| {
                    this.save_log.push(line);
                    cx.notify();
                });
                if !go_on {
                    break;
                }
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.room.busy = false;
                let line = batch.summary(&s.rollnote_shoot_name);
                if batch.sent == count && batch.left_over == 0 {
                    this.say(line, Say::Info, cx);
                } else {
                    this.save_log.push(line.clone());
                    this.say(format!("{line} See All negatives, Saved."), Say::Error, cx);
                }
                this.changed(window, cx);
            });
        })
        .detach();
    }

    /// The group `name` folded or not, kept for the next run.
    fn set_fold(&mut self, name: &'static str, open: bool, cx: &mut Context<Self>) {
        self.folds.insert(name, open);
        let kept: serde_json::Map<String, Value> = self
            .folds
            .iter()
            .map(|(k, v)| (k.to_string(), json!(v)))
            .collect();
        prefs::set("folds", Value::Object(kept));
        cx.notify();
    }

    fn folded(&self, name: &str) -> bool {
        !self.folds.get(name).copied().unwrap_or(true)
    }

    // ---- after each change

    /// After anything changed: what follows from it, and the window drawn again.
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let converted = self.room.is_converted(self.room.current);
        if !converted || self.room.busy {
            self.room.picking = None;
        }
        // in black and white, only the curve of all three channels is left
        if let Some(id) = self.room.current
            && self.room.adjusted(id).black_and_white
        {
            self.curve_channel = Channel::Master;
        }
        self.sync_fields(false, window, cx);
        self.remake_current(window, cx);
        self.thumbs_soon(window, cx);
        // before and after, and the clipping, follow the picture shown
        if self.split {
            self.want_shot(window, cx);
        }
        self.overlay_soon(window, cx);
        cx.notify();
    }

    /// The sliders and fields show what is set on the negative shown; what is being
    /// typed is left alone unless `all`.
    fn sync_fields(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let adjusted = self
            .room
            .current
            .map(|id| self.room.adjusted(id))
            .unwrap_or_default();
        for widgets in &self.adjusts {
            let value = adjusted.get(widgets.slider);
            widgets.state.update(cx, |state, cx| {
                if state.value().start() != value as f32 {
                    state.set_value(value as f32, window, cx);
                }
            });
            set_field(&widgets.field, &value.to_string(), all, window, cx);
        }
        let angle = self.room.current.map_or(0, |id| self.room.angle_of(id));
        let degrees = angle as f32 / 10.0;
        self.angle_bar.update(cx, |state, cx| {
            if state.value().start() != degrees {
                state.set_value(degrees, window, cx);
            }
        });
        set_field(&self.angle_field, &degrees.to_string(), all, window, cx);
        let layers = self.room.layers.as_ref().map(|l| l.rgb);
        let measured = self.measured_layers();
        let placeholders = self.placeholders_of != Some(measured);
        self.placeholders_of = Some(measured);
        for (field, c) in [(&self.layer_red, 0), (&self.layer_blue, 2)] {
            let text = layers.map(|l| format!("{:.2}", l[c])).unwrap_or_default();
            set_field(field, &text, all, window, cx);
            if placeholders {
                let placeholder =
                    measured.map_or_else(|| "auto".to_string(), |m| format!("{:.2}", m[c]));
                field.update(cx, |field, cx| {
                    field.set_placeholder(placeholder, window, cx)
                });
            }
        }
    }

    /// The picture of the negative shown turned as it is now, and its small picture in
    /// the strip showing what it is now, made again from the picture last made.
    fn remake_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(negative) = self.room.current_negative().cloned() else {
            return;
        };
        let id = negative.id;
        let Some(made) = self.made.as_ref().filter(|m| m.id == id) else {
            return;
        };
        if self.remaking || self.in_flight > 0 {
            return;
        }
        let turns = self.room.turns_of(id);
        let display = self.display_key != Some((id, turns));
        let key = self.room.thumb_key(id);
        // a positive comes with a report: the small picture follows only what it is now
        let thumb = made.report.is_some() == self.room.converted.contains(&id)
            && self.thumbs.get(&id).is_none_or(|(k, _)| *k != key);
        if !display && !thumb {
            return;
        }
        self.remaking = true;
        let rgb = made.rgb.clone();
        let frame = self.room.frame_of(id);
        // the small picture follows the frame, and so does the histogram, which counts it
        let job = self.backend.run(cx, move |_| {
            Ok((
                display.then(|| display_of(&rgb, turns)),
                thumb.then(|| {
                    (
                        thumb_of(&rgb, &negative, frame, turns),
                        Histogram::of(&rgb, frame_part(&rgb, &negative, frame)),
                    )
                }),
            ))
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.remaking = false;
                if let Ok((display, thumb)) = done
                    && this.room.current == Some(id)
                {
                    if let Some(display) = display {
                        pixels::replace(&mut this.display, Some(display), window);
                        this.display_key = Some((id, turns));
                    }
                    if let Some((thumb, histogram)) = thumb {
                        this.set_thumb(id, key, Some(thumb), window);
                        if let Some(made) = this.made.as_mut().filter(|m| m.id == id) {
                            made.histogram = histogram;
                        }
                    }
                }
                this.changed(window, cx);
            });
        })
        .detach();
    }

    /// The small pictures that no longer show what their negative is, made again one at
    /// a time.
    fn thumbs_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.thumbing {
            return;
        }
        let Some(negative) = self
            .room
            .negatives
            .iter()
            .find(|n| {
                Some(n.id) != self.room.current
                    && self
                        .thumbs
                        .get(&n.id)
                        .is_none_or(|(key, _)| *key != self.room.thumb_key(n.id))
            })
            .cloned()
        else {
            return;
        };
        self.thumbing = true;
        let id = negative.id;
        let key = self.room.thumb_key(id);
        let converted = self.room.converted.contains(&id);
        let recipe = self.room.recipe_for(id);
        let (frame, turns) = (self.room.frame_of(id), self.room.turns_of(id));
        let job = self.backend.run(cx, move |backend| {
            let rgb = if converted {
                backend.darkroom.preview(id, &recipe)?.0
            } else {
                backend.darkroom.negative(id, recipe.angle)?
            };
            Ok(thumb_of(&rgb, &negative, frame, turns))
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.thumbing = false;
                if this.room.negative(id).is_some() {
                    match done {
                        Ok(picture) => this.set_thumb(id, key, Some(picture), window),
                        // left as it was, and not asked for again until it changes
                        Err(_) => {
                            let old = this.thumbs.remove(&id).and_then(|(_, p)| p);
                            this.thumbs.insert(id, (key, old));
                        }
                    }
                }
                this.thumbs_soon(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn set_thumb(&mut self, id: u64, key: ThumbKey, picture: Option<Picture>, window: &mut Window) {
        let mut slot = self.thumbs.remove(&id).and_then(|(_, p)| p);
        pixels::replace(&mut slot, picture, window);
        self.thumbs.insert(id, (key, slot));
    }

    // ---- the keyboard

    fn on_escape(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        // a pick on the picture stops; before and after goes; a tool that draws gives way
        // to Move; then the selection goes
        if self.room.picking.is_some() {
            self.room.picking = None;
        } else if self.split {
            self.split = false;
            self.split_drag = false;
        } else if self.picture_only {
            self.toggle_picture_only(window, cx);
            return;
        } else if self.room.tool != Tool::Hand {
            self.room.tool = Tool::Hand;
        } else if !self.room.selected.is_empty() {
            self.room.selected.clear();
        } else {
            cx.propagate();
            return;
        }
        self.changed(window, cx);
    }

    fn on_key_up(&mut self, event: &KeyUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "b" if self.before => self.hold_shot(false, window, cx),
            "space" => {
                self.space_held = false;
                cx.notify();
            }
            _ => {}
        }
    }

    /// Whether a picture of the negative shown is drawn: zooming has something to act on.
    fn picture_shown(&self) -> bool {
        self.display.is_some() && self.room.current_negative().is_some()
    }

    /// The picture alone, the window full screen, or the panels back. A window already
    /// full screen stays so after.
    pub(super) fn toggle_picture_only(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.picture_only = !self.picture_only;
        if self.picture_only {
            self.made_fullscreen = !window.is_fullscreen();
            if self.made_fullscreen {
                window.toggle_fullscreen();
            }
        } else if std::mem::take(&mut self.made_fullscreen) && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        cx.notify();
    }

    /// Whether the picture is shown alone: the window's own bar goes too.
    pub fn picture_only(&self) -> bool {
        self.picture_only
    }

    /// The picture drawn now and the turn it was made with: as shot while B is held over
    /// a positive, the positive or the negative as shot otherwise.
    fn drawn_picture(&self) -> Option<(&Picture, u8, bool)> {
        let id = self.room.current?;
        if self.before
            && let (Some(shot), Some((of, turns, _))) = (&self.shot, self.shot_key)
            && of == id
        {
            return Some((shot, turns, true));
        }
        let (of, turns) = self.display_key?;
        (of == id).then_some(())?;
        self.display.as_ref().map(|p| (p, turns, false))
    }

    /// How the negative shown is shown: turned as its picture is, and cropped to its
    /// frame when asked.
    fn shown(&self) -> Option<Shown> {
        let negative = self.room.current_negative()?;
        let (_, turns, _) = self.drawn_picture()?;
        let part = if self.room.shows_crop() {
            self.room.frame_of(negative.id)?
        } else {
            [0, negative.w, 0, negative.h]
        };
        Some(Shown {
            w: negative.w,
            h: negative.h,
            turns,
            part,
        })
    }
}

/// Degrees, from a slider or typed, as an angle is kept: tenths, held within 45 degrees.
fn tenths(degrees: f64) -> i32 {
    (crate::negative::angle(degrees as f32) * 10.0).round() as i32
}

/// A number typed in a field, as the page's fields read it: nothing or no number is 0.
fn typed(text: &str) -> f64 {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// A field shows `text`, unless it is being typed in (and `all` is not asked).
fn set_field(field: &Entity<InputState>, text: &str, all: bool, window: &mut Window, cx: &mut App) {
    let focused = field.read(cx).focus_handle(cx).is_focused(window);
    if (all || !focused) && field.read(cx).value() != text {
        let text = text.to_string();
        field.update(cx, |field, cx| field.set_value(text, window, cx));
    }
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// A folder shown by its last two parts.
fn short_path(path: &str) -> String {
    let sep = if path.contains('\\') { '\\' } else { '/' };
    let parts: Vec<&str> = path.split(sep).filter(|p| !p.is_empty()).collect();
    if parts.len() > 2 {
        format!("…{sep}{}", parts[parts.len() - 2..].join(&sep.to_string()))
    } else {
        path.to_string()
    }
}

/// A RAW file's name without its extension, as its positive is named after it.
fn raw_stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("negative")
        .to_string()
}

/// What became of the positives sent to RollNote in one go. Each goes on the shoot's first
/// frame without a picture, so the first that fails stops the rest: the next one would
/// land on its frame, for good.
#[derive(Default)]
struct Batch {
    sent: usize,
    /// The one that failed, and how many were not sent for it, itself included.
    failed: Option<(String, usize)>,
    /// Those the shoot has no frame for.
    left_over: usize,
}

impl Batch {
    /// What came of `stem`, `waiting` being still to send with it: the frame it went on,
    /// None when no frame is free. Its line in the log, and whether the next one may go.
    fn answered(
        &mut self,
        stem: &str,
        waiting: usize,
        answer: Result<Option<u32>, SharedString>,
    ) -> (String, bool) {
        match answer {
            Ok(Some(frame)) => {
                self.sent += 1;
                (format!("{stem}: sent to RollNote, frame {frame}"), true)
            }
            // pictures put on the shoot's last free frames meanwhile, on the web
            Ok(None) => {
                self.left_over += waiting;
                let line = format!("{stem}: not sent to RollNote: no frame is left for it");
                (line, false)
            }
            Err(e) => {
                self.failed = Some((stem.to_string(), waiting));
                (format!("{stem}: not sent to RollNote: {e}"), false)
            }
        }
    }

    /// What is said when done: what went to the shoot `name`, and what didn't.
    fn summary(&self, name: &str) -> String {
        let mut line = format!("{} sent to {name}.", self.sent);
        match &self.failed {
            Some((stem, 1)) => line += &format!(" 1 not sent: {stem} failed. Send it again."),
            Some((stem, waiting)) => {
                line += &format!(
                    " {waiting} not sent: {stem} failed, and the ones after it would have taken \
                     its frame. Send them again, starting from {stem}."
                )
            }
            None => {}
        }
        if self.left_over > 0 {
            line += &format!(
                " {} not sent: {name} has no frame left for them. Add frames in RollNote to \
                 send them.",
                self.left_over
            );
        }
        line
    }
}

/// The first few of a list, and how many more there are.
fn first_few(items: &[String]) -> String {
    const SHOWN: usize = 3;
    let mut listed = items[..items.len().min(SHOWN)].join(", ");
    if items.len() > SHOWN {
        listed += &format!(" and {} more", items.len() - SHOWN);
    }
    listed
}

/// What Send to RollNote asks when negatives of the roll named `roll` (file stem, frame
/// it would go on) would land on a frame of another number. None when they all match.
fn mismatch_question(placed: &[(&str, u32)], roll: &str) -> Option<String> {
    let off: Vec<String> = placed
        .iter()
        .filter(|&&(stem, frame)| rollnote::frame_number(stem, roll) != Some(frame))
        .map(|&(stem, frame)| format!("{stem} on frame {frame}"))
        .collect();
    if off.is_empty() {
        return None;
    }
    Some(format!(
        "Pictures go on the shoot's frames without a picture, in order, so these would land \
         on a frame of another number: {}. Send anyway?",
        first_few(&off)
    ))
}

/// A picture turned as the negative is shown.
fn display_of(rgb: &Rgb, turns: u8) -> Picture {
    if turns.is_multiple_of(4) {
        Picture::from_rgb(rgb.w as u32, rgb.h as u32, &rgb.px)
    } else {
        let turned = turned(rgb, None, turns, 1.0);
        Picture::from_rgb(turned.w as u32, turned.h as u32, &turned.px)
    }
}

/// The part of a picture of `negative` its frame is, all of it without one.
fn frame_part(rgb: &Rgb, negative: &Added, frame: Option<Area>) -> Area {
    frame.map_or([0, rgb.w, 0, rgb.h], |f| {
        area_in_picture(f, rgb.w, negative.w)
    })
}

/// A negative's small picture: its frame alone, turned.
fn thumb_of(rgb: &Rgb, negative: &Added, frame: Option<Area>, turns: u8) -> Picture {
    let part = frame_part(rgb, negative, frame);
    let k = THUMB_SIDE / (part[1] - part[0]).max(part[3] - part[2]).max(1) as f32;
    let small = turned(rgb, Some(part), turns, k);
    Picture::from_rgb(small.w as u32, small.h as u32, &small.px)
}

impl Focusable for ConvertView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ConvertView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picture_only = self.picture_only;
        let shown = self.shown;
        let height = self.strip_height(cx);
        // the strip under the picture, its top edge dragged; gone with the picture alone
        let strip = (!picture_only && shown.strip).then(|| self.render_strip(height, cx));
        let middle = v_resizable("convert-middle")
            .with_state(&self.strip_sizes)
            .child(resizable_panel().child(v_flex_full().child(self.render_stage(window, cx))))
            .child(
                resizable_panel()
                    .size(px(height))
                    .size_range(px(panels::STRIP_MIN)..px(panels::STRIP_MAX))
                    .fixed()
                    .visible(strip.is_some())
                    .children(strip),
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
        // the panels each side, each hidden on its own, or both with Tab or the picture
        // alone
        let left = !picture_only && shown.left;
        let right = !picture_only && shown.right;
        let presets = left.then(|| self.render_presets(cx));
        let inspector = right.then(|| self.render_inspector(window, cx));
        // a handle along each edge hides its panel, and stays to bring it back; none
        // with the picture alone
        let edge = |which, on, what| {
            (!picture_only)
                .then(|| panels::edge(which, on, what, CONTEXT, cx, ConvertView::toggle_panel))
        };
        let (left_edge, right_edge, strip_edge) = (
            edge(panels::Which::Left, shown.left, "the presets"),
            edge(panels::Which::Right, shown.right, "the panel at the right"),
            edge(panels::Which::Strip, shown.strip, "the strip of negatives"),
        );
        let middle = v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().child(middle))
            .children(strip_edge);
        let range = px(panels::MIN)..px(panels::MAX);
        let panels = h_resizable("convert-panels")
            .with_state(&self.panel_widths)
            .child(
                resizable_panel()
                    .size(px(panels::size(LEFT, LEFT_WIDTH, panels::MIN, panels::MAX)))
                    .size_range(range.clone())
                    .fixed()
                    .visible(left)
                    .children(presets),
            )
            .child(resizable_panel().child(middle))
            .child(
                resizable_panel()
                    .size(px(panels::size(
                        RIGHT,
                        RIGHT_WIDTH,
                        panels::MIN,
                        panels::MAX,
                    )))
                    .size_range(range)
                    .fixed()
                    .visible(right)
                    .children(inspector),
            )
            .on_resize(|state, _, cx| {
                // a hidden panel takes no room: its width stays as it was
                let sizes = state.read(cx).sizes();
                for (at, key) in [(0, LEFT), (2, RIGHT)] {
                    if let Some(&width) = sizes.get(at).filter(|w| f32::from(**w) > 0.0) {
                        panels::keep(key, width);
                    }
                }
            });
        div()
            .id("convert")
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_row()
            .on_action(cx.listener(|this, _: &Previous, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &Next, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(|this, _: &SelectAll, window, cx| {
                if !this.room.negatives.is_empty() && !this.room.busy {
                    this.room.selected = this.room.negatives.iter().map(|n| n.id).collect();
                    this.changed(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleConverted, window, cx| {
                let on = !this.room.is_converted(this.room.current);
                this.show_converted(on, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ConvertSelected, window, cx| {
                if this.room.busy {
                    return;
                }
                if this.room.picked_ids().is_empty() {
                    this.say(
                        "Select the negatives to convert first: Ctrl + click them in the strip, or Ctrl + A for all",
                        Say::Info,
                        cx,
                    );
                    return;
                }
                this.convert_many(window, cx);
            }))
            .on_action(
                cx.listener(|this, _: &CropView, window, cx| this.toggle_crop_view(window, cx)),
            )
            .on_action(cx.listener(|this, _: &HoldShot, window, cx| {
                if !this.before {
                    this.hold_shot(true, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SaveShown, window, cx| this.save_shown(window, cx)))
            .on_action(cx.listener(|this, _: &PictureOnly, window, cx| {
                this.toggle_picture_only(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &PickGrey, window, cx| {
                    this.start_pick(Pick::Grey, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &PickBlack, window, cx| {
                this.start_pick(Pick::Black, window, cx)
            }))
            .on_action(cx.listener(|this, _: &PickWhite, window, cx| {
                this.start_pick(Pick::White, window, cx)
            }))
            .on_action(cx.listener(|this, _: &TurnLeft, window, cx| this.turn(-1, window, cx)))
            .on_action(cx.listener(|this, _: &TurnRight, window, cx| this.turn(1, window, cx)))
            .on_action(cx.listener(|this, _: &StraightenLeft, window, cx| {
                this.straighten(-1, window, cx)
            }))
            .on_action(cx.listener(|this, _: &StraightenRight, window, cx| {
                this.straighten(1, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                if this.picture_shown() {
                    this.zoom.zoom_in(this.place);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                if this.picture_shown() {
                    this.zoom.zoom_out(this.place);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| {
                if this.picture_shown() {
                    this.zoom = Zoom::FIT;
                    cx.notify();
                }
            }))
            .on_action(cx.listener(Self::on_escape))
            .on_action(
                cx.listener(|this, _: &MoveTool, window, cx| this.use_tool(Tool::Hand, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &DrawBase, window, cx| this.use_tool(Tool::Base, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &DrawFrame, window, cx| {
                    this.use_tool(Tool::Frame, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &DrawGreys, window, cx| {
                    this.use_tool(Tool::Greys, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &HoldSpace, window, cx| {
                // Space belongs to the control that has the keyboard, if it is one
                if !this.focus_handle.is_focused(window) {
                    cx.propagate();
                    return;
                }
                this.space_held = true;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SplitView, window, cx| this.toggle_split(window, cx)))
            .on_action(cx.listener(|this, _: &ShowClipping, window, cx| {
                this.toggle_clipping(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleGrid, _, cx| {
                this.set_grid(|g| g.shown = !g.shown, cx)
            }))
            .on_action(cx.listener(|this, _: &NextGrid, _, cx| this.next_grid(cx)))
            .on_action(cx.listener(|this, _: &TurnGrid, _, cx| {
                this.set_grid(grid::Grid::next_orientation, cx)
            }))
            .on_action(cx.listener(|this, PickGrid(kind): &PickGrid, _, cx| {
                this.set_grid(
                    |g| {
                        g.kind = *kind;
                        g.shown = true;
                    },
                    cx,
                )
            }))
            .on_action(cx.listener(|this, GridColour(colour): &GridColour, _, cx| {
                this.set_grid(|g| g.colour = *colour, cx)
            }))
            .on_action(cx.listener(|this, _: &GridClockwise, _, cx| {
                this.set_grid(|g| g.clockwise = !g.clockwise, cx)
            }))
            .on_action(cx.listener(|this, _: &GridMirrored, _, cx| {
                this.set_grid(|g| g.mirrored = !g.mirrored, cx)
            }))
            .on_action(cx.listener(|this, _: &GridFitFrame, _, cx| {
                this.set_grid(|g| g.fit_frame = !g.fit_frame, cx)
            }))
            .on_action(cx.listener(|this, _: &CopySettings, _, cx| this.copy_settings(cx)))
            .on_action(cx.listener(|this, _: &PasteSettings, window, cx| {
                this.paste_settings(window, cx)
            }))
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
            .on_key_up(cx.listener(Self::on_key_up))
            .child(
                h_flex()
                    .size_full()
                    .children(left_edge)
                    .child(div().flex_1().min_w_0().h_full().child(panels))
                    .children(right_edge),
            )
    }
}

fn v_flex_full() -> Div {
    div().flex().flex_col().flex_1().min_w_0().h_full()
}

/// The adjustments of the negative shown, for its panel.
fn adjusted_of(room: &Room) -> Adjusted {
    room.current.map(|id| room.adjusted(id)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{Batch, SharedString, mismatch_question, short_path, typed};

    /// roll_01 and so on sent with these answers, as `send_positives` does: what became of
    /// them, and how many were tried.
    fn sent(left_over: usize, answers: &[Result<Option<u32>, SharedString>]) -> (Batch, usize) {
        let mut batch = Batch {
            left_over,
            ..Batch::default()
        };
        for (i, answer) in answers.iter().enumerate() {
            let stem = format!("roll_{:02}", i + 1);
            let (line, go_on) = batch.answered(&stem, answers.len() - i, answer.clone());
            assert!(line.starts_with(&stem), "{line}");
            if !go_on {
                return (batch, i + 1);
            }
        }
        (batch, answers.len())
    }

    #[test]
    fn a_positive_that_fails_stops_the_ones_after_it() {
        let failed = || Err("Can't read this as a RAW file".into());
        let (batch, tried) = sent(2, &[Ok(Some(1)), failed(), Ok(Some(2)), Ok(Some(3))]);
        assert_eq!(tried, 2, "the third would land on the second's frame");
        assert_eq!(
            batch.summary("Paris"),
            "1 sent to Paris. 3 not sent: roll_02 failed, and the ones after it would have taken \
             its frame. Send them again, starting from roll_02. 2 not sent: Paris has no frame \
             left for them. Add frames in RollNote to send them."
        );
        let (batch, _) = sent(0, &[Ok(Some(1)), failed()]);
        assert_eq!(
            batch.summary("Paris"),
            "1 sent to Paris. 1 not sent: roll_02 failed. Send it again."
        );
    }

    #[test]
    fn send_to_rollnote_says_what_found_no_frame() {
        let (batch, _) = sent(0, &[Ok(Some(1)), Ok(Some(2))]);
        assert_eq!(batch.summary("Paris"), "2 sent to Paris.");
        // the last free frames taken meanwhile
        let (batch, tried) = sent(1, &[Ok(Some(1)), Ok(None), Ok(None)]);
        assert_eq!(tried, 2);
        assert_eq!(
            batch.summary("Paris"),
            "1 sent to Paris. 3 not sent: Paris has no frame left for them. Add frames in \
             RollNote to send them."
        );
    }

    #[test]
    fn send_to_rollnote_asks_when_numbers_do_not_match() {
        assert_eq!(
            mismatch_question(&[("roll_01", 1), ("roll_02", 2)], "roll"),
            None
        );
        let asked = mismatch_question(
            &[
                ("roll_01", 1),
                ("roll_07", 2),
                ("roll_14", 3),
                ("DSCF0012", 4),
                ("roll_20", 5),
            ],
            "roll",
        )
        .unwrap();
        assert!(
            asked
                .contains("roll_07 on frame 2, roll_14 on frame 3, DSCF0012 on frame 4 and 1 more"),
            "{asked}"
        );
    }

    #[test]
    fn a_folder_is_shown_by_its_last_two_parts() {
        assert_eq!(short_path("/home/me/Pictures/scans"), "…/Pictures/scans");
        assert_eq!(short_path("/scans"), "/scans");
        assert_eq!(short_path("C:\\Users\\me\\scans"), "…\\me\\scans");
    }

    #[test]
    fn a_typed_value_is_a_number_or_none() {
        assert_eq!(typed(" 12 "), 12.0);
        assert_eq!(typed("-4.6"), -4.6);
        assert_eq!(typed("abc"), 0.0);
        assert_eq!(typed(""), 0.0);
    }
}

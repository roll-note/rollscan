//! What Convert holds, without the window: the negatives, what is drawn on them (the film's
//! base, the frame, greys), what is set on each one, and what follows from it: the recipe
//! each is converted with, what the strip and the panel say, the selection, the copy of
//! one negative's settings to others, and a look pasted or a preset put on them.
use std::collections::{HashMap, HashSet};

use super::curves::{Channel, is_straight};
use super::geometry::{Area, SHAPES, fit_shape};
use crate::darkroom::{Added, Recipe};
use crate::negative::{Adjust, Curves};

/// What a click on the picture does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// Nothing is drawn: the picture is dragged once zoomed in.
    Hand,
    Base,
    Frame,
    Greys,
}

/// What the next click on the picture picks on a positive: a grey for the mid-tones, or
/// the black or the white point of each channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Grey,
    Black,
    White,
}

/// The film's base: drawn on the negative `from` (gone from the list: None), measured as
/// `rgb` once it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Base {
    pub area: Area,
    pub from: Option<u64>,
    pub rgb: Option<[f32; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayersHow {
    /// Typed in the fields.
    Typed,
    /// Measured on a negative, and kept for all.
    Kept,
    /// Solved from the greys picked.
    Greys,
}

/// The colour layers' contrasts, set for every negative.
#[derive(Clone, Debug, PartialEq)]
pub struct Layers {
    pub rgb: [f32; 3],
    pub how: LayersHow,
    /// The name of the negative they were measured or solved on.
    pub from: Option<String>,
}

/// What was grey in the scene, picked on the negative `from`.
#[derive(Clone, Debug, PartialEq)]
pub struct Greys {
    pub from: u64,
    pub areas: Vec<Area>,
}

/// An adjustment with a slider, from -100 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slider {
    Black,
    White,
    Exposure,
    Contrast,
    Brightness,
    Warmth,
    Tint,
    ShadowWarmth,
    ShadowTint,
    HighlightWarmth,
    HighlightTint,
    Saturation,
}

impl Slider {
    pub const ALL: [Slider; 12] = [
        Slider::Black,
        Slider::White,
        Slider::Exposure,
        Slider::Contrast,
        Slider::Brightness,
        Slider::Warmth,
        Slider::Tint,
        Slider::ShadowWarmth,
        Slider::ShadowTint,
        Slider::HighlightWarmth,
        Slider::HighlightTint,
        Slider::Saturation,
    ];
    pub const TONE: [Slider; 5] = [
        Slider::Black,
        Slider::White,
        Slider::Exposure,
        Slider::Contrast,
        Slider::Brightness,
    ];
    pub const COLOUR: [Slider; 7] = [
        Slider::Warmth,
        Slider::Tint,
        Slider::ShadowWarmth,
        Slider::ShadowTint,
        Slider::HighlightWarmth,
        Slider::HighlightTint,
        Slider::Saturation,
    ];

    fn index(self) -> usize {
        self as usize
    }

    /// Beside its slider.
    pub fn label(self) -> &'static str {
        match self {
            Slider::Black => "Black point",
            Slider::White => "White point",
            Slider::Exposure => "Exposure",
            Slider::Contrast => "Contrast",
            Slider::Brightness => "Brightness",
            Slider::Warmth | Slider::ShadowWarmth | Slider::HighlightWarmth => "Warmth",
            Slider::Tint | Slider::ShadowTint | Slider::HighlightTint => "Tint",
            Slider::Saturation => "Saturation",
        }
    }

    /// In a sentence: the label, and which tones it is about.
    pub fn name(self) -> &'static str {
        match self {
            Slider::ShadowWarmth => "Warmth of the shadows",
            Slider::ShadowTint => "Tint of the shadows",
            Slider::HighlightWarmth => "Warmth of the highlights",
            Slider::HighlightTint => "Tint of the highlights",
            other => other.label(),
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Slider::Black => "Above 0, a deeper black; below, a lighter one.",
            Slider::White => "Above 0, a brighter white; below, a duller one.",
            Slider::Exposure => {
                "Above 0, more light on the whole picture, its black included; below, less. 100 is two stops."
            }
            Slider::Contrast => {
                "Above 0, more contrast around mid-grey; below, less. Black, mid-grey and white stay where they are."
            }
            Slider::Brightness => {
                "Above 0, brighter mid-tones; below, darker. Black and white stay where they are."
            }
            Slider::Warmth => {
                "Above 0, warmer mid-tones; below, cooler. Black and white stay neutral."
            }
            Slider::Tint => "Above 0, more magenta in the mid-tones; below, more green.",
            Slider::ShadowWarmth => {
                "Above 0, warmer shadows; below, cooler. Each channel's black point moves its own way."
            }
            Slider::ShadowTint => "Above 0, more magenta in the shadows; below, more green.",
            Slider::HighlightWarmth => {
                "Above 0, warmer highlights; below, cooler. Each channel's white point moves its own way."
            }
            Slider::HighlightTint => "Above 0, more magenta in the highlights; below, more green.",
            Slider::Saturation => {
                "Above 0, more colour; -100 is none at all. Greyed out in black and white."
            }
        }
    }

    /// As kept between runs, in a preset.
    pub fn key(self) -> &'static str {
        match self {
            Slider::Black => "black",
            Slider::White => "white",
            Slider::Exposure => "exposure",
            Slider::Contrast => "contrast",
            Slider::Brightness => "brightness",
            Slider::Warmth => "warmth",
            Slider::Tint => "tint",
            Slider::ShadowWarmth => "shadow-warmth",
            Slider::ShadowTint => "shadow-tint",
            Slider::HighlightWarmth => "highlight-warmth",
            Slider::HighlightTint => "highlight-tint",
            Slider::Saturation => "saturation",
        }
    }
}

/// What is changed on a negative's positive: the sliders from -100 to 100, black and
/// white, the curves (empty: straight), and the black and white points picked on it, as
/// colours of the negative (none: measured).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Adjusted {
    values: [i32; 12],
    pub black_and_white: bool,
    pub curves: [Vec<[f32; 2]>; 4],
    pub black_point: Option<[f32; 3]>,
    pub white_point: Option<[f32; 3]>,
}

impl Adjusted {
    pub fn get(&self, slider: Slider) -> i32 {
        self.values[slider.index()]
    }

    /// Held between -100 and 100.
    pub fn set(&mut self, slider: Slider, value: i32) {
        self.values[slider.index()] = value.clamp(-100, 100);
    }

    pub fn curve(&self, channel: Channel) -> &[[f32; 2]] {
        &self.curves[channel.index()]
    }

    /// A straight curve is not kept.
    pub fn set_curve(&mut self, channel: Channel, points: Vec<[f32; 2]>) {
        self.curves[channel.index()] = if is_straight(&points) {
            Vec::new()
        } else {
            points
        };
    }

    pub fn is_empty(&self) -> bool {
        *self == Adjusted::default()
    }

    /// How many of `sliders` are changed.
    pub fn changed(&self, sliders: &[Slider]) -> usize {
        sliders.iter().filter(|&&s| self.get(s) != 0).count()
    }

    /// How many of the black and the white points are picked.
    pub fn points_picked(&self) -> usize {
        usize::from(self.black_point.is_some()) + usize::from(self.white_point.is_some())
    }

    /// How many curves are changed.
    pub fn curves_changed(&self) -> usize {
        self.curves.iter().filter(|c| !c.is_empty()).count()
    }

    /// The parts of `from` among `parts` that are tone, colour or curves put on this one:
    /// they replace these, "none" included. The rotation and the frame are not kept here.
    pub fn take_parts(&mut self, from: &Adjusted, parts: &[CopyPart]) {
        for &part in parts {
            match part {
                CopyPart::Tone => {
                    for s in Slider::TONE {
                        self.set(s, from.get(s));
                    }
                    // colours of the negative: the same black and white on the same film
                    self.black_point = from.black_point;
                    self.white_point = from.white_point;
                }
                CopyPart::Colour => {
                    self.black_and_white = from.black_and_white;
                    for s in Slider::COLOUR {
                        self.set(s, from.get(s));
                    }
                }
                CopyPart::Curves => self.curves = from.curves.clone(),
                CopyPart::Turn | CopyPart::Frame => {}
            }
        }
    }

    /// As the conversion counts them, from -1 to 1.
    pub fn to_adjust(&self) -> Adjust {
        let v = |s: Slider| self.get(s) as f32 / 100.0;
        Adjust {
            black: v(Slider::Black),
            white: v(Slider::White),
            shadow_warmth: v(Slider::ShadowWarmth),
            shadow_tint: v(Slider::ShadowTint),
            highlight_warmth: v(Slider::HighlightWarmth),
            highlight_tint: v(Slider::HighlightTint),
            warmth: v(Slider::Warmth),
            tint: v(Slider::Tint),
            saturation: v(Slider::Saturation),
            contrast: v(Slider::Contrast),
            brightness: v(Slider::Brightness),
            exposure: v(Slider::Exposure),
            black_and_white: self.black_and_white,
            curves: Curves {
                master: self.curve(Channel::Master).to_vec(),
                red: self.curve(Channel::Red).to_vec(),
                green: self.curve(Channel::Green).to_vec(),
                blue: self.curve(Channel::Blue).to_vec(),
            },
        }
    }
}

/// What a negative's small picture in the strip shows: as shot, turned and cropped to its
/// frame, or its positive as the recipe makes it.
#[derive(Clone, Debug, PartialEq)]
pub enum ThumbKey {
    Shot {
        angle: i32,
        turns: u8,
        frame: Option<Area>,
    },
    Positive(Box<Recipe>),
}

/// The parts of a negative's settings copied to others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CopyPart {
    Tone,
    Colour,
    Curves,
    Turn,
    Frame,
}

impl CopyPart {
    pub const ALL: [CopyPart; 5] = [
        CopyPart::Tone,
        CopyPart::Colour,
        CopyPart::Curves,
        CopyPart::Turn,
        CopyPart::Frame,
    ];
    /// Ticked the first time the dialog opens.
    pub const FIRST: [CopyPart; 4] = [
        CopyPart::Tone,
        CopyPart::Colour,
        CopyPart::Curves,
        CopyPart::Turn,
    ];

    /// What a paste and a preset set: what a negative looks like, not how it is turned or
    /// framed.
    pub const LOOK: [CopyPart; 3] = [CopyPart::Tone, CopyPart::Colour, CopyPart::Curves];

    /// Beside its box.
    pub fn label(self) -> &'static str {
        match self {
            CopyPart::Tone => "Tone",
            CopyPart::Colour => "Colour",
            CopyPart::Curves => "Curves",
            CopyPart::Turn => "Rotation",
            CopyPart::Frame => "Frame",
        }
    }

    /// In the sentence saying what was copied.
    pub fn name(self) -> &'static str {
        match self {
            CopyPart::Tone => "tone",
            CopyPart::Colour => "colour",
            CopyPart::Curves => "curves",
            CopyPart::Turn => "rotation",
            CopyPart::Frame => "frame",
        }
    }

    /// As kept between runs.
    pub fn key(self) -> &'static str {
        match self {
            CopyPart::Turn => "turn",
            other => other.name(),
        }
    }

    pub fn from_key(key: &str) -> Option<CopyPart> {
        CopyPart::ALL.into_iter().find(|p| p.key() == key)
    }
}

const TURNS: [&str; 4] = ["", "a quarter right", "half a turn", "a quarter left"];

/// "1 negative", "2 negatives".
pub fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// A list in a sentence: "a", "a and b", "a, b and c".
fn and_list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

pub struct Room {
    /// What the app holds, in the strip's order.
    pub negatives: Vec<Added>,
    /// Names of the files being read.
    pub loading: Vec<String>,
    /// The negative shown.
    pub current: Option<u64>,
    pub base: Option<Base>,
    /// The first frame drawn: for every negative without one of its own.
    pub frame: Option<Area>,
    /// The negatives' own frames, drawn or moved on them.
    pub frames: HashMap<u64, Area>,
    /// Set for every negative; None to measure them on each.
    pub layers: Option<Layers>,
    pub greys: Option<Greys>,
    /// What the next click on the picture picks, when not drawing.
    pub picking: Option<Pick>,
    pub tool: Tool,
    /// Shown as positives: the others as shot.
    pub converted: HashSet<u64>,
    /// Ticked in the strip: Convert, Copy and Save act on all of them.
    pub selected: HashSet<u64>,
    /// Only the frame is shown, when there is one.
    pub crop_view: bool,
    /// Quarter turns clockwise each negative is shown and saved with: 1 to 3.
    pub turns: HashMap<u64, u8>,
    /// Tenths of a degree each negative is turned clockwise to straighten it, before
    /// anything is drawn on it: -450 to 450, never 0.
    pub angles: HashMap<u64, i32>,
    pub adjust: HashMap<u64, Adjusted>,
    /// What each negative was last saved with.
    pub saved: HashMap<u64, Recipe>,
    /// Saving.
    pub busy: bool,
    /// The frame's shape: the long side over the short one, 0 when free.
    pub frame_shape: f32,
    /// Percent of the frame clipped to black, and to white.
    pub clip_shadows: f32,
    pub clip_highlights: f32,
    /// Saved files keep only the frame.
    pub crop: bool,
    /// The last negative clicked: where a Shift-click's run starts.
    select_from: Option<u64>,
}

impl Default for Room {
    fn default() -> Self {
        Room {
            negatives: Vec::new(),
            loading: Vec::new(),
            current: None,
            base: None,
            frame: None,
            frames: HashMap::new(),
            layers: None,
            greys: None,
            picking: None,
            tool: Tool::Hand,
            converted: HashSet::new(),
            selected: HashSet::new(),
            crop_view: false,
            turns: HashMap::new(),
            angles: HashMap::new(),
            adjust: HashMap::new(),
            saved: HashMap::new(),
            busy: false,
            frame_shape: 0.0,
            clip_shadows: 0.5,
            clip_highlights: 0.001,
            crop: true,
            select_from: None,
        }
    }
}

impl Room {
    pub fn negative(&self, id: u64) -> Option<&Added> {
        self.negatives.iter().find(|n| n.id == id)
    }

    pub fn current_negative(&self) -> Option<&Added> {
        self.current.and_then(|id| self.negative(id))
    }

    fn name_of(&self, id: Option<u64>) -> Option<&str> {
        id.and_then(|id| self.negative(id)).map(|n| n.name.as_str())
    }

    /// A negative's frame: its own, or the one shared by every negative.
    pub fn frame_of(&self, id: u64) -> Option<Area> {
        self.frames.get(&id).copied().or(self.frame)
    }

    pub fn turns_of(&self, id: u64) -> u8 {
        self.turns.get(&id).copied().unwrap_or(0)
    }

    /// In tenths of a degree, clockwise.
    pub fn angle_of(&self, id: u64) -> i32 {
        self.angles.get(&id).copied().unwrap_or(0)
    }

    /// A negative straightened by `tenths` of a degree clockwise, held between -45 and
    /// 45 degrees.
    pub fn set_angle(&mut self, id: u64, tenths: i32) {
        match tenths.clamp(-450, 450) {
            0 => self.angles.remove(&id),
            tenths => self.angles.insert(id, tenths),
        };
    }

    pub fn adjusted(&self, id: u64) -> Adjusted {
        self.adjust.get(&id).cloned().unwrap_or_default()
    }

    /// Kept with the negative, or forgotten when it changes nothing.
    pub fn set_adjusted(&mut self, id: u64, adjusted: Adjusted) {
        if adjusted.is_empty() {
            self.adjust.remove(&id);
        } else {
            self.adjust.insert(id, adjusted);
        }
    }

    pub fn is_converted(&self, id: Option<u64>) -> bool {
        id.is_some_and(|id| self.converted.contains(&id))
    }

    /// Only the frame of the negative shown is shown.
    pub fn shows_crop(&self) -> bool {
        self.crop_view && self.current.and_then(|id| self.frame_of(id)).is_some()
    }

    /// The Move tool, and nothing being picked.
    pub fn hand_tool(&self) -> bool {
        self.tool == Tool::Hand && self.picking.is_none()
    }

    /// How a negative is to be converted: the base is measured where it was drawn, and
    /// given as numbers to the other negatives.
    pub fn recipe_for(&self, id: u64) -> Recipe {
        let adjusted = self.adjust.get(&id);
        let mut recipe = Recipe {
            clip_shadows: Some(self.clip_shadows.clamp(0.0, 10.0)),
            clip_highlights: Some(self.clip_highlights.clamp(0.0, 1.0)),
            crop: self.crop,
            frame: self.frame_of(id),
            layers: self.layers.as_ref().map(|l| l.rgb),
            angle: self.angle_of(id) as f32 / 10.0,
            rotate: self.turns_of(id),
            black: adjusted.and_then(|a| a.black_point),
            white: adjusted.and_then(|a| a.white_point),
            adjust: adjusted.map(Adjusted::to_adjust).unwrap_or_default(),
            ..Recipe::default()
        };
        match &self.base {
            Some(base) if base.from == Some(id) => recipe.base_area = Some(base.area),
            Some(base) => recipe.base = base.rgb,
            None => {}
        }
        recipe
    }

    /// The negatives ticked in the strip, in its order.
    pub fn picked_ids(&self) -> Vec<u64> {
        self.negatives
            .iter()
            .filter(|n| self.selected.contains(&n.id))
            .map(|n| n.id)
            .collect()
    }

    /// Changed beyond the conversion: adjusted, turned, or given a frame of its own.
    pub fn adjusted_of(&self, id: u64) -> bool {
        self.adjust.contains_key(&id)
            || self.turns.contains_key(&id)
            || self.angles.contains_key(&id)
            || self.frames.contains_key(&id)
    }

    /// Saved, and nothing changed since.
    pub fn saved_of(&self, id: u64) -> bool {
        self.saved.get(&id) == Some(&self.recipe_for(id))
    }

    pub fn thumb_key(&self, id: u64) -> ThumbKey {
        if self.converted.contains(&id) {
            ThumbKey::Positive(Box::new(self.recipe_for(id)))
        } else {
            ThumbKey::Shot {
                angle: self.angle_of(id),
                turns: self.turns_of(id),
                frame: self.frame_of(id),
            }
        }
    }

    /// What the tooltip of a negative in the strip says.
    pub fn tile_tip(&self, n: &Added) -> String {
        let mut marks = Vec::new();
        if self.converted.contains(&n.id) {
            marks.push("converted");
        }
        if self.adjusted_of(n.id) {
            marks.push("adjusted");
        }
        if self.saved_of(n.id) {
            marks.push("saved");
        }
        let done = if marks.is_empty() {
            "As shot.".to_string()
        } else {
            let done = marks.join(", ");
            format!("{}{}.", done[..1].to_uppercase(), &done[1..])
        };
        format!(
            "{}, {} × {}. {done} Ctrl-click selects it, Shift-click the ones between.",
            n.name, n.w, n.h
        )
    }

    /// As in a file manager: a click shows the negative (the answer), Ctrl-click (Cmd on a
    /// Mac) adds it to the selection or takes it out, Shift-click selects all from the last
    /// one clicked to it (Ctrl-Shift adds them). The negative shown stays the one the
    /// settings are copied from.
    pub fn click(&mut self, id: u64, add: bool, shift: bool) -> Option<u64> {
        if !add && !shift {
            self.select_from = Some(id);
            return Some(id);
        }
        if self.busy {
            return None;
        }
        // nothing selected yet: the negative shown is where the selection starts
        if self.selected.is_empty()
            && let Some(current) = self.current
            && current != id
        {
            self.selected.insert(current);
        }
        let ids: Vec<u64> = self.negatives.iter().map(|n| n.id).collect();
        if shift {
            let index = |of: u64| ids.iter().position(|&i| i == of);
            let to = index(id)?;
            let from = index(self.select_from.or(self.current).unwrap_or(id)).unwrap_or(to);
            if !add {
                self.selected.clear();
            }
            self.selected
                .extend(ids[from.min(to)..=from.max(to)].iter().copied());
        } else {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
            self.select_from = Some(id);
        }
        None
    }

    /// The negative before or after the one shown, in the strip's order.
    pub fn step(&self, by: i64) -> Option<u64> {
        if self.negatives.is_empty() {
            return None;
        }
        let at = self
            .current
            .and_then(|id| self.negatives.iter().position(|n| n.id == id))
            .map_or(-1, |i| i as i64);
        let last = self.negatives.len() as i64 - 1;
        let next = self.negatives[(at + by).clamp(0, last) as usize].id;
        (Some(next) != self.current).then_some(next)
    }

    /// A negative taken out of the strip: what was measured on it still holds for the
    /// others. The negative to show instead, when it was the one shown. The last one taken
    /// out takes the roll's settings with it (base, frames, greys, layers, clipping, frame
    /// shape, crop): the next film starts afresh, as when the app opens.
    pub fn remove(&mut self, id: u64) -> Option<Option<u64>> {
        self.negatives.retain(|n| n.id != id);
        if self.negatives.is_empty() {
            let shown = self.current.is_some();
            *self = Room {
                loading: std::mem::take(&mut self.loading),
                busy: self.busy,
                ..Room::default()
            };
            return shown.then_some(None);
        }
        if let Some(base) = &mut self.base
            && base.from == Some(id)
        {
            if base.rgb.is_some() {
                base.from = None;
            } else {
                self.base = None;
            }
        }
        self.converted.remove(&id);
        self.selected.remove(&id);
        self.adjust.remove(&id);
        self.turns.remove(&id);
        self.angles.remove(&id);
        self.frames.remove(&id);
        self.saved.remove(&id);
        (self.current == Some(id)).then(|| self.negatives.first().map(|n| n.id))
    }

    /// The negative shown turned a quarter, left (-1) or right (1).
    pub fn turn(&mut self, id: u64, by: i8) {
        let turns = ((self.turns_of(id) as i8 + by).rem_euclid(4)) as u8;
        if turns == 0 {
            self.turns.remove(&id);
        } else {
            self.turns.insert(id, turns);
        }
    }

    /// A frame's shape picked: the frames already drawn take it, kept inside them and
    /// centred on them.
    pub fn set_frame_shape(&mut self, ratio: f32) {
        self.frame_shape = ratio;
        if ratio <= 0.0 {
            return;
        }
        let any = self
            .current_negative()
            .or(self.negatives.first())
            .map(|n| (n.w, n.h));
        if let (Some(frame), Some(size)) = (self.frame, any) {
            self.frame = Some(fit_shape(frame, ratio, size));
        }
        let sizes: HashMap<u64, (usize, usize)> =
            self.negatives.iter().map(|n| (n.id, (n.w, n.h))).collect();
        for (id, area) in self.frames.iter_mut() {
            if let Some(&size) = sizes.get(id) {
                *area = fit_shape(*area, ratio, size);
            }
        }
    }

    /// The rectangle of the kind being drawn, when it shows on the negative shown and can
    /// be moved.
    pub fn drawn_area(&self, tool: Tool) -> Option<Area> {
        let id = self.current_negative()?.id;
        match tool {
            Tool::Frame => self.frame_of(id),
            Tool::Base => self
                .base
                .as_ref()
                .filter(|b| b.from == Some(id))
                .map(|b| b.area),
            _ => None,
        }
    }

    /// A rectangle drawn or moved on the negative shown, the first frame serving every
    /// negative and any after it this one alone.
    pub fn drawn(&mut self, tool: Tool, area: Area) {
        let Some(id) = self.current else {
            return;
        };
        match tool {
            Tool::Base => {
                self.base = Some(Base {
                    area,
                    from: Some(id),
                    rgb: None,
                })
            }
            Tool::Frame if self.frame.is_none() => self.frame = Some(area),
            Tool::Frame => {
                self.frames.insert(id, area);
            }
            Tool::Greys => {
                let mut areas = match &self.greys {
                    Some(greys) if greys.from == id => greys.areas.clone(),
                    _ => Vec::new(),
                };
                areas.push(area);
                self.greys = Some(Greys { from: id, areas });
            }
            Tool::Hand => {}
        }
    }

    /// The base drawn at `area` on the negative `id` was measured. Not kept when it was
    /// drawn elsewhere since; an answer that isn't the `latest` only serves until that one
    /// comes. Whether the base changed.
    pub fn base_measured(&mut self, id: u64, area: Area, rgb: [f32; 3], latest: bool) -> bool {
        let Some(base) = self
            .base
            .as_mut()
            .filter(|b| b.from == Some(id) && b.area == area && (latest || b.rgb.is_none()))
        else {
            return false;
        };
        base.rgb.replace(rgb) != Some(rgb)
    }

    /// The grey picked last taken back: the app refused it.
    pub fn grey_refused(&mut self) {
        if let Some(greys) = &mut self.greys {
            greys.areas.pop();
            if greys.areas.is_empty() {
                self.greys = None;
            }
        }
    }

    /// This negative's own frame forgotten, and the shared one serves it again; with none
    /// of its own, the shared one is forgotten.
    pub fn clear_frame(&mut self) {
        if let Some(id) = self.current
            && self.frames.remove(&id).is_some()
        {
            return;
        }
        self.frame = None;
    }

    /// This negative's frame becomes the one shared by every negative without its own.
    pub fn share_frame(&mut self) {
        if let Some(own) = self.current.and_then(|id| self.frames.remove(&id)) {
            self.frame = Some(own);
        }
    }

    pub fn clear_greys(&mut self) {
        self.greys = None;
        if self
            .layers
            .as_ref()
            .is_some_and(|l| l.how == LayersHow::Greys)
        {
            self.layers = None;
        }
    }

    /// The layers typed: both fields empty measures them on each negative again; one left
    /// empty keeps what was measured for it (`measured`, or 1).
    pub fn layers_typed(&mut self, red: &str, blue: &str, measured: Option<[f32; 3]>) {
        let (red, blue) = (red.trim(), blue.trim());
        if red.is_empty() && blue.is_empty() {
            self.layers = None;
            return;
        }
        let measured = measured.unwrap_or([1.0; 3]);
        let value = |text: &str, c: usize| {
            text.parse::<f32>()
                .ok()
                .filter(|v| *v != 0.0 && v.is_finite())
                .unwrap_or(measured[c])
                .clamp(0.5, 2.0)
        };
        self.layers = Some(Layers {
            rgb: [value(red, 0), 1.0, value(blue, 2)],
            how: LayersHow::Typed,
            from: None,
        });
    }

    /// What is drawn, as the All negatives tab says it.
    pub fn state_base(&self) -> String {
        match &self.base {
            None => "auto: the clearest film".into(),
            Some(base) if base.rgb.is_none() => "measuring…".into(),
            Some(base) => match self.name_of(base.from) {
                Some(name) => format!("drawn on {name}"),
                None => "measured".into(),
            },
        }
    }

    pub fn state_frame(&self) -> String {
        let Some(id) = self.current.filter(|&id| self.frame_of(id).is_some()) else {
            return "none: the whole picture".into();
        };
        let whose = if self.frames.contains_key(&id) {
            "this negative's own"
        } else {
            "shared"
        };
        let shape = SHAPES
            .iter()
            .find(|(ratio, _)| *ratio > 0.0 && *ratio == self.frame_shape)
            .map(|(_, name)| format!(", {}", name.split(',').next().unwrap_or(name)))
            .unwrap_or_default();
        format!("{whose}{shape}")
    }

    pub fn state_greys(&self) -> String {
        match &self.greys {
            None => "none".into(),
            Some(greys) => format!(
                "{} picked{}",
                greys.areas.len(),
                self.name_of(Some(greys.from))
                    .map(|n| format!(" on {n}"))
                    .unwrap_or_default()
            ),
        }
    }

    /// What the colour layers are, under their fields; `measured`: this negative's, when
    /// they were measured on it.
    pub fn layers_text(&self, measured: bool) -> String {
        let Some(layers) = &self.layers else {
            return format!(
                "Auto: measured on each negative{}.",
                if measured {
                    ", this one's shown in grey"
                } else {
                    ""
                }
            );
        };
        let kept_from = layers
            .from
            .as_ref()
            .map(|n| format!(" on {n}"))
            .unwrap_or_default();
        match layers.how {
            LayersHow::Typed => "Typed: used for every negative.".into(),
            LayersHow::Kept => format!("Measured{kept_from}: used for every negative."),
            LayersHow::Greys => {
                format!("Solved from the greys{kept_from}: used for every negative.")
            }
        }
    }

    /// What a part of the settings is on the negative `id`, in words; empty when nothing
    /// is set.
    pub fn copy_value(&self, part: CopyPart, id: u64) -> String {
        let mine = self.adjusted(id);
        let sliders = |sliders: &[Slider]| {
            sliders
                .iter()
                .filter(|&&s| mine.get(s) != 0)
                .map(|&s| {
                    let v = mine.get(s);
                    format!("{} {}{v}", s.name(), if v > 0 { "+" } else { "" })
                })
                .collect::<Vec<_>>()
        };
        match part {
            CopyPart::Tone => {
                let mut said = sliders(&Slider::TONE);
                if mine.black_point.is_some() {
                    said.push("black point picked".into());
                }
                if mine.white_point.is_some() {
                    said.push("white point picked".into());
                }
                said.join(", ")
            }
            CopyPart::Colour => {
                let mut said = Vec::new();
                if mine.black_and_white {
                    said.push("black and white".to_string());
                }
                said.extend(sliders(&Slider::COLOUR));
                said.join(", ")
            }
            CopyPart::Curves => Channel::ALL
                .into_iter()
                .filter(|&c| !mine.curve(c).is_empty())
                .map(Channel::name)
                .collect::<Vec<_>>()
                .join(", "),
            CopyPart::Turn => {
                let angle = match self.angle_of(id) {
                    0 => String::new(),
                    a => format!("straightened {}°", a as f32 / 10.0),
                };
                let turn = TURNS[self.turns_of(id) as usize % 4];
                [turn, angle.as_str()]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ")
            }
            CopyPart::Frame => {
                if self.frames.contains_key(&id) {
                    "its own".into()
                } else if self.frame.is_some() {
                    "the shared one".into()
                } else {
                    String::new()
                }
            }
        }
    }

    /// The negatives the settings of the one shown go to: the ones selected, or every
    /// other one.
    pub fn copy_targets(&self, to_selected: bool) -> Vec<u64> {
        let ids = if to_selected {
            self.picked_ids()
        } else {
            self.negatives.iter().map(|n| n.id).collect()
        };
        ids.into_iter()
            .filter(|&id| Some(id) != self.current)
            .collect()
    }

    /// The parts ticked of the negative `from` copied to `to`: they replace theirs, "none"
    /// included. What it says once done.
    pub fn copy(&mut self, from: u64, parts: &[CopyPart], to: &[u64]) -> String {
        let mine = self.adjusted(from);
        for &id in to {
            let mut theirs = self.adjusted(id);
            theirs.take_parts(&mine, parts);
            for &part in parts {
                match part {
                    CopyPart::Tone | CopyPart::Colour | CopyPart::Curves => {}
                    CopyPart::Turn => {
                        match self.turns_of(from) {
                            0 => self.turns.remove(&id),
                            turns => self.turns.insert(id, turns),
                        };
                        self.set_angle(id, self.angle_of(from));
                    }
                    CopyPart::Frame => {
                        let own = self.frames.get(&from).copied();
                        match (own, self.negative(id).map(|n| (n.w, n.h))) {
                            (Some(own), Some((w, h))) => {
                                let area =
                                    [own[0].min(w), own[1].min(w), own[2].min(h), own[3].min(h)];
                                self.frames.insert(id, area);
                            }
                            _ => {
                                self.frames.remove(&id);
                            }
                        }
                    }
                }
            }
            self.set_adjusted(id, theirs);
        }
        let names: Vec<&str> = parts.iter().map(|p| p.name()).collect();
        format!(
            "The {} of {} copied to {}.",
            and_list(&names),
            self.name_of(Some(from)).unwrap_or("this negative"),
            plural(to.len(), "negative")
        )
    }

    /// What the buttons under the panel, a paste and a preset act on: the negatives
    /// selected, or the one shown.
    pub fn chosen(&self) -> Vec<u64> {
        let picked = self.picked_ids();
        if picked.is_empty() {
            self.current.into_iter().collect()
        } else {
            picked
        }
    }

    /// The tone, colour and curves copied put on `to`: they replace theirs, "none"
    /// included, as Copy settings does.
    pub fn paste(&mut self, copied: &Adjusted, to: &[u64]) {
        for &id in to {
            let mut theirs = self.adjusted(id);
            theirs.take_parts(copied, &CopyPart::LOOK);
            self.set_adjusted(id, theirs);
        }
    }

    /// A preset's look put on `to`: its tone, colour and curves replace theirs, but the
    /// black and white points picked on each stay, being colours of that film.
    pub fn put_look(&mut self, look: &Adjusted, to: &[u64]) {
        for &id in to {
            let mut theirs = self.adjusted(id);
            let points = (theirs.black_point, theirs.white_point);
            theirs.take_parts(look, &CopyPart::LOOK);
            (theirs.black_point, theirs.white_point) = points;
            self.set_adjusted(id, theirs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(n: u64) -> Room {
        Room {
            negatives: (1..=n)
                .map(|id| Added {
                    id,
                    name: format!("DSCF{id:04}.RAF"),
                    w: 6000,
                    h: 4000,
                })
                .collect(),
            current: Some(1),
            ..Room::default()
        }
    }

    #[test]
    fn the_base_is_measured_where_it_was_drawn_and_given_as_numbers_to_the_others() {
        let mut room = room(2);
        room.drawn(Tool::Base, [10, 100, 10, 100]);
        assert_eq!(room.recipe_for(1).base_area, Some([10, 100, 10, 100]));
        assert_eq!(room.recipe_for(2).base, None, "not measured yet");
        room.base.as_mut().unwrap().rgb = Some([0.6, 0.3, 0.15]);
        assert_eq!(room.recipe_for(2).base, Some([0.6, 0.3, 0.15]));
        assert_eq!(room.recipe_for(2).base_area, None);
        // removed, its measure still serves
        room.remove(1);
        assert_eq!(room.recipe_for(2).base, Some([0.6, 0.3, 0.15]));
    }

    #[test]
    fn a_base_measured_late_is_kept_unless_drawn_again() {
        let (old, new) = ([10, 100, 10, 100], [200, 300, 10, 100]);
        let mut room = room(2);
        room.drawn(Tool::Base, old);
        room.drawn(Tool::Base, new);
        room.current = Some(2);
        assert!(!room.base_measured(1, old, [0.1; 3], true), "drawn again");
        assert!(!room.base_measured(2, new, [0.1; 3], true), "not on it");
        assert!(room.base_measured(1, new, [0.6, 0.3, 0.15], false));
        assert_eq!(room.recipe_for(2).base, Some([0.6, 0.3, 0.15]));
        // an older answer that comes last changes nothing; the latest does
        assert!(!room.base_measured(1, new, [0.1; 3], false));
        assert!(room.base_measured(1, new, [0.5; 3], true));
        assert!(!room.base_measured(1, new, [0.5; 3], true), "the same");
    }

    #[test]
    fn the_first_frame_serves_every_negative_and_later_ones_their_own() {
        let mut room = room(3);
        room.drawn(Tool::Frame, [100, 5900, 100, 3900]);
        room.current = Some(2);
        room.drawn(Tool::Frame, [200, 5800, 200, 3800]);
        assert_eq!(room.frame_of(1), Some([100, 5900, 100, 3900]));
        assert_eq!(room.frame_of(2), Some([200, 5800, 200, 3800]));
        assert!(room.adjusted_of(2) && !room.adjusted_of(3));
        room.share_frame();
        assert_eq!(room.frame_of(3), Some([200, 5800, 200, 3800]));
        room.set_frame_shape(1.5);
        assert_eq!(room.frame_of(3), Some([300, 5700, 200, 3800]));
        room.clear_frame();
        assert_eq!(room.frame_of(1), None);
    }

    #[test]
    fn the_last_negative_taken_out_takes_the_roll_s_settings_with_it() {
        let mut room = room(2);
        room.drawn(Tool::Base, [10, 100, 10, 100]);
        room.base.as_mut().unwrap().rgb = Some([0.6, 0.3, 0.15]);
        room.drawn(Tool::Frame, [100, 5900, 100, 3900]);
        room.drawn(Tool::Greys, [1, 2, 3, 4]);
        room.layers_typed("1.2", "0.8", None);
        room.set_frame_shape(1.0);
        room.clip_shadows = 2.0;
        room.crop = false;
        room.tool = Tool::Frame;
        room.loading.push("DSCF0003.RAF".into());
        // one left: the roll's settings still serve it
        assert_eq!(room.remove(1), Some(Some(2)));
        assert!(room.base.is_some() && room.frame.is_some() && room.layers.is_some());
        room.current = Some(2);
        // none left: the next film starts afresh, the files being read still come in
        assert_eq!(room.remove(2), Some(None));
        assert_eq!(
            (room.base.clone(), room.frame, room.greys.clone()),
            (None, None, None)
        );
        assert!(room.layers.is_none() && room.current.is_none());
        assert_eq!(
            (room.frame_shape, room.clip_shadows, room.crop),
            (0.0, 0.5, true)
        );
        assert_eq!(room.tool, Tool::Hand);
        assert_eq!(room.loading, ["DSCF0003.RAF"]);
    }

    #[test]
    fn a_recipe_carries_the_sliders_from_minus_one_to_one_and_the_turn() {
        let mut room = room(1);
        let mut adjusted = Adjusted::default();
        adjusted.set(Slider::Warmth, 50);
        adjusted.set(Slider::Black, 300);
        adjusted.set_curve(Channel::Red, vec![[0.0, 0.0], [0.5, 0.6], [1.0, 1.0]]);
        adjusted.set_curve(
            Channel::Master,
            crate::app::convert::curves::STRAIGHT.to_vec(),
        );
        room.set_adjusted(1, adjusted);
        room.turn(1, -1);
        room.clip_shadows = 50.0;
        let recipe = room.recipe_for(1);
        assert_eq!(recipe.adjust.warmth, 0.5);
        assert_eq!(recipe.adjust.black, 1.0);
        assert_eq!(recipe.adjust.curves.red.len(), 3);
        assert!(recipe.adjust.curves.master.is_empty());
        assert_eq!(recipe.rotate, 3);
        assert_eq!(recipe.clip_shadows, Some(10.0));
        room.set_adjusted(1, Adjusted::default());
        assert!(room.adjust.is_empty());
        // saved, then changed: no longer saved
        room.saved.insert(1, room.recipe_for(1));
        assert!(room.saved_of(1));
        room.turn(1, 1);
        assert!(!room.saved_of(1));
        assert_eq!(
            room.thumb_key(1),
            ThumbKey::Shot {
                angle: 0,
                turns: 0,
                frame: None
            }
        );
    }

    #[test]
    fn negatives_are_selected_as_in_a_file_manager() {
        let mut room = room(5);
        assert_eq!(room.click(3, false, false), Some(3));
        room.current = Some(3);
        // Ctrl-click: the negative shown starts the selection
        assert_eq!(room.click(4, true, false), None);
        assert_eq!(room.picked_ids(), [3, 4]);
        room.click(4, true, false);
        assert_eq!(room.picked_ids(), [3]);
        // Shift-click: from the last one clicked
        room.click(1, false, true);
        assert_eq!(room.picked_ids(), [1, 2, 3, 4]);
        // Ctrl-Shift adds the run
        room.selected.clear();
        room.selected.insert(5);
        room.click(2, true, true);
        assert_eq!(room.picked_ids(), [2, 3, 4, 5]);
        room.busy = true;
        room.click(1, true, false);
        assert_eq!(room.picked_ids(), [2, 3, 4, 5]);
        // the arrows step through the strip, and stop at its ends
        assert_eq!(room.step(1), Some(4));
        room.current = Some(5);
        assert_eq!(room.step(1), None);
        room.current = None;
        assert_eq!(room.step(1), Some(1));
    }

    #[test]
    fn the_parts_ticked_replace_theirs_none_included_and_the_others_stay() {
        let mut room = room(3);
        let mut mine = Adjusted::default();
        mine.set(Slider::Exposure, 20);
        mine.set(Slider::ShadowTint, -5);
        mine.black_and_white = true;
        room.set_adjusted(1, mine);
        room.turn(1, 1);
        let mut theirs = Adjusted::default();
        theirs.set(Slider::Contrast, 40);
        theirs.set(Slider::Warmth, 10);
        room.set_adjusted(2, theirs);
        room.frames.insert(2, [1, 2, 3, 4]);

        assert_eq!(room.copy_value(CopyPart::Tone, 1), "Exposure +20");
        assert_eq!(
            room.copy_value(CopyPart::Colour, 1),
            "black and white, Tint of the shadows -5"
        );
        assert_eq!(room.copy_value(CopyPart::Turn, 1), "a quarter right");
        assert_eq!(room.copy_value(CopyPart::Frame, 1), "");
        assert_eq!(room.copy_value(CopyPart::Frame, 2), "its own");
        assert_eq!(room.copy_targets(false), [2, 3]);

        let said = room.copy(1, &[CopyPart::Tone, CopyPart::Turn, CopyPart::Frame], &[2]);
        assert_eq!(
            said,
            "The tone, rotation and frame of DSCF0001.RAF copied to 1 negative."
        );
        let theirs = room.adjusted(2);
        assert_eq!(theirs.get(Slider::Exposure), 20);
        assert_eq!(theirs.get(Slider::Contrast), 0, "replaced by none");
        assert_eq!(theirs.get(Slider::Warmth), 10, "colour not ticked");
        assert!(!theirs.black_and_white);
        assert_eq!(room.turns_of(2), 1);
        assert_eq!(room.frame_of(2), None, "the negative copied from had none");
        assert!(room.copy_targets(true).is_empty());
    }

    #[test]
    fn the_angle_goes_into_the_recipe_and_is_copied_with_the_rotation_alone() {
        let mut room = room(3);
        room.set_angle(1, -15);
        assert!(room.adjusted_of(1), "straightened is changed");
        assert_eq!(room.recipe_for(1).angle, -1.5);
        room.set_angle(2, 600);
        assert_eq!(room.recipe_for(2).angle, 45.0, "held within 45 degrees");
        room.turn(1, 1);
        assert_eq!(
            room.copy_value(CopyPart::Turn, 1),
            "a quarter right, straightened -1.5°"
        );
        // what is copied with the rotation replaces theirs, none included
        room.copy(3, &[CopyPart::Turn], &[2]);
        assert_eq!(room.angle_of(2), 0);
        assert!(!room.angles.contains_key(&2));
        room.copy(1, &[CopyPart::Tone], &[2]);
        assert_eq!(room.angle_of(2), 0, "not with the tone");
        room.copy(1, &[CopyPart::Turn], &[2]);
        assert_eq!((room.angle_of(2), room.turns_of(2)), (-15, 1));
        // a look pasted does not straighten
        room.paste(&room.adjusted(1), &[3]);
        assert_eq!(room.angle_of(3), 0);
    }

    #[test]
    fn points_picked_go_into_the_recipe_and_are_copied_with_the_tone() {
        let mut room = room(2);
        let mine = Adjusted {
            black_point: Some([0.5, 0.3, 0.2]),
            ..Adjusted::default()
        };
        room.set_adjusted(1, mine);
        assert!(room.adjusted_of(1), "a point picked is an adjustment");
        assert_eq!(room.adjusted(1).points_picked(), 1);
        let recipe = room.recipe_for(1);
        assert_eq!((recipe.black, recipe.white), (Some([0.5, 0.3, 0.2]), None));
        assert_eq!(room.copy_value(CopyPart::Tone, 1), "black point picked");
        room.copy(1, &[CopyPart::Tone], &[2]);
        assert_eq!(room.recipe_for(2).black, Some([0.5, 0.3, 0.2]));
        // colour alone copied: the points stay theirs
        room.set_adjusted(2, Adjusted::default());
        room.copy(1, &[CopyPart::Colour], &[2]);
        assert_eq!(room.recipe_for(2).black, None);
    }

    #[test]
    fn greys_picked_are_taken_back_one_by_one_when_refused() {
        let mut room = room(2);
        room.drawn(Tool::Greys, [1, 2, 3, 4]);
        room.drawn(Tool::Greys, [5, 6, 7, 8]);
        assert_eq!(room.greys.as_ref().map(|g| g.areas.len()), Some(2));
        room.grey_refused();
        assert_eq!(room.greys.as_ref().map(|g| g.areas.len()), Some(1));
        room.grey_refused();
        assert!(room.greys.is_none());
    }

    #[test]
    fn layers_typed_are_set_for_all_and_held_in_their_range() {
        let mut room = room(1);
        room.layers_typed("3", "", Some([0.8, 1.0, 1.2]));
        assert_eq!(room.layers.as_ref().unwrap().rgb, [2.0, 1.0, 1.2]);
        room.layers_typed(" ", "", None);
        assert!(room.layers.is_none());
    }

    #[test]
    fn a_paste_puts_the_look_on_the_negatives_selected_or_the_one_shown() {
        let mut room = room(3);
        assert_eq!(room.chosen(), [1]);
        room.selected.extend([3, 2]);
        assert_eq!(room.chosen(), [2, 3], "in the strip's order");
        let mut copied = Adjusted::default();
        copied.set(Slider::Contrast, 30);
        copied.black_point = Some([0.5, 0.3, 0.2]);
        copied.set_curve(Channel::Red, vec![[0.0, 0.0], [0.5, 0.6], [1.0, 1.0]]);
        let mut theirs = Adjusted::default();
        theirs.set(Slider::Warmth, 40);
        room.set_adjusted(2, theirs);
        room.turn(2, 1);
        room.paste(&copied, &room.chosen());
        let pasted = room.adjusted(2);
        assert_eq!(pasted.get(Slider::Contrast), 30);
        assert_eq!(pasted.get(Slider::Warmth), 0, "replaced by none");
        assert_eq!(pasted.black_point, Some([0.5, 0.3, 0.2]));
        assert_eq!(pasted.curve(Channel::Red).len(), 3);
        assert_eq!(room.turns_of(2), 1, "the rotation is not pasted");
        assert_eq!(room.adjusted(3), pasted);
        assert!(room.adjusted(1).is_empty());
    }

    #[test]
    fn a_look_keeps_the_points_picked_on_each_negative() {
        let mut room = room(1);
        let mine = Adjusted {
            white_point: Some([0.9, 0.8, 0.7]),
            ..Adjusted::default()
        };
        room.set_adjusted(1, mine);
        let mut look = Adjusted::default();
        look.set(Slider::Saturation, -100);
        look.black_and_white = true;
        room.put_look(&look, &[1]);
        let now = room.adjusted(1);
        assert_eq!(now.white_point, Some([0.9, 0.8, 0.7]));
        assert_eq!(now.get(Slider::Saturation), -100);
        assert!(now.black_and_white);
        // a look of nothing leaves the points alone, and nothing else
        room.put_look(&Adjusted::default(), &[1]);
        assert_eq!(room.adjusted(1).points_picked(), 1);
        assert_eq!(room.adjusted(1).changed(&Slider::ALL), 0);
    }
}

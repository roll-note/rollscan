//! Looks kept by name and put on negatives with a click, in the panel at the left of the
//! picture: a few that come with the app, and the ones saved from a negative, kept between
//! runs. A preset sets what a paste does: the tone, the colour and the curves.
use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Map, Value, json};

use super::curves::Channel;
use super::room::{Adjusted, Slider, plural};
use super::{ConvertView, Say};
use crate::app::prefs;
use crate::app::tips::Tip as _;

/// A look and its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub look: Adjusted,
}

fn look(sliders: &[(Slider, i32)], black_and_white: bool) -> Adjusted {
    let mut look = Adjusted::default();
    look.black_and_white = black_and_white;
    for &(slider, value) in sliders {
        look.set(slider, value);
    }
    look
}

/// The presets that come with the app.
pub fn built_in() -> Vec<Preset> {
    use Slider::*;
    [
        ("Neutral", look(&[], false)),
        (
            "Punchy",
            look(&[(Contrast, 35), (Black, 10), (Saturation, 15)], false),
        ),
        ("Soft", look(&[(Contrast, -30), (Brightness, 10)], false)),
        ("Warm", look(&[(Warmth, 25), (HighlightWarmth, 10)], false)),
        (
            "Cool",
            look(&[(Warmth, -25), (HighlightWarmth, -10)], false),
        ),
        ("Black and white", look(&[], true)),
        (
            "High-contrast black and white",
            look(&[(Contrast, 45), (Black, 15), (White, 10)], true),
        ),
    ]
    .into_iter()
    .map(|(name, look)| Preset {
        name: name.into(),
        look,
    })
    .collect()
}

/// A look without what belongs to one film: the black and white points picked.
pub fn look_of(adjusted: &Adjusted) -> Adjusted {
    let mut look = adjusted.clone();
    look.black_point = None;
    look.white_point = None;
    look
}

fn channel_key(channel: Channel) -> String {
    channel.name().to_lowercase()
}

/// As kept in `window.json`: the sliders changed, black and white, and the curves bent.
pub fn to_json(preset: &Preset) -> Value {
    let look = &preset.look;
    let sliders: Map<String, Value> = Slider::ALL
        .into_iter()
        .filter(|&s| look.get(s) != 0)
        .map(|s| (s.key().to_string(), json!(look.get(s))))
        .collect();
    let curves: Map<String, Value> = Channel::ALL
        .into_iter()
        .filter(|&c| !look.curve(c).is_empty())
        .map(|c| (channel_key(c), json!(look.curve(c))))
        .collect();
    json!({
        "name": preset.name,
        "sliders": sliders,
        "black-and-white": look.black_and_white,
        "curves": curves,
    })
}

/// A preset as kept; None without a name. What can't be read is left as none.
pub fn from_json(value: &Value) -> Option<Preset> {
    let name = value["name"].as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    let mut look = look(&[], value["black-and-white"].as_bool().unwrap_or(false));
    for slider in Slider::ALL {
        if let Some(v) = value["sliders"][slider.key()].as_i64() {
            look.set(slider, v.clamp(-100, 100) as i32);
        }
    }
    for channel in Channel::ALL {
        let points: Option<Vec<[f32; 2]>> =
            serde_json::from_value(value["curves"][channel_key(channel).as_str()].clone()).ok();
        if let Some(points) = points.filter(|p| p.len() >= 2) {
            look.set_curve(channel, points);
        }
    }
    Some(Preset {
        name: name.to_string(),
        look,
    })
}

/// The presets saved, in the order they were.
pub fn kept() -> Vec<Preset> {
    prefs::get("presets")
        .and_then(|v| {
            v.as_array()
                .map(|all| all.iter().filter_map(from_json).collect())
        })
        .unwrap_or_default()
}

fn keep(presets: &[Preset]) {
    prefs::set(
        "presets",
        Value::Array(presets.iter().map(to_json).collect()),
    );
}

/// A preset saved under `name`: one of that name already is replaced, in its place.
fn saved_as(presets: &mut Vec<Preset>, name: &str, look: Adjusted) -> bool {
    let preset = Preset {
        name: name.trim().to_string(),
        look,
    };
    match presets.iter_mut().find(|p| p.name == preset.name) {
        Some(old) => {
            *old = preset;
            true
        }
        None => {
            presets.push(preset);
            false
        }
    }
}

/// What a look sets, in its tooltip.
pub fn what_it_sets(look: &Adjusted) -> String {
    let mut said = Vec::new();
    if look.black_and_white {
        said.push("black and white".to_string());
    }
    for slider in Slider::ALL {
        let v = look.get(slider);
        if v != 0 {
            said.push(format!(
                "{} {}{v}",
                slider.name(),
                if v > 0 { "+" } else { "" }
            ));
        }
    }
    let curves: Vec<&str> = Channel::ALL
        .into_iter()
        .filter(|&c| !look.curve(c).is_empty())
        .map(Channel::name)
        .collect();
    if !curves.is_empty() {
        said.push(format!("curves: {}", curves.join(", ")));
    }
    if said.is_empty() {
        return "Every slider at 0, no curve".into();
    }
    let said = said.join(", ");
    format!("{}{}", said[..1].to_uppercase(), &said[1..])
}

impl ConvertView {
    /// A preset put on the negatives selected, or on the one shown once converted.
    fn apply_preset(&mut self, preset: Preset, window: &mut Window, cx: &mut Context<Self>) {
        if self.room.busy {
            return;
        }
        let to = self.room.chosen();
        if to.is_empty() {
            return;
        }
        if self.room.picked_ids().is_empty() && !self.room.is_converted(self.room.current) {
            self.say(
                "Convert the negative first (Y): a preset changes its positive.",
                Say::Info,
                cx,
            );
            return;
        }
        self.room.put_look(&preset.look, &to);
        let on = match to.as_slice() {
            [id] => self
                .room
                .negative(*id)
                .map_or_else(String::new, |n| n.name.clone()),
            _ => plural(to.len(), "negative"),
        };
        self.changed(window, cx);
        if to.iter().any(|id| Some(*id) == self.room.current) {
            self.develop_if_converted(window, cx);
        }
        // said once the positive is on its way, which would say it is being made
        self.say(format!("{} set on {on}.", preset.name), Say::Info, cx);
    }

    /// Asks the name to save the look of the negative shown under.
    fn open_save_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.room.current else {
            return;
        };
        let look = look_of(&self.room.adjusted(id));
        let convert = cx.entity().downgrade();
        let dialog = cx.new(|cx| {
            let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
            let entered = cx.subscribe_in(
                &name,
                window,
                |this: &mut PresetDialog, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.save(window, cx);
                    }
                },
            );
            PresetDialog {
                convert,
                look,
                name,
                focused: false,
                _entered: entered,
            }
        });
        window.open_dialog(cx, move |d, _, _| {
            d.title("Save as preset").w(px(420.)).child(dialog.clone())
        });
    }

    fn save_preset(&mut self, name: &str, look: Adjusted, cx: &mut Context<Self>) {
        let replaced = saved_as(&mut self.presets, name, look);
        keep(&self.presets);
        let said = if replaced {
            format!("Preset {} replaced.", name.trim())
        } else {
            format!(
                "Preset {} saved: it is under Presets, at the left.",
                name.trim()
            )
        };
        self.say(said, Say::Info, cx);
    }

    fn remove_preset(&mut self, at: usize, cx: &mut Context<Self>) {
        if at < self.presets.len() {
            let gone = self.presets.remove(at);
            keep(&self.presets);
            self.say(format!("Preset {} removed.", gone.name), Say::Info, cx);
        }
    }

    /// The panel at the left of the picture: the presets.
    pub(super) fn render_presets(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let radius = cx.theme().radius;
        let room = &self.room;
        let can_save = room.is_converted(room.current) && !room.busy;
        let row = |id: ElementId, index: usize, preset: &Preset, mine: bool| {
            let group: SharedString = format!("preset-{}-{index}", u8::from(mine)).into();
            let applied = preset.clone();
            h_flex()
                .id(id)
                .group(group.clone())
                .gap_2()
                .pl_2()
                .pr_1()
                .h(px(28.))
                .rounded(radius)
                .text_sm()
                .cursor_pointer()
                .hover(|row| row.bg(theme.muted))
                .tip(format!(
                    "{}. Click to set it on the negative shown, or on the ones selected.",
                    what_it_sets(&preset.look)
                ))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.apply_preset(applied.clone(), window, cx)
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(preset.name.clone()),
                )
                .when(mine, |row| {
                    row.child(
                        div()
                            .opacity(0.)
                            .group_hover(group, |s| s.opacity(1.))
                            .child(
                                Button::new(("preset-remove", index))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::X)
                                    .accessibility_label(format!("Remove {}", preset.name))
                                    .tip("Remove this preset")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.remove_preset(index, cx)
                                    })),
                            ),
                    )
                })
        };
        let built = built_in();
        let mut list = v_flex()
            .gap_0p5()
            .children(
                built
                    .iter()
                    .enumerate()
                    .map(|(i, p)| row(("preset", i).into(), i, p, false)),
            )
            .child(
                div()
                    .pt_3()
                    .pb_1()
                    .px_2()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(SelectableText::new("presets-yours", "Yours")),
            );
        if self.presets.is_empty() {
            list = list.child(
                div()
                    .px_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(SelectableText::new(
                        "presets-none",
                        "None yet: set a negative as you like it, then + saves its look.",
                    )),
            );
        } else {
            list = list.children(
                self.presets
                    .iter()
                    .enumerate()
                    .map(|(i, p)| row(("my-preset", i).into(), i, p, true)),
            );
        }
        let add = Button::new("preset-add")
            .ghost()
            .xsmall()
            .icon(IconName::Plus)
            .accessibility_label("Save as preset")
            .disabled(!can_save)
            .tip("Save as preset: the tone, colour and curves of the negative shown, under a name")
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.open_save_preset(window, cx)
            }));
        v_flex()
            .size_full()
            .child(
                div()
                    .id("presets-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4()
                    .child(self.fold_with(
                        "presets",
                        "Presets",
                        "A look put on the negative shown, or on the ones selected, with a click: its tone, colour and curves. The black and white points picked, the rotation and the frame stay as they are.",
                        Some(
                            h_flex()
                                .flex_1()
                                .justify_end()
                                .child(add)
                                .into_any_element(),
                        ),
                        list,
                        cx,
                    )),
            )
    }
}

/// What Save as preset asks: a name.
pub struct PresetDialog {
    convert: WeakEntity<ConvertView>,
    look: Adjusted,
    name: Entity<InputState>,
    focused: bool,
    _entered: Subscription,
}

impl PresetDialog {
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        let look = self.look.clone();
        let _ = self
            .convert
            .update(cx, |convert, cx| convert.save_preset(&name, look, cx));
        window.close_dialog(cx);
    }
}

impl Render for PresetDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the name is typed at once
        if !self.focused {
            self.focused = true;
            let field = self.name.read(cx).focus_handle(cx);
            window.defer(cx, move |window, cx| field.focus(window, cx));
        }
        let theme = cx.theme().colors;
        let empty = self.name.read(cx).value().trim().is_empty();
        v_flex()
            .gap_4()
            .child(Input::new(&self.name))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(SelectableText::new(
                        "preset-note",
                        "Keeps the tone, colour and curves of the negative shown, to set on others with a click. Not its black and white points, which belong to this film. A preset of the same name is replaced.",
                    )),
            )
            .child(
                h_flex()
                    .pt_3()
                    .gap_3()
                    .justify_end()
                    .child(
                        Button::new("preset-cancel")
                            .ghost()
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("preset-save")
                            .primary()
                            .label("Save")
                            .disabled(empty)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        Adjusted, Channel, Preset, Slider, built_in, from_json, look, look_of, saved_as, to_json,
        what_it_sets,
    };

    #[test]
    fn the_presets_that_come_with_the_app_say_what_they_set() {
        let all = built_in();
        assert_eq!(all[0].name, "Neutral");
        assert!(all[0].look.is_empty());
        assert_eq!(what_it_sets(&all[0].look), "Every slider at 0, no curve");
        let punchy = &all[1].look;
        assert_eq!(
            what_it_sets(punchy),
            "Black point +10, Contrast +35, Saturation +15"
        );
        assert!(all.iter().any(|p| p.look.black_and_white));
        for preset in &all {
            for slider in Slider::ALL {
                assert!(preset.look.get(slider).abs() <= 100, "{}", preset.name);
            }
        }
    }

    #[test]
    fn a_preset_is_kept_and_read_back_as_it_was() {
        let mut look = look(&[(Slider::Warmth, -20), (Slider::Contrast, 15)], true);
        look.set_curve(Channel::Blue, vec![[0.0, 0.1], [1.0, 1.0]]);
        look.black_point = Some([0.1, 0.2, 0.3]);
        let preset = Preset {
            name: "Cold print".into(),
            look: look_of(&look),
        };
        let kept = to_json(&preset);
        assert_eq!(kept["sliders"]["warmth"], -20);
        assert_eq!(from_json(&kept), Some(preset.clone()));
        assert_eq!(
            preset.look.black_point, None,
            "the points stay with the film"
        );
        assert_eq!(
            what_it_sets(&preset.look),
            "Black and white, Contrast +15, Warmth -20, curves: Blue"
        );
        // out of range held, nameless dropped
        let odd =
            json!({ "name": " Odd ", "sliders": { "exposure": 400 }, "curves": { "red": "x" } });
        let read = from_json(&odd).unwrap();
        assert_eq!(
            (read.name.as_str(), read.look.get(Slider::Exposure)),
            ("Odd", 100)
        );
        assert!(read.look.curves_changed() == 0);
        assert_eq!(from_json(&json!({ "name": "  " })), None);
    }

    #[test]
    fn a_preset_saved_under_a_name_taken_replaces_it_in_its_place() {
        let mut presets = Vec::new();
        assert!(!saved_as(
            &mut presets,
            "A",
            look(&[(Slider::Tint, 5)], false)
        ));
        assert!(!saved_as(&mut presets, "B", Adjusted::default()));
        assert!(saved_as(
            &mut presets,
            " A ",
            look(&[(Slider::Tint, 9)], false)
        ));
        assert_eq!(presets.len(), 2);
        assert_eq!(
            (presets[0].name.as_str(), presets[0].look.get(Slider::Tint)),
            ("A", 9)
        );
    }
}

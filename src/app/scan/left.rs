//! The left panel: what is being scanned (the film, the roll, where it goes), and the
//! scanner's setup, folded away.
use gpui_kit::assets::IconName;
use gpui_kit::base::{Selectable as _, SelectableText};
use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::input::{Input, NumberInput};
use gpui_kit::component::select::Select;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Value, json};

use super::super::status::Snapshot;
use super::{Controls, ScanView, texts};
use crate::app::tips::Tip as _;
use crate::detect::Polarity;

/// A group of the panel, under its title.
pub(super) fn group(title: &'static str) -> Div {
    v_flex().gap_3().child(
        div()
            .font_weight(FontWeight::SEMIBOLD)
            .child(SelectableText::new(title, title)),
    )
}

/// What a control is, over it.
pub(super) fn field_label(text: impl IntoElement) -> Div {
    div().pt_1p5().text_sm().child(text)
}

/// A line of help, small and quiet; `id` tells it from the other lines of its group.
pub(super) fn hint(id: &'static str, text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(SelectableText::new(id, text))
}

/// An info icon, its tooltip saying what is beside it.
fn info(id: &'static str, text: &'static str, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .child(
            Icon::new(IconName::Info)
                .small()
                .text_color(cx.theme().muted_foreground),
        )
        .tip(text)
}

/// A group under a line that sets it apart from the one above.
fn below_line(group: Div, cx: &App) -> Div {
    group.pt_5().border_t_1().border_color(cx.theme().border)
}

/// Buttons of which one is picked: `options` are the value and what its button says;
/// `key` is the setting saved when another is picked.
fn segmented(
    id: &'static str,
    key: &'static str,
    options: &'static [(&'static str, &'static str)],
    selected: &str,
    locked: bool,
    cx: &Context<ScanView>,
) -> ButtonGroup {
    let current = selected.to_string();
    ButtonGroup::new(id)
        .outline()
        .disabled(locked)
        .children(options.iter().map(|&(value, label)| {
            Button::new(SharedString::from(format!("{id}-{value}")))
                .label(label)
                .selected(value == selected)
        }))
        .on_click(cx.listener(move |this, picked: &Vec<usize>, window, cx| {
            let Some(&(value, _)) = picked.first().and_then(|&i| options.get(i)) else {
                return;
            };
            if value != current {
                let mut changes = serde_json::Map::new();
                changes.insert(key.into(), json!(value));
                this.save(Value::Object(changes), window, cx);
            }
        }))
}

const FILMS: &[(&str, &str)] = &[("35mm", "35mm"), ("120", "120")];
const POLARITIES: &[(&str, &str)] = &[("negative", "Negative"), ("positive", "Slide")];
const SENDS: &[(&str, &str)] = &[("scans", "Scans"), ("positives", "Positives")];

impl ScanView {
    pub(super) fn render_left(
        &self,
        snap: &Snapshot,
        controls: Controls,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let s = &snap.settings;
        let locked = controls.locked;
        let polarity = json!(s.polarity);
        let film = v_flex()
            .gap_3()
            .child(segmented("film", "film", FILMS, &s.film, locked, cx))
            .child(field_label(SelectableText::new("frame-size", "Frame size")))
            .child(
                segmented(
                    "frame",
                    "frame",
                    texts::frames_of(&s.film),
                    &s.frame,
                    locked,
                    cx,
                )
                .flex_wrap(),
            )
            .child(field_label(SelectableText::new("film-type", "Film type")))
            .child(segmented(
                "polarity",
                "polarity",
                POLARITIES,
                polarity.as_str().unwrap_or_default(),
                locked,
                cx,
            ));

        let muted = cx.theme().muted_foreground;
        let roll = v_flex()
            .gap_1p5()
            .child(field_label(SelectableText::new("name", "Name")))
            .child(Input::new(&self.name).disabled(locked))
            .child(field_label(
                h_flex()
                    .gap_1p5()
                    .child(SelectableText::new("file-name", "File name"))
                    .child(
                        div()
                            .text_color(muted)
                            .child(SelectableText::new("optional", "(optional)")),
                    ),
            ))
            .child(Input::new(&self.file_name).disabled(locked))
            .child(field_label(SelectableText::new("saved-in", "Saved in")))
            .child(
                h_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.out_dir).disabled(locked)),
                    )
                    .child(
                        Button::new("browse")
                            .outline()
                            .icon(IconName::Folder)
                            .label("Change")
                            .tip("Pick the folder the scans go to")
                            .disabled(locked)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.pick_folder(window, cx)),
                            ),
                    ),
            )
            .child(
                h_flex().child(
                    Button::new("open-folder")
                        .ghost()
                        .small()
                        .icon(IconName::ExternalLink)
                        .label("Show scans in the file manager")
                        .disabled(locked)
                        .on_click(cx.listener(|this, _, window, cx| this.open_folder(window, cx))),
                ),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1p5()
                            .child(field_label(SelectableText::new("frames", "Frames")))
                            .child(NumberInput::new(&self.frames).disabled(locked)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1p5()
                            .child(field_label(SelectableText::new(
                                "first-number",
                                "First number",
                            )))
                            .child(NumberInput::new(&self.start).disabled(locked)),
                    ),
            );

        v_flex()
            .id("scan-settings")
            .w(px(300.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .p_5()
            .gap_5()
            .child(group("Film").child(film))
            .child(below_line(group("Roll").child(roll), cx))
            .child(self.render_setup(snap, controls, cx))
            .child(below_line(
                group("RollNote").child(self.render_rollnote(snap, locked, cx)),
                cx,
            ))
    }

    /// Where the pictures go in RollNote: the key, the shoot, and what is sent.
    fn render_rollnote(&self, snap: &Snapshot, locked: bool, cx: &mut Context<Self>) -> Div {
        let s = &snap.settings;
        let shown = &snap.rollnote;
        let warning = cx.theme().warning;
        // the server goes with the key: typed with it, and changed by removing the key
        let server = match &shown.key {
            None => Input::new(&self.rollnote_server)
                .disabled(locked)
                .into_any_element(),
            Some(_) => div()
                .text_sm()
                // truncate() hides the overflow, which lets the column shrink the row to
                // nothing when the panel is taller than the window: keep its height
                .flex_shrink_0()
                .truncate()
                .child(SelectableText::new(
                    "server-shown",
                    shown
                        .server
                        .strip_prefix("https://")
                        .unwrap_or(&shown.server)
                        .to_string(),
                ))
                .into_any_element(),
        };
        let key = match &shown.key {
            None => v_flex()
                .gap_1p5()
                .child(
                    Input::new(&self.rollnote_key)
                        .mask_toggle()
                        .disabled(locked),
                )
                .child(hint(
                    "key-hint",
                    "Make a key in RollNote: Profile, Connected apps, Rollscan.",
                    cx,
                )),
            Some(key) => h_flex()
                .gap_1p5()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .child(SelectableText::new("key-shown", key.clone())),
                )
                .child(
                    Button::new("remove-key")
                        .outline()
                        .label("Remove")
                        .tip("Forget the key, and its server, on this computer")
                        .disabled(locked)
                        .on_click(cx.listener(|this, _, window, cx| this.remove_key(window, cx))),
                ),
        };
        let placeholder = if s.rollnote_shoot_name.is_empty() {
            "Pick a shoot".to_string()
        } else {
            s.rollnote_shoot_name.clone() // kept while the list can't be read
        };
        v_flex()
            .gap_1p5()
            .child(field_label(
                h_flex()
                    .gap_1p5()
                    .child(SelectableText::new("server-label", "Server"))
                    .child(info(
                        "server-info",
                        "RollNote's API address. Leave it empty for RollNote itself; a self-hosted RollNote has its own, the one its web app talks to. It is kept with the key: remove the key to change it.",
                        cx,
                    )),
            ))
            .child(server)
            .child(field_label(SelectableText::new("api-key", "API key")))
            .child(key)
            .child(field_label(SelectableText::new("shoot", "Shoot")))
            .child(
                Select::new(&self.rollnote_shoot)
                    .placeholder(placeholder)
                    .disabled(locked || shown.key.is_none()),
            )
            .when_some(texts::shoot_details(snap), |group, details| {
                group.child(hint("shoot-details", details, cx))
            })
            .child(
                h_flex().pt_1p5().child(
                    Checkbox::new("rollnote-send")
                        .label("Send pictures to this shoot")
                        .checked(s.rollnote_send)
                        .disabled(locked)
                        .on_click(cx.listener(|this, on: &bool, window, cx| {
                            this.save(json!({ "rollnote_send": *on }), window, cx)
                        })),
                ),
            )
            .when(s.polarity == Polarity::Negative, |group| {
                let sends = json!(s.rollnote_sends);
                group
                    .child(field_label(
                        h_flex()
                            .gap_1p5()
                            .child(SelectableText::new("send-label", "Send"))
                            .child(info(
                                "sends-info",
                                "Scans: the camera's pictures, sent as they are shot. Positives: converted in Convert, sent with its Send to RollNote button.",
                                cx,
                            )),
                    ))
                    .child(segmented(
                        "rollnote-sends",
                        "rollnote_sends",
                        SENDS,
                        sends.as_str().unwrap_or_default(),
                        locked,
                        cx,
                    ))
            })
            .when_some(shown.error.clone(), |group, error| {
                group.child(
                    div()
                        .text_xs()
                        .text_color(warning)
                        .child(SelectableText::new("rollnote-error", error)),
                )
            })
    }

    fn render_setup(
        &self,
        snap: &Snapshot,
        controls: Controls,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let cal = texts::calibration_info(snap);
        let note_color = if cal.ok {
            theme.muted_foreground
        } else {
            theme.warning
        };
        let open = self.setup_open;
        let summary = h_flex()
            .id("setup-summary")
            .gap_3()
            .py_1p5()
            .cursor_pointer()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Setup"))
            .child(
                div()
                    .flex_1()
                    .text_right()
                    .text_sm()
                    .text_color(note_color)
                    .child(cal.short.clone()),
            )
            .child(
                Icon::new(if open {
                    IconName::ChevronUp
                } else {
                    IconName::ChevronDown
                })
                .small()
                .text_color(theme.muted_foreground),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.setup_open = !this.setup_open;
                this.setup_touched = true;
                cx.notify();
            }));
        let body = v_flex()
            .gap_3()
            .pt_1p5()
            .child(
                div()
                    .text_sm()
                    .text_color(note_color)
                    .when(!cal.ok, |line| line.font_weight(FontWeight::MEDIUM))
                    .child(SelectableText::new("calibration", cal.text.clone())),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        Button::new("calibrate")
                            .flex_1()
                            .outline()
                            .label(if snap.calibration.is_some() {
                                "Calibrate again"
                            } else {
                                "Calibrate"
                            })
                            .disabled(!controls.calibrate)
                            .on_click(cx.listener(|this, _, window, cx| this.calibrate(window, cx))),
                    )
                    .child(info(
                        "calibrate-info",
                        "Load a strip with a frame roughly centred first. Calibrate again after changing the lens, the camera's height or the film format.",
                        cx,
                    )),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        Button::new("transport-test")
                            .flex_1()
                            .outline()
                            .label("Test motor & servo")
                            .disabled(!controls.transport_test)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start("transport_test", window, cx)
                            })),
                    )
                    .child(info(
                        "transport-test-info",
                        "Works without the camera: the plate lifts twice, and the film moves a little forward, then back.",
                        cx,
                    )),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        Checkbox::new("reverse-motor")
                            .flex_1()
                            .label("Turn the motor the other way")
                            .checked(snap.settings.reverse_motor)
                            .disabled(controls.locked)
                            .on_click(cx.listener(|this, on: &bool, window, cx| {
                                this.save(json!({ "reverse_motor": *on }), window, cx)
                            })),
                    )
                    .child(info(
                        "reverse-motor-info",
                        "For film fed in from the sprocket's side, so that the sprocket holds a strip from its first frame. Forward stays forward in the app, and the calibration holds. The scanner's own buttons still turn the motor the usual way.",
                        cx,
                    )),
            );
        Collapsible::new()
            .open(open)
            .pt_5()
            .border_t_1()
            .border_color(theme.border)
            .child(summary)
            .content(body)
    }
}

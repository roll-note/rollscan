//! The settings of the negative shown, copied to others: the parts ticked, to the
//! negatives selected or to every other one.
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::radio::Radio;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use serde_json::json;

use super::ConvertView;
use super::room::{CopyPart, plural};
use crate::app::prefs;

/// What the Copy settings dialog asks.
pub struct CopyDialog {
    convert: WeakEntity<ConvertView>,
    /// Each part, and what it is on the negative shown.
    parts: Vec<(CopyPart, String)>,
    ticked: Vec<CopyPart>,
    to_selected: bool,
    /// How many negatives are selected besides the one shown, and how many others there
    /// are.
    selected: usize,
    others: usize,
}

impl CopyDialog {
    fn targets(&self) -> usize {
        if self.to_selected {
            self.selected
        } else {
            self.others
        }
    }
}

impl Render for CopyDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().colors;
        let legend = |text: &'static str| {
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(SelectableText::new(text, text))
        };
        let parts = self.parts.iter().map(|(part, value)| {
            let part = *part;
            let none = value.is_empty();
            h_flex()
                .gap_4()
                .child(
                    div().w(px(120.)).child(
                        Checkbox::new(SharedString::from(format!("copy-{}", part.key())))
                            .label(part.label())
                            .checked(self.ticked.contains(&part))
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                this.ticked.retain(|&p| p != part);
                                if *on {
                                    this.ticked.push(part);
                                }
                                cx.notify();
                            })),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .when_italic(none)
                        .child(SelectableText::new(
                            SharedString::from(format!("copy-value-{}", part.key())),
                            if none {
                                "none".to_string()
                            } else {
                                value.clone()
                            },
                        )),
                )
        });
        let n = self.targets();
        let ready = !self.ticked.is_empty() && n > 0;
        v_flex()
            .gap_4()
            .child(legend("What to copy"))
            .children(parts)
            .child(div().text_xs().text_color(theme.muted_foreground).child(
                SelectableText::new(
                    "copy-note",
                    "Ticked parts replace theirs, \"none\" included. The others stay as they are.",
                ),
            ))
            .child(legend("To"))
            .child(
                Radio::new("copy-to-selected")
                    .label(if self.selected > 0 {
                        format!("The {} selected", plural(self.selected, "negative"))
                    } else {
                        "The negatives selected: none".to_string()
                    })
                    .checked(self.to_selected)
                    .disabled(self.selected == 0)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.to_selected = true;
                        cx.notify();
                    })),
            )
            .child(
                Radio::new("copy-to-all")
                    .label(format!("Every other negative ({})", self.others))
                    .checked(!self.to_selected)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.to_selected = false;
                        cx.notify();
                    })),
            )
            .child(
                h_flex()
                    .pt_3()
                    .gap_3()
                    .justify_end()
                    .child(
                        Button::new("copy-cancel")
                            .ghost()
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("copy-go")
                            .primary()
                            .label(if n > 0 {
                                format!("Copy to {}", plural(n, "negative"))
                            } else {
                                "Copy".to_string()
                            })
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let (ticked, to_selected) = (this.ticked.clone(), this.to_selected);
                                let _ = this.convert.update(cx, |convert, cx| {
                                    convert.apply_copy(ticked, to_selected, window, cx)
                                });
                                window.close_dialog(cx);
                            })),
                    ),
            )
    }
}

/// Italic for "none".
trait WhenItalic {
    fn when_italic(self, on: bool) -> Self;
}

impl WhenItalic for Div {
    fn when_italic(self, on: bool) -> Self {
        if on { self.italic() } else { self }
    }
}

impl ConvertView {
    /// Asks what to copy from the negative shown, and to which.
    pub(super) fn open_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(negative) = self.room.current_negative().cloned() else {
            return;
        };
        if self.room.busy {
            return;
        }
        let parts = CopyPart::ALL
            .into_iter()
            .map(|part| (part, self.room.copy_value(part, negative.id)))
            .collect();
        let selected = self.room.copy_targets(true).len();
        let convert = cx.entity().downgrade();
        let dialog = cx.new(|_| CopyDialog {
            convert,
            parts,
            ticked: self.copy_parts.clone(),
            to_selected: selected > 0,
            selected,
            others: self.room.negatives.len().saturating_sub(1),
        });
        let title: SharedString = format!("Copy the settings of {}", negative.name).into();
        window.open_dialog(cx, move |d, _, _| {
            d.title(title.clone()).w(px(520.)).child(dialog.clone())
        });
    }

    /// The parts ticked copied from the negative shown, and kept ticked for next time.
    pub(super) fn apply_copy(
        &mut self,
        parts: Vec<CopyPart>,
        to_selected: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(from) = self.room.current else {
            return;
        };
        // in the dialog's order, as the sentence says them
        let parts: Vec<CopyPart> = CopyPart::ALL
            .into_iter()
            .filter(|p| parts.contains(p))
            .collect();
        prefs::set(
            "copy",
            json!(parts.iter().map(|p| p.key()).collect::<Vec<_>>()),
        );
        self.copy_parts = parts.clone();
        let to = self.room.copy_targets(to_selected);
        let said = self.room.copy(from, &parts, &to);
        self.say(said, super::Say::Info, cx);
        self.changed(window, cx);
    }
}

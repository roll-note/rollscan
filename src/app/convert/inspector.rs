//! The panel beside the picture: the negative shown (as shot or positive, what its
//! conversion found, its adjustments and curves), and what serves every negative (what is
//! drawn, the colour layers, the clipping, where the files go).
use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::accordion::Accordion;
use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::NumberInput;
use gpui_kit::component::slider::Slider as SliderBar;
use gpui_kit::component::tab::{Tab as TabItem, TabBar};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::curves::{self, Channel, STRAIGHT};
use super::histogram::{self, share};
use super::picture::key_square;
use super::room::{Pick, Slider};
use super::{
    AdjustWidgets, CONTEXT, ConvertSelected, ConvertView, Kind, PickBlack, PickWhite, SaveShown,
    ShowClipping, StraightenRight, Tab, ToggleConverted, adjusted_of,
};
use crate::app::theme::Picked as _;
use crate::app::tips::Tip as _;

/// The side of the curves' square.
const CURVE_SIDE: f32 = 280.;

fn muted(id: &'static str, text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(SelectableText::new(id, text))
}

/// A sub-heading in a group.
fn sub(text: &'static str, cx: &App) -> Div {
    div()
        .pt_3()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(SelectableText::new(text, text))
}

/// The numbers measured, side by side.
fn numbers(values: &[f32], digits: usize) -> String {
    values
        .iter()
        .map(|v| format!("{v:.digits$}"))
        .collect::<Vec<_>>()
        .join("  ")
}

impl ConvertView {
    pub(super) fn render_inspector(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tabs = TabBar::new("cv-tabs")
            .underline()
            .selected_index(if self.tab == Tab::This { 0 } else { 1 })
            .child(
                TabItem::new()
                    .label("This negative").tip("What changes the negative shown alone: as shot or positive, tone, colour, curves. Each negative keeps its own."),
            )
            .child(
                TabItem::new()
                    .label("All negatives").tip("What serves every negative in the list: the film base and the frame drawn, the colour layers, the clipping, where the files go"),
            )
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                this.tab = if *index == 0 { Tab::This } else { Tab::Roll };
                cx.notify();
            }));
        let body = match self.tab {
            Tab::This => self.render_this(cx).into_any_element(),
            Tab::Roll => self.render_roll(cx).into_any_element(),
        };
        // the panel it sits in sets its width, and its edge is the line dragged
        v_flex()
            .size_full()
            .child(div().key_context("Tabs").px_3().pt_3().child(tabs))
            .child(
                div()
                    .id("inspector-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4()
                    .child(body),
            )
            .child(self.render_actions(cx))
    }

    /// Under the panel: what acts on the negatives selected, or on the one shown when
    /// none is.
    fn render_actions(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let room = &self.room;
        let busy = room.busy;
        let sends = self.sends_positives(cx);
        let chosen = self.chosen();
        let n = room.picked_ids().len();
        let none = chosen.is_empty() || busy;
        // with a selection, each button says how many it acts on
        let counted = |what: &str| {
            if n > 0 {
                format!("{what} {n}")
            } else {
                what.to_string()
            }
        };
        let back = n > 0 && chosen.iter().all(|id| room.converted.contains(id));
        // the dialog picks the targets: the ones selected, or every other negative
        let others = room.negatives.len() >= 2;
        let save = Button::new("save")
            .primary()
            .flex_1()
            .icon(IconName::Save)
            .label(counted("Save"))
            .disabled(none);
        let save = if n > 0 {
            save.tip("Save each negative selected, converted on the screen or not: you choose the folder and the file type")
        } else {
            save.tip_keys(
                "Save the negative shown, converted on the screen or not: you choose the folder and the file type",
                &SaveShown,
                CONTEXT,
            )
        };
        v_flex()
            .gap_3()
            .p_4()
            .border_t_1()
            .border_color(theme.border)
            .when(n > 0, |actions| {
                actions.child(
                    Button::new("convert-many")
                        .outline()
                        .w_full()
                        .icon(if back { IconName::Film } else { IconName::Contrast })
                        .label(if back {
                            format!("Show {n} as shot")
                        } else {
                            format!("Convert {n}")
                        })
                        .disabled(busy)
                        .tip_keys(
                            "Turn the negatives selected into positives, or all back as shot",
                            &ConvertSelected,
                            CONTEXT,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.convert_many(window, cx))),
                )
            })
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        Button::new("copy-open")
                            .outline()
                            .icon(IconName::Copy)
                            .accessibility_label("Copy settings to others")
                            .disabled(room.current.is_none() || !others || busy)
                            .tip("Copy settings of the negative shown to others: you choose what (tone, colour, curves, rotation, frame) and to which. Ctrl + C and Ctrl + V copy and paste the tone, colour and curves.")
                            .on_click(cx.listener(|this, _, window, cx| this.open_copy(window, cx))),
                    )
                    .child(save.on_click(cx.listener(|this, _, window, cx| {
                        this.open_save(this.chosen(), window, cx)
                    }))),
            )
            // on a row of its own: beside Save, its label didn't fit a narrow panel
            .when(sends, |actions| {
                actions.child(
                    Button::new("send")
                        .outline()
                        .w_full()
                        .icon(IconName::Upload)
                        .label(if n > 0 {
                            format!("Send {n} to RollNote")
                        } else {
                            "Send to RollNote".to_string()
                        })
                        .disabled(none)
                        .tip("Convert as set on the screen and send to the frames of the RollNote shoot picked in Scan. Nothing is saved.")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.send_chosen_to_rollnote(window, cx)
                        })),
                )
            })
    }

    /// A group that folds, its state kept between runs.
    fn fold(
        &self,
        name: &'static str,
        title: &'static str,
        title_tip: &'static str,
        note: String,
        body: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme().colors;
        let note = (!note.is_empty()).then(|| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(note)
                .into_any_element()
        });
        self.fold_with(name, title, title_tip, note, body, cx)
    }

    /// A group that folds, with something after its title: what it holds, or a button.
    pub(super) fn fold_with(
        &self,
        name: &'static str,
        title: &'static str,
        title_tip: &'static str,
        after: Option<AnyElement>,
        body: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = !self.folded(name);
        let theme = cx.theme().colors;
        let title = h_flex()
            .id(SharedString::from(format!("fold-{name}")))
            .flex_1()
            .gap_3()
            .tip(title_tip)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(
                Icon::new(IconName::Info)
                    .xsmall()
                    .text_color(theme.muted_foreground),
            )
            .children(after);
        // a line over each group sets it apart from the one before
        div()
            .border_t_1()
            .border_color(theme.border)
            .py_1p5()
            .child(
                Accordion::new(SharedString::from(format!("accordion-{name}")))
                    .bordered(false)
                    .small()
                    .item(|item| item.open(open).title(title).child(body))
                    .on_toggle_click(cx.listener(move |this, open: &[usize], _, cx| {
                        this.set_fold(name, !open.is_empty(), cx)
                    })),
            )
    }

    /// The negative shown: what changes it alone.
    fn render_this(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let radius = cx.theme().radius;
        let mono = cx.theme().mono_font_family.clone();
        let room = &self.room;
        let negative = room.current_negative().is_some();
        let converted = room.is_converted(room.current);
        let locked = !converted || room.busy;
        let adjusted = adjusted_of(room);
        let report = self.report().cloned();

        let shown = ButtonGroup::new("shown")
            .outline()
            .child(
                Button::new("shown-shot")
                    .label("As shot")
                    .picked(!converted, cx)
                    .disabled(!negative || room.busy)
                    .tip_keys(
                        "The negative as it was shot. Hold B to see it over the positive.",
                        &ToggleConverted,
                        CONTEXT,
                    ),
            )
            .child(
                Button::new("shown-positive")
                    .label("Positive")
                    .picked(converted, cx)
                    .disabled(!negative || room.busy)
                    .tip_keys(
                        "Converted to a positive, with what is set for it: then it can be adjusted",
                        &ToggleConverted,
                        CONTEXT,
                    ),
            )
            .on_click(cx.listener(|this, picked: &Vec<usize>, window, cx| {
                this.show_converted(picked.first() == Some(&1), window, cx)
            }));
        let head = v_flex()
            .gap_4()
            .pb_4()
            .child(
                h_flex()
                    .gap_3()
                    .child(shown)
                    .child(div().flex_1())
                    .child(
                        Button::new("adj-reset")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Undo2)
                            .accessibility_label("Reset all adjustments")
                            .disabled(locked || adjusted.is_empty()).tip("Every adjustment and curve of the negative shown back to none")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.reset_adjustments(window, cx)
                            })),
                    ),
            )
            .child(self.straighten_row(!negative || room.busy, cx))
            .when_some(self.histogram_shown(), |head, histogram| {
                let black = share(histogram.black);
                let white = share(histogram.white);
                let marks = [
                    (false, histogram.black > histogram::LIT),
                    (true, histogram.white > histogram::LIT),
                ]
                .map(|(white, lit)| self.clip_mark(white, lit, cx));
                let [shadows, highlights] = marks;
                head.child(
                    v_flex()
                        .id("histogram")
                        .gap_1p5().tip("The frame's red, green and blue, from black at the left to white at the right, and the share of it clipped to black and to white")
                        .child(
                            div()
                                .relative()
                                .child(
                                    canvas(
                                        |_, _, _| {},
                                        move |bounds, _, window, _| {
                                            histogram::paint(bounds, &histogram, window)
                                        },
                                    )
                                    .w_full()
                                    .h(px(96.))
                                    .rounded(radius)
                                    .bg(theme.muted.opacity(0.5)),
                                )
                                .child(div().absolute().top_1().left_1().child(shadows))
                                .child(div().absolute().top_1().right_1().child(highlights)),
                        )
                        .child(
                            h_flex()
                                .justify_between()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(SelectableText::new("histogram-black", black))
                                .child(SelectableText::new("histogram-white", white)),
                        ),
                )
            })
            .when_some(report.as_ref(), |head, report| {
                let mut checks: Vec<(bool, String)> =
                    report.warnings.iter().map(|w| (false, w.clone())).collect();
                if checks.is_empty() {
                    checks.push((true, "Nothing to check in this conversion".into()));
                }
                head.child(v_flex().gap_1p5().children(checks.into_iter().enumerate().map(|(i, (ok, text))| {
                    h_flex()
                        .gap_3()
                        .items_start()
                        .text_sm()
                        .child(
                            Icon::new(if ok { IconName::Check } else { IconName::CircleAlert })
                                .small()
                                .flex_none()
                                .text_color(if ok { theme.success } else { theme.warning }),
                        )
                        .child(div().flex_1().min_w_0().child(SelectableText::new(("check", i), text)))
                })))
            })
            .when(negative && !converted, |head| {
                head.child(
                    v_flex()
                        .gap_3()
                        .p_3()
                        .rounded(radius)
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.muted.opacity(0.4))
                        .child(
                            h_flex()
                                .gap_3()
                                .items_start()
                                .text_sm()
                                .child(Icon::new(IconName::Info).small().flex_none().mt_0p5())
                                .child(div().flex_1().min_w_0().child(SelectableText::new(
                                    "convert-first",
                                    "This negative is shown as shot. Convert it to a positive to adjust its tone, colour and curves.",
                                ))),
                        )
                        .child(
                            Button::new("convert-shown")
                                .primary()
                                .icon(IconName::Contrast)
                                .label("Convert")
                                .disabled(room.busy)
                                .tip_keys("Convert the negative shown to a positive", &ToggleConverted, CONTEXT)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.show_converted(true, window, cx)
                                })),
                        ),
                )
            });

        let count = |n: usize| {
            if n > 0 {
                format!("{n} changed")
            } else {
                String::new()
            }
        };
        let tone_note = count(adjusted.changed(&Slider::TONE) + adjusted.points_picked());
        let colour_note =
            count(adjusted.changed(&Slider::COLOUR) + usize::from(adjusted.black_and_white));
        let curves_note = count(adjusted.curves_changed());
        let tone = v_flex()
            .gap_3()
            .children(Slider::TONE.map(|s| self.adjust_row(s, locked, false, cx)))
            .child(sub("Picked on the picture", cx))
            .child(self.point_row(false, locked, cx))
            .child(self.point_row(true, locked, cx));
        let grey = adjusted.black_and_white;
        let colour = v_flex()
            .gap_3()
            .child(
                div()
                    .id("adj-bw-row").tip("No colour left at all, whatever cast the film has, and a grey TIFF. Warmth and tint then work as a coloured filter on the lens: they change how light each colour of the scene comes out in grey.")
                    .child(
                        Checkbox::new("adj-bw")
                            .label("Black and white")
                            .checked(grey)
                            .disabled(locked)
                            .on_click(cx.listener(|this, on: &bool, window, cx| {
                                this.set_black_and_white(*on, window, cx)
                            })),
                    ),
            )
            .child(sub("Mid-tones", cx))
            .child(self.adjust_row(Slider::Warmth, locked, false, cx))
            .child(self.adjust_row(Slider::Tint, locked, false, cx))
            .child(sub("Shadows", cx))
            .child(self.adjust_row(Slider::ShadowWarmth, locked, false, cx))
            .child(self.adjust_row(Slider::ShadowTint, locked, false, cx))
            .child(sub("Highlights", cx))
            .child(self.adjust_row(Slider::HighlightWarmth, locked, false, cx))
            .child(self.adjust_row(Slider::HighlightTint, locked, false, cx))
            .child(div().pt_3().child(self.adjust_row(Slider::Saturation, locked, grey, cx)));

        let details = match &report {
            None => muted(
                "details-none",
                "Measured once the negative is converted.",
                cx,
            )
            .into_any_element(),
            Some(r) => {
                let row = |id: &'static str,
                           name: &'static str,
                           tip_text: &'static str,
                           value: String| {
                    h_flex()
                        .id(id)
                        .gap_4()
                        .text_sm()
                        .tip(tip_text)
                        .child(
                            div()
                                .w(px(100.))
                                .text_color(theme.muted_foreground)
                                .child(SelectableText::new("name", name)),
                        )
                        .child(
                            div()
                                .font_family(mono.clone())
                                .child(SelectableText::new("value", value)),
                        )
                };
                v_flex()
                    .gap_1p5()
                    .child(row("m-base", "Film base", "The bare film as the sensor read it, red, green and blue", numbers(&r.base, 3)))
                    .child(row("m-wb", "White balance", "What each channel is multiplied by so that the film base comes out grey, green kept as it is", numbers(&r.wb, 2)))
                    .child(row("m-black", "Black at", "Where black is set in each channel: from the shadows clipped, or picked on the picture", numbers(&r.levels.lo, 2)))
                    .child(row("m-white", "White at", "Where white is set in each channel: widened alike from each one's sure highlights until one reaches the highlights clipped, or picked on the picture", numbers(&r.levels.hi, 2)))
                    .child(row(
                        "m-layers",
                        "Layers",
                        "Red's and blue's contrast as a share of green's: measured on this negative, or set for every negative",
                        format!("{}{}", numbers(&r.layers, 2), if r.layers_measured { "" } else { "  set" }),
                    ))
                    .into_any_element()
            }
        };

        // shown as shot, the adjustments can't be changed: they are greyed as a whole
        let adjustments = v_flex()
            .when(locked, |groups| groups.opacity(0.4))
            .child(self.fold(
                "tone",
                "Tone",
                "Type a value or drag, from -100 to 100: 0 changes nothing. A double click on a slider, or the arrow beside it, puts it back. The black and white points can also be picked on the picture, each channel its own.",
                tone_note,
                tone,
                cx,
            ))
            .child(self.fold(
                "colour",
                "Colour",
                "Type a value or drag, from -100 to 100: 0 changes nothing. Pick a grey, beside the picture, sets warmth and tint from something grey in the scene.",
                colour_note,
                colour,
                cx,
            ))
            .child(self.fold(
                "curves",
                "Curves",
                "Applied last, from black at the left to white at the right. Click to add a point, drag it, double-click it to remove it. The bottom-left point dragged right clips the shadows to black, the top-right one dragged left the highlights to white. Red, Green and Blue act on that channel alone, before All; in black and white, only All is used.",
                curves_note,
                self.render_curves(locked, cx),
                cx,
            ));
        v_flex().child(head).child(adjustments).child(self.fold(
            "details",
            "Details",
            "What the conversion measured on this negative",
            String::new(),
            details,
            cx,
        ))
    }

    /// The histogram of the picture shown, positive or as shot.
    fn histogram_shown(&self) -> Option<histogram::Histogram> {
        let made = self.made.as_ref()?;
        (Some(made.id) == self.room.current).then(|| made.histogram.clone())
    }

    /// The mark at an end of the histogram, black's (`white` false) or white's: lit when
    /// that end clips more than a little of the frame. A click shows the pixels clipped on
    /// the picture, or no longer.
    fn clip_mark(&self, white: bool, lit: bool, cx: &mut Context<Self>) -> Button {
        let colour: Hsla = match (lit, white) {
            (false, _) => cx.theme().muted_foreground.opacity(0.5),
            (true, true) => rgb(0xff453a).into(),
            (true, false) => rgb(0x0a84ff).into(),
        };
        let over = histogram::LIT * 100.0;
        let (id, tip) = if white {
            (
                "clip-white",
                format!(
                    "Highlights clipped: lit when more than {over}% of the frame is white in a channel. A click shows them on the picture, red."
                ),
            )
        } else {
            (
                "clip-black",
                format!(
                    "Shadows clipped: lit when more than {over}% of the frame is black in a channel. A click shows them on the picture, blue."
                ),
            )
        };
        let triangle = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let (o, s) = (bounds.origin, bounds.size);
                let mut shape = PathBuilder::fill();
                shape.move_to(point(o.x + s.width / 2., o.y));
                shape.line_to(point(o.x + s.width, o.y + s.height));
                shape.line_to(point(o.x, o.y + s.height));
                shape.close();
                if let Ok(path) = shape.build() {
                    window.paint_path(path, colour);
                }
            },
        )
        .w(px(10.))
        .h(px(8.));
        Button::new(id)
            .ghost()
            .xsmall()
            .size_6()
            .picked(self.clipping, cx)
            .accessibility_label(if white {
                "Show the highlights clipped"
            } else {
                "Show the shadows clipped"
            })
            .tip_keys(tip, &ShowClipping, CONTEXT)
            .child(triangle)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_clipping(window, cx)))
    }

    /// The black (`white` false) or the white point: measured or picked, the picker, and
    /// the button that measures it again.
    fn point_row(
        &self,
        white: bool,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let adjusted = adjusted_of(&self.room);
        let picked = if white {
            adjusted.white_point.is_some()
        } else {
            adjusted.black_point.is_some()
        };
        let (id, name, pick, icon, tip) = if white {
            (
                "point-white",
                "White",
                Pick::White,
                IconName::Sun,
                "Pick the white point: then click on the brightest part of the picture, which should be white. Each channel's white point is set from it, so it comes out neutral.",
            )
        } else {
            (
                "point-black",
                "Black",
                Pick::Black,
                IconName::Moon,
                "Pick the black point: then click on the darkest part of the picture, which should be black. Each channel's black point is set from it, so it comes out neutral.",
            )
        };
        let picker = Button::new((id, 0usize))
            .ghost()
            .xsmall()
            .icon(icon)
            .picked(self.room.picking == Some(pick), cx)
            .disabled(locked)
            .accessibility_label(format!("Pick the {} point", name.to_lowercase()));
        let picker = if white {
            picker.tip_keys(tip, &PickWhite, CONTEXT)
        } else {
            picker.tip_keys(tip, &PickBlack, CONTEXT)
        };
        h_flex()
            .gap_3()
            .child(
                div()
                    .w(px(84.))
                    .flex_none()
                    .text_sm()
                    .when(picked, |l| l.font_weight(FontWeight::SEMIBOLD))
                    .when(locked, |l| l.text_color(theme.muted_foreground))
                    .child(SelectableText::new((id, 1usize), name)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(SelectableText::new(
                        (id, 2usize),
                        if picked {
                            "picked, each channel its own"
                        } else {
                            "measured on the frame"
                        },
                    )),
            )
            .child(picker.on_click(
                cx.listener(move |this, _, window, cx| this.start_pick(pick, window, cx)),
            ))
            .child(
                Button::new((id, 3usize))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Undo2)
                    .disabled(locked || !picked)
                    .accessibility_label(format!("Measure the {} point again", name.to_lowercase()))
                    .tip("Back to the point measured on the frame")
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.clear_point(white, window, cx)),
                    ),
            )
    }

    /// An adjustment: its name, slider, field, and the button that puts it back.
    fn adjust_row(
        &self,
        slider: Slider,
        locked: bool,
        off: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let off = locked || off;
        let AdjustWidgets { state, field, .. } = self
            .adjusts
            .iter()
            .find(|a| a.slider == slider)
            .expect("a slider for each adjustment");
        let value = adjusted_of(&self.room).get(slider);
        let index = Slider::ALL.iter().position(|&s| s == slider).unwrap_or(0);
        h_flex()
            .gap_3()
            .child(
                div()
                    .id(("adj-label", index))
                    .w(px(84.))
                    .flex_none()
                    .text_sm()
                    .when(value != 0, |l| l.font_weight(FontWeight::SEMIBOLD))
                    .when(off, |l| l.text_color(theme.muted_foreground))
                    .tip(slider.tip())
                    .child(SelectableText::new("label", slider.label())),
            )
            .child(
                // a double click on the slider puts it back to no change
                div()
                    .id(("adj-slider", index))
                    .key_context("Slider")
                    .flex_1()
                    .min_w_0()
                    .capture_any_mouse_down(cx.listener(
                        move |this, e: &MouseDownEvent, window, cx| {
                            if e.click_count == 2 && e.button == MouseButton::Left {
                                this.adjust_to(slider, 0.0, window, cx);
                            }
                        },
                    ))
                    .child(
                        SliderBar::new(state)
                            .disabled(off)
                            .accessibility_label(slider.name()),
                    ),
            )
            .child(
                div().w(px(56.)).flex_none().child(
                    NumberInput::new(field)
                        .stepper(false)
                        .small()
                        .disabled(off)
                        .accessibility_label(format!("{}, from -100 to 100", slider.name())),
                ),
            )
            .child(
                Button::new(("adj-reset", index))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Undo2)
                    .disabled(off || value == 0)
                    .accessibility_label(format!("Reset {}", slider.name().to_lowercase()))
                    .tip("Back to 0")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.adjust_to(slider, 0.0, window, cx)
                    })),
            )
    }

    /// The angle the negative shown is straightened by, as shot or as a positive: a
    /// slider from -45 to 45 degrees and a field taking tenths.
    fn straighten_row(&self, off: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let angle = self.room.current.map_or(0, |id| self.room.angle_of(id));
        h_flex()
            .gap_3()
            .child(
                div()
                    .id("straighten-label")
                    .w(px(84.))
                    .flex_none()
                    .text_sm()
                    .when(angle != 0, |l| l.font_weight(FontWeight::SEMIBOLD))
                    .when(off, |l| l.text_color(theme.muted_foreground))
                    .tip_keys(
                        "Degrees the negative is turned to make it level, clockwise above 0: before anything is drawn on it, and in the saved file. Hold Alt and press ← or → to turn it a tenth, or ↑ ↓ in the field.",
                        &StraightenRight,
                        CONTEXT,
                    )
                    .child(SelectableText::new("label", "Rotation")),
            )
            .child(
                // a double click on the slider puts it back to level
                div()
                    .id("straighten-slider")
                    .key_context("Slider")
                    .flex_1()
                    .min_w_0()
                    .capture_any_mouse_down(cx.listener(
                        move |this, e: &MouseDownEvent, window, cx| {
                            if e.click_count == 2 && e.button == MouseButton::Left {
                                this.straighten_to(0, window, cx);
                            }
                        },
                    ))
                    .child(
                        SliderBar::new(&self.angle_bar)
                            .disabled(off)
                            .accessibility_label("Rotation"),
                    ),
            )
            .child(
                div().w(px(56.)).flex_none().child(
                    NumberInput::new(&self.angle_field)
                        .stepper(false)
                        .small()
                        .disabled(off)
                        .accessibility_label("Rotation, in degrees from -45 to 45, to a tenth"),
                ),
            )
            .child(
                Button::new("straighten-reset")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Undo2)
                    .disabled(off || angle == 0)
                    .accessibility_label("Reset rotation")
                    .tip("Back to level, 0")
                    .on_click(cx.listener(|this, _, window, cx| this.straighten_to(0, window, cx))),
            )
    }

    /// The curves: the channel picked, its curve drawn and edited with the pointer.
    fn render_curves(&self, locked: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let radius = cx.theme().radius;
        let adjusted = adjusted_of(&self.room);
        let grey = adjusted.black_and_white;
        let channel = self.curve_channel;
        let mut group = ButtonGroup::new("curve-channels").outline();
        for c in Channel::ALL {
            group = group.child(
                Button::new(SharedString::from(format!("curve-{}", c.short())))
                    .label(c.short())
                    .picked(c == channel, cx)
                    .disabled(locked || (grey && c != Channel::Master)),
            );
        }
        let curves_now = adjusted.curves.clone();
        let (ink, rule) = (theme.foreground, theme.border);
        let view = cx.entity();
        let editor = canvas(
            move |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                curves::paint(bounds, &curves_now, channel, ink, rule, window);
                let down = view.clone();
                let hovered = hitbox.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble
                        && e.button == MouseButton::Left
                        && hovered.is_hovered(window)
                    {
                        down.update(cx, |this, cx| this.curve_down(bounds, e, window, cx));
                    }
                });
                let moved = view.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        moved.update(cx, |this, cx| this.curve_move(bounds, e, window, cx));
                    }
                });
                let up = view;
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        up.update(cx, |this, _| this.curve_drag = None);
                    }
                });
            },
        )
        .size(px(CURVE_SIDE));
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        group.on_click(cx.listener(|this, picked: &Vec<usize>, window, cx| {
                            if let Some(&i) = picked.first() {
                                this.curve_channel = Channel::ALL[i.min(3)];
                                this.changed(window, cx);
                            }
                        })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("curve-reset")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Undo2)
                            .accessibility_label("Straighten this curve")
                            .disabled(locked || adjusted.curve(channel).is_empty())
                            .tip("Straighten the curve picked: its points are removed")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let channel = this.curve_channel;
                                this.set_curve(channel, STRAIGHT.to_vec(), window, cx)
                            })),
                    ),
            )
            .child(
                div()
                    .id("curve")
                    .size(px(CURVE_SIDE))
                    .rounded(radius)
                    .bg(theme.muted.opacity(0.5))
                    .when(locked, |d| d.opacity(0.5))
                    .child(editor),
            )
    }

    /// The points of a channel's curve on the negative shown.
    fn curve_points(&self, channel: Channel) -> Vec<[f32; 2]> {
        let adjusted = adjusted_of(&self.room);
        let points = adjusted.curve(channel);
        if points.is_empty() {
            STRAIGHT.to_vec()
        } else {
            points.to_vec()
        }
    }

    fn curve_locked(&self) -> bool {
        self.room.busy || !self.room.is_converted(self.room.current)
    }

    /// A press on the curve: a point taken hold of, a new one between the two around it,
    /// or one removed with a double click.
    fn curve_down(
        &mut self,
        bounds: Bounds<Pixels>,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.curve_locked() {
            return;
        }
        let channel = self.curve_channel;
        let mut points = self.curve_points(channel);
        let at = curves::curve_xy(bounds, e.position);
        let near = 12.0 / f32::from(bounds.size.width).max(1.0);
        let found = curves::point_at(&points, at, near);
        if e.click_count == 2 {
            self.curve_drag = None;
            if let Some(index) = found
                && curves::remove_point(&mut points, index)
            {
                self.set_curve(channel, points, window, cx);
            }
            return;
        }
        let index = match found {
            Some(index) => index,
            None => match curves::insert_point(&mut points, at) {
                Some(index) => index,
                None => return,
            },
        };
        self.curve_drag = Some((channel, index, points.clone()));
        self.set_curve(channel, points, window, cx);
    }

    fn curve_move(
        &mut self,
        bounds: Bounds<Pixels>,
        e: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((channel, index, mut points)) = self.curve_drag.take() else {
            return;
        };
        // a press let go where the curve did not hear it: the drag is over
        if e.pressed_button != Some(MouseButton::Left) {
            return;
        }
        curves::drag_point(&mut points, index, curves::curve_xy(bounds, e.position));
        self.curve_drag = Some((channel, index, points.clone()));
        self.set_curve(channel, points, window, cx);
    }

    /// What serves every negative in the list.
    fn render_roll(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let room = &self.room;
        let current_frame = room.current.and_then(|id| room.frame_of(id));
        let own_frame = room.current.is_some_and(|id| room.frames.contains_key(&id));
        let drawn_row = |kind: Kind,
                         name: &'static str,
                         what: &'static str,
                         state: String,
                         clear_id: &'static str,
                         clear_label: &'static str,
                         clear_tip: &'static str,
                         enabled: bool,
                         cx: &mut Context<Self>| {
            let state_tip = state.clone();
            h_flex()
                .gap_3()
                .child(
                    h_flex()
                        .id(SharedString::from(format!("what-{clear_id}")))
                        .w(px(96.))
                        .flex_none()
                        .gap_3()
                        .text_sm()
                        .tip(what)
                        .child(key_square(kind))
                        .child(SelectableText::new(name, name)),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("state-{clear_id}")))
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .tip(state_tip)
                        .child(SelectableText::new("state", state)),
                )
                .child(
                    Button::new(clear_id)
                        .ghost()
                        .xsmall()
                        .icon(IconName::X)
                        .accessibility_label(clear_label)
                        .disabled(!enabled)
                        .tip(clear_tip)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            match kind {
                                Kind::Base => this.room.base = None,
                                Kind::Frame => this.room.clear_frame(),
                                _ => this.room.clear_greys(),
                            }
                            this.changed(window, cx);
                            this.develop_if_converted(window, cx);
                        })),
                )
        };
        let drawn = v_flex()
            .gap_3()
            .child(muted(
                "drawn-hint",
                "Drawn with the tools left of the picture.",
                cx,
            ))
            .child(drawn_row(
                Kind::Base,
                "Film base",
                "Bare film, between frames or on the rebate: the film's colour, taken out of every negative. Not drawn, the clearest film of each picture is taken. Tool 1, yellow.",
                room.state_base(),
                "clear-base",
                "Forget the film base",
                "Forget the film base: the clearest film in each picture is taken for it",
                room.base.is_some(),
                cx,
            ))
            .child(drawn_row(
                Kind::Frame,
                "Frame",
                "Just inside the frame: the black and white points are measured there, and Crop keeps it. The first one drawn serves every negative. Tool 2, green.",
                room.state_frame(),
                "clear-frame",
                "Forget the frame",
                "Forget this negative's own frame, or the shared one when it has none",
                current_frame.is_some(),
                cx,
            ))
            .child(drawn_row(
                Kind::Greys,
                "Greys",
                "Things that were grey in the scene: the colour layers are solved from them, for every negative. Tool 3, blue.",
                room.state_greys(),
                "clear-greys",
                "Forget the greys",
                "Forget the greys picked, and the colour layers solved from them",
                room.greys.is_some(),
                cx,
            ))
            .child(
                h_flex().child(
                    Button::new("share-frame")
                        .link()
                        .small()
                        .label("Use this frame for all")
                        .disabled(!own_frame).tip("Every negative without a frame of its own takes the frame of the one shown")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.room.share_frame();
                            this.changed(window, cx);
                        })),
                ),
            )
            .child(
                div()
                    .id("crop-row").tip("Keep only the frame in the TIFF files saved. Untick to save the whole picture.")
                    .child(
                        Checkbox::new("crop")
                            .label("Crop saved files to the frame")
                            .checked(room.crop)
                            .on_click(cx.listener(|this, on: &bool, window, cx| {
                                this.room.crop = *on;
                                this.changed(window, cx);
                            })),
                    ),
            );

        let measured = self.measured_layers().is_some();
        let field = |id: &'static str,
                     name: &'static str,
                     tip_text: &'static str,
                     input: &Entity<gpui_kit::component::input::InputState>,
                     disabled: bool| {
            h_flex()
                .id(id)
                .flex_1()
                .gap_3()
                .text_sm()
                .tip(tip_text)
                .child(SelectableText::new("name", name))
                .child(
                    div()
                        .flex_1()
                        .child(NumberInput::new(input).stepper(false).disabled(disabled)),
                )
        };
        let layers = v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_4()
                    .child(field("layer-red-row", "Red", "Red's contrast as a share of green's, for every negative. Empty: measured on each.", &self.layer_red, room.busy))
                    .child(field("layer-blue-row", "Blue", "Blue's contrast as a share of green's, for every negative. Empty: measured on each.", &self.layer_blue, room.busy)),
            )
            .child(muted("layers-text", room.layers_text(measured), cx))
            .child(
                h_flex()
                    .gap_4()
                    .child(
                        Button::new("layers-keep")
                            .link()
                            .small()
                            .label("Use this one's for all")
                            .disabled(room.busy || room.layers.is_some() || !measured)
                            .tip("The layers measured on the negative shown, used for every negative")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let Some(rgb) = this.measured_layers() else {
                                    return;
                                };
                                let from = this.room.current_negative().map(|n| n.name.clone());
                                this.room.layers = Some(super::room::Layers {
                                    rgb,
                                    how: super::room::LayersHow::Kept,
                                    from,
                                });
                                this.sync_fields(true, window, cx);
                                this.changed(window, cx);
                                this.develop_if_converted(window, cx);
                            })),
                    )
                    .child(
                        Button::new("layers-auto")
                            .link()
                            .small()
                            .label("Back to auto")
                            .disabled(room.busy || room.layers.is_none())
                            .tip("Measure the layers on each negative again")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.room.layers = None;
                                this.room.greys = None;
                                this.sync_fields(true, window, cx);
                                this.changed(window, cx);
                                this.develop_if_converted(window, cx);
                            })),
                    ),
            );
        let clipping = h_flex()
            .gap_4()
            .child(field(
                "clip-shadows-row",
                "Shadows",
                "Share of the frame turned fully black, in %",
                &self.clip_shadows,
                false,
            ))
            .child(field(
                "clip-highlights-row",
                "Highlights",
                "Share of the frame turned fully white, in %",
                &self.clip_highlights,
                false,
            ));

        let saving = v_flex()
            .id("convert-log")
            .max_h(px(200.))
            .overflow_y_scroll()
            .gap_1p5()
            .when(self.save_log.is_empty(), |log| {
                log.child(muted("save-log-empty", "Nothing saved or sent yet.", cx))
            })
            .children(self.save_log.iter().enumerate().map(|(i, line)| {
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(SelectableText::new(("save-log", i), line.clone()))
            }));

        let layers_note = if room.layers.is_some() {
            "for all"
        } else {
            "auto"
        };
        v_flex()
            .child(div().pb_4().child(muted(
                "roll-intro",
                "What is set here serves every negative in the list, not only the one shown.",
                cx,
            )))
            .child(self.fold(
                "drawn",
                "Drawn on the picture",
                "Drawn with the tools left of the picture, once, for every negative",
                String::new(),
                drawn,
                cx,
            ))
            .child(self.fold(
                "layers",
                "Colour layers",
                "Each colour layer of the film has its own contrast. Red's and blue's, as a share of green's, are brought to green's so that a grey comes out grey in the mid-tones too. Measured on each negative by itself; typed, kept from one negative or solved from greys, the same for all. 1 changes nothing.",
                layers_note.to_string(),
                layers,
                cx,
            ))
            .child(self.fold(
                "clipping",
                "Clipping",
                "The share of the frame left to turn fully black, and fully white. More gives more contrast and a firmer neutral, and loses detail in the darkest or the brightest tones. Dust shows white: clip more highlights when a dusty frame comes out dark.",
                String::new(),
                clipping,
                cx,
            ))
            .child(self.fold(
                "saving",
                "Saved",
                "What was saved and where, and what was sent to RollNote. Save asks for the folder and the file type.",
                String::new(),
                saving,
                cx,
            ))
    }
}

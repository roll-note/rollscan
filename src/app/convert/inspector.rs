//! The panel beside the picture: the negative shown (as shot or positive, what its
//! conversion found, its adjustments and curves), and what serves every negative (what is
//! drawn, the colour layers, the clipping, where the files go).
use gpui_kit::assets::IconName;
use gpui_kit::base::{Selectable as _, SelectableText};
use gpui_kit::component::accordion::Accordion;
use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::slider::Slider as SliderBar;
use gpui_kit::component::tab::{Tab as TabItem, TabBar};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::curves::{self, Channel, STRAIGHT};
use super::histogram::{self, share};
use super::picture::key_square;
use super::room::Slider;
use super::{
    AdjustWidgets, CONTEXT, ConvertView, Kind, SaveShown, Tab, ToggleConverted, adjusted_of,
    short_path,
};

/// The side of the curves' square.
const CURVE_SIDE: f32 = 280.;

/// A tooltip saying `text`.
fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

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
        let theme = cx.theme().colors;
        let negative = self.room.current_negative().is_some();
        let busy = self.room.busy;
        let sends = self.sends_positives(cx);
        let tabs = TabBar::new("cv-tabs")
            .underline()
            .small()
            .selected_index(if self.tab == Tab::This { 0 } else { 1 })
            .child(
                TabItem::new()
                    .label("This negative")
                    .tooltip(tip("What changes the negative shown alone: as shot or positive, tone, colour, curves. Each negative keeps its own.")),
            )
            .child(
                TabItem::new()
                    .label("All negatives")
                    .tooltip(tip("What serves every negative in the list: the film base and the frame drawn, the colour layers, the clipping, where the files go")),
            )
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                this.tab = if *index == 0 { Tab::This } else { Tab::Roll };
                cx.notify();
            }));
        let body = match self.tab {
            Tab::This => self.render_this(cx).into_any_element(),
            Tab::Roll => self.render_roll(cx).into_any_element(),
        };
        v_flex()
            .w(px(360.))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme.border)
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
            .child(
                h_flex()
                    .gap_3()
                    .p_4()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        Button::new("copy-open")
                            .small()
                            .outline()
                            .icon(IconName::Copy)
                            .accessibility_label("Copy settings to others")
                            .disabled(!negative || self.room.negatives.len() < 2 || busy)
                            .tooltip("Copy settings of this negative to others: you choose what (tone, colour, curves, rotation, frame) and to which")
                            .on_click(cx.listener(|this, _, window, cx| this.open_copy(window, cx))),
                    )
                    .child(
                        Button::new("save-one")
                            .small()
                            .primary()
                            .flex_1()
                            .icon(IconName::Save)
                            .label("Save")
                            .disabled(!negative || busy)
                            .tooltip_with_action(
                                "Save a 16-bit TIFF of the negative shown, converted on the screen or not",
                                &SaveShown,
                                Some(CONTEXT),
                            )
                            .on_click(cx.listener(|this, _, window, cx| this.save_shown(window, cx))),
                    )
                    .when(sends, |row| {
                        row.child(
                            Button::new("send-one")
                                .small()
                                .outline()
                                .icon(IconName::Upload)
                                .label("Send to RollNote")
                                .disabled(!negative || busy)
                                .tooltip("Convert the negative shown as set on the screen and send it to its frame in the RollNote shoot picked in Scan. Nothing is saved.")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.send_shown_to_rollnote(window, cx)
                                })),
                        )
                    }),
            )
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
    ) -> Accordion {
        let open = !self.folded(name);
        let theme = cx.theme().colors;
        let title = h_flex()
            .id(SharedString::from(format!("fold-{name}")))
            .gap_3()
            .tooltip(tip(title_tip))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .when(!note.is_empty(), |t| {
                t.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(note),
                )
            });
        Accordion::new(SharedString::from(format!("accordion-{name}")))
            .bordered(false)
            .small()
            .item(|item| item.open(open).title(title).child(body))
            .on_toggle_click(cx.listener(move |this, open: &[usize], _, cx| {
                this.set_fold(name, !open.is_empty(), cx)
            }))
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
            .small()
            .child(
                Button::new("shown-shot")
                    .label("As shot")
                    .selected(!converted)
                    .disabled(!negative || room.busy)
                    .tooltip_with_action(
                        "The negative as it was shot. Hold B to see it over the positive.",
                        &ToggleConverted,
                        Some(CONTEXT),
                    ),
            )
            .child(
                Button::new("shown-positive")
                    .label("Positive")
                    .selected(converted)
                    .disabled(!negative || room.busy)
                    .tooltip_with_action(
                        "Converted to a positive, with what is set for it: then it can be adjusted",
                        &ToggleConverted,
                        Some(CONTEXT),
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
                            .disabled(locked || adjusted.is_empty())
                            .tooltip("Every adjustment and curve of the negative shown back to none")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.reset_adjustments(window, cx)
                            })),
                    ),
            )
            .when_some(self.histogram_shown(), |head, histogram| {
                let black = share(histogram.black);
                let white = share(histogram.white);
                head.child(
                    v_flex()
                        .id("histogram")
                        .gap_1p5()
                        .tooltip(tip("The frame's red, green and blue, from black at the left to white at the right, and the share of it clipped to black and to white"))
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
                    h_flex()
                        .gap_1p5()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(SelectableText::new("pick-hint-1", "Pick"))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .child(SelectableText::new("pick-hint-2", "Positive")),
                        )
                        .child(SelectableText::new("pick-hint-3", "to adjust it.")),
                )
            });

        let count = |n: usize| {
            if n > 0 {
                format!("{n} changed")
            } else {
                String::new()
            }
        };
        let tone_note = count(adjusted.changed(&Slider::TONE));
        let colour_note =
            count(adjusted.changed(&Slider::COLOUR) + usize::from(adjusted.black_and_white));
        let curves_note = count(adjusted.curves_changed());
        let tone = v_flex()
            .gap_3()
            .children(Slider::TONE.map(|s| self.adjust_row(s, locked, false, cx)));
        let grey = adjusted.black_and_white;
        let colour = v_flex()
            .gap_3()
            .child(
                div()
                    .id("adj-bw-row")
                    .tooltip(tip("No colour left at all, whatever cast the film has, and a grey TIFF. Warmth and tint then work as a coloured filter on the lens: they change how light each colour of the scene comes out in grey."))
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
                        .tooltip(tip(tip_text))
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
                    .child(row("m-black", "Black at", "Where black is set in each channel, from the shadows clipped", numbers(&r.levels.lo, 2)))
                    .child(row("m-white", "White at", "Where white is set in each channel, from the highlights clipped", numbers(&r.levels.hi, 2)))
                    .child(row(
                        "m-layers",
                        "Layers",
                        "Red's and blue's contrast as a share of green's: measured on this negative, or set for every negative",
                        format!("{}{}", numbers(&r.layers, 2), if r.layers_measured { "" } else { "  set" }),
                    ))
                    .into_any_element()
            }
        };

        v_flex()
            .gap_1p5()
            .child(head)
            .child(self.fold(
                "tone",
                "Tone",
                "Type a value or drag, from -100 to 100: 0 changes nothing. A double click on a slider, or the arrow beside it, puts it back.",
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
            ))
            .child(self.fold(
                "details",
                "Details",
                "What the conversion measured on this negative",
                String::new(),
                details,
                cx,
            ))
    }

    /// The histogram of the positive shown.
    fn histogram_shown(&self) -> Option<histogram::Histogram> {
        let made = self.made.as_ref()?;
        (Some(made.id) == self.room.current
            && self.room.converted.contains(&made.id)
            && made.report.is_some())
        .then(|| made.histogram.clone())
        .flatten()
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
                    .tooltip(tip(slider.tip()))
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
                    Input::new(field)
                        .xsmall()
                        .disabled(off)
                        .aria_label(format!("{}, from -100 to 100", slider.name())),
                ),
            )
            .child(
                Button::new(("adj-reset", index))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Undo2)
                    .disabled(off || value == 0)
                    .accessibility_label(format!("Reset {}", slider.name().to_lowercase()))
                    .tooltip("Back to 0")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.adjust_to(slider, 0.0, window, cx)
                    })),
            )
    }

    /// The curves: the channel picked, its curve drawn and edited with the pointer.
    fn render_curves(&self, locked: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let radius = cx.theme().radius;
        let adjusted = adjusted_of(&self.room);
        let grey = adjusted.black_and_white;
        let channel = self.curve_channel;
        let mut group = ButtonGroup::new("curve-channels").outline().xsmall();
        for c in Channel::ALL {
            group = group.child(
                Button::new(SharedString::from(format!("curve-{}", c.short())))
                    .label(c.short())
                    .selected(c == channel)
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
                            .tooltip("Straighten the curve picked: its points are removed")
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
        let mono = cx.theme().mono_font_family.clone();
        let room = &self.room;
        let current_frame = room.current.and_then(|id| room.frame_of(id));
        let own_frame = room.current.is_some_and(|id| room.frames.contains_key(&id));
        let drawn_row = |kind: Kind,
                         name: &'static str,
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
                        .w(px(80.))
                        .gap_3()
                        .text_sm()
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
                        .tooltip(tip(state_tip))
                        .child(SelectableText::new("state", state)),
                )
                .child(
                    Button::new(clear_id)
                        .ghost()
                        .xsmall()
                        .icon(IconName::X)
                        .accessibility_label(clear_label)
                        .disabled(!enabled)
                        .tooltip(clear_tip)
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
            .child(drawn_row(
                Kind::Base,
                "Base",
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
                        .disabled(!own_frame)
                        .tooltip("Every negative without a frame of its own takes the frame of the one shown")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.room.share_frame();
                            this.changed(window, cx);
                        })),
                ),
            )
            .child(
                div()
                    .id("crop-row")
                    .tooltip(tip("Keep only the frame in the TIFF files saved. Untick to save the whole picture."))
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
                .tooltip(tip(tip_text))
                .child(SelectableText::new("name", name))
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(input).small().disabled(disabled)),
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
                            .label("Keep these for all")
                            .disabled(room.busy || room.layers.is_some() || !measured)
                            .tooltip("The layers measured on the negative shown, kept for every negative")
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
                            .label("Measure on each")
                            .disabled(room.busy || room.layers.is_none())
                            .tooltip("Measure the layers on each negative again")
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

        let out_dir = self.out_dir(cx);
        let saving = v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        div()
                            .id("positives-path")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_family(mono)
                            .tooltip(tip(out_dir.clone()))
                            .child(SelectableText::new("path", short_path(&out_dir))),
                    )
                    .child(
                        Button::new("positives-browse")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Folder)
                            .accessibility_label("Change the folder")
                            .tooltip("Choose another folder, for the scans and the positives")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.pick_folder(window, cx)),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .id("convert-log")
                    .max_h(px(200.))
                    .overflow_y_scroll()
                    .gap_1p5()
                    .children(self.save_log.iter().enumerate().map(|(i, line)| {
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(SelectableText::new(("save-log", i), line.clone()))
                    })),
            );

        let layers_note = if room.layers.is_some() {
            "for all"
        } else {
            "auto"
        };
        v_flex()
            .gap_1p5()
            .child(self.fold(
                "drawn",
                "Drawn on the picture",
                "What is drawn on the picture with the tools beside it, and serves every negative",
                String::new(),
                drawn,
                cx,
            ))
            .child(self.fold(
                "layers",
                "Colour layers",
                "Each colour layer of the film has its own contrast. Red's and blue's, as a share of green's, are brought to green's so that a grey comes out grey in the mid-tones, not only in the black and the white. 1 changes nothing.",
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
                "Saved in",
                "16-bit TIFF files named after the RAW file (DSCF0012_positive.tif), in the same folder as the scans. Saving again replaces the file.",
                String::new(),
                saving,
                cx,
            ))
    }
}

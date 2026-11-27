//! The strip of negatives under the picture: a small picture of each, what was done to
//! it, and what acts on the ones selected.
use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ConvertView;
use super::room::plural;
use crate::darkroom::Added;

const TILE_W: f32 = 132.;
const THUMB_H: f32 = 88.;

impl ConvertView {
    pub(super) fn render_strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sends = self.sends_positives(cx);
        let theme = cx.theme().colors;
        let radius = cx.theme().radius;
        let room = &self.room;
        let picked = room.picked_ids();
        let count = room.negatives.len();
        let busy = room.busy;
        let back = !picked.is_empty() && picked.iter().all(|id| room.converted.contains(id));
        let others_picked = picked.iter().any(|&id| Some(id) != room.current);

        let head = h_flex()
            .gap_4()
            .px_4()
            .py_1p5()
            .min_h(px(36.))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(SelectableText::new(
                        "count",
                        if count > 0 {
                            plural(count, "negative")
                        } else {
                            "No negatives".to_string()
                        },
                    )),
            )
            .when(count >= 2, |head| {
                head.child(
                    Checkbox::new("pick-all")
                        .label("All")
                        .checked(!picked.is_empty() && picked.len() == count)
                        .indeterminate(!picked.is_empty() && picked.len() < count)
                        .disabled(busy)
                        .tooltip("Convert, Copy and Save then act on every negative")
                        .on_click(cx.listener(|this, on: &bool, window, cx| {
                            this.room.selected = if *on {
                                this.room.negatives.iter().map(|n| n.id).collect()
                            } else {
                                Default::default()
                            };
                            this.changed(window, cx);
                        })),
                )
            })
            .child(div().flex_1())
            .when(!picked.is_empty(), |head| {
                head.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(SelectableText::new("picked", format!("{} selected", picked.len()))),
                )
                .child(
                    Button::new("convert-many")
                        .xsmall()
                        .outline()
                        .icon(if back { IconName::Film } else { IconName::Contrast })
                        .label(if back { "Show as shot" } else { "Convert" })
                        .disabled(busy)
                        .tooltip("Turn the negatives selected into positives, or all back as shot")
                        .on_click(cx.listener(|this, _, window, cx| this.convert_many(window, cx))),
                )
                .child(
                    Button::new("copy-many")
                        .xsmall()
                        .outline()
                        .icon(IconName::Copy)
                        .accessibility_label("Copy settings to them")
                        .disabled(busy || !others_picked)
                        .tooltip("Copy settings of the negative shown to the ones selected: you choose what (tone, colour, curves, rotation, frame)")
                        .on_click(cx.listener(|this, _, window, cx| this.open_copy(window, cx))),
                )
            })
            .when(!picked.is_empty() || count >= 2, |head| {
                head.child(
                    Button::new("save-all")
                        .xsmall()
                        .outline()
                        .icon(IconName::Save)
                        .label(if picked.is_empty() {
                            format!("Save all {count}")
                        } else {
                            format!("Save {}", picked.len())
                        })
                        .disabled(busy)
                        .tooltip("Save a 16-bit TIFF of each, converted on the screen or not")
                        .on_click(cx.listener(|this, _, window, cx| this.save_all(window, cx))),
                )
            })
            .when(sends && count > 0, |head| {
                head.child(
                    Button::new("send-rollnote")
                        .xsmall()
                        .outline()
                        .icon(IconName::Upload)
                        .label(if picked.is_empty() {
                            "Send to RollNote".to_string()
                        } else {
                            format!("Send {} to RollNote", picked.len())
                        })
                        .disabled(busy)
                        .tooltip("Convert each as set on the screen and send it to its frame in the RollNote shoot picked in Scan. Nothing is saved.")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.send_all_to_rollnote(window, cx)
                        })),
                )
            });

        let add = Button::new("add-negatives")
            .outline()
            .icon(IconName::Plus)
            .accessibility_label("Add RAW files")
            .disabled(busy)
            .w(px(56.))
            .h(px(THUMB_H))
            .tooltip("Add RAW files, or drop them anywhere on the window. The files themselves are never changed.")
            .on_click(cx.listener(|this, _, window, cx| this.pick_files(window, cx)));
        let tiles = room
            .negatives
            .iter()
            .map(|n| self.render_tile(n, cx).into_any_element())
            .chain(room.loading.iter().enumerate().map(|(i, name)| {
                v_flex()
                    .id(("loading", i))
                    .w(px(TILE_W))
                    .flex_none()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .h(px(THUMB_H))
                            .justify_center()
                            .rounded(radius)
                            .bg(theme.muted)
                            .child(Spinner::new()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(SelectableText::new("name", format!("{name}: reading…"))),
                    )
                    .into_any_element()
            }));
        v_flex()
            .flex_none()
            .border_t_1()
            .border_color(theme.border)
            .child(head)
            .child(
                h_flex()
                    .id("negatives")
                    .items_start()
                    .gap_3()
                    .px_4()
                    .pb_4()
                    .overflow_x_scroll()
                    .track_scroll(&self.strip_scroll)
                    .child(add)
                    .children(tiles),
            )
    }

    fn render_tile(&self, n: &Added, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let radius = cx.theme().radius;
        let room = &self.room;
        let id = n.id;
        let current = room.current == Some(id);
        let selected = room.selected.contains(&id);
        let mut marks = Vec::new();
        if room.converted.contains(&id) {
            marks.push((IconName::Contrast, theme.foreground));
        }
        if room.adjusted_of(id) {
            marks.push((IconName::SlidersHorizontal, theme.warning));
        }
        if room.saved_of(id) {
            marks.push((IconName::Check, theme.success));
        }
        let tip: SharedString = format!("{} (← →)", room.tile_tip(n)).into();
        let thumb = self.thumbs.get(&id).and_then(|(_, p)| p.as_ref());
        let picture = h_flex()
            .id(("pick", id))
            .relative()
            .h(px(THUMB_H))
            .w_full()
            .justify_center()
            .rounded(radius)
            .overflow_hidden()
            .bg(theme.muted)
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .when_some(thumb, |pic, thumb| {
                pic.child(
                    img(thumb.image.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
            })
            .child(h_flex().absolute().bottom_1().right_1().gap_1().children(
                marks.into_iter().map(|(icon, colour)| {
                    div()
                        .p(px(2.))
                        .rounded(px(4.))
                        .bg(theme.background.opacity(0.85))
                        .child(Icon::new(icon).xsmall().text_color(colour))
                }),
            ))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let modifiers = event.modifiers();
                let add = modifiers.control || modifiers.platform;
                if let Some(show) = this.room.click(id, add, modifiers.shift) {
                    if this.room.current != Some(show) {
                        this.select(Some(show), window, cx);
                    }
                } else {
                    this.changed(window, cx);
                }
            }));
        v_flex()
            .id(("tile", id))
            .relative()
            .w(px(TILE_W))
            .flex_none()
            .gap_1p5()
            .p_1p5()
            .rounded(radius)
            .border_2()
            .border_color(if current {
                theme.primary
            } else {
                transparent_black()
            })
            .when(selected, |tile| tile.bg(theme.accent))
            .child(picture)
            .child(
                h_flex()
                    .gap_1p5()
                    .child(
                        Checkbox::new(("select", id))
                            .checked(selected)
                            .disabled(room.busy)
                            .accessibility_label(format!("Select {}", n.name))
                            .tooltip("Select it: Convert, Copy adjustments and Save then act on every negative selected")
                            .on_click(cx.listener(move |this, on: &bool, window, cx| {
                                if *on {
                                    this.room.selected.insert(id);
                                } else {
                                    this.room.selected.remove(&id);
                                }
                                this.changed(window, cx);
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .truncate()
                            .when(current, |name| name.font_weight(FontWeight::SEMIBOLD))
                            .child(SelectableText::new("name", n.name.clone())),
                    )
                    .child(
                        Button::new(("remove", id))
                            .ghost()
                            .xsmall()
                            .icon(IconName::X)
                            .disabled(room.busy)
                            .accessibility_label(format!("Remove {}", n.name))
                            .tooltip("Remove it from the list. The file itself is not touched.")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.remove_negative(id, window, cx)
                            })),
                    ),
            )
    }
}

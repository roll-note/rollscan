//! The strip of negatives under the picture: a small picture of each, what was done to
//! it, and which are selected for the right panel's buttons to act on.
use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ConvertView;
use super::room::plural;
use crate::app::tips::Tip as _;
use crate::darkroom::Added;

/// What the strip takes besides its pictures: its title line, its padding, and each
/// picture's frame, checkbox and name.
const STRIP_CHROME: f32 = 100.;
/// A picture's width over its height, a negative's with a little room.
const THUMB_RATIO: f32 = 1.5;

/// How big a picture of the strip is, for the strip's height: its height, and its tile's
/// width.
fn tile_size(height: f32) -> (f32, f32) {
    let thumb_h = (height - STRIP_CHROME).max(24.);
    (thumb_h, thumb_h * THUMB_RATIO + 16.)
}

impl ConvertView {
    /// The strip, `height` high: its pictures as big as it allows.
    pub(super) fn render_strip(
        &self,
        height: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (thumb_h, tile_w) = tile_size(height);
        let theme = cx.theme().colors;
        let radius = cx.theme().radius;
        let room = &self.room;
        let picked = room.picked_ids();
        let count = room.negatives.len();
        let busy = room.busy;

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
                        .tip("Select every negative: the buttons under the right panel then act on all of them")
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
            .when(!picked.is_empty(), |head| {
                head.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(SelectableText::new("picked", format!("{} selected", picked.len()))),
                )
            });

        let add = Button::new("add-negatives")
            .outline()
            .icon(IconName::Plus)
            .accessibility_label("Add RAW files")
            .disabled(busy)
            .w(px(56.))
            // as tall as the negatives beside it, the strip's row stretching it; alone, a
            // small picture's height
            .h_auto()
            .min_h(px(thumb_h))
            .tip("Add RAW files, or drop them anywhere on the window. The files themselves are never changed.")
            .on_click(cx.listener(|this, _, window, cx| this.pick_files(window, cx)));
        let tiles = room
            .negatives
            .iter()
            .map(|n| self.render_tile(n, height, cx).into_any_element())
            .chain(room.loading.iter().enumerate().map(|(i, name)| {
                v_flex()
                    .id(("loading", i))
                    .w(px(tile_w))
                    .flex_none()
                    .gap_1p5()
                    // a negative's frame, so the pictures line up
                    .p_1p5()
                    .border_2()
                    .border_color(transparent_black())
                    .child(
                        h_flex()
                            .h(px(thumb_h))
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
            .size_full()
            .border_t_1()
            .border_color(theme.border)
            .child(head)
            .child(
                h_flex()
                    .id("negatives")
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .gap_3()
                    .px_4()
                    .pb_4()
                    .overflow_x_scroll()
                    .track_scroll(&self.strip_scroll)
                    .child(add)
                    .children(tiles),
            )
    }

    fn render_tile(
        &self,
        n: &Added,
        height: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (thumb_h, tile_w) = tile_size(height);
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
            .h(px(thumb_h))
            .w_full()
            .justify_center()
            .rounded(radius)
            .overflow_hidden()
            .bg(theme.muted)
            .cursor_pointer()
            .tip(tip)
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
            .w(px(tile_w))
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
                            .tip("Select it: the buttons under the right panel then act on every negative selected")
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
                            .accessibility_label(format!("Remove {}", n.name)).tip("Remove it from the list. The file itself is not touched.")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.remove_negative(id, window, cx)
                            })),
                    ),
            )
    }
}

//! The filmstrip under the picture: each frame the latest scan saved, as it was shot,
//! the newest last. A negative opens in Convert at a click; a slide in the system's
//! picture viewer.
use std::path::PathBuf;

use gpui_kit::base::SelectableText;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::pixels::Picture;
use super::{ScanEvent, ScanView};
use crate::app::tips::Tip as _;
use crate::camera::has_extension;
use crate::detect::Polarity;

/// What the strip takes besides its pictures: its title line, its padding, and each
/// picture's frame and name.
const STRIP_CHROME: f32 = 74.;
/// A picture's width over its height, a 36 × 24 frame with a little gap.
const THUMB_RATIO: f32 = 1.6;

/// A frame in the strip.
pub(super) struct Shot {
    pub n: u32,
    pub files: Vec<PathBuf>,
    pub thumb: Option<Picture>,
}

impl Shot {
    /// The file a click opens: the RAW file of a negative, else the JPEG.
    fn opens(&self, negative: bool) -> Option<&PathBuf> {
        let jpeg = |f: &&PathBuf| has_extension(f, &["jpg", "jpeg"]);
        if negative {
            self.files.iter().find(|f| !jpeg(f))
        } else {
            self.files.iter().find(jpeg).or(self.files.first())
        }
    }

    fn name(&self) -> String {
        self.files
            .first()
            .and_then(|f| f.file_stem())
            .map_or_else(|| format!("{:02}", self.n), |s| s.to_string_lossy().into())
    }
}

impl ScanView {
    /// The strip read again from the session: the frames it has that the strip hasn't
    /// yet, or all of them when a new scan began. One read at a time.
    pub(super) fn read_strip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.strip_reading {
            self.strip_again = true;
            return;
        }
        self.strip_reading = true;
        let have: Vec<u32> = self.strip.iter().map(|shot| shot.n).collect();
        let read = self.backend.run(cx, move |backend| {
            let saved = backend.session.saved();
            let same_scan =
                saved.len() >= have.len() && saved.iter().zip(&have).all(|(shot, n)| shot.n == *n);
            let from = if same_scan { have.len() } else { 0 };
            let new: Vec<Shot> = saved[from..]
                .iter()
                .map(|shot| Shot {
                    n: shot.n,
                    files: shot.files.clone(),
                    thumb: shot
                        .thumb
                        .as_ref()
                        .and_then(|jpeg| Picture::from_jpeg(jpeg).ok()),
                })
                .collect();
            Ok((same_scan, new))
        });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.strip_reading = false;
                if let Ok((same_scan, new)) = read {
                    if !same_scan {
                        for shot in this.strip.drain(..) {
                            if let Some(thumb) = shot.thumb {
                                let _ = window.drop_image(thumb.image);
                            }
                        }
                    }
                    if !new.is_empty() {
                        this.strip.extend(new);
                        this.strip_scroll.scroll_to_item(this.strip.len() - 1);
                    }
                    cx.notify();
                }
                if std::mem::take(&mut this.strip_again) {
                    this.read_strip(window, cx);
                }
            });
        })
        .detach();
    }

    /// The strip, `height` high: its pictures as big as it allows.
    pub(super) fn render_strip(
        &self,
        polarity: Polarity,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let negative = polarity == Polarity::Negative;
        let count = self.strip.len();
        let thumb_h = (height - STRIP_CHROME).max(24.);
        let tile_w = thumb_h * THUMB_RATIO + 12.;
        let head = h_flex()
            .h(px(32.))
            .px_4()
            .gap_3()
            .text_sm()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(SelectableText::new(
                        "strip-count",
                        match count {
                            0 => "No frames yet".to_string(),
                            1 => "1 frame scanned".to_string(),
                            n => format!("{n} frames scanned"),
                        },
                    )),
            )
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(SelectableText::new(
                        "strip-hint",
                        if count == 0 {
                            "Each frame the scan saves shows here."
                        } else if negative {
                            "Click one to convert it."
                        } else {
                            "Click one to open it."
                        },
                    )),
            );
        let newest = self.strip.last().map(|shot| shot.n);
        let tiles = self.strip.iter().map(|shot| {
            let opens = shot.opens(negative).cloned();
            let name = shot.name();
            let tip = match (&opens, negative) {
                (None, _) => format!("{name}: no file to open"),
                (Some(_), true) => format!("{name}: open it in Convert"),
                (Some(_), false) => format!("{name}: open it in your picture viewer"),
            };
            v_flex()
                .id(("shot", shot.n as usize))
                .w(px(tile_w))
                .flex_none()
                .gap_1()
                .p_1()
                .rounded(theme.radius)
                .border_2()
                .border_color(if Some(shot.n) == newest {
                    theme.primary
                } else {
                    transparent_black()
                })
                .when(opens.is_some(), |tile| {
                    tile.cursor_pointer().hover(|tile| tile.bg(theme.secondary))
                })
                .tip(tip)
                .child(
                    h_flex()
                        .h(px(thumb_h))
                        .w_full()
                        .justify_center()
                        .rounded(theme.radius)
                        .overflow_hidden()
                        .bg(rgb(crate::app::theme::VIEWER))
                        .when_some(shot.thumb.as_ref(), |pic, thumb| {
                            pic.child(
                                img(thumb.image.clone())
                                    .size_full()
                                    .object_fit(ObjectFit::Contain),
                            )
                        }),
                )
                .child(
                    div()
                        .px_0p5()
                        .text_xs()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(name),
                )
                .when_some(opens, |tile, path| {
                    tile.on_click(cx.listener(move |_, _, _, cx| {
                        if negative {
                            cx.emit(ScanEvent::OpenFrame(path.clone()));
                        } else {
                            cx.open_with_system(&path);
                        }
                    }))
                })
        });
        v_flex()
            .size_full()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(head)
            .child(
                h_flex()
                    .id("scan-strip")
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .gap_2()
                    .px_4()
                    .pb_2()
                    .overflow_x_scroll()
                    .track_scroll(&self.strip_scroll)
                    .children(tiles),
            )
    }
}

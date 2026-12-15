//! The right panel: the scan. How far it is, what is ready for it (with the button that
//! does what is missing), Start or Stop, what the app is doing, and what it did.
use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::status::Snapshot;
use super::texts::{self, Fix, NoteKind};
use super::{CONTEXT, Controls, Refresh, ScanEvent, ScanView, StartScan, StopScan};
use crate::app::tips::Tip as _;

/// A title across the panel, as the left panel's groups have.
fn heading(id: &'static str, text: &'static str, cx: &App) -> Div {
    h_flex()
        .h(px(44.))
        .flex_none()
        .px_5()
        .border_b_1()
        .border_color(cx.theme().border)
        .font_weight(FontWeight::SEMIBOLD)
        .child(SelectableText::new(id, text))
}

impl ScanView {
    pub(super) fn render_right(
        &self,
        snap: &Snapshot,
        controls: Controls,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let (now, of, full) = texts::counter(snap);
        let cal = texts::calibration_info(snap);
        let ready = texts::ready_items(snap, &cal)
            .into_iter()
            .enumerate()
            .map(|(i, item)| {
                let fix = item.fix.map(|fix| {
                    let button = Button::new(("fix", i)).outline().small().flex_none();
                    match fix {
                        Fix::Refresh => button
                            .label("Refresh")
                            .disabled(!controls.refresh)
                            .tip_keys("Look for the camera and the scanner again", &Refresh, CONTEXT)
                            .on_click(cx.listener(|this, _, window, cx| this.refresh(window, cx))),
                        Fix::Calibrate => button
                            .label("Calibrate")
                            .disabled(!controls.calibrate)
                            .tip("Load a strip with a frame roughly centred, then measure the film's base and a frame")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.calibrate(window, cx)),
                            ),
                    }
                });
                h_flex()
                    .gap_2p5()
                    .items_start()
                    .text_sm()
                    .text_color(if item.ok {
                        theme.muted_foreground
                    } else {
                        theme.foreground
                    })
                    .child(
                        Icon::new(if item.ok {
                            IconName::Check
                        } else {
                            IconName::CircleAlert
                        })
                        .small()
                        .mt_0p5()
                        .flex_none()
                        .text_color(if item.ok {
                            theme.success
                        } else {
                            theme.warning
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(SelectableText::new(("ready", i), item.text)),
                    )
                    .children(fix)
            });

        let note = self.note(snap).map(|(text, kind)| {
            let (icon, colour) = match kind {
                NoteKind::Info => (IconName::Info, theme.info),
                NoteKind::Busy => (IconName::LoaderCircle, theme.primary),
                NoteKind::Warn => (IconName::TriangleAlert, theme.warning),
                NoteKind::Error => (IconName::CircleAlert, theme.danger),
            };
            h_flex()
                .gap_3()
                .items_start()
                .p_3()
                .rounded(theme.radius)
                .border_1()
                .border_color(colour.opacity(0.4))
                .bg(colour.opacity(0.08))
                .text_sm()
                .child(
                    Icon::new(icon)
                        .small()
                        .mt_0p5()
                        .flex_none()
                        .text_color(colour),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(SelectableText::new("note", text)),
                )
        });

        let scanned = snap.scanned_negatives;
        let scan_button = if controls.scan_shown {
            Button::new("scan")
                .primary()
                .large()
                .w_full()
                .icon(IconName::Play)
                .label("Start scan")
                .disabled(!controls.scan)
                .tip_keys(
                    "Center, shoot and advance, frame after frame",
                    &StartScan,
                    CONTEXT,
                )
                .on_click(cx.listener(|this, _, window, cx| this.scan(window, cx)))
        } else {
            Button::new("stop")
                .danger()
                .large()
                .w_full()
                .icon(IconName::Square)
                .label("Stop scan")
                .tip_keys("Stop after the frame being shot", &StopScan, CONTEXT)
                .on_click(cx.listener(|this, _, window, cx| this.stop(window, cx)))
        };

        let log = v_flex()
            .id("activity")
            .flex_1()
            .min_h(px(96.))
            .overflow_y_scroll()
            .track_scroll(&self.log_scroll)
            .px_5()
            .py_4()
            .gap_2()
            .text_sm()
            .text_color(theme.muted_foreground)
            .when(self.log.is_empty(), |log| {
                log.child(SelectableText::new("activity-none", "Nothing yet."))
            })
            .children(self.log.iter().enumerate().map(|(i, line)| {
                div()
                    .when(i + 1 == self.log.len(), |last| {
                        last.text_color(theme.foreground)
                    })
                    .child(SelectableText::new(("activity", i), line.clone()))
            }));

        v_flex()
            .w(px(300.))
            .flex_none()
            .h_full()
            .child(heading("scan-title", "Scan", cx))
            .child(
                v_flex()
                    .flex_none()
                    .px_5()
                    .py_4()
                    .gap_4()
                    .child(
                        v_flex()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_baseline()
                                    .gap_2p5()
                                    .child(
                                        div()
                                            .text_3xl()
                                            .font_family(theme.mono_font_family.clone())
                                            .child(SelectableText::new("counter-now", now)),
                                    )
                                    .child(
                                        div()
                                            .text_color(theme.muted_foreground)
                                            .child(SelectableText::new("counter-of", of)),
                                    ),
                            )
                            .child(Progress::new("scan-progress").value(full * 100.0)),
                    )
                    .child(v_flex().gap_2().children(ready))
                    .child(scan_button)
                    .children(note)
                    .when(controls.scan_shown && scanned > 0, |panel| {
                        panel.child(
                            Button::new("to-convert")
                                .outline()
                                .w_full()
                                .icon(IconName::Film)
                                .label(texts::to_convert_text(scanned))
                                .tip("Opens Convert with the RAW files of this scan")
                                .on_click(
                                    cx.listener(|_, _, _, cx| cx.emit(ScanEvent::OpenConvert)),
                                ),
                        )
                    }),
            )
            .child(heading("activity-title", "Activity", cx).border_t_1())
            .child(log)
    }

    /// The status note: the session's, or the camera being set up.
    fn note(&self, snap: &Snapshot) -> Option<(String, NoteKind)> {
        if self.setting_up_camera {
            return Some((
                "Setting up the camera: accept Windows' administrator prompt".into(),
                NoteKind::Busy,
            ));
        }
        texts::status_note(snap)
    }
}

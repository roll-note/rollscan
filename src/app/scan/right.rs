//! The right panel: the scan. How far it is, what is ready for it, Start or Stop, what
//! the app is doing, and what it did.
use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::status::Snapshot;
use super::texts::{self, NoteKind};
use super::{CONTEXT, Controls, ScanEvent, ScanView, StartScan, StopScan};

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
        let ready =
            texts::ready_items(snap, &cal)
                .into_iter()
                .enumerate()
                .map(|(i, (ok, text))| {
                    h_flex()
                        .gap_3()
                        .items_start()
                        .text_sm()
                        .text_color(if ok {
                            theme.muted_foreground
                        } else {
                            theme.foreground
                        })
                        .child(
                            Icon::new(if ok {
                                IconName::Check
                            } else {
                                IconName::CircleAlert
                            })
                            .small()
                            .mt_0p5()
                            .flex_none()
                            .text_color(if ok {
                                theme.success
                            } else {
                                theme.warning
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(SelectableText::new(("ready", i), text)),
                        )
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
                .tooltip_with_action(
                    "Center, shoot and advance, frame after frame",
                    &StartScan,
                    Some(CONTEXT),
                )
                .on_click(cx.listener(|this, _, window, cx| this.scan(window, cx)))
        } else {
            Button::new("stop")
                .danger()
                .large()
                .w_full()
                .icon(IconName::Square)
                .label("Stop scan")
                .tooltip_with_action("Stop after the frame being shot", &StopScan, Some(CONTEXT))
                .on_click(cx.listener(|this, _, window, cx| this.stop(window, cx)))
        };

        let log = v_flex()
            .id("activity")
            .flex_1()
            .min_h(px(96.))
            .overflow_y_scroll()
            .track_scroll(&self.log_scroll)
            .gap_1p5()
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
            .p_5()
            .gap_5()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(SelectableText::new("scan-title", "Scan")),
            )
            .child(
                v_flex()
                    .gap_3()
                    .child(
                        h_flex()
                            .items_baseline()
                            .gap_3()
                            .child(
                                div()
                                    .text_3xl()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_color(theme.primary)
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
            .child(v_flex().gap_1p5().children(ready))
            .child(scan_button)
            .children(note)
            .when(controls.scan_shown && scanned > 0, |panel| {
                panel.child(
                    Button::new("to-convert")
                        .outline()
                        .w_full()
                        .icon(IconName::Film)
                        .label(texts::to_convert_text(scanned))
                        .tooltip("Opens Convert with the RAW files of this scan")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(ScanEvent::OpenConvert))),
                )
            })
            .child(
                div()
                    .pt_4()
                    .border_t_1()
                    .border_color(theme.border)
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(SelectableText::new("activity-title", "Activity")),
            )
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

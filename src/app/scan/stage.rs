//! The middle: the picture (the live view with its marks, or the latest still), what
//! covers it when needed (the empty state, the zoom, a paused scan), the calibration's
//! first step, and the film's controls under it.
use gpui_kit::assets::IconName;
use gpui_kit::base::{Selectable as _, SelectableText};
use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::empty::{
    Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::panels;
use super::super::picture::{MAX_ZOOM, Zoom};
use super::super::pixels::Picture;
use super::super::status::Snapshot;
use super::overlay::{self, Colour, Found, Mark};
use super::texts::{self, BaseStep};
use super::{
    Back, CONTEXT, CheckFraming, Controls, Drag, Forward, FrameBack, FrameForward, Move, ScanView,
    ToggleMarks, ZoomFit, ZoomIn, ZoomOut,
};
use crate::app::theme::{self, Picked as _};
use crate::app::tips::Tip as _;
use crate::session::Area;

/// What the picture is drawn with, taken out of the view for the frame being drawn.
struct Scene {
    picture: Option<Picture>,
    found: Option<Found>,
    picked: Option<Area>,
    zoom: Zoom,
    /// The live view shows no new frames: dimmed.
    held: bool,
    drawing: bool,
    panning: bool,
}

impl ScanView {
    pub(super) fn render_stage(
        &mut self,
        snap: &Snapshot,
        controls: Controls,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let shown = self.picture.is_some();
        let picture_area = div()
            .relative()
            .flex_1()
            .min_h(px(256.))
            .rounded(cx.theme().radius_lg)
            .overflow_hidden()
            .border_1()
            .border_color(cx.theme().border)
            .bg(rgb(theme::VIEWER))
            .child(self.render_picture(cx))
            .when(!shown, |area| area.child(self.render_empty(snap, cx)))
            .when_some(
                self.live_note.clone().filter(|_| snap.live),
                |area, note| {
                    area.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .max_w(px(320.))
                                    .px_4()
                                    .py_3()
                                    .rounded(cx.theme().radius)
                                    .bg(gpui_kit::black().opacity(0.7))
                                    .text_color(gpui_kit::white())
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_center()
                                    .child(SelectableText::new("live-note", note)),
                            ),
                    )
                },
            )
            .when(
                shown && self.marks_shown && self.showing_live && snap.waiting.is_none(),
                |area| {
                    area.child(
                        div()
                            .absolute()
                            .left_2()
                            .bottom_2()
                            .px_2()
                            .py_1()
                            .rounded(cx.theme().radius)
                            .bg(gpui_kit::black().opacity(0.6))
                            .child(legend(cx)),
                    )
                },
            )
            .when_some(snap.waiting.clone(), |area, waiting| {
                area.child(self.render_pause(&waiting, cx))
            });

        // what was found in the frame, said and coloured, with the frame being scanned
        let found = self
            .found
            .as_ref()
            .filter(|_| self.showing_live && self.live_status.is_some())
            .map(|found| {
                !found.base_out_of_date && !matches!(found.status.as_str(), "none" | "empty")
            });
        let theme = cx.theme();
        let scanning = snap
            .progress
            .filter(|_| texts::scanning(snap))
            .map(|p| snap.settings.start.saturating_add(p.n));
        let status = h_flex()
            .flex_1()
            .min_w(px(160.))
            .gap_2()
            .text_sm()
            .when_some(scanning, |line, n| {
                line.child(
                    div()
                        .flex_none()
                        .px_2()
                        .py_0p5()
                        .rounded(theme.radius)
                        .bg(theme.secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("Frame {n}")),
                )
            })
            .when_some(found, |line, found| {
                line.child(div().size(px(8.)).flex_none().rounded_full().bg(if found {
                    theme.success
                } else {
                    theme.warning
                }))
            })
            .when(snap.live, |line| {
                line.child(div().min_w_0().truncate().child(SelectableText::new(
                    "live-status",
                    self.live_status.clone().unwrap_or_default(),
                )))
            });
        let view = h_flex()
            .flex_none()
            .ml_auto()
            .justify_end()
            .gap_2()
            .when(shown, |tools| {
                tools
                    .child(
                        Button::new("marks")
                            .ghost()
                            .small()
                            .icon(IconName::Crosshair)
                            .label("Marks")
                            .picked(self.marks_shown, cx)
                            .tip_keys(
                                "Show or hide what the scanner found: the gaps, the frame's center, the middle of the picture",
                                &ToggleMarks,
                                CONTEXT,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_marks(cx))),
                    )
                    .child(self.render_zoom_tools(cx))
            })
            .child(panels::toggles(
                self.shown,
                ("the settings at the left", "the scan's panel at the right"),
                CONTEXT,
                cx,
                ScanView::toggle_panel,
            ));
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .child(picture_area)
            .when_some(self.base_step, |stage, step| {
                stage.child(self.render_base_step(step, snap, cx))
            })
            .child(
                h_flex()
                    .min_h(px(40.))
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_2()
                    .child(status)
                    .child(self.render_toolbar(controls, cx))
                    .child(view),
            )
    }

    fn render_picture(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let scene = Scene {
            picture: self.picture.clone(),
            found: self
                .found
                .clone()
                .filter(|_| self.showing_live && self.marks_shown),
            picked: self
                .picked
                .filter(|_| self.base_step == Some(BaseStep::Base)),
            zoom: self.zoom,
            held: self.showing_live && self.live_note.is_some(),
            drawing: self.drawing(cx),
            panning: matches!(self.drag, Some(Drag::Pan(_))),
        };
        let place = self.place.clone();
        let view = cx.entity().downgrade();
        canvas(
            move |bounds, window, _| {
                place.set(bounds);
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, _| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    paint_scene(&scene, bounds, window);
                });
                if scene.drawing && scene.found.is_some() {
                    window.set_cursor_style(CursorStyle::Crosshair, &hitbox);
                } else if scene.panning {
                    window.set_cursor_style(CursorStyle::ClosedHand, &hitbox);
                } else if scene.zoom.is_zoomed() {
                    window.set_cursor_style(CursorStyle::OpenHand, &hitbox);
                }

                // the pointer on the picture: zoom, drag, draw (followed outside it too
                // once pressed, as a captured pointer is)
                let (down, wheel) = (view.clone(), view.clone());
                let pressed = hitbox.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble
                        && e.button == MouseButton::Left
                        && pressed.is_hovered(window)
                    {
                        let _ = down.update(cx, |this, cx| {
                            this.press(e.position, e.click_count, window, cx)
                        });
                    }
                });
                let moved = view.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble
                        && moved
                            .upgrade()
                            .is_some_and(|view| view.read(cx).drag.is_some())
                    {
                        let _ = moved.update(cx, |this, cx| this.drag_to(e.position, window, cx));
                    }
                });
                let released = view;
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble
                        && released
                            .upgrade()
                            .is_some_and(|view| view.read(cx).drag.is_some())
                    {
                        let _ =
                            released.update(cx, |this, cx| this.release(e.position, window, cx));
                    }
                });
                window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && hitbox.is_hovered(window) {
                        cx.stop_propagation();
                        let _ = wheel.update(cx, |this, cx| {
                            if this.picture.is_some() {
                                this.zoom.wheel(e.delta, e.position, this.place.get());
                                cx.notify();
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    /// Where a point of the window is on the detector's picture, kept on it.
    fn detector_at(&self, at: Point<Pixels>) -> Option<(usize, usize)> {
        let (picture, found) = (self.picture.as_ref()?, self.found.as_ref()?);
        let (w, h) = (picture.w as f32, picture.h as f32);
        let (x, y) = self.zoom.picture_at(self.place.get(), w, h, at);
        Some(overlay::detector_pixel(
            (x * found.w / w, y * found.h / h),
            found.w,
            found.h,
        ))
    }

    fn press(
        &mut self,
        at: Point<Pixels>,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        if self.picture.is_none() {
            return;
        }
        if self.drawing(cx) {
            if let Some(start) = self.detector_at(at) {
                self.drag = Some(Drag::Draw(start));
                self.picked = Some(overlay::area_between(start, start));
            }
        } else if clicks == 2 {
            self.zoom.toggle(at, self.place.get());
        } else if self.zoom.is_zoomed() {
            self.drag = Some(Drag::Pan(at));
        }
        cx.notify();
    }

    fn drag_to(&mut self, at: Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        match self.drag {
            Some(Drag::Pan(from)) => {
                self.zoom.pan(at - from, self.place.get());
                self.drag = Some(Drag::Pan(at));
            }
            Some(Drag::Draw(start)) => {
                if let Some(to) = self.detector_at(at) {
                    self.picked = Some(overlay::area_between(start, to));
                }
            }
            None => return,
        }
        cx.notify();
    }

    fn release(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.drag_to(at, window, cx);
        if matches!(self.drag.take(), Some(Drag::Draw(_)))
            && !self.picked.is_some_and(overlay::is_drawn)
        {
            self.picked = None; // a click, not a rectangle
        }
        cx.notify();
    }

    fn render_empty(&self, snap: &Snapshot, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, text, set_up) = texts::empty_texts(snap);
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p_8()
            .child(
                Empty::new()
                    .header(
                        EmptyHeader::new()
                            .media(
                                EmptyMedia::new()
                                    .with_variant(EmptyMediaVariant::Icon)
                                    .child(Icon::new(IconName::Film)),
                            )
                            .title(
                                EmptyTitle::new().child(SelectableText::new("empty-title", title)),
                            )
                            .description(
                                EmptyDescription::new()
                                    .max_w(px(340.))
                                    .child(SelectableText::new("empty-text", text)),
                            ),
                    )
                    .when(set_up, |empty| {
                        empty.content(
                            EmptyContent::new().child(
                                Button::new("set-up-camera")
                                    .primary()
                                    .label("Set up the camera")
                                    .disabled(!snap.idle() || self.setting_up_camera)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.set_up_camera(window, cx)
                                    })),
                            ),
                        )
                    }),
            )
    }

    fn render_zoom_tools(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let z = self.zoom.z;
        h_flex()
            .flex_none()
            .gap_0p5()
            .p_0p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                Button::new("zoom-out")
                    .ghost()
                    .small()
                    .icon(IconName::Minus)
                    .disabled(z <= 1.0)
                    .tip_keys("Zoom out", &ZoomOut, CONTEXT)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_by(Zoom::zoom_out, cx))),
            )
            .child(
                Button::new("zoom-reset")
                    .ghost()
                    .small()
                    .min_w(px(60.))
                    .label(self.zoom.percent())
                    .selected(self.zoom.is_zoomed())
                    .tip_keys("Show the whole picture", &ZoomFit, CONTEXT)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.zoom_by(|zoom, place| zoom.to(1.0, None, place), cx)
                    })),
            )
            .child(
                Button::new("zoom-in")
                    .ghost()
                    .small()
                    .icon(IconName::Plus)
                    .disabled(z >= MAX_ZOOM)
                    .tip_keys("Zoom in", &ZoomIn, CONTEXT)
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_by(Zoom::zoom_in, cx))),
            )
    }

    /// A scan waiting for the user: over the bottom of the picture, which stays in view.
    fn render_pause(
        &self,
        waiting: &super::super::status::Waiting,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let (title, text, shoot) = texts::pause_texts(waiting);
        h_flex()
            .id("pause")
            .absolute()
            .left_3()
            .right_3()
            .bottom_3()
            .gap_4()
            .p_4()
            .rounded(theme.radius)
            .border_1()
            .border_l_4()
            .border_color(theme.warning)
            .bg(theme.background.opacity(0.92))
            .occlude()
            .child(Icon::new(IconName::TriangleAlert).text_color(theme.warning))
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(220.))
                    .text_sm()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SelectableText::new("pause-title", title)),
                    )
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(SelectableText::new("pause-text", text)),
                    ),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        Button::new("shoot")
                            .primary()
                            .label(shoot)
                            .on_click(cx.listener(|this, _, window, cx| this.shoot(window, cx))),
                    )
                    .child(
                        Button::new("pause-stop")
                            .danger()
                            .label("Stop scan")
                            .on_click(cx.listener(|this, _, window, cx| this.stop(window, cx))),
                    ),
            )
    }

    /// The step before a calibration. The film's base is measured in a blank frame, or in
    /// a gap drawn on the live view, or not at all; then a frame with a picture is
    /// calibrated on.
    fn render_base_step(
        &self,
        step: BaseStep,
        snap: &Snapshot,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let busy = texts::busy(snap) || texts::scanning(snap);
        let asking = step == BaseStep::Base;
        let actions = h_flex()
            .flex_wrap()
            .gap_3()
            .when(asking, |actions| {
                actions
                    .child(
                        Button::new("base-blank")
                            .outline()
                            .small()
                            .label("Measure this blank frame")
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.ask(
                                    |backend| backend.session.measure_film_base(None),
                                    window,
                                    cx,
                                )
                            })),
                    )
                    .when(snap.live, |actions| {
                        actions.child(
                            Button::new("base-picked")
                                .outline()
                                .small()
                                .label("Measure what I drew")
                                .disabled(busy || self.picked.is_none())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(area) = this.picked {
                                        this.ask(
                                            move |backend| {
                                                backend.session.measure_film_base(Some(area))
                                            },
                                            window,
                                            cx,
                                        )
                                    }
                                })),
                        )
                    })
                    .child(
                        Button::new("base-skip")
                            .ghost()
                            .small()
                            .label("Skip: learn it while scanning")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.base_step = Some(BaseStep::Frame);
                                cx.notify();
                            })),
                    )
            })
            .when(!asking, |actions| {
                actions.child(
                    Button::new("base-go")
                        .primary()
                        .small()
                        .label("Calibrate")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_base_step();
                            this.start("calibrate", window, cx);
                        })),
                )
            })
            .child(
                Button::new("base-cancel")
                    .ghost()
                    .small()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_base_step();
                        this.ask(|backend| backend.session.forget_film_base(), window, cx);
                    })),
            );
        v_flex()
            .gap_3()
            .p_4()
            .rounded(theme.radius)
            .border_1()
            .border_l_4()
            .border_color(theme.primary)
            .bg(theme.secondary)
            .text_sm()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(SelectableText::new("base-title", texts::base_title(step))),
            )
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(SelectableText::new(
                        "base-text",
                        texts::base_text(step, snap.live),
                    )),
            )
            .when(!asking, |step| {
                step.child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(SelectableText::new(
                            "base-result",
                            texts::base_result(snap.measured_base),
                        )),
                )
            })
            .child(actions)
    }

    fn render_toolbar(&self, controls: Controls, cx: &mut Context<Self>) -> impl IntoElement {
        let off = !controls.move_film;
        let mm = self.step_mm;
        let arrow =
            |id: &'static str, icon: IconName, how: Move| {
                Button::new(id).ghost().icon(icon).disabled(off).on_click(
                    cx.listener(move |this, _, window, cx| this.move_film(how, window, cx)),
                )
            };
        let steps = ButtonGroup::new("steps")
            .outline()
            .small()
            .disabled(off)
            .children(texts::STEPS_MM.iter().map(|&step| {
                Button::new(SharedString::from(format!("step-{step}")))
                    .label(texts::step_label(step))
                    .picked(step == mm, cx)
                    .tip(format!("Move {step} mm at a time (↑ ↓)"))
            }))
            .on_click(cx.listener(|this, picked: &Vec<usize>, _, cx| {
                if let Some(&mm) = picked.first().and_then(|&i| texts::STEPS_MM.get(i)) {
                    this.pick_step(mm, cx);
                }
            }));
        let transport = h_flex()
            .gap_1p5()
            .p_1p5()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                arrow("frame-back", IconName::ChevronFirst, Move::Frame(-1)).tip_keys(
                    "Back one frame",
                    &FrameBack,
                    CONTEXT,
                ),
            )
            .child(
                arrow("step-back", IconName::ChevronLeft, Move::Step(-1)).tip_keys(
                    format!("Back {mm} mm"),
                    &Back,
                    CONTEXT,
                ),
            )
            .child(steps)
            .child(
                div()
                    .px_1p5()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(SelectableText::new("step-unit", "mm")),
            )
            .child(
                arrow("step-forward", IconName::ChevronRight, Move::Step(1)).tip_keys(
                    format!("Forward {mm} mm"),
                    &Forward,
                    CONTEXT,
                ),
            )
            .child(
                arrow("frame-forward", IconName::ChevronLast, Move::Frame(1)).tip_keys(
                    "Forward one frame",
                    &FrameForward,
                    CONTEXT,
                ),
            );
        h_flex()
            .flex_wrap()
            .justify_center()
            .gap_4()
            .child(transport)
            .when(controls.test_shot_shown, |bar| {
                bar.child(
                    Button::new("test-shot")
                        .outline()
                        .icon(IconName::CircleDot)
                        .label("Check framing")
                        .disabled(!controls.test_shot)
                        .tip_keys(
                            "Take a picture and show what the scanner finds in it",
                            &CheckFraming,
                            CONTEXT,
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.start("test_shot", window, cx)),
                        ),
                )
            })
    }
}

/// What the marks on the picture mean.
fn legend(cx: &App) -> impl IntoElement {
    let key = |swatch: Div, text: &'static str| {
        h_flex()
            .gap_1p5()
            .child(swatch)
            .child(SelectableText::new(text, text))
    };
    let swatch = || div().w(px(14.)).rounded(px(2.));
    h_flex()
        .flex_wrap()
        .justify_center()
        .gap_5()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(key(
            swatch()
                .h(px(8.))
                .border_2()
                .border_color(rgb(Colour::Gap.rgb())),
            "Gaps between frames",
        ))
        .child(key(
            swatch().h(px(2.)).bg(rgb(Colour::Frame.rgb())),
            "Frame center",
        ))
        .child(key(
            swatch().h(px(1.)).bg(rgb(Colour::Middle.rgb())),
            "Middle of the picture",
        ))
}

/// The picture, zoomed as asked, with the live view's marks over it.
fn paint_scene(scene: &Scene, place: Bounds<Pixels>, window: &mut Window) {
    let Some(picture) = &scene.picture else {
        return;
    };
    let (w, h) = (picture.w as f32, picture.h as f32);
    let shown = scene.zoom.placed(place, w, h);
    let _ = window.paint_image(
        place,
        shown,
        Corners::default(),
        picture.image.clone(),
        0,
        false,
    );
    if scene.held {
        window.paint_quad(fill(shown, gpui_kit::black().opacity(0.6)));
    }
    let Some(found) = &scene.found else {
        return;
    };
    if found.w <= 0.0 || found.h <= 0.0 {
        return;
    }
    let (sw, sh): (f32, f32) = (shown.size.width.into(), shown.size.height.into());
    let (sx, sy) = (sw / found.w, sh / found.h);
    // the marks' widths are the camera picture's pixels, as on a still
    let width = |w_px: f32| px((w_px * sw / w).max(1.0));
    let x_at = |x: f32| shown.origin.x + px(x * sx);
    let y_at = |y: f32| shown.origin.y + px(y * sy);
    for mark in overlay::marks(found, scene.picked) {
        match mark {
            Mark::Band {
                x0,
                x1,
                colour,
                width: w_px,
            } => {
                let bounds = Bounds::from_corners(
                    point(x_at(x0), shown.origin.y),
                    point(x_at(x1), shown.origin.y + shown.size.height),
                );
                window.paint_quad(quad(
                    bounds,
                    px(0.),
                    transparent_black(),
                    width(w_px),
                    rgb(colour.rgb()),
                    BorderStyle::Solid,
                ));
            }
            Mark::Line {
                x,
                colour,
                width: w_px,
            } => {
                let line = width(w_px);
                window.paint_quad(fill(
                    Bounds::new(
                        point(x_at(x) - line / 2., shown.origin.y),
                        size(line, shown.size.height),
                    ),
                    rgb(colour.rgb()),
                ));
            }
            Mark::Rect {
                x0,
                x1,
                y0,
                y1,
                colour,
                width: w_px,
            } => {
                let line = width(w_px);
                let half = line / 2.;
                let bounds = Bounds::from_corners(
                    point(x_at(x0) - half, y_at(y0) - half),
                    point(x_at(x1) + half, y_at(y1) + half),
                );
                window.paint_quad(quad(
                    bounds,
                    px(0.),
                    transparent_black(),
                    line,
                    rgb(colour.rgb()),
                    BorderStyle::Solid,
                ));
            }
        }
    }
}

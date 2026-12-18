//! The picture of the negative shown, with what is drawn on it, the tools beside it, the
//! toolbar under it (the zoom among them), and what the app says over it. Before and after
//! shows the negative as shot and its positive either side of a line, and the clipping and
//! the grid are painted over the picture, placed exactly as it is.
use gpui_kit::assets::IconName;
use gpui_kit::base::{Selectable as _, SelectableText};
use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::select::Select;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::geometry::{self, Grip};
use super::grid;
use super::room::{Pick, Tool};
use super::{
    CONTEXT, ConvertView, CropView, DrawBase, DrawFrame, DrawGreys, Drawing, GridClockwise,
    GridColour, GridFitFrame, GridMirrored, Kind, MoveTool, PickBlack, PickGrey, PickGrid,
    PickWhite, PictureOnly, Say, ShowClipping, SplitView, ToggleGrid, TurnLeft, TurnRight, ZoomIn,
    ZoomOut, ZoomReset,
};
use crate::app::alert;
use crate::app::panels;
use crate::app::picture::MAX_ZOOM;
use crate::app::pixels::Picture;
use crate::app::theme::{self, Picked as _};
use crate::app::tips::Tip as _;

/// The colours of what is drawn: the film's base, the frame, the greys.
pub fn drawn_colour(kind: Kind) -> Hsla {
    match kind {
        Kind::Base => rgb(0xffd60a).into(),
        Kind::Frame => rgb(0x30d158).into(),
        Kind::Greys | Kind::Picked(_) => rgb(0x64d2ff).into(),
    }
}

/// A small square of a colour, standing for what is drawn in it.
pub fn key_square(kind: Kind) -> Div {
    div()
        .size(px(12.))
        .flex_none()
        .rounded(px(2.))
        .border_2()
        .border_color(drawn_colour(kind))
}

/// What a pointer over a rectangle that can be moved looks like: the picture shown a
/// quarter turned has the picture's sides at the screen's ends.
fn grip_cursor(grip: Option<&Grip>, turned: bool) -> CursorStyle {
    let Some(grip) = grip else {
        return CursorStyle::Crosshair;
    };
    if grip.moves {
        return CursorStyle::OpenHand;
    }
    let [l, r, t, b] = grip.edges;
    let (down_right, up_right) = (
        CursorStyle::ResizeUpLeftDownRight,
        CursorStyle::ResizeUpRightDownLeft,
    );
    if (l && t) || (r && b) {
        return if turned { up_right } else { down_right };
    }
    if (r && t) || (l && b) {
        return if turned { down_right } else { up_right };
    }
    if (l || r) != turned {
        CursorStyle::ResizeLeftRight
    } else {
        CursorStyle::ResizeUpDown
    }
}

/// What the canvas needs to paint the picture.
struct Scene {
    image: std::sync::Arc<RenderImage>,
    shown: geometry::Shown,
    cropped: bool,
    /// Rectangles of the RAW file, their colour, and whether they are being drawn.
    outlines: Vec<(geometry::Area, Hsla, bool)>,
    /// In before and after, the negative as shot, at the left of the line, which is at
    /// this share of the place's width.
    before: Option<(std::sync::Arc<RenderImage>, f32)>,
    /// The clipped pixels, painted over the picture.
    overlay: Option<std::sync::Arc<RenderImage>>,
    /// The grid, when it shows, and the rectangle of the RAW file it covers (the whole
    /// picture shown when none).
    grid: Option<(grid::Grid, Option<geometry::Area>)>,
    cursor: CursorStyle,
}

/// How near the line of before and after a press takes hold of it.
const DIVIDER_GRIP: f32 = 8.;

impl ConvertView {
    /// Where the picture is drawn in `place`, and how the negative is shown in it.
    fn placed(&self, place: Bounds<Pixels>) -> Option<(geometry::Shown, Bounds<Pixels>)> {
        let shown = self.shown()?;
        let (w, h) = shown.size();
        Some((shown, self.zoom.placed(place, w, h)))
    }

    /// The pixel of the RAW file under a point of the window.
    fn negative_at(&self, place: Bounds<Pixels>, at: Point<Pixels>) -> Option<(usize, usize)> {
        let (shown, placed) = self.placed(place)?;
        let u = f32::from(at.x - placed.origin.x) / f32::from(placed.size.width).max(1.0);
        let v = f32::from(at.y - placed.origin.y) / f32::from(placed.size.height).max(1.0);
        Some(shown.pixel_at(u, v))
    }

    /// What a pointer at `at` would take hold of: the rectangle of the tool picked, its
    /// edges caught within a few pixels of the screen.
    fn grip_at(&self, place: Bounds<Pixels>, at: Point<Pixels>) -> Option<Grip> {
        let tool = self.room.tool;
        let area = self.room.drawn_area(tool)?;
        let (shown, placed) = self.placed(place)?;
        let xy = self.negative_at(place, at)?;
        // turned, its width is shown upright
        let across = if shown.turns % 2 == 1 {
            placed.size.height
        } else {
            placed.size.width
        };
        let near = 8.0 * shown.w as f32 / f32::from(across).max(1.0);
        geometry::grip_at(area, xy, near)
    }

    /// In before and after, once the negative as shot is ready: the picture drawn at the
    /// left of the line.
    pub(super) fn split_before(&self) -> Option<&Picture> {
        if !self.split_shown() {
            return None;
        }
        let (_, turns, shot) = self.drawn_picture()?;
        let id = self.room.current?;
        let key = (id, turns, self.room.angle_of(id));
        (!shot && self.shot_key == Some(key))
            .then_some(())
            .and(self.shot.as_ref())
    }

    /// Whether a point is on the line of before and after, near enough to drag it.
    fn on_divider(&self, place: Bounds<Pixels>, at: Point<Pixels>) -> bool {
        let x = f32::from(place.origin.x) + f32::from(place.size.width) * self.split_at;
        self.split_before().is_some()
            && place.contains(&at)
            && (f32::from(at.x) - x).abs() <= DIVIDER_GRIP
    }

    fn cursor_at(&self, place: Bounds<Pixels>, at: Point<Pixels>) -> CursorStyle {
        if self.split_drag || self.on_divider(place, at) {
            return CursorStyle::ResizeLeftRight;
        }
        if self.panning.is_some() {
            return CursorStyle::ClosedHand;
        }
        if self.space_held || self.room.hand_tool() {
            return if self.zoom.is_zoomed() {
                CursorStyle::OpenHand
            } else {
                CursorStyle::Arrow
            };
        }
        if self.room.picking.is_some() {
            return CursorStyle::Crosshair;
        }
        if self.room.busy || self.room.shows_crop() {
            return CursorStyle::Arrow;
        }
        let turned = self
            .room
            .current
            .is_some_and(|id| self.room.turns_of(id) % 2 == 1);
        grip_cursor(self.grip_at(place, at).as_ref(), turned)
    }

    fn pointer_down(
        &mut self,
        place: Bounds<Pixels>,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        let at = event.position;
        // the line of before and after is dragged, whatever tool is picked
        if event.button == MouseButton::Left && self.on_divider(place, at) {
            self.split_drag = true;
            cx.notify();
            return;
        }
        // Space held, or the middle button, drags the picture around when it is zoomed
        // in: a press then draws nothing; with Move picked, a plain drag does too
        let left = event.button == MouseButton::Left;
        if event.button == MouseButton::Middle
            || (left && (self.space_held || self.room.hand_tool()))
        {
            if left && self.room.hand_tool() && event.click_count == 2 {
                // with Move picked, a double click zooms in where it points, or back out
                self.zoom.toggle(at, place);
            }
            self.panning = Some(at);
            cx.notify();
            return;
        }
        if !left
            || self.room.current.is_none()
            || self.room.busy
            || (self.room.shows_crop() && self.room.picking.is_none())
        {
            return;
        }
        let Some(from) = self.negative_at(place, at) else {
            return;
        };
        let kind = match self.room.picking {
            Some(pick) => Kind::Picked(pick),
            None => match self.room.tool {
                Tool::Base => Kind::Base,
                Tool::Frame => Kind::Frame,
                Tool::Greys => Kind::Greys,
                Tool::Hand => return,
            },
        };
        let grip = if self.room.picking.is_some() {
            None
        } else {
            self.grip_at(place, at)
        };
        self.drawing = Some(Drawing {
            kind,
            from,
            area: None,
            grip,
        });
    }

    /// The rectangle being drawn follows the pointer.
    fn draw_to(&mut self, place: Bounds<Pixels>, at: Point<Pixels>) {
        let Some(to) = self.negative_at(place, at) else {
            return;
        };
        let Some(negative) = self.room.current_negative() else {
            return;
        };
        let size = (negative.w, negative.h);
        let shape = self.room.frame_shape;
        if let Some(drawing) = &mut self.drawing {
            drawing.area = Some(geometry::dragged(
                drawing.from,
                to,
                drawing.grip.as_ref(),
                drawing.kind == Kind::Frame,
                shape,
                size,
            ));
        }
    }

    fn pointer_move(
        &mut self,
        place: Bounds<Pixels>,
        event: &MouseMoveEvent,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        if self.split_drag {
            if event.pressed_button.is_none() {
                self.split_drag = false;
            } else {
                let x = f32::from(event.position.x - place.origin.x);
                self.split_at = (x / f32::from(place.size.width).max(1.0)).clamp(0.02, 0.98);
            }
            cx.notify();
            return;
        }
        if let Some(from) = self.panning {
            if event.pressed_button.is_none() {
                self.panning = None;
            } else {
                self.zoom.pan(event.position - from, place);
                self.panning = Some(event.position);
            }
            cx.notify();
            return;
        }
        if self.drawing.is_some() {
            self.draw_to(place, event.position);
            cx.notify();
            return;
        }
        if hovered {
            let cursor = self.cursor_at(place, event.position);
            if cursor != self.cursor {
                self.cursor = cursor;
                cx.notify();
            }
        }
    }

    fn pointer_up(
        &mut self,
        place: Bounds<Pixels>,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.split_drag {
            self.split_drag = false;
            cx.notify();
            return;
        }
        if self.panning.take().is_some() {
            cx.notify();
            return;
        }
        if self.drawing.is_none() {
            return;
        }
        self.draw_to(place, event.position);
        let Some(Drawing {
            kind,
            from,
            area,
            grip,
        }) = self.drawing.take()
        else {
            return;
        };
        let Some(negative) = self.room.current_negative().cloned() else {
            return;
        };
        let size = (negative.w, negative.h);
        let area = area.unwrap_or([from.0, from.0, from.1, from.1]);
        let mut picked = area;
        if let Some(grip) = grip {
            // taken hold of and let go where it was: nothing changes
            if area == grip.area {
                cx.notify();
                return;
            }
        } else if geometry::is_click(area, size) {
            if kind == Kind::Frame {
                cx.notify();
                return;
            }
            picked = geometry::square_around(area, size);
        }
        let id = negative.id;
        match kind {
            Kind::Picked(Pick::Grey) => self.pick_neutral(id, picked, window, cx),
            Kind::Picked(Pick::Black) => self.pick_point(id, picked, false, window, cx),
            Kind::Picked(Pick::White) => self.pick_point(id, picked, true, window, cx),
            Kind::Greys => {
                self.room.drawn(Tool::Greys, picked);
                self.changed(window, cx);
                self.solve_layers(id, window, cx);
            }
            Kind::Base | Kind::Frame => {
                let tool = if kind == Kind::Base {
                    Tool::Base
                } else {
                    Tool::Frame
                };
                self.room.drawn(tool, picked);
                self.changed(window, cx);
                if self.room.converted.contains(&id) {
                    self.develop(window, cx);
                } else if kind == Kind::Base {
                    self.measure_base(id, window, cx);
                }
            }
        }
    }

    /// What the canvas paints now.
    fn scene(&self) -> Option<Scene> {
        let (picture, _, _) = self.drawn_picture()?;
        let shown = self.shown()?;
        let id = self.room.current?;
        let cropped = self.room.shows_crop();
        let mut outlines = Vec::new();
        if !cropped {
            let drawn = self
                .drawing
                .as_ref()
                .filter(|d| d.area.is_some())
                .map(|d| d.kind);
            if let Some(frame) = self.room.frame_of(id)
                && drawn != Some(Kind::Frame)
            {
                outlines.push((frame, drawn_colour(Kind::Frame), false));
            }
            if let Some(base) = self.room.base.as_ref().filter(|b| b.from == Some(id))
                && drawn != Some(Kind::Base)
            {
                outlines.push((base.area, drawn_colour(Kind::Base), false));
            }
            if let Some(greys) = self.room.greys.as_ref().filter(|g| g.from == id) {
                for &area in &greys.areas {
                    outlines.push((area, drawn_colour(Kind::Greys), false));
                }
            }
            if let Some(drawing) = &self.drawing
                && let Some(area) = drawing.area
            {
                outlines.push((area, drawn_colour(drawing.kind), true));
            }
        }
        // over the frame, or the one being drawn, which it follows; cropped, what is shown
        // is the frame already
        let grid = self.grid.shown.then(|| {
            let area = if !cropped && self.grid.fit_frame {
                self.drawing
                    .as_ref()
                    .filter(|d| d.kind == Kind::Frame)
                    .and_then(|d| d.area)
                    .or_else(|| self.room.frame_of(id))
            } else {
                None
            };
            (self.grid, area)
        });
        Some(Scene {
            image: picture.image.clone(),
            shown,
            cropped,
            outlines,
            before: self
                .split_before()
                .map(|shot| (shot.image.clone(), self.split_at)),
            overlay: self.overlay_shown().map(|o| o.image.clone()),
            grid,
            cursor: self.cursor,
        })
    }

    /// The picture, painted, and what the pointer does on it.
    fn render_canvas(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let scene = self.scene();
        let zoom = self.zoom;
        let view = cx.entity();
        canvas(
            move |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |place, hitbox, window, cx| {
                view.update(cx, |this, _| this.place = place);
                if let Some(scene) = scene {
                    window.with_content_mask(Some(ContentMask { bounds: place }), |window| {
                        paint_scene(&scene, zoom, place, window);
                    });
                    window.set_cursor_style(scene.cursor, &hitbox);
                }
                let down = view.clone();
                let hovered = hitbox.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && hovered.is_hovered(window) {
                        down.update(cx, |this, cx| this.pointer_down(place, e, window, cx));
                    }
                });
                let moved = view.clone();
                let hovered = hitbox.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let over = hovered.is_hovered(window);
                        moved.update(cx, |this, cx| this.pointer_move(place, e, over, cx));
                    }
                });
                let up = view.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        up.update(cx, |this, cx| this.pointer_up(place, e, window, cx));
                    }
                });
                let wheel = view;
                window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && hitbox.is_hovered(window) {
                        wheel.update(cx, |this, cx| {
                            if this.picture_shown() {
                                this.zoom.wheel(e.delta, e.position, place);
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

    /// The picture with its tools, or what to do when there is none.
    pub(super) fn render_stage(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let radius = cx.theme().radius;
        let radius_lg = cx.theme().radius_lg;
        let negative = self.room.current_negative().cloned();
        let as_shot = self.drawn_picture().is_some_and(|(_, _, shot)| shot);
        let mut stage = div()
            .id("picture")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(rgb(theme::VIEWER))
            .child(self.render_canvas(cx));
        if negative.is_none() {
            stage = stage.child(
                v_flex()
                    .absolute()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .px_10()
                    .child(Icon::new(IconName::Film).size(px(40.)).text_color(theme.muted_foreground))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SelectableText::new("empty-title", "No negative yet")),
                    )
                    .child(
                        div()
                            .max_w(px(460.))
                            .text_center()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(SelectableText::new("empty-hint", "Add the RAW files of a colour negative, shot on the scanner, or drop them on the window. Each one shows here as it was shot, until it is converted.")),
                    )
                    .child(
                        Button::new("add-negatives-empty")
                            .primary()
                            .small()
                            .icon(IconName::Plus)
                            .label("Add RAW files")
                            .disabled(self.room.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.pick_files(window, cx))),
                    ),
            );
        }
        // the tools beside the picture keep the window's height for it; what the app says
        // floats over its bottom, the place and look of the window's alerts
        if let Some((text, kind)) = self.said.clone() {
            let (icon, edge) = match kind {
                Say::Info => (
                    Icon::new(IconName::Info)
                        .text_color(theme.info)
                        .into_any_element(),
                    theme.info,
                ),
                Say::Busy => (Spinner::new().small().into_any_element(), theme.border),
                Say::Error => (
                    Icon::new(IconName::CircleX)
                        .text_color(theme.danger)
                        .into_any_element(),
                    theme.danger,
                ),
            };
            stage = stage.child(
                h_flex()
                    .absolute()
                    .bottom_6()
                    .left_0()
                    .right_0()
                    .justify_center()
                    .child(
                        h_flex()
                            .gap_3()
                            .px_4()
                            .py_3p5()
                            .w(px(alert::WIDTH))
                            .max_w(relative(0.9))
                            .rounded(radius_lg)
                            .border_2()
                            .border_color(edge)
                            .bg(theme.popover)
                            .shadow_lg()
                            .text_sm()
                            .child(icon)
                            // a long line wraps inside the box
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(SelectableText::new("said", text)),
                            ),
                    ),
            );
        }
        if negative.is_none() {
            return v_flex().flex_1().min_h_0().child(stage);
        }
        // before and after: which is which, at the top corners
        if self.split_before().is_some() {
            let chip = |text: &'static str| {
                div()
                    .px_2()
                    .py_0p5()
                    .rounded(radius)
                    .bg(theme.background.opacity(0.85))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text)
            };
            stage = stage
                .child(div().absolute().top_3().left_3().child(chip("Before")))
                .child(div().absolute().top_3().right_3().child(chip("After")));
        }
        let toolbar = self.render_toolbar(as_shot, cx);
        // the picture alone: the tools beside it go, their keys still work
        let rail = (!self.picture_only).then(|| self.render_rail(cx));
        h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .children(rail)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(stage)
                    .child(toolbar),
            )
    }

    /// Under the picture, as a photo editor has it: the frame's shape while drawing a
    /// frame, what is shown, before and after, the clipping, the zoom and the panels. Never
    /// on the picture: its edges stay in view and can be drawn on.
    fn render_toolbar(&self, as_shot: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().colors;
        let radius = cx.theme().radius;
        let converted = self.room.is_converted(self.room.current);
        let shape_shown = self.room.tool == Tool::Frame && !self.room.shows_crop();
        h_flex()
            .id("toolbar")
            .flex_none()
            .h(px(40.))
            .px_3()
            .gap_2()
            .items_center()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_sm()
            .when(shape_shown, |bar| {
                bar.child(
                    h_flex()
                        .id("frame-shape")
                        .gap_3()
                        .items_center()
                        .tip("The frame's shape: a film format's, either way round, or free. A frame already drawn takes it, kept inside and centred.")
                        .child(SelectableText::new("label", "Shape"))
                        .child(div().w(px(200.)).child(Select::new(&self.shape).small())),
                )
            })
            .when(as_shot, |bar| {
                bar.child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded(radius)
                        .bg(theme.muted)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("As shot"),
                )
            })
            .child(div().flex_1())
            .child(
                Button::new("split-view")
                    .ghost()
                    .small()
                    .icon(IconName::Columns2)
                    .label("Before / after")
                    .picked(self.split, cx)
                    .disabled(!converted && !self.split)
                    .tip_keys(
                        "Before and after: the negative as shot at the left of a line, its positive at the right, placed alike. Drag the line to move it; V or Esc leaves.",
                        &SplitView,
                        CONTEXT,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_split(window, cx))),
            )
            .child(
                Button::new("show-clipping")
                    .ghost()
                    .small()
                    .icon(IconName::TriangleAlert)
                    .label("Clipping")
                    .picked(self.clipping, cx)
                    .tip_keys(
                        "Show the clipping: highlights at white in a channel painted red, shadows at black painted blue",
                        &ShowClipping,
                        CONTEXT,
                    )
                    .on_click(
                        cx.listener(|this, _, window, cx| this.toggle_clipping(window, cx)),
                    ),
            )
            .child(self.render_grid_buttons(cx))
            .child(self.render_zoom(cx))
            .when(!self.picture_only, |bar| {
                bar.child(panels::toggles(
                    self.shown,
                    ("the presets", "the panel at the right"),
                    CONTEXT,
                    cx,
                    ConvertView::toggle_panel,
                ))
            })
            .child(
                Button::new("picture-only")
                    .ghost()
                    .small()
                    .icon(if self.picture_only {
                        IconName::Minimize
                    } else {
                        IconName::Maximize
                    })
                    .accessibility_label(if self.picture_only {
                        "Show the panels again"
                    } else {
                        "Show the picture alone"
                    })
                    .picked(self.picture_only, cx)
                    .tip_keys(
                        if self.picture_only {
                            "Show the panels again (Esc too)"
                        } else {
                            "Show the picture alone, full screen: no panels, no strip, no tools"
                        },
                        &PictureOnly,
                        CONTEXT,
                    )
                    .on_click(
                        cx.listener(|this, _, window, cx| this.toggle_picture_only(window, cx)),
                    ),
            )
    }

    /// Beside the picture: what a click on it does, and the negative's turn.
    fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let room = &self.room;
        let locked = !room.is_converted(room.current) || room.busy;
        let tools = [
            (
                Tool::Hand,
                "draw-hand",
                "Move: nothing is drawn. Drag the picture around once zoomed in; the wheel zooms where it points, a double click zooms in or back out.",
                &MoveTool as &dyn Action,
            ),
            (
                Tool::Base,
                "draw-base",
                "Film base: click on bare film, in a gap between frames or on the rebate, or drag a rectangle there. Measured once, it serves every negative here, so they must be of the same film.",
                &DrawBase,
            ),
            (
                Tool::Frame,
                "draw-frame",
                "Frame: drag a rectangle just inside the frame, without rebate, gaps or film holder. The black and white points are measured there, and it is what Crop keeps. The first one drawn serves every negative.",
                &DrawFrame,
            ),
            (
                Tool::Greys,
                "draw-greys",
                "Greys: click on things that were grey in the scene (a grey card, a wall, a cloud, asphalt). The colour layers are solved from them, for every negative. More, from dark to light, give a surer result.",
                &DrawGreys,
            ),
        ];
        let mut group = ButtonGroup::new("draw")
            .outline()
            .small()
            .layout(Axis::Vertical);
        for (tool, id, tip, action) in tools {
            // the same square for each, whether it shows an icon or a colour
            let button = Button::new(id)
                .size_8()
                .picked(room.tool == tool, cx)
                .tip_keys(tip, action, CONTEXT);
            let button = match tool {
                Tool::Hand => button.icon(IconName::Hand).accessibility_label("Move"),
                Tool::Base => button.child(key_square(Kind::Base)),
                Tool::Frame => button.child(key_square(Kind::Frame)),
                Tool::Greys => button.child(key_square(Kind::Greys)),
            };
            group = group.child(button);
        }
        let no_turn = room.current.is_none() || room.busy;
        let crop_off = room.current.and_then(|id| room.frame_of(id)).is_none();
        v_flex()
            .flex_none()
            .items_center()
            .gap_3()
            .p_3()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(group.on_click(cx.listener(|this, picked: &Vec<usize>, window, cx| {
                let tool = match picked.first() {
                    Some(1) => Tool::Base,
                    Some(2) => Tool::Frame,
                    Some(3) => Tool::Greys,
                    _ => Tool::Hand,
                };
                this.room.tool = tool;
                this.changed(window, cx);
            })))
            .child(
                Button::new("pick-grey")
                    .ghost()
                    .small()
                    .size_8()
                    .icon(IconName::Target)
                    .picked(room.picking == Some(Pick::Grey), cx)
                    .disabled(locked)
                    .accessibility_label("Pick a grey").tip_keys("Pick a grey: then click on something that was grey in the scene, and warmth and tint are set to make it grey. Esc stops.", &PickGrey, CONTEXT)
                    .on_click(cx.listener(|this, _, window, cx| this.start_pick(Pick::Grey, window, cx))),
            )
            .child(
                Button::new("pick-black")
                    .ghost()
                    .small()
                    .size_8()
                    .icon(IconName::Moon)
                    .picked(room.picking == Some(Pick::Black), cx)
                    .disabled(locked)
                    .accessibility_label("Pick the black point").tip_keys("Pick the black point: then click on the darkest part of the picture, which should be black. Each channel's black point is set from it, so it comes out neutral. Esc stops.", &PickBlack, CONTEXT)
                    .on_click(cx.listener(|this, _, window, cx| this.start_pick(Pick::Black, window, cx))),
            )
            .child(
                Button::new("pick-white")
                    .ghost()
                    .small()
                    .size_8()
                    .icon(IconName::Sun)
                    .picked(room.picking == Some(Pick::White), cx)
                    .disabled(locked)
                    .accessibility_label("Pick the white point").tip_keys("Pick the white point: then click on the brightest part of the picture, which should be white. Each channel's white point is set from it, so it comes out neutral. Esc stops.", &PickWhite, CONTEXT)
                    .on_click(cx.listener(|this, _, window, cx| this.start_pick(Pick::White, window, cx))),
            )
            .child(
                Button::new("turn-left")
                    .ghost()
                    .small()
                    .size_8()
                    .icon(IconName::RotateCcw)
                    .disabled(no_turn)
                    .accessibility_label("Turn left").tip_keys("Turn a quarter left, on the screen and in the saved file. What is drawn turns with it.", &TurnLeft, CONTEXT)
                    .on_click(cx.listener(|this, _, window, cx| this.turn(-1, window, cx))),
            )
            .child(
                Button::new("turn-right")
                    .ghost()
                    .small()
                    .size_8()
                    .icon(IconName::RotateCw)
                    .disabled(no_turn)
                    .accessibility_label("Turn right").tip_keys("Turn a quarter right, on the screen and in the saved file. What is drawn turns with it.", &TurnRight, CONTEXT)
                    .on_click(cx.listener(|this, _, window, cx| this.turn(1, window, cx))),
            )
            .child(
                Button::new("crop-view")
                    .ghost()
                    .small()
                    .size_8()
                    .icon(IconName::Crop)
                    .picked(room.shows_crop(), cx)
                    .disabled(crop_off)
                    .accessibility_label("Show only the frame").tip_keys("Crop: show only the frame, as it is saved. Press again to draw on the whole picture.", &CropView, CONTEXT)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_crop_view(window, cx))),
            )
    }

    /// In the toolbar: the grid shown or not, and its menu, which opens upwards.
    fn render_grid_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let grid = self.grid;
        let focus = self.focus_handle.clone();
        h_flex()
            .items_center()
            .child(
                Button::new("show-grid")
                    .ghost()
                    .small()
                    .icon(IconName::Grid3x3)
                    .label("Grid")
                    .picked(grid.shown, cx)
                    .tip_keys(
                        "A grid over the picture, to compose and straighten by: over the frame, or the whole picture. O shows the next one.",
                        &ToggleGrid,
                        CONTEXT,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_grid(|g| g.shown = !g.shown, cx)
                    })),
            )
            .child(
                Button::new("grid-options")
                    .ghost()
                    .small()
                    .icon(IconName::ChevronDown)
                    .accessibility_label("The grid's kind, colour and way round")
                    .tip("Which grid, its colour, which way round, and what it covers")
                    .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, window, cx| {
                        let mut menu = menu.action_context(focus.clone());
                        for kind in grid::Kind::ALL {
                            menu = menu.menu_with_check(
                                kind.name(),
                                grid.kind == kind,
                                Box::new(PickGrid(kind)),
                            );
                        }
                        menu.separator()
                            .menu_with_check_and_disabled(
                                "Clockwise",
                                grid.clockwise,
                                Box::new(GridClockwise),
                                !grid.kind.turns(),
                            )
                            .menu_with_check_and_disabled(
                                "Mirrored",
                                grid.mirrored,
                                Box::new(GridMirrored),
                                !grid.kind.mirrors(),
                            )
                            .separator()
                            .submenu("Colour", window, cx, move |mut menu, _, _| {
                                for colour in grid::Colour::ALL {
                                    menu = menu.menu_with_check(
                                        colour.name(),
                                        grid.colour == colour,
                                        Box::new(GridColour(colour)),
                                    );
                                }
                                menu
                            })
                            .separator()
                            .menu_with_check(
                                "Fit the frame",
                                grid.fit_frame,
                                Box::new(GridFitFrame),
                            )
                    }),
            )
    }

    /// In the bar over the picture, at its right: zoom out, the zoom (a click shows the
    /// whole picture), zoom in.
    fn render_zoom(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let shown = self.picture_shown();
        h_flex()
            .gap_0p5()
            .p_0p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .child(
                Button::new("zoom-out")
                    .ghost()
                    .small()
                    .icon(IconName::Minus)
                    .accessibility_label("Zoom out")
                    .disabled(!shown || !self.zoom.is_zoomed())
                    .tip_keys("Zoom out", &ZoomOut, CONTEXT)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.zoom.zoom_out(this.place);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("zoom-reset")
                    .ghost()
                    .small()
                    .min_w(px(60.))
                    .label(self.zoom.percent())
                    .selected(self.zoom.is_zoomed())
                    .disabled(!shown)
                    .tip_keys(
                        "Show the whole picture. The wheel zooms where it points; Space held, or the middle button, drags the picture.",
                        &ZoomReset,
                        CONTEXT,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.zoom = crate::app::picture::Zoom::FIT;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("zoom-in")
                    .ghost()
                    .small()
                    .icon(IconName::Plus)
                    .accessibility_label("Zoom in")
                    .disabled(!shown || self.zoom.z >= MAX_ZOOM)
                    .tip_keys("Zoom in", &ZoomIn, CONTEXT)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.zoom.zoom_in(this.place);
                        cx.notify();
                    })),
            )
    }
}

/// The picture where the zoom puts it in `place`, cropped to the frame when asked, the
/// clipping over it, the negative as shot at the left of the line in before and after, and
/// the rectangles drawn on it. Each picture is placed the same, so they line up.
fn paint_scene(
    scene: &Scene,
    zoom: crate::app::picture::Zoom,
    place: Bounds<Pixels>,
    window: &mut Window,
) {
    let (w, h) = scene.shown.size();
    let placed = zoom.placed(place, w, h);
    let in_placed = |[u0, u1, v0, v1]: [f32; 4]| {
        let (pw, ph): (f32, f32) = (placed.size.width.into(), placed.size.height.into());
        Bounds::new(
            point(placed.origin.x + px(u0 * pw), placed.origin.y + px(v0 * ph)),
            size(px((u1 - u0) * pw), px((v1 - v0) * ph)),
        )
    };
    // cropped, the whole picture is placed so that its frame fills what is shown
    let image_bounds = if scene.cropped {
        let whole = [0, scene.shown.w, 0, scene.shown.h];
        in_placed(scene.shown.area_in_view(whole))
    } else {
        placed
    };
    let shown = placed.intersect(&place);
    // before and after: the place cut in two at the line
    let split = scene.before.as_ref().map(|(_, at)| {
        let x = place.size.width * *at;
        let left = Bounds::new(place.origin, size(x, place.size.height));
        let right = Bounds::new(
            point(place.origin.x + x, place.origin.y),
            size(place.size.width - x, place.size.height),
        );
        (left, right)
    });
    let after = split.map_or(shown, |(_, right)| shown.intersect(&right));
    let paint =
        |window: &mut Window, bounds: Bounds<Pixels>, image: &std::sync::Arc<RenderImage>| {
            let _ = window.paint_image(
                bounds,
                image_bounds,
                Corners::default(),
                image.clone(),
                0,
                false,
            );
        };
    paint(window, after, &scene.image);
    if let Some(overlay) = &scene.overlay {
        paint(window, after, overlay);
    }
    if let (Some((before, _)), Some((left, _))) = (&scene.before, split) {
        paint(window, shown.intersect(&left), before);
    }
    if let Some((grid, area)) = &scene.grid {
        let bounds = area.map_or(placed, |area| in_placed(scene.shown.area_in_view(area)));
        paint_grid(grid, bounds, window);
    }
    for &(area, colour, dashed) in &scene.outlines {
        let bounds = in_placed(scene.shown.area_in_view(area));
        let style = if dashed {
            BorderStyle::Dashed
        } else {
            BorderStyle::Solid
        };
        window.paint_quad(quad(
            bounds,
            px(0.),
            transparent_black(),
            px(2.),
            colour,
            style,
        ));
    }
    if let Some((left, _)) = split {
        let x = left.origin.x + left.size.width;
        let white = Hsla::from(rgb(0xffffff)).opacity(0.9);
        window.paint_quad(fill(
            Bounds::new(
                point(x - px(1.), place.origin.y),
                size(px(2.), place.size.height),
            ),
            white,
        ));
        // a grip in its middle says it can be dragged
        let middle = place.origin.y + place.size.height / 2.;
        window.paint_quad(quad(
            Bounds::new(point(x - px(7.), middle - px(18.)), size(px(14.), px(36.))),
            px(7.),
            rgb(theme::STAGE),
            px(2.),
            white,
            BorderStyle::Solid,
        ));
    }
}

/// The grid's lines in `bounds`, one pixel wide.
fn paint_grid(grid: &grid::Grid, bounds: Bounds<Pixels>, window: &mut Window) {
    let (w, h): (f32, f32) = (bounds.size.width.into(), bounds.size.height.into());
    let at = |[x, y]: [f32; 2]| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
    let mut path = PathBuilder::stroke(px(1.));
    for line in grid::lines(grid, w, h) {
        let mut points = line.into_iter();
        let Some(first) = points.next() else {
            continue;
        };
        path.move_to(at(first));
        for p in points {
            path.line_to(at(p));
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, grid.colour.hsla());
    }
}

#[cfg(test)]
mod tests {
    use super::{Grip, grip_cursor};
    use gpui_kit::CursorStyle;

    #[test]
    fn the_cursor_says_which_way_an_edge_or_a_corner_moves_on_the_screen() {
        let grip = |edges| Grip {
            area: [0, 10, 0, 10],
            edges,
            moves: false,
        };
        let left = grip([true, false, false, false]);
        assert_eq!(
            grip_cursor(Some(&left), false),
            CursorStyle::ResizeLeftRight
        );
        assert_eq!(grip_cursor(Some(&left), true), CursorStyle::ResizeUpDown);
        let top_left = grip([true, false, true, false]);
        assert_eq!(
            grip_cursor(Some(&top_left), false),
            CursorStyle::ResizeUpLeftDownRight
        );
        assert_eq!(
            grip_cursor(Some(&top_left), true),
            CursorStyle::ResizeUpRightDownLeft
        );
        assert_eq!(grip_cursor(None, false), CursorStyle::Crosshair);
        // every edge alone, and every corner, upright
        for (edges, cursor) in [
            ([false, true, false, false], CursorStyle::ResizeLeftRight),
            ([false, false, true, false], CursorStyle::ResizeUpDown),
            ([false, false, false, true], CursorStyle::ResizeUpDown),
            (
                [false, true, false, true],
                CursorStyle::ResizeUpLeftDownRight,
            ),
            (
                [false, true, true, false],
                CursorStyle::ResizeUpRightDownLeft,
            ),
            (
                [true, false, false, true],
                CursorStyle::ResizeUpRightDownLeft,
            ),
        ] {
            assert_eq!(grip_cursor(Some(&grip(edges)), false), cursor, "{edges:?}");
        }
        // a corner on a picture turned a quarter
        let bottom_left = grip([true, false, false, true]);
        assert_eq!(
            grip_cursor(Some(&bottom_left), true),
            CursorStyle::ResizeUpLeftDownRight
        );
    }
}

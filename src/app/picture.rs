//! A picture shown whole in its place, zoomed in with the wheel or the buttons and dragged
//! around once zoomed: where it is drawn, and which of its pixels is under the pointer.
//!
//! The picture is first fitted inside the place it is shown in (whole, centred, bands
//! beside or above it), then made `z` times bigger around the middle of that place and
//! moved by `x`, `y` (screen pixels). It never moves further than its edges allow.
use gpui_kit::{Bounds, Pixels, Point, ScrollDelta, point, px, size};

pub const MAX_ZOOM: f32 = 8.0;
/// One press of a zoom button.
pub const ZOOM_STEP: f32 = 1.5;
/// How far a double click zooms in.
pub const DOUBLE_CLICK_ZOOM: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom {
    /// How many times bigger than fitted.
    pub z: f32,
    /// How far from the middle, in screen pixels.
    pub x: f32,
    pub y: f32,
}

impl Default for Zoom {
    fn default() -> Self {
        Zoom::FIT
    }
}

fn f(p: Pixels) -> f32 {
    p.into()
}

impl Zoom {
    pub const FIT: Zoom = Zoom {
        z: 1.0,
        x: 0.0,
        y: 0.0,
    };

    pub fn is_zoomed(&self) -> bool {
        self.z > 1.0
    }

    /// The zoom as the buttons show it: "100%" for the whole picture.
    pub fn percent(&self) -> String {
        format!("{}%", (self.z * 100.0).round())
    }

    /// Where a picture `w` by `h` of its own pixels is drawn in `place`.
    pub fn placed(&self, place: Bounds<Pixels>, w: f32, h: f32) -> Bounds<Pixels> {
        let (pw, ph) = (f(place.size.width), f(place.size.height));
        let scale = if w > 0.0 && h > 0.0 {
            (pw / w).min(ph / h)
        } else {
            0.0
        };
        let (fw, fh) = (w * scale * self.z, h * scale * self.z);
        let (cx, cy) = (
            f(place.origin.x) + pw / 2.0 + self.x,
            f(place.origin.y) + ph / 2.0 + self.y,
        );
        Bounds::new(
            point(px(cx - fw / 2.0), px(cy - fh / 2.0)),
            size(px(fw), px(fh)),
        )
    }

    /// The pixel of the picture (`w` by `h`) under a point of the window, as fractional
    /// pixels: outside 0..w, 0..h when the point is beside the picture.
    pub fn picture_at(
        &self,
        place: Bounds<Pixels>,
        w: f32,
        h: f32,
        at: Point<Pixels>,
    ) -> (f32, f32) {
        let shown = self.placed(place, w, h);
        let (sw, sh) = (f(shown.size.width), f(shown.size.height));
        if sw <= 0.0 || sh <= 0.0 {
            return (0.0, 0.0);
        }
        (
            (f(at.x) - f(shown.origin.x)) * w / sw,
            (f(at.y) - f(shown.origin.y)) * h / sh,
        )
    }

    /// Zooms to `z`, keeping what is under `at` (a point of the window; the middle of the
    /// place when None) where it is.
    pub fn to(&mut self, z: f32, at: Option<Point<Pixels>>, place: Bounds<Pixels>) {
        let mut z = z.clamp(1.0, MAX_ZOOM);
        if (z - 1.0).abs() < 0.02 {
            z = 1.0;
        }
        let (ax, ay) = match at {
            Some(at) => (
                f(at.x) - f(place.origin.x) - f(place.size.width) / 2.0,
                f(at.y) - f(place.origin.y) - f(place.size.height) / 2.0,
            ),
            None => (0.0, 0.0),
        };
        let k = z / self.z;
        self.x = ax - k * (ax - self.x);
        self.y = ay - k * (ay - self.y);
        self.z = z;
        self.keep_in(place);
    }

    pub fn zoom_in(&mut self, place: Bounds<Pixels>) {
        self.to(self.z * ZOOM_STEP, None, place);
    }

    pub fn zoom_out(&mut self, place: Bounds<Pixels>) {
        self.to(self.z / ZOOM_STEP, None, place);
    }

    /// The wheel turned over the picture at `at`: up zooms in, down zooms out.
    pub fn wheel(&mut self, delta: ScrollDelta, at: Point<Pixels>, place: Bounds<Pixels>) {
        // GPUI counts a turn up as positive, the way the content would scroll
        let up = match delta {
            ScrollDelta::Pixels(delta) => f(delta.y) * 0.0015,
            ScrollDelta::Lines(delta) => delta.y * 0.05,
        };
        self.to(self.z * up.exp(), Some(at), place);
    }

    /// A double click: in to `DOUBLE_CLICK_ZOOM` where it points, or back to the whole
    /// picture.
    pub fn toggle(&mut self, at: Point<Pixels>, place: Bounds<Pixels>) {
        let z = if self.is_zoomed() {
            1.0
        } else {
            DOUBLE_CLICK_ZOOM
        };
        self.to(z, Some(at), place);
    }

    /// The picture dragged by `by`.
    pub fn pan(&mut self, by: Point<Pixels>, place: Bounds<Pixels>) {
        self.x += f(by.x);
        self.y += f(by.y);
        self.keep_in(place);
    }

    /// Not further than the zoomed picture's edges allow.
    fn keep_in(&mut self, place: Bounds<Pixels>) {
        let max_x = f(place.size.width) * (self.z - 1.0) / 2.0;
        let max_y = f(place.size.height) * (self.z - 1.0) / 2.0;
        self.x = self.x.clamp(-max_x, max_x);
        self.y = self.y.clamp(-max_y, max_y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Bounds<Pixels> {
        Bounds::new(point(px(100.), px(50.)), size(px(400.), px(300.)))
    }

    #[test]
    fn a_wide_picture_is_fitted_whole_with_bands_above_and_below() {
        let shown = Zoom::FIT.placed(place(), 800.0, 400.0);
        assert_eq!(
            shown,
            Bounds::new(point(px(100.), px(100.)), size(px(400.), px(200.)))
        );
        assert_eq!(
            Zoom::FIT.picture_at(place(), 800.0, 400.0, point(px(300.), px(200.))),
            (400.0, 200.0)
        );
        assert_eq!(
            Zoom::FIT
                .picture_at(place(), 800.0, 400.0, point(px(100.), px(60.)))
                .1,
            -80.0
        );
    }

    #[test]
    fn a_tall_picture_is_fitted_whole_with_bands_beside_it() {
        assert_eq!(
            Zoom::FIT.placed(place(), 400.0, 800.0),
            Bounds::new(point(px(225.), px(50.)), size(px(150.), px(300.)))
        );
    }

    #[test]
    fn a_picture_with_no_pixels_yet_takes_no_room() {
        for (w, h) in [(0.0, 400.0), (800.0, 0.0)] {
            let shown = Zoom::FIT.placed(place(), w, h);
            assert_eq!(shown.size, size(px(0.), px(0.)), "{w} x {h}");
        }
    }

    #[test]
    fn the_zoom_reads_as_a_percentage_of_the_whole_picture() {
        assert_eq!(Zoom::FIT.percent(), "100%");
        let zoom = Zoom {
            z: 2.345,
            ..Zoom::FIT
        };
        assert_eq!(zoom.percent(), "235%");
    }

    #[test]
    fn the_buttons_zoom_by_half_again_at_each_press() {
        let mut zoom = Zoom::FIT;
        zoom.zoom_in(place());
        zoom.zoom_in(place());
        assert!((zoom.z - 2.25).abs() < 1e-5, "{}", zoom.z);
        zoom.zoom_out(place());
        assert!((zoom.z - 1.5).abs() < 1e-5, "{}", zoom.z);
    }

    #[test]
    fn the_wheel_zooms_in_turned_up_and_out_turned_down() {
        // a trackpad in pixels, a wheel in lines: e^(0.0015 a pixel), e^(0.05 a line)
        let at = point(px(300.), px(200.));
        let mut zoom = Zoom::FIT;
        zoom.wheel(ScrollDelta::Pixels(point(px(0.), px(100.))), at, place());
        assert!((zoom.z - 0.15f32.exp()).abs() < 1e-4, "{}", zoom.z);
        zoom.wheel(ScrollDelta::Lines(point(0.0, 2.0)), at, place());
        assert!((zoom.z - 0.25f32.exp()).abs() < 1e-4, "{}", zoom.z);
        zoom.wheel(ScrollDelta::Lines(point(0.0, -3.0)), at, place());
        assert!((zoom.z - 0.1f32.exp()).abs() < 1e-4, "{}", zoom.z);
    }

    #[test]
    fn zooming_keeps_what_is_under_the_pointer_where_it_is() {
        // from the whole picture, then again from there with the pointer elsewhere: the
        // second zoom starts from a picture already zoomed and moved
        let mut zoom = Zoom::FIT;
        for (z, at) in [
            (2.0, point(px(150.), px(120.))),
            (5.0, point(px(420.), px(300.))),
            (3.0, point(px(200.), px(100.))),
        ] {
            let before = zoom.picture_at(place(), 800.0, 400.0, at);
            zoom.to(z, Some(at), place());
            let after = zoom.picture_at(place(), 800.0, 400.0, at);
            assert!(
                (before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3,
                "{before:?} {after:?} at {z}"
            );
        }
    }

    #[test]
    fn the_zoom_stays_between_the_whole_picture_and_eight_times_and_never_shows_past_its_edge() {
        let mut zoom = Zoom::FIT;
        zoom.to(100.0, None, place());
        assert_eq!(zoom.z, MAX_ZOOM);
        zoom.pan(point(px(10_000.), px(-10_000.)), place());
        assert_eq!((zoom.x, zoom.y), (400.0 * 7.0 / 2.0, -300.0 * 7.0 / 2.0));
        zoom.to(1.01, None, place());
        assert_eq!(zoom, Zoom::FIT);
        zoom.toggle(point(px(300.), px(200.)), place());
        assert_eq!(zoom.z, DOUBLE_CLICK_ZOOM);
        zoom.toggle(point(px(300.), px(200.)), place());
        assert_eq!(zoom, Zoom::FIT);
    }
}

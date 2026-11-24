//! Curves: one per channel and one for all, each a list of points `[x, y]` from 0 to 1,
//! flat before its first point and after its last; a straight one is not kept.
use gpui_kit::*;

/// The curve that changes nothing.
pub const STRAIGHT: [[f32; 2]; 2] = [[0.0, 0.0], [1.0, 1.0]];
/// How close to its neighbours a new point may be put, and a point dragged.
const APART_NEW: f32 = 0.02;
const APART_DRAGGED: f32 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    Master,
    Red,
    Green,
    Blue,
}

impl Channel {
    pub const ALL: [Channel; 4] = [Channel::Master, Channel::Red, Channel::Green, Channel::Blue];

    pub fn index(self) -> usize {
        self as usize
    }

    /// On its button.
    pub fn short(self) -> &'static str {
        match self {
            Channel::Master => "All",
            Channel::Red => "R",
            Channel::Green => "G",
            Channel::Blue => "B",
        }
    }

    /// In a sentence.
    pub fn name(self) -> &'static str {
        match self {
            Channel::Master => "All",
            Channel::Red => "Red",
            Channel::Green => "Green",
            Channel::Blue => "Blue",
        }
    }

    pub fn colour(self, ink: Hsla) -> Hsla {
        match self {
            Channel::Master => ink,
            Channel::Red => rgb(0xff453a).into(),
            Channel::Green => rgb(0x30d158).into(),
            Channel::Blue => rgb(0x0a84ff).into(),
        }
    }
}

pub fn is_straight(points: &[[f32; 2]]) -> bool {
    points == STRAIGHT
}

/// The curve through points as the conversion draws it: a monotone cubic, which never
/// overshoots a point.
pub fn curve_through(points: &[[f32; 2]]) -> impl Fn(f32) -> f32 + '_ {
    let n = points.len();
    let x: Vec<f32> = points.iter().map(|p| p[0]).collect();
    let y: Vec<f32> = points.iter().map(|p| p[1]).collect();
    let d: Vec<f32> = (0..n.saturating_sub(1))
        .map(|k| (y[k + 1] - y[k]) / (x[k + 1] - x[k]))
        .collect();
    let mut m: Vec<f32> = (0..n)
        .map(|k| {
            if n < 2 {
                0.0
            } else if k == 0 {
                d[0]
            } else if k == n - 1 {
                d[n - 2]
            } else if d[k - 1] * d[k] <= 0.0 {
                0.0
            } else {
                (d[k - 1] + d[k]) / 2.0
            }
        })
        .collect();
    for k in 0..n.saturating_sub(1) {
        if d[k] == 0.0 {
            m[k] = 0.0;
            m[k + 1] = 0.0;
            continue;
        }
        let a = m[k] / d[k];
        let b = m[k + 1] / d[k];
        let r = a * a + b * b;
        if r > 9.0 {
            let t = 3.0 / r.sqrt();
            m[k] = t * a * d[k];
            m[k + 1] = t * b * d[k];
        }
    }
    move |v: f32| {
        if n == 0 {
            return v;
        }
        if v <= x[0] {
            return y[0];
        }
        if v >= x[n - 1] {
            return y[n - 1];
        }
        let mut k = 0;
        while x[k + 1] <= v {
            k += 1;
        }
        let h = x[k + 1] - x[k];
        let t = (v - x[k]) / h;
        let (t2, t3) = (t * t, t * t * t);
        ((2.0 * t3 - 3.0 * t2 + 1.0) * y[k]
            + (t3 - 2.0 * t2 + t) * h * m[k]
            + (-2.0 * t3 + 3.0 * t2) * y[k + 1]
            + (t3 - t2) * h * m[k + 1])
            .clamp(0.0, 1.0)
    }
}

/// The point within `near` of `(x, y)`, the closest one.
pub fn point_at(points: &[[f32; 2]], (x, y): (f32, f32), near: f32) -> Option<usize> {
    let mut found = None;
    let mut best = near;
    for (i, p) in points.iter().enumerate() {
        let d = (p[0] - x).hypot(p[1] - y);
        if d < best {
            best = d;
            found = Some(i);
        }
    }
    found
}

/// A new point between the two around it, never on top of either: where it went.
pub fn insert_point(points: &mut Vec<[f32; 2]>, (x, y): (f32, f32)) -> Option<usize> {
    let index = points.iter().position(|q| q[0] > x)?;
    if index == 0 || x - points[index - 1][0] < APART_NEW || points[index][0] - x < APART_NEW {
        return None;
    }
    points.insert(index, [x, y]);
    Some(index)
}

/// A point dragged to `(x, y)`: it stays between its neighbours. The first one moved right
/// clips the shadows, the last one moved left the highlights.
pub fn drag_point(points: &mut [[f32; 2]], index: usize, (x, y): (f32, f32)) {
    let last = points.len() - 1;
    let lo = if index == 0 {
        0.0
    } else {
        points[index - 1][0] + APART_DRAGGED
    };
    let hi = if index == last {
        1.0
    } else {
        points[index + 1][0] - APART_DRAGGED
    };
    points[index] = [x.clamp(lo, hi.max(lo)), y.clamp(0.0, 1.0)];
}

/// A point removed: never the first or the last.
pub fn remove_point(points: &mut Vec<[f32; 2]>, index: usize) -> bool {
    if index == 0 || index + 1 >= points.len() {
        return false;
    }
    points.remove(index);
    true
}

/// The space around the curve, as a share of its side.
pub const PAD: f32 = 12.0 / 480.0;

/// Where on the curve a point of the window is, from 0 to 1 both ways.
pub fn curve_xy(bounds: Bounds<Pixels>, at: Point<Pixels>) -> (f32, f32) {
    let side: f32 = bounds.size.width.into();
    let pad = PAD * side;
    let span = side - 2.0 * pad;
    let cx: f32 = (at.x - bounds.origin.x).into();
    let cy: f32 = (at.y - bounds.origin.y).into();
    (
        ((cx - pad) / span).clamp(0.0, 1.0),
        ((side - pad - cy) / span).clamp(0.0, 1.0),
    )
}

/// The curves drawn in `bounds`: a grid, the straight line, the other curves faint and
/// the one picked on top with its points.
pub fn paint(
    bounds: Bounds<Pixels>,
    curves: &[Vec<[f32; 2]>; 4],
    picked: Channel,
    ink: Hsla,
    rule: Hsla,
    window: &mut Window,
) {
    let side: f32 = bounds.size.width.into();
    let pad = PAD * side;
    let span = side - 2.0 * pad;
    let at = |x: f32, y: f32| {
        point(
            bounds.origin.x + px(pad + x * span),
            bounds.origin.y + px(side - pad - y * span),
        )
    };
    for q in [0.25, 0.5, 0.75] {
        let p = at(q, q);
        window.paint_quad(fill(
            Bounds::new(
                point(p.x, bounds.origin.y + px(pad)),
                size(px(1.), px(span)),
            ),
            rule,
        ));
        window.paint_quad(fill(
            Bounds::new(
                point(bounds.origin.x + px(pad), p.y),
                size(px(span), px(1.)),
            ),
            rule,
        ));
    }
    let mut diagonal = PathBuilder::stroke(px(1.)).dash_array(&[px(6.), px(6.)]);
    diagonal.move_to(at(0.0, 0.0));
    diagonal.line_to(at(1.0, 1.0));
    if let Ok(path) = diagonal.build() {
        window.paint_path(path, rule);
    }
    let others = Channel::ALL.into_iter().filter(|&c| c != picked);
    for channel in others.chain([picked]) {
        let points = &curves[channel.index()];
        let on = channel == picked;
        if !on && points.is_empty() {
            continue;
        }
        let points: &[[f32; 2]] = if points.is_empty() { &STRAIGHT } else { points };
        let f = curve_through(points);
        let colour = channel.colour(ink).opacity(if on { 1.0 } else { 0.35 });
        let mut line = PathBuilder::stroke(px(if on { 2.5 } else { 1.5 }));
        for i in 0..=200 {
            let x = i as f32 / 200.0;
            if i == 0 {
                line.move_to(at(x, f(x)));
            } else {
                line.line_to(at(x, f(x)));
            }
        }
        if let Ok(path) = line.build() {
            window.paint_path(path, colour);
        }
        if on {
            for p in points {
                let c = at(p[0], p[1]);
                let r = px(5.);
                window.paint_quad(
                    fill(
                        Bounds::new(point(c.x - r, c.y - r), size(r * 2., r * 2.)),
                        colour,
                    )
                    .corner_radii(r),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        STRAIGHT, curve_through, curve_xy, drag_point, insert_point, is_straight, point_at,
        remove_point,
    };
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn the_curve_goes_through_its_points_flat_beyond_them_and_never_overshoots() {
        let points = [[0.1, 0.0], [0.5, 0.7], [0.6, 0.72], [0.9, 1.0]];
        let f = curve_through(&points);
        for p in points {
            assert!((f(p[0]) - p[1]).abs() < 1e-5, "{p:?}");
        }
        assert_eq!(f(0.0), 0.0);
        assert_eq!(f(1.0), 1.0);
        // monotone: between two points it stays between their heights
        let mut last = 0.0;
        for i in 0..=100 {
            let v = f(i as f32 / 100.0);
            assert!(v >= last - 1e-6, "falls at {i}");
            last = v;
        }
        let straight = curve_through(&STRAIGHT);
        assert!((straight(0.3) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn points_are_added_between_their_neighbours_dragged_within_them_and_removed_inside() {
        let mut points = STRAIGHT.to_vec();
        assert_eq!(insert_point(&mut points, (0.5, 0.6)), Some(1));
        assert_eq!(insert_point(&mut points, (0.51, 0.6)), None, "too close");
        assert_eq!(insert_point(&mut points, (1.0, 0.6)), None, "past the last");
        drag_point(&mut points, 1, (0.0, 1.4));
        assert_eq!(points[1], [0.01, 1.0]);
        drag_point(&mut points, 0, (0.5, 0.2));
        assert_eq!(points[0], [0.0, 0.2]);
        drag_point(&mut points, 2, (0.4, 0.9));
        assert_eq!(points[2], [0.4, 0.9]);
        assert_eq!(point_at(&points, (0.02, 0.98), 0.05), Some(1));
        assert_eq!(point_at(&points, (0.5, 0.5), 0.05), None);
        assert!(!remove_point(&mut points, 0));
        assert!(remove_point(&mut points, 1));
        assert!(!remove_point(&mut points, 1), "the last one stays");
        assert_eq!(points.len(), 2);
        assert!(!is_straight(&points));
        assert!(is_straight(&STRAIGHT));
    }

    #[test]
    fn a_point_of_the_window_is_found_on_the_curve() {
        let bounds = Bounds::new(point(px(100.), px(100.)), size(px(480.), px(480.)));
        assert_eq!(curve_xy(bounds, point(px(112.), px(568.))), (0.0, 0.0));
        assert_eq!(curve_xy(bounds, point(px(568.), px(112.))), (1.0, 1.0));
        assert_eq!(curve_xy(bounds, point(px(340.), px(340.))), (0.5, 0.5));
    }
}

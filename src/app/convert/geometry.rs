//! Where things are on a negative and on the screen: the picture shown turned and maybe
//! cropped to its frame, the rectangles drawn on it, moved and resized by their edges,
//! and the frame's shape. Areas are `[x0, x1, y0, y1]` in the RAW file's pixels.
use crate::operations::Rgb;

pub type Area = [usize; 4];

/// The frame's shapes: the long side over the short one (0 when free), and its name.
pub const SHAPES: [(f32, &str); 6] = [
    (0.0, "Free"),
    (1.5, "3:2, 35mm and 6 × 9"),
    (1.0, "1:1, 6 × 6"),
    (1.3494, "4:3, 6 × 4.5"),
    (1.2411, "5:4, 6 × 7"),
    (2.7083, "35mm panoramic"),
];

/// Which side of an area is kept when it is made to a shape: the other one follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Width,
    Height,
}

/// How an area is made to a shape: drawn wide or tall, the side kept, the point that stays
/// put, and the way the area grows from it on each axis (-1, 1, or 0 for both ways).
#[derive(Clone, Copy, Debug)]
pub struct Shaping {
    pub wide: bool,
    pub keep: Keep,
    pub at: (f32, f32),
    pub dir: (i8, i8),
}

/// An area of a negative `w` by `h` made to the shape `ratio` (the long side over the short
/// one, 0 when free): its width kept (or its height) and the other side made to fit, from
/// a point that stays put; smaller when it would leave the picture.
pub fn shape_area(area: Area, ratio: f32, (w, h): (usize, usize), shaping: Shaping) -> Area {
    if ratio <= 0.0 {
        return area;
    }
    let k = if shaping.wide { ratio } else { 1.0 / ratio }; // width over height
    let mut aw = area[1] as f32 - area[0] as f32;
    let mut ah = area[3] as f32 - area[2] as f32;
    match shaping.keep {
        Keep::Width => ah = aw / k,
        Keep::Height => aw = ah * k,
    }
    let space = |p: f32, s: i8, size: f32| match s.signum() {
        1 => size - p,
        -1 => p,
        _ => 2.0 * p.min(size - p),
    };
    let (px, py) = shaping.at;
    let fit = 1f32
        .min(space(px, shaping.dir.0, w as f32) / aw)
        .min(space(py, shaping.dir.1, h as f32) / ah);
    let fit = if fit.is_finite() { fit.max(0.0) } else { 1.0 };
    aw *= fit;
    ah *= fit;
    let start = |p: f32, s: i8, size: f32| match s.signum() {
        1 => p,
        -1 => p - size,
        _ => p - size / 2.0,
    };
    let x0 = start(px, shaping.dir.0, aw);
    let y0 = start(py, shaping.dir.1, ah);
    let at = |v: f32| v.round().max(0.0) as usize;
    [at(x0), at(x0 + aw), at(y0), at(y0 + ah)]
}

/// A frame already drawn, given a shape: the largest of that shape inside it, centred.
pub fn fit_shape(area: Area, ratio: f32, size: (usize, usize)) -> Area {
    if ratio <= 0.0 {
        return area;
    }
    let [x0, x1, y0, y1] = area.map(|v| v as f32);
    let wide = x1 - x0 >= y1 - y0;
    let k = if wide { ratio } else { 1.0 / ratio };
    let keep = if (x1 - x0) / (y1 - y0) > k {
        Keep::Height
    } else {
        Keep::Width
    };
    shape_area(
        area,
        ratio,
        size,
        Shaping {
            wide,
            keep,
            at: ((x0 + x1) / 2.0, (y0 + y1) / 2.0),
            dir: (0, 0),
        },
    )
}

/// What a pointer takes hold of on a rectangle drawn: its inside (it is moved), or its
/// edges and corners (left, right, top, bottom: they are resized).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub area: Area,
    pub edges: [bool; 4],
    pub moves: bool,
}

/// What a pointer at `(x, y)` takes hold of on `area`: nothing (a new rectangle is drawn
/// from there), its inside, or its edges, caught within `near` pixels of the RAW file. A
/// rectangle too small to tell its edges from its inside is only moved.
pub fn grip_at(area: Area, (x, y): (usize, usize), near: f32) -> Option<Grip> {
    let [x0, x1, y0, y1] = area.map(|v| v as f32);
    let (x, y) = (x as f32, y as f32);
    if x < x0 - near || x > x1 + near || y < y0 - near || y > y1 + near {
        return None;
    }
    let small = x1 - x0 < 4.0 * near || y1 - y0 < 4.0 * near;
    if small && (x < x0 || x > x1 || y < y0 || y > y1) {
        return None;
    }
    let edges = if small {
        [false; 4]
    } else {
        [
            (x - x0).abs() <= near,
            (x - x1).abs() <= near,
            (y - y0).abs() <= near,
            (y - y1).abs() <= near,
        ]
    };
    Some(Grip {
        area,
        edges,
        moves: !edges.iter().any(|&e| e),
    })
}

/// The rectangle a drag from `from` to `to` makes on a negative `w` by `h`: a new one
/// (made to the frame's shape when `frame`), the one held moved, or resized by its edges.
pub fn dragged(
    from: (usize, usize),
    to: (usize, usize),
    grip: Option<&Grip>,
    frame: bool,
    ratio: f32,
    (w, h): (usize, usize),
) -> Area {
    let (fx, fy) = (from.0 as i64, from.1 as i64);
    let (x, y) = (to.0 as i64, to.1 as i64);
    let size = (w, h);
    let Some(grip) = grip else {
        let area = [
            fx.min(x) as usize,
            fx.max(x) as usize,
            fy.min(y) as usize,
            fy.max(y) as usize,
        ];
        if !frame {
            return area;
        }
        // drawn from where the press was, as wide or as tall as the pointer went
        let wide = (x - fx).abs() >= (y - fy).abs();
        let sign = |d: i64| if d < 0 { -1 } else { 1 };
        return shape_area(
            area,
            ratio,
            size,
            Shaping {
                wide,
                keep: if wide { Keep::Width } else { Keep::Height },
                at: (fx as f32, fy as f32),
                dir: (sign(x - fx), sign(y - fy)),
            },
        );
    };
    let [gx0, gx1, gy0, gy1] = grip.area.map(|v| v as i64);
    let (w, h) = (w as i64, h as i64);
    if grip.moves {
        // the whole rectangle follows the pointer, and stays in the picture
        let dx = (x - fx).clamp(-gx0, (w - gx1).max(-gx0));
        let dy = (y - fy).clamp(-gy0, (h - gy1).max(-gy0));
        return [gx0 + dx, gx1 + dx, gy0 + dy, gy1 + dy].map(|v| v as usize);
    }
    // the edges held follow the pointer; the others stay, and are never crossed
    let least = (w.max(h) as f32 / 100.0).round() as i64;
    let [l, r, t, b] = grip.edges;
    let (mut x0, mut x1, mut y0, mut y1) = (gx0, gx1, gy0, gy1);
    if l {
        x0 = (x0 + x - fx).clamp(0, (x1 - least).max(0));
    }
    if r {
        x1 = (x1 + x - fx).clamp((x0 + least).min(w), w);
    }
    if t {
        y0 = (y0 + y - fy).clamp(0, (y1 - least).max(0));
    }
    if b {
        y1 = (y1 + y - fy).clamp((y0 + least).min(h), h);
    }
    let area = [x0, x1, y0, y1].map(|v| v as usize);
    if !frame || ratio <= 0.0 {
        return area;
    }
    // the side held decides the size; the side across it follows, from the edge or the
    // corner across from the one held, or from the middle
    let wide = gx1 - gx0 >= gy1 - gy0;
    let mid = |a: i64, b: i64| (a + b) as f32 / 2.0;
    shape_area(
        area,
        ratio,
        size,
        Shaping {
            wide,
            keep: if l || r { Keep::Width } else { Keep::Height },
            at: (
                if l {
                    x1 as f32
                } else if r {
                    x0 as f32
                } else {
                    mid(x0, x1)
                },
                if t {
                    y1 as f32
                } else if b {
                    y0 as f32
                } else {
                    mid(y0, y1)
                },
            ),
            dir: (
                if l {
                    -1
                } else if r {
                    1
                } else {
                    0
                },
                if t {
                    -1
                } else if b {
                    1
                } else {
                    0
                },
            ),
        },
    )
}

/// A click, not a rectangle, on a negative `w` by `h`: less than a hundredth of the
/// picture across. For the base and the greys it picks a small square around it, a few
/// thousand pixels whose median no grain, dust or single pixel moves.
pub fn is_click(area: Area, (w, h): (usize, usize)) -> bool {
    let least = w.max(h) as f32 / 100.0;
    ((area[1] - area[0]) as f32) < least || ((area[3] - area[2]) as f32) < least
}

pub fn square_around(area: Area, (w, h): (usize, usize)) -> Area {
    let side = (w.max(h) as f32 / 100.0).round() as i64;
    let mid = |a: usize, b: usize| (a + b) as f32 / 2.0;
    let x0 = ((mid(area[0], area[1]) - side as f32 / 2.0).round() as i64)
        .clamp(0, (w as i64 - side).max(0));
    let y0 = ((mid(area[2], area[3]) - side as f32 / 2.0).round() as i64)
        .clamp(0, (h as i64 - side).max(0));
    [x0, x0 + side, y0, y0 + side].map(|v| v as usize)
}

/// A negative as shown: `w` by `h` in the RAW file, `part` of it (the frame alone, or all
/// of it) turned `turns` quarters clockwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub w: usize,
    pub h: usize,
    pub turns: u8,
    pub part: Area,
}

impl Shown {
    /// The size of what is shown, in the RAW file's pixels: turned, a picture is as wide
    /// as it was high.
    pub fn size(&self) -> (f32, f32) {
        let (pw, ph) = (
            (self.part[1] - self.part[0]) as f32,
            (self.part[3] - self.part[2]) as f32,
        );
        if self.turns % 2 == 1 {
            (ph, pw)
        } else {
            (pw, ph)
        }
    }

    /// The pixel of the RAW file at a point of what is shown, `u` and `v` from 0 to 1
    /// across and down it: the turn undone, held inside the part shown.
    pub fn pixel_at(&self, u: f32, v: f32) -> (usize, usize) {
        let (fx, fy) = match self.turns % 4 {
            0 => (u, v),
            1 => (v, 1.0 - u),
            2 => (1.0 - u, 1.0 - v),
            _ => (1.0 - v, u),
        };
        let [x0, x1, y0, y1] = self.part.map(|p| p as f32);
        (
            (x0 + fx * (x1 - x0)).round().clamp(x0, x1) as usize,
            (y0 + fy * (y1 - y0)).round().clamp(y0, y1) as usize,
        )
    }

    /// Where a pixel of the RAW file is in what is shown, from 0 to 1 across and down
    /// (outside for a pixel outside the part).
    pub fn in_view(&self, x: f32, y: f32) -> (f32, f32) {
        let [x0, x1, y0, y1] = self.part.map(|p| p as f32);
        let fx = (x - x0) / (x1 - x0).max(f32::MIN_POSITIVE);
        let fy = (y - y0) / (y1 - y0).max(f32::MIN_POSITIVE);
        match self.turns % 4 {
            0 => (fx, fy),
            1 => (1.0 - fy, fx),
            2 => (1.0 - fx, 1.0 - fy),
            _ => (fy, 1.0 - fx),
        }
    }

    /// An area of the RAW file in what is shown: `[u0, u1, v0, v1]`, from 0 to 1.
    pub fn area_in_view(&self, area: Area) -> [f32; 4] {
        let a = self.in_view(area[0] as f32, area[2] as f32);
        let b = self.in_view(area[1] as f32, area[3] as f32);
        [a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1)]
    }
}

/// The part of a picture of a negative `neg_w` wide that an area of the RAW file is, in
/// the picture's pixels (at least one).
pub fn area_in_picture(area: Area, picture_w: usize, neg_w: usize) -> Area {
    let scale = picture_w as f32 / neg_w.max(1) as f32;
    let x0 = (area[0] as f32 * scale).floor() as usize;
    let y0 = (area[2] as f32 * scale).floor() as usize;
    let w = (((area[1] - area[0]) as f32 * scale).round() as usize).max(1);
    let h = (((area[3] - area[2]) as f32 * scale).round() as usize).max(1);
    [x0, x0 + w, y0, y0 + h]
}

/// A part of a picture (all of it for `None`), turned `turns` quarters clockwise, made
/// `k` times its size: each pixel the average of the ones it covers.
pub fn turned(picture: &Rgb, part: Option<Area>, turns: u8, k: f32) -> Rgb {
    let [x0, x1, y0, y1] = part.unwrap_or([0, picture.w, 0, picture.h]);
    let (x1, y1) = (x1.min(picture.w), y1.min(picture.h));
    let (x0, y0) = (x0.min(x1.saturating_sub(1)), y0.min(y1.saturating_sub(1)));
    let (pw, ph) = (x1 - x0, y1 - y0);
    let turns = turns % 4;
    let (cw, ch) = if turns % 2 == 1 { (ph, pw) } else { (pw, ph) };
    let (ow, oh) = (
        ((cw as f32 * k).round() as usize).max(1),
        ((ch as f32 * k).round() as usize).max(1),
    );
    // the pixel of the part under a point of the turned picture
    let source = |tx: usize, ty: usize| -> (usize, usize) {
        match turns {
            0 => (tx, ty),
            1 => (ty, ph - 1 - tx),
            2 => (pw - 1 - tx, ph - 1 - ty),
            _ => (pw - 1 - ty, tx),
        }
    };
    let samples = ((1.0 / k).ceil() as usize).clamp(1, 8);
    let mut px = Vec::with_capacity(ow * oh * 3);
    for oy in 0..oh {
        for ox in 0..ow {
            let mut sum = [0u32; 3];
            for sy in 0..samples {
                for sx in 0..samples {
                    let tx = ((ox as f32 + (sx as f32 + 0.5) / samples as f32) / k) as usize;
                    let ty = ((oy as f32 + (sy as f32 + 0.5) / samples as f32) / k) as usize;
                    let (x, y) = source(tx.min(cw - 1), ty.min(ch - 1));
                    let p = picture.pixel(x0 + x, y0 + y);
                    for c in 0..3 {
                        sum[c] += p[c] as u32;
                    }
                }
            }
            let n = (samples * samples) as u32;
            px.extend(sum.map(|s| ((s + n / 2) / n) as u8));
        }
    }
    Rgb { w: ow, h: oh, px }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (6000, 4000);

    #[test]
    fn a_frame_drawn_to_a_shape_keeps_the_side_drawn_and_stays_in_the_picture() {
        // 3:2 drawn wide from (1000, 1000) to the right and down: the width kept
        let area = dragged((1000, 1000), (4000, 1500), None, true, 1.5, SIZE);
        assert_eq!(area, [1000, 4000, 1000, 3000]);
        // drawn up and to the left, the press stays a corner
        let area = dragged((4000, 3000), (1000, 2500), None, true, 1.5, SIZE);
        assert_eq!(area, [1000, 4000, 1000, 3000]);
        // too tall to fit below the press: made smaller, the press still a corner
        let area = dragged((0, 3000), (5400, 3100), None, true, 1.5, SIZE);
        assert_eq!(area, [0, 1500, 3000, 4000]);
        // free: the rectangle as dragged
        assert_eq!(
            dragged((10, 20), (5, 40), None, true, 0.0, SIZE),
            [5, 10, 20, 40]
        );
        // the base is never shaped
        assert_eq!(
            dragged((10, 20), (500, 40), None, false, 1.5, SIZE),
            [10, 500, 20, 40]
        );
        // drawn up and to the left from near the bottom right corner: room enough above
        // and to the left, so kept as drawn
        let area = dragged((5800, 3900), (2800, 3400), None, true, 1.5, SIZE);
        assert_eq!(area, [2800, 5800, 1900, 3900]);
        // drawn tall: the height kept, the width two thirds of it
        let area = dragged((1000, 500), (1200, 3500), None, true, 1.5, SIZE);
        assert_eq!(area, [1000, 3000, 500, 3500]);
        // drawn tall near the right edge: too wide to fit, made smaller
        let area = dragged((5500, 500), (5600, 3500), None, true, 1.5, SIZE);
        assert_eq!(area, [5500, 6000, 500, 1250]);
    }

    #[test]
    fn a_frame_given_a_shape_is_the_largest_of_it_inside_centred() {
        assert_eq!(
            fit_shape([1000, 5000, 1000, 3000], 1.5, SIZE),
            [1500, 4500, 1000, 3000]
        );
        assert_eq!(
            fit_shape([1000, 3000, 0, 4000], 1.0, SIZE),
            [1000, 3000, 1000, 3000]
        );
        assert_eq!(fit_shape([1, 2, 3, 4], 0.0, SIZE), [1, 2, 3, 4]);
        // wide, but less than 3:2: the width kept, the height made two thirds of it
        assert_eq!(
            fit_shape([1000, 3400, 1000, 3000], 1.5, SIZE),
            [1000, 3400, 1200, 2800]
        );
        // wider than 3:2, lower down: the height kept
        assert_eq!(
            fit_shape([1000, 5000, 1500, 3500], 1.5, SIZE),
            [1500, 4500, 1500, 3500]
        );
        // tall: the height one and a half times the width
        assert_eq!(
            fit_shape([1000, 3000, 100, 4000], 1.5, SIZE),
            [1000, 3000, 550, 3550]
        );
    }

    #[test]
    fn a_rectangle_is_moved_by_its_inside_and_resized_by_its_edges() {
        let area = [1000, 3000, 1000, 2000];
        assert_eq!(grip_at(area, (500, 500), 20.0), None);
        let inside = grip_at(area, (2000, 1500), 20.0).unwrap();
        assert!(inside.moves);
        let corner = grip_at(area, (3010, 990), 20.0).unwrap();
        assert_eq!(corner.edges, [false, true, true, false]);
        assert!(!corner.moves);
        // too small to tell its edges: only moved, and only from inside it
        let small = [1000, 1050, 1000, 1050];
        assert!(grip_at(small, (1000, 1025), 20.0).unwrap().moves);
        assert_eq!(grip_at(small, (990, 1025), 20.0), None);

        // moved, never past the picture's edge
        assert_eq!(
            dragged((2000, 1500), (9000, 1600), Some(&inside), false, 0.0, SIZE),
            [4000, 6000, 1100, 2100]
        );
        // the right edge dragged left: never across the left one
        let right = grip_at(area, (3000, 1500), 20.0).unwrap();
        assert_eq!(
            dragged((3000, 1500), (0, 1500), Some(&right), false, 0.0, SIZE),
            [1000, 1060, 1000, 2000]
        );
        // a 3:2 frame resized by its right edge: the height follows, from the middle
        let frame = [1000, 4000, 1000, 3000];
        let right = grip_at(frame, (4000, 2000), 20.0).unwrap();
        assert_eq!(
            dragged((4000, 2000), (2500, 2000), Some(&right), true, 1.5, SIZE),
            [1000, 2500, 1500, 2500]
        );
        // the same frame near the bottom, made wider: the height follows from the middle
        // until it reaches the bottom, and the width is made to fit it
        let low = [1000, 2500, 2900, 3900];
        let right = grip_at(low, (2500, 3400), 20.0).unwrap();
        assert_eq!(
            dragged((2500, 3400), (5500, 3400), Some(&right), true, 1.5, SIZE),
            [1000, 2800, 2800, 4000]
        );
    }

    #[test]
    fn each_edge_is_caught_within_near_pixels_and_no_further() {
        let area = [1000, 3000, 1000, 2000];
        let edges = |at: (usize, usize)| grip_at(area, at, 20.0).map(|g| g.edges);
        // 20 pixels out, on each side: its edge; 21, nothing
        assert_eq!(edges((980, 1500)), Some([true, false, false, false]));
        assert_eq!(edges((3020, 1500)), Some([false, true, false, false]));
        assert_eq!(edges((2000, 980)), Some([false, false, true, false]));
        assert_eq!(edges((2000, 2020)), Some([false, false, false, true]));
        for outside in [(979, 1500), (3021, 1500), (2000, 979), (2000, 2021)] {
            assert_eq!(edges(outside), None, "{outside:?}");
        }
        // 80 pixels across, four times `near`, its edges are still told apart; narrower, or
        // lower, it is only moved, and only from inside
        let narrow = |area: Area, at| grip_at(area, at, 20.0);
        assert!(
            !narrow([1000, 1080, 1000, 2000], (1000, 1500))
                .unwrap()
                .moves
        );
        assert!(
            !narrow([1000, 3000, 1000, 1080], (2000, 1000))
                .unwrap()
                .moves
        );
        assert!(
            narrow([1000, 1079, 1000, 2000], (1000, 1500))
                .unwrap()
                .moves
        );
        assert!(
            narrow([1000, 3000, 1000, 1079], (2000, 1000))
                .unwrap()
                .moves
        );
        for (area, at) in [
            ([1000, 1079, 1000, 2000], (999, 1500)),
            ([1000, 1079, 1000, 2000], (1080, 1500)),
            ([1000, 3000, 1000, 1079], (2000, 999)),
            ([1000, 3000, 1000, 1079], (2000, 1080)),
        ] {
            assert_eq!(narrow(area, at), None, "{area:?} {at:?}");
        }
        assert!(
            narrow([1000, 1079, 1000, 2000], (1079, 1500))
                .unwrap()
                .moves
        );
        assert!(
            narrow([1000, 3000, 1000, 1079], (2000, 1079))
                .unwrap()
                .moves
        );
    }

    #[test]
    fn a_rectangle_moved_stops_at_every_edge_of_the_picture() {
        let moved = |area: Area, to: (usize, usize)| {
            let from = ((area[0] + area[1]) / 2, (area[2] + area[3]) / 2);
            let grip = grip_at(area, from, 20.0).unwrap();
            dragged(from, to, Some(&grip), false, 0.0, SIZE)
        };
        assert_eq!(
            moved([1000, 3000, 1000, 2000], (0, 1500)),
            [0, 2000, 1000, 2000]
        );
        assert_eq!(
            moved([1000, 3000, 1000, 2000], (2000, 0)),
            [1000, 3000, 0, 1000]
        );
        assert_eq!(
            moved([4000, 5500, 1000, 2000], (6000, 1500)),
            [4500, 6000, 1000, 2000]
        );
        assert_eq!(
            moved([1000, 3000, 3000, 3800], (2000, 4000)),
            [1000, 3000, 3200, 4000]
        );
        // moved a little, as far as the pointer went
        assert_eq!(
            moved([1000, 3000, 1000, 2000], (2100, 1400)),
            [1100, 3100, 900, 1900]
        );
    }

    #[test]
    fn each_edge_follows_the_pointer_and_never_comes_closer_than_a_hundredth_to_the_other() {
        // the picture 6000 across: edges stay 60 apart
        let area = [1000, 3000, 1000, 2000];
        let resized = |from: (usize, usize), to: (usize, usize)| {
            let grip = grip_at(area, from, 20.0).unwrap();
            dragged(from, to, Some(&grip), false, 0.0, SIZE)
        };
        assert_eq!(
            resized((1000, 1500), (1500, 1500)),
            [1500, 3000, 1000, 2000]
        );
        assert_eq!(
            resized((1000, 1500), (5000, 1500)),
            [2940, 3000, 1000, 2000]
        );
        assert_eq!(resized((2000, 1000), (2000, 800)), [1000, 3000, 800, 2000]);
        assert_eq!(
            resized((2000, 1000), (2000, 4000)),
            [1000, 3000, 1940, 2000]
        );
        assert_eq!(
            resized((2000, 2000), (2000, 2500)),
            [1000, 3000, 1000, 2500]
        );
        assert_eq!(resized((2000, 2000), (2000, 0)), [1000, 3000, 1000, 1060]);
        // the base or a grey is never shaped, whatever shape the frame has: made square,
        // it stays square
        let right = grip_at(area, (3000, 1500), 20.0).unwrap();
        assert_eq!(
            dragged((3000, 1500), (2000, 1500), Some(&right), false, 1.5, SIZE),
            [1000, 2000, 1000, 2000]
        );
        // a tall 3:2 frame made longer by its bottom edge: two thirds as wide, from the
        // middle
        let tall = [1000, 2000, 500, 2000];
        let bottom = grip_at(tall, (1500, 2000), 20.0).unwrap();
        assert_eq!(
            dragged((1500, 2000), (1500, 2300), Some(&bottom), true, 1.5, SIZE),
            [900, 2100, 500, 2300]
        );
        // and by its top edge: it grows up from the bottom
        let top = grip_at(tall, (1500, 500), 20.0).unwrap();
        assert_eq!(
            dragged((1500, 500), (1500, 200), Some(&top), true, 1.5, SIZE),
            [900, 2100, 200, 2000]
        );
        // a wide frame made narrower by its left edge: from the right, the height from the
        // middle
        let wide = [1000, 4000, 1000, 3000];
        let left = grip_at(wide, (1000, 2000), 20.0).unwrap();
        assert_eq!(
            dragged((1000, 2000), (1600, 2000), Some(&left), true, 1.5, SIZE),
            [1600, 4000, 1200, 2800]
        );
    }

    #[test]
    fn a_frame_drawn_straight_across_hangs_below_the_line() {
        assert_eq!(
            dragged((1000, 1000), (4000, 1000), None, true, 1.5, SIZE),
            [1000, 4000, 1000, 3000]
        );
        // and one drawn straight down, to the right of it
        assert_eq!(
            dragged((1000, 1000), (1000, 4000), None, true, 1.5, SIZE),
            [1000, 3000, 1000, 4000]
        );
    }

    #[test]
    fn a_click_picks_a_square_a_hundredth_of_the_picture_across() {
        assert!(is_click([100, 130, 100, 400], SIZE));
        assert!(!is_click([100, 200, 100, 400], SIZE));
        // a hundredth of 6000 is 60: 59 across or down is a click, 60 is a rectangle
        assert!(is_click([100, 159, 100, 400], SIZE));
        assert!(!is_click([100, 160, 100, 400], SIZE));
        assert!(is_click([100, 400, 100, 159], SIZE));
        assert!(!is_click([100, 400, 100, 160], SIZE));
        assert_eq!(
            square_around([100, 100, 200, 200], SIZE),
            [70, 130, 170, 230]
        );
        assert_eq!(square_around([0, 0, 3999, 3999], SIZE), [0, 60, 3940, 4000]);
        assert_eq!(
            square_around([5990, 6000, 100, 110], SIZE),
            [5940, 6000, 75, 135]
        );
    }

    #[test]
    fn a_point_of_the_screen_is_found_on_the_negative_turned_and_cropped() {
        let whole = Shown {
            w: 600,
            h: 400,
            turns: 0,
            part: [0, 600, 0, 400],
        };
        assert_eq!(whole.size(), (600.0, 400.0));
        assert_eq!(whole.pixel_at(0.5, 0.25), (300, 100));
        // a quarter right: the top left of the screen is the bottom left of the negative
        let right = Shown { turns: 1, ..whole };
        assert_eq!(right.size(), (400.0, 600.0));
        assert_eq!(right.pixel_at(0.0, 0.0), (0, 400));
        assert_eq!(right.pixel_at(1.0, 0.0), (0, 0));
        let left = Shown { turns: 3, ..whole };
        assert_eq!(left.pixel_at(0.0, 0.0), (600, 0));
        let half = Shown { turns: 2, ..whole };
        assert_eq!(half.pixel_at(0.0, 0.0), (600, 400));
        // and back again, every way round
        for turns in 0..4 {
            let shown = Shown {
                turns,
                part: [100, 500, 50, 350],
                ..whole
            };
            let (u, v) = shown.in_view(200.0, 300.0);
            assert_eq!(shown.pixel_at(u, v), (200, 300), "{turns}");
        }
        // cropped: only the frame, and nothing outside it
        let crop = Shown {
            part: [100, 500, 50, 350],
            ..whole
        };
        assert_eq!(crop.size(), (400.0, 300.0));
        assert_eq!(crop.pixel_at(0.0, 1.0), (100, 350));
        assert_eq!(crop.pixel_at(-1.0, 2.0), (100, 350));
        assert_eq!(right.area_in_view([0, 300, 0, 100]), [0.75, 1.0, 0.0, 0.5]);
    }

    #[test]
    fn a_picture_is_turned_cropped_and_made_smaller() {
        // 3 by 2: pixels numbered in their red
        let picture = Rgb {
            w: 3,
            h: 2,
            px: (0..6u8).flat_map(|i| [i, 0, 0]).collect(),
        };
        let reds = |p: &Rgb| p.px.iter().step_by(3).copied().collect::<Vec<_>>();
        assert_eq!(reds(&turned(&picture, None, 0, 1.0)), [0, 1, 2, 3, 4, 5]);
        let right = turned(&picture, None, 1, 1.0);
        assert_eq!((right.w, right.h), (2, 3));
        assert_eq!(reds(&right), [3, 0, 4, 1, 5, 2]);
        assert_eq!(reds(&turned(&picture, None, 2, 1.0)), [5, 4, 3, 2, 1, 0]);
        assert_eq!(reds(&turned(&picture, None, 3, 1.0)), [2, 5, 1, 4, 0, 3]);
        let part = turned(&picture, Some([1, 3, 0, 2]), 0, 1.0);
        assert_eq!(reds(&part), [1, 2, 4, 5]);
        let lower = turned(&picture, Some([0, 3, 1, 2]), 0, 1.0);
        assert_eq!((lower.w, lower.h, reds(&lower)), (3, 1, vec![3, 4, 5]));
        // half the size: each pixel the average of the four it covers, each different
        let wide = Rgb {
            w: 2,
            h: 2,
            px: [0u8, 0, 0, 40, 0, 0, 200, 0, 0, 100, 0, 0].to_vec(),
        };
        assert_eq!(reds(&turned(&wide, None, 0, 0.5)), [85]);
        // 3 by 1 at half: 2 by 1, rounded up; the last pixel covers the last column alone,
        // never one past the picture
        let odd = Rgb {
            w: 3,
            h: 1,
            px: [10u8, 0, 0, 20, 0, 0, 60, 0, 0].to_vec(),
        };
        let half = turned(&odd, None, 0, 0.5);
        assert_eq!((half.w, half.h, reds(&half)), (2, 1, vec![15, 60]));
        assert_eq!(
            area_in_picture([100, 500, 50, 350], 300, 600),
            [50, 250, 25, 175]
        );
    }
}

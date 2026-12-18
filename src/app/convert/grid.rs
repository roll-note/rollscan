//! The grid laid over the picture to compose and straighten by: thirds, the golden ratio,
//! the golden spiral, the golden triangles, diagonals, or a fine grid. Its lines are
//! worked out for a rectangle of the screen, so they keep their angles whatever its shape.
use gpui_kit::{Hsla, rgb};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app::prefs;

const PHI: f32 = std::f32::consts::GOLDEN_RATIO;

/// How many sections the fine grid has along the short side, and at most along the long.
const FINE: f32 = 6.0;
const FINE_MOST: f32 = 48.0;

/// Which grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Thirds,
    GoldenRatio,
    Spiral,
    Triangles,
    Diagonals,
    Fine,
}

impl Kind {
    /// In the order O goes through them, and the menu lists them.
    pub const ALL: [Kind; 6] = [
        Kind::Thirds,
        Kind::GoldenRatio,
        Kind::Spiral,
        Kind::Triangles,
        Kind::Diagonals,
        Kind::Fine,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Thirds => "Thirds",
            Kind::GoldenRatio => "Golden ratio",
            Kind::Spiral => "Golden spiral",
            Kind::Triangles => "Golden triangles",
            Kind::Diagonals => "Diagonals",
            Kind::Fine => "Fine grid",
        }
    }

    /// The one after it, the first after the last.
    pub fn next(self) -> Kind {
        let at = Kind::ALL.iter().position(|k| *k == self).unwrap_or(0);
        Kind::ALL[(at + 1) % Kind::ALL.len()]
    }

    /// Whether it winds one way or the other.
    pub fn turns(self) -> bool {
        self == Kind::Spiral
    }

    /// Whether it has a mirror image.
    pub fn mirrors(self) -> bool {
        matches!(self, Kind::Spiral | Kind::Triangles)
    }
}

/// The colour of the lines, picked to be seen on the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Colour {
    #[default]
    White,
    Black,
    Red,
    Yellow,
    Magenta,
    Cyan,
}

impl Colour {
    pub const ALL: [Colour; 6] = [
        Colour::White,
        Colour::Black,
        Colour::Red,
        Colour::Yellow,
        Colour::Magenta,
        Colour::Cyan,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Colour::White => "White",
            Colour::Black => "Black",
            Colour::Red => "Red",
            Colour::Yellow => "Yellow",
            Colour::Magenta => "Magenta",
            Colour::Cyan => "Cyan",
        }
    }

    /// The colour, a little see-through so the picture shows under the lines.
    pub fn hsla(self) -> Hsla {
        let hex = match self {
            Colour::White => 0xffffff,
            Colour::Black => 0x000000,
            Colour::Red => 0xff2a2a,
            Colour::Yellow => 0xffe62a,
            Colour::Magenta => 0xff2aff,
            Colour::Cyan => 0x2affff,
        };
        Hsla::from(rgb(hex)).opacity(0.8)
    }
}

/// The grid over the picture: whether it shows, which, its colour, which way the spiral
/// winds and whether it is mirrored, and whether it covers the frame or the whole picture.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    pub shown: bool,
    pub kind: Kind,
    pub colour: Colour,
    pub clockwise: bool,
    pub mirrored: bool,
    pub fit_frame: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Grid {
            shown: false,
            kind: Kind::Thirds,
            colour: Colour::White,
            clockwise: true,
            mirrored: false,
            fit_frame: true,
        }
    }
}

impl Grid {
    /// As it was left at the last run.
    pub fn kept() -> Grid {
        Grid::from_kept(prefs::get("grid"))
    }

    /// What was kept, read; anything unreadable is the grid as at first.
    fn from_kept(kept: Option<Value>) -> Grid {
        kept.and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    /// Kept for the next run.
    pub fn keep(&self) {
        if let Ok(value) = serde_json::to_value(self) {
            prefs::set("grid", value);
        }
    }

    /// The next way round: the spiral winds one way, mirrored, the other way, mirrored,
    /// the other way; the triangles are mirrored or not.
    pub fn next_orientation(&mut self) {
        if self.kind.turns() {
            (self.clockwise, self.mirrored) = match (self.clockwise, self.mirrored) {
                (true, false) => (true, true),
                (true, true) => (false, true),
                (false, true) => (false, false),
                (false, false) => (true, false),
            };
        } else if self.kind.mirrors() {
            self.mirrored = !self.mirrored;
        }
    }
}

/// The grid's lines in a rectangle `w` by `h` pixels, from its top left corner: each a
/// line through two points or more.
pub fn lines(grid: &Grid, w: f32, h: f32) -> Vec<Vec<[f32; 2]>> {
    if !(w > 0.0 && h > 0.0) {
        return Vec::new();
    }
    match grid.kind {
        Kind::Thirds => cuts(&[1.0 / 3.0, 2.0 / 3.0], &[1.0 / 3.0, 2.0 / 3.0], w, h),
        Kind::GoldenRatio => {
            let at = [1.0 / (PHI * PHI), 1.0 / PHI];
            cuts(&at, &at, w, h)
        }
        Kind::Fine => {
            let long = (FINE * w.max(h) / w.min(h)).round().clamp(FINE, FINE_MOST);
            let (across, down) = if w >= h { (long, FINE) } else { (FINE, long) };
            let shares = |n: f32| (1..n as usize).map(|i| i as f32 / n).collect::<Vec<_>>();
            cuts(&shares(across), &shares(down), w, h)
        }
        Kind::Diagonals => {
            let m = w.min(h);
            vec![
                vec![[0.0, 0.0], [m, m]],
                vec![[w, 0.0], [w - m, m]],
                vec![[0.0, h], [m, h - m]],
                vec![[w, h], [w - m, h - m]],
            ]
        }
        Kind::Triangles => {
            let (a, b, corners) = if grid.mirrored {
                ([0.0, 0.0], [w, h], [[w, 0.0], [0.0, h]])
            } else {
                ([0.0, h], [w, 0.0], [[0.0, 0.0], [w, h]])
            };
            let mut lines = vec![vec![a, b]];
            for p in corners {
                lines.push(vec![p, foot(p, a, b)]);
            }
            lines
        }
        Kind::Spiral => spiral(grid, w, h),
    }
}

/// Lines straight across at shares of the width (`across`) and down at shares of the
/// height (`down`).
fn cuts(across: &[f32], down: &[f32], w: f32, h: f32) -> Vec<Vec<[f32; 2]>> {
    let vertical = across.iter().map(|u| vec![[u * w, 0.0], [u * w, h]]);
    let horizontal = down.iter().map(|v| vec![[0.0, v * h], [w, v * h]]);
    vertical.chain(horizontal).collect()
}

/// Where the line from `p` square to the line through `a` and `b` meets it.
fn foot(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let t = ((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1]);
    [a[0] + ab[0] * t, a[1] + ab[1] * t]
}

/// The golden spiral: the rectangle cut again and again into a square and what is left,
/// a side at a time going round, and a quarter turn drawn in each square. Built across
/// a square of side 1, then stretched to the rectangle, its first cut across the long
/// side. The spiral comes first, then the cuts.
fn spiral(grid: &Grid, w: f32, h: f32) -> Vec<Vec<[f32; 2]>> {
    const STEPS: usize = 16;
    let [mut x0, mut x1, mut y0, mut y1] = [0.0f32, 1.0, 0.0, 1.0];
    let mut curve: Vec<[f32; 2]> = Vec::new();
    let mut cut_lines = Vec::new();
    for i in 0..12 {
        if x1 - x0 < 1e-4 || y1 - y0 < 1e-4 {
            break;
        }
        // the cut, the quarter turn from `a` to `b` around `c`, and what is left
        let (cut, a, b, c, left) = match i % 4 {
            0 => {
                let x = x0 + (x1 - x0) / PHI;
                (
                    [[x, y0], [x, y1]],
                    [x0, y1],
                    [x, y0],
                    [x, y1],
                    [x, x1, y0, y1],
                )
            }
            1 => {
                let y = y0 + (y1 - y0) / PHI;
                (
                    [[x0, y], [x1, y]],
                    [x0, y0],
                    [x1, y],
                    [x0, y],
                    [x0, x1, y, y1],
                )
            }
            2 => {
                let x = x1 - (x1 - x0) / PHI;
                (
                    [[x, y0], [x, y1]],
                    [x1, y0],
                    [x, y1],
                    [x, y0],
                    [x0, x, y0, y1],
                )
            }
            _ => {
                let y = y1 - (y1 - y0) / PHI;
                (
                    [[x0, y], [x1, y]],
                    [x1, y1],
                    [x0, y],
                    [x1, y],
                    [x0, x1, y0, y],
                )
            }
        };
        cut_lines.push(cut.to_vec());
        let skip = usize::from(!curve.is_empty());
        for s in skip..=STEPS {
            let t = s as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2;
            let (cos, sin) = (t.cos(), t.sin());
            curve.push([
                c[0] + (a[0] - c[0]) * cos + (b[0] - c[0]) * sin,
                c[1] + (a[1] - c[1]) * cos + (b[1] - c[1]) * sin,
            ]);
        }
        [x0, x1, y0, y1] = left;
    }
    let place = |[mut u, mut v]: [f32; 2]| {
        if h > w {
            // a quarter turn: the first cut goes across the long side, winding the same
            (u, v) = (1.0 - v, u);
        }
        if !grid.clockwise {
            v = 1.0 - v;
        }
        if grid.mirrored {
            u = 1.0 - u;
        }
        [(u * w).clamp(0.0, w), (v * h).clamp(0.0, h)]
    };
    std::iter::once(curve)
        .chain(cut_lines)
        .map(|line| line.into_iter().map(place).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    fn near_point(a: [f32; 2], b: [f32; 2]) -> bool {
        near(a[0], b[0]) && near(a[1], b[1])
    }

    fn of(kind: Kind) -> Grid {
        Grid {
            kind,
            ..Grid::default()
        }
    }

    #[test]
    fn thirds_cut_each_side_in_three() {
        let lines = lines(&Grid::default(), 300., 200.);
        assert_eq!(lines.len(), 4);
        assert!(near_point(lines[0][0], [100., 0.]) && near_point(lines[0][1], [100., 200.]));
        assert!(near_point(lines[1][0], [200., 0.]) && near_point(lines[1][1], [200., 200.]));
        assert!(near_point(lines[2][0], [0., 66.667]) && near_point(lines[2][1], [300., 66.667]));
        assert!(near_point(lines[3][0], [0., 133.333]) && near_point(lines[3][1], [300., 133.333]));
    }

    #[test]
    fn golden_ratio_lines_sit_at_0_382_and_0_618() {
        let lines = lines(&of(Kind::GoldenRatio), 1000., 1000.);
        let xs: Vec<f32> = lines[..2].iter().map(|l| l[0][0]).collect();
        let ys: Vec<f32> = lines[2..].iter().map(|l| l[0][1]).collect();
        for at in [xs, ys] {
            assert!(near(at[0], 381.966) && near(at[1], 618.034), "{at:?}");
        }
    }

    #[test]
    fn fine_grid_has_nearly_square_cells() {
        let count = |w, h| {
            let lines = lines(&of(Kind::Fine), w, h);
            let vertical = lines.iter().filter(|l| l[0][0] == l[1][0]).count();
            (vertical, lines.len() - vertical)
        };
        assert_eq!(count(300., 200.), (8, 5));
        assert_eq!(count(200., 300.), (5, 8));
    }

    #[test]
    fn diagonals_leave_each_corner_at_45_degrees() {
        let lines = lines(&of(Kind::Diagonals), 300., 200.);
        assert_eq!(lines.len(), 4);
        assert!(near_point(lines[0][0], [0., 0.]) && near_point(lines[0][1], [200., 200.]));
        assert!(near_point(lines[1][0], [300., 0.]) && near_point(lines[1][1], [100., 200.]));
        for line in &lines {
            let (dx, dy) = (line[1][0] - line[0][0], line[1][1] - line[0][1]);
            assert!(near(dx.abs(), dy.abs()), "{line:?}");
        }
    }

    #[test]
    fn golden_triangles_meet_the_diagonal_at_a_right_angle() {
        for (mirrored, diagonal) in [
            (false, [[0., 200.], [300., 0.]]),
            (true, [[0., 0.], [300., 200.]]),
        ] {
            let grid = Grid {
                mirrored,
                ..of(Kind::Triangles)
            };
            let lines = lines(&grid, 300., 200.);
            assert_eq!(lines.len(), 3);
            assert!(near_point(lines[0][0], diagonal[0]) && near_point(lines[0][1], diagonal[1]));
            let d = [
                diagonal[1][0] - diagonal[0][0],
                diagonal[1][1] - diagonal[0][1],
            ];
            for line in &lines[1..] {
                let l = [line[1][0] - line[0][0], line[1][1] - line[0][1]];
                assert!((l[0] * d[0] + l[1] * d[1]).abs() < 1e-1, "{line:?}");
                // the end is on the diagonal
                let e = [line[1][0] - diagonal[0][0], line[1][1] - diagonal[0][1]];
                assert!((e[0] * d[1] - e[1] * d[0]).abs() < 1e-1, "{line:?}");
            }
        }
    }

    #[test]
    fn the_spiral_is_one_continuous_line_from_a_corner() {
        let lines = lines(&of(Kind::Spiral), 300., 200.);
        let curve = &lines[0];
        assert!(near_point(curve[0], [0., 200.]));
        for pair in curve.windows(2) {
            let step = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
            assert!(step < 25., "a jump: {pair:?}");
        }
        // first up the left side, then right along the top: clockwise on the screen
        assert!(near_point(curve[16], [300. / PHI, 0.]));
        for p in lines.iter().flatten() {
            assert!((0.0..=300.).contains(&p[0]) && (0.0..=200.).contains(&p[1]));
        }
        // the first cut, then the one across what is left
        assert!(near(lines[1][0][0], 300. / PHI) && near(lines[1][1][0], 300. / PHI));
        assert!(near(lines[2][0][1], 200. / PHI) && near(lines[2][1][1], 200. / PHI));
    }

    #[test]
    fn spiral_on_a_portrait_cuts_the_long_side_first() {
        let lines = lines(&of(Kind::Spiral), 200., 300.);
        let first = &lines[1];
        assert!(near(first[0][1], 300. / PHI) && near(first[1][1], 300. / PHI));
        assert!(near(first[0][0], 0.) || near(first[1][0], 0.));
        // still clockwise: from the top left corner, right along the top, then down
        let curve = &lines[0];
        assert!(near_point(curve[0], [0., 0.]));
        assert!(curve[8][0] > 100. && curve[8][1] < 100., "{:?}", curve[8]);
        assert!(near_point(curve[16], [200., 300. / PHI]));
    }

    #[test]
    fn mirrored_and_anticlockwise_flip_the_spiral() {
        let (w, h) = (300., 200.);
        let plain = lines(&of(Kind::Spiral), w, h);
        let mirrored = lines(
            &Grid {
                mirrored: true,
                ..of(Kind::Spiral)
            },
            w,
            h,
        );
        let other_way = lines(
            &Grid {
                clockwise: false,
                ..of(Kind::Spiral)
            },
            w,
            h,
        );
        for ((p, m), o) in plain
            .iter()
            .flatten()
            .zip(mirrored.iter().flatten())
            .zip(other_way.iter().flatten())
        {
            assert!(near_point(*m, [w - p[0], p[1]]));
            assert!(near_point(*o, [p[0], h - p[1]]));
        }
    }

    #[test]
    fn every_kind_stays_inside_a_tiny_rectangle() {
        for kind in Kind::ALL {
            for mirrored in [false, true] {
                for (w, h) in [(1., 1.), (0.5, 300.), (300., 0.5)] {
                    let grid = Grid {
                        mirrored,
                        ..of(kind)
                    };
                    for p in lines(&grid, w, h).iter().flatten() {
                        assert!(p[0].is_finite() && p[1].is_finite(), "{kind:?} {p:?}");
                        assert!(
                            (-1e-3..=w + 1e-3).contains(&p[0])
                                && (-1e-3..=h + 1e-3).contains(&p[1]),
                            "{kind:?} {w}x{h} {p:?}"
                        );
                    }
                }
            }
            assert!(lines(&of(kind), 0., 100.).is_empty());
        }
    }

    #[test]
    fn an_unreadable_grid_is_the_default() {
        assert_eq!(Grid::from_kept(None), Grid::default());
        assert_eq!(Grid::from_kept(Some(json!("nonsense"))), Grid::default());
        assert_eq!(
            Grid::from_kept(Some(json!({"kind": "nonsense"}))),
            Grid::default()
        );
        assert_eq!(
            Grid::from_kept(Some(json!({"kind": "spiral"}))),
            of(Kind::Spiral)
        );
        let set = Grid {
            shown: true,
            kind: Kind::Triangles,
            colour: Colour::Cyan,
            clockwise: false,
            mirrored: true,
            fit_frame: false,
        };
        assert_eq!(
            Grid::from_kept(serde_json::to_value(set).ok()),
            set,
            "kept as it was set"
        );
    }

    #[test]
    fn o_goes_through_every_kind_and_back() {
        let mut kind = Kind::Thirds;
        let mut seen = Vec::new();
        for _ in 0..6 {
            seen.push(kind);
            kind = kind.next();
        }
        assert_eq!(kind, Kind::Thirds);
        assert_eq!(seen, Kind::ALL);
    }

    #[test]
    fn shift_o_goes_round_the_four_ways_of_the_spiral_and_mirrors_the_triangles() {
        let mut grid = of(Kind::Spiral);
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push((grid.clockwise, grid.mirrored));
            grid.next_orientation();
        }
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 4);
        assert_eq!((grid.clockwise, grid.mirrored), (true, false));
        let mut grid = of(Kind::Triangles);
        grid.next_orientation();
        assert!(grid.mirrored && grid.clockwise);
        let mut grid = of(Kind::Thirds);
        grid.next_orientation();
        assert_eq!(grid, of(Kind::Thirds));
    }
}

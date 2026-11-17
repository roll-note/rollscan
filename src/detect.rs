//! Find the frame in a backlit preview of the film strip.
//!
//! The film runs along the image x axis. Between two frames the film is unexposed:
//! bare base, which on a negative is the most transparent (brightest) part of the
//! strip, and on a slide the darkest. A real gap is that bright from top to bottom;
//! a thin shadow inside a picture is not, which is how the two are told apart.
//!
//! The thresholds are tuned to pixel values, so the arithmetic is kept in f32 and in
//! the same order as the numpy code this was ported from (tools/parity.py checks it).
use serde::{Deserialize, Serialize};

use crate::Gray;

pub const BASE_MARGIN: f32 = 0.04; // a gap column is within this of the bare-base level (sky: 0.05+ below)...
pub const GAP_MAX_STD: f32 = 0.02; // ...and this uniform along the column (bare base: ~0.01, picture: 0.03+)
// In a live view the bare base is grainier (0.015, some columns to 0.03), and a speck of dust
// on it makes a few columns more uneven still: a break of at most `MAX_BREAK` columns, all
// as bright as the base and this even, doesn't cut a gap in two.
pub const NEARLY_EVEN_STD: f32 = 0.04;
pub const MAX_BREAK: usize = 6;
pub const MIN_FRAME_FRACTION: f64 = 0.3; // a frame is at least this share of the image width
pub const EMPTY_FRACTION: f64 = 0.9; // this share of gap columns = no film in view
pub const WIDTH_TOLERANCE: f64 = 0.05; // a frame is within this of the calibrated width (cameras: ~1 mm of 36)
pub const MASK_LEVEL: f32 = 0.04; // columns darker than this get no light: the pressure frame's mask
pub const MAX_GAP_FRACTION: f64 = 0.15; // a gap is at most this share of the frame width (35mm: 2 of 36 mm, 6x6: 6 of 56)
pub const LONE_GAP_RANGE: f64 = 0.15; // one gap alone is trusted only if it puts the frame this close to center
pub const LONE_GAP_AGREEMENT: f64 = 0.02; // ...and other lone gaps agree with it to this share of the frame width
pub const WIDE_RUN: f64 = 1.5; // a bright run wider than this many gap widths is a gap merged with clear picture
// A bright run this close to the gap's width, with a frame's dense edge on one side, is the
// gap: the frame on its other side starts there, however clear it is (measured on a real
// roll: gaps of 41 px where the calibration said 43).
pub const GAP_TOLERANCE: f64 = 0.25;
pub const EDGE_PROBE: i64 = 4; // columns looked at just outside a run, to see what borders it
// ...or up to this many columns further out: between a gap and the picture there can be a
// soft fringe, as bright as the base but too uneven to be part of the run (measured in the
// live view of an X-T5: 3 to 8 columns).
pub const EDGE_REACH: i64 = 8;
// A run borders a picture's edge if the picture is dense there in this share of the rows
// (measured on real thin negatives: a frame's edge 0.6-1.0, the fading edge of a clear area
// inside a picture 0.35 or less).
pub const DENSE_SHARE: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Polarity {
    Negative,
    Positive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Partial,
    None,
    Empty,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Partial => "partial",
            Status::None => "none",
            Status::Empty => "empty",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Detection {
    pub status: Status,
    pub offset_px: Option<f64>, // frame center - image center; + = frame right of center
    pub frame_width_px: Option<f64>,
    pub gaps: Vec<(usize, usize)>, // (start, end) end-exclusive
}

impl Detection {
    fn without_frame(status: Status, gaps: Vec<(usize, usize)>) -> Self {
        Detection {
            status,
            offset_px: None,
            frame_width_px: None,
            gaps,
        }
    }
}

/// Mean of each column over rows `r0..r1`.
fn column_means(img: &Gray, r0: usize, r1: usize, value: impl Fn(f32) -> f32) -> Vec<f32> {
    let mut mean = vec![0f32; img.w];
    for y in r0..r1 {
        for (m, &v) in mean.iter_mut().zip(img.row(y)) {
            *m += value(v);
        }
    }
    let n = (r1 - r0) as f32;
    mean.iter_mut().for_each(|m| *m /= n);
    mean
}

/// A pixel as the detector reads it: on a slide, dark and bright swap places.
fn value(polarity: Polarity, v: f32) -> f32 {
    if polarity == Polarity::Positive {
        1.0 - v
    } else {
        v
    }
}

/// Mean and standard deviation of each column, over the central rows.
fn profiles(img: &Gray, polarity: Polarity) -> (Vec<f32>, Vec<f32>) {
    let (r0, r1) = (img.h / 4, 3 * img.h / 4); // central rows: away from sprocket holes and film edges
    let value = |v: f32| value(polarity, v);
    let mean = column_means(img, r0, r1, value);
    let mut std = vec![0f32; img.w];
    for y in r0..r1 {
        for ((s, &m), &v) in std.iter_mut().zip(&mean).zip(img.row(y)) {
            let d = value(v) - m;
            *s += d * d;
        }
    }
    let n = (r1 - r0) as f32;
    std.iter_mut().for_each(|s| *s = (*s / n).sqrt());
    (mean, std)
}

/// The q-th percentile (0..100), linearly interpolated between the two nearest values.
fn percentile(values: &[f32], q: f64) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let n = sorted.len();
    let q = q / 100.0;
    let index = n as f64 * q + (1.0 - q) - 1.0;
    let lo = (index.floor() as usize).min(n - 1);
    let hi = (lo + 1).min(n - 1);
    let t = index - lo as f64;
    let (a, b) = (sorted[lo], sorted[hi]);
    let diff = (b - a) as f64;
    (if t >= 0.5 {
        b as f64 - diff * (1.0 - t)
    } else {
        a as f64 + diff * t
    }) as f32
}

/// The bare base's level: that of the brightest columns, once the picture's thinnest bright
/// lines are taken out (each column replaced by the median of the `FRINGE` around it). A
/// camera sharpens its live view, and leaves a column or two brighter than anything on the
/// film beside every sharp dark edge: those are not the base.
fn base_level(mean: &[f32]) -> f32 {
    const FRINGE: usize = 9;
    let half = FRINGE / 2;
    let smooth: Vec<f32> = (0..mean.len())
        .map(|x| {
            let around = &mean[x.saturating_sub(half)..(x + half + 1).min(mean.len())];
            percentile(around, 50.0)
        })
        .collect();
    percentile(&smooth, 99.0)
}

/// Runs of true columns: runs less than `MERGE` columns apart are joined, then runs
/// narrower than `min_width` are dropped.
fn runs(mask: &[bool], min_width: usize) -> Vec<(usize, usize)> {
    const MERGE: usize = 3;
    let mut merged: Vec<(usize, usize)> = Vec::new();
    let mut start = None;
    for x in 0..=mask.len() {
        let on = x < mask.len() && mask[x];
        match (start, on) {
            (None, true) => start = Some(x),
            (Some(s), false) => {
                start = None;
                match merged.last_mut() {
                    Some(last) if s - last.1 < MERGE => last.1 = x,
                    _ => merged.push((s, x)),
                }
            }
            _ => {}
        }
    }
    merged.retain(|&(s, e)| e - s >= min_width);
    merged
}

/// Runs a few columns apart are one run when every column between them is as bright as the
/// base and only a little too uneven: grain and noise, not picture.
fn bridge(runs: Vec<(usize, usize)>, nearly: &[bool], max_break: usize) -> Vec<(usize, usize)> {
    let mut bridged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in runs {
        match bridged.last_mut() {
            Some(last) if s - last.1 <= max_break && nearly[last.1..s].iter().all(|&n| n) => {
                last.1 = e
            }
            _ => bridged.push((s, e)),
        }
    }
    bridged
}

/// `expected_width_px` and `gap_px` come from the calibration: how wide a frame is in the
/// picture, and how wide the gap between two frames.
pub fn detect_frame(
    img: &Gray,
    polarity: Polarity,
    expected_width_px: Option<f64>,
    gap_px: Option<f64>,
) -> Detection {
    let w = img.w;
    let expected_width_px = expected_width_px.filter(|&width| width != 0.0);
    let (mean, std) = profiles(img, polarity);
    let base = base_level(&mean);
    let gap_cols: Vec<bool> = mean
        .iter()
        .zip(&std)
        .map(|(&m, &s)| m > base - BASE_MARGIN && s < GAP_MAX_STD)
        .collect();
    let share = gap_cols.iter().filter(|&&g| g).count() as f64 / w as f64;
    if share >= EMPTY_FRACTION {
        return Detection::without_frame(Status::Empty, Vec::new());
    }

    let min_width = ((0.01 * w as f64) as usize).max(4);
    let nearly: Vec<bool> = mean
        .iter()
        .zip(&std)
        .map(|(&m, &s)| m > base - BASE_MARGIN && s < NEARLY_EVEN_STD)
        .collect();
    let mut gaps = bridge(runs(&gap_cols, 1), &nearly, MAX_BREAK);
    gaps.retain(|&(s, e)| e - s >= min_width);
    let center = w as f64 / 2.0;

    let Some(width) = expected_width_px else {
        // Not calibrated yet: two gaps in a row far enough apart to hold a frame.
        let frames = gaps
            .windows(2)
            .filter(|pair| (pair[1].0 - pair[0].1) as f64 >= MIN_FRAME_FRACTION * w as f64);
        let off_center =
            |pair: &&[(usize, usize)]| ((pair[0].1 + pair[1].0) as f64 / 2.0 - center).abs();
        let Some(pair) = frames.min_by(|a, b| off_center(a).total_cmp(&off_center(b))) else {
            return Detection::without_frame(Status::None, gaps);
        };
        let (x0, x1) = (pair[0].1, pair[1].0);
        return Detection {
            status: Status::Ok,
            offset_px: Some((x0 + x1) as f64 / 2.0 - center),
            frame_width_px: Some((x1 - x0) as f64),
            gaps,
        };
    };

    // A bright run only says where a frame's edge is on a side where dense picture borders
    // it: on a thin negative the clear parts of a picture look like the gap, and a run fades
    // out where the picture slowly gets denser, not at an edge.
    let (r0, r1) = (img.h / 4, 3 * img.h / 4);
    let lit = lit_columns(img, img);
    let dense = |x0: i64, x1: i64| {
        if x0 < lit.0 as i64 || x1 > lit.1 as i64 {
            return false; // the window's edge or the picture's: no frame there
        }
        let (x0, x1) = (x0 as usize, x1 as usize);
        let rows = (r0..r1).filter(|&y| {
            let sum = img.row(y)[x0..x1]
                .iter()
                .fold(0f32, |sum, &v| sum + value(polarity, v));
            (sum / (x1 - x0) as f32) < base - BASE_MARGIN
        });
        rows.count() as f64 / (r1 - r0) as f64 >= DENSE_SHARE
    };
    let (mut lefts, mut rights): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new()); // where this frame may start, and end
    // The same, but not seen: worked out from the edge on the other side of a gap. Only
    // ever good for a lone reading, and nothing is worked out from these in turn.
    let (mut unseen_lefts, mut unseen_rights): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    // And the surest: the two edges of a gap seen from both sides, dense picture a gap's
    // width apart. A lone reading from one of these outweighs the others.
    let (mut sure_lefts, mut sure_rights): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    for &(s, e) in &gaps {
        // Where dense picture borders a run, a frame ends or starts: this one. Or, if the
        // run is wider than any real gap (a gap merged with picture as clear as the base, or
        // with blank film), maybe its neighbour, and this one is a gap's width further.
        let neighbour_gap = gap_px.filter(|&gap| (e - s) as f64 > WIDE_RUN * gap);
        let (s, e) = (s as i64, e as i64);
        // The picture's edge is where it gets dense: at the run's end, or a fringe further.
        // (A probe is dense as soon as part of it is: its first dense column is the edge.)
        let before = (0..=EDGE_REACH)
            .map(|d| s - d)
            .find(|&x| dense(x - EDGE_PROBE, x))
            .map(|x| {
                (0..EDGE_PROBE)
                    .map(|i| x - i)
                    .find(|&c| dense(c - 1, c))
                    .unwrap_or(x)
            });
        let after = (0..=EDGE_REACH)
            .map(|d| e + d)
            .find(|&x| dense(x, x + EDGE_PROBE))
            .map(|x| {
                (0..EDGE_PROBE)
                    .map(|i| x + i)
                    .find(|&c| dense(c, c + 1))
                    .unwrap_or(x)
            });
        if let Some(x) = before {
            // a picture ends where the run starts
            rights.push(x as f64);
            lefts.extend(neighbour_gap.map(|gap| x as f64 + gap));
        }
        if let Some(x) = after {
            // a picture starts where the run ends
            lefts.push(x as f64);
            rights.extend(neighbour_gap.map(|gap| x as f64 - gap));
        }
        // A frame's edge on one side only, and from it to the run's other end is a gap's
        // width: the run is the gap, and the other frame's edge is at its other end, in
        // picture too clear to show it.
        let is_gap = |from: i64, to: i64| {
            gap_px.is_some_and(|gap| ((to - from) as f64 - gap).abs() <= GAP_TOLERANCE * gap)
        };
        match (before, after) {
            (Some(x0), Some(x1)) if is_gap(x0, x1) => {
                sure_rights.push(x0 as f64);
                sure_lefts.push(x1 as f64);
            }
            (Some(x), None) if is_gap(x, e) => unseen_lefts.push(e as f64),
            (None, Some(x)) if is_gap(s, x) => unseen_rights.push(s as f64),
            _ => {}
        }
    }

    // Both edges, the right distance apart: a false edge inside the picture is skipped over.
    let mut frame: Option<(f64, f64)> = None;
    for &x0 in &lefts {
        for &x1 in &rights {
            let fits = ((x1 - x0) - width).abs() <= WIDTH_TOLERANCE * width;
            let off = |f: (f64, f64)| ((f.0 + f.1) / 2.0 - center).abs();
            if fits && frame.is_none_or(|best| off((x0, x1)) < off(best)) {
                frame = Some((x0, x1));
            }
        }
    }
    if let Some((x0, x1)) = frame {
        return Detection {
            status: Status::Ok,
            offset_px: Some((x0 + x1) / 2.0 - center),
            frame_width_px: Some(x1 - x0),
            gaps,
        };
    }

    // One edge to go on. Only a reading that puts the frame near the center is believable
    // (the film was just moved by a frame, or lined up by hand). Several that disagree: no
    // telling.
    let (half, near) = (width / 2.0, LONE_GAP_RANGE * width);
    let near_center = |lefts: &[f64], rights: &[f64]| -> Vec<f64> {
        let lefts = lefts.iter().map(|x0| x0 + half - center);
        let rights = rights.iter().map(|x1| x1 - half - center);
        lefts
            .chain(rights)
            .filter(|offset| offset.abs() <= near)
            .collect()
    };
    let mut readings = near_center(&sure_lefts, &sure_rights);
    if readings.is_empty() {
        lefts.extend(unseen_lefts);
        rights.extend(unseen_rights);
        readings = near_center(&lefts, &rights);
    }
    let min = readings.iter().copied().fold(f64::INFINITY, f64::min);
    let max = readings.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !readings.is_empty() && max - min <= LONE_GAP_AGREEMENT * width {
        return Detection {
            status: Status::Partial,
            offset_px: Some(readings.iter().sum::<f64>() / readings.len() as f64),
            frame_width_px: Some(width),
            gaps,
        };
    }

    Detection::without_frame(Status::None, gaps)
}

/// The columns the light reaches in both previews, a little inside the edges. Outside
/// them is the pressure frame's window (the mask), which doesn't move with the film.
/// How much two pictures of the same view differ: the largest change in a column's mean
/// brightness, once a change of the whole picture's brightness (a lamp that flickers) is
/// taken out. Close to 0 when nothing moved; film moving by half a pixel changes the
/// columns at a frame's edge by a quarter of the edge's contrast.
pub fn profile_change(a: &Gray, b: &Gray) -> f32 {
    if (a.w, a.h) != (b.w, b.h) {
        return f32::INFINITY;
    }
    let (pa, pb) = (
        column_means(a, 0, a.h, |v| v),
        column_means(b, 0, b.h, |v| v),
    );
    let overall = pa.iter().zip(&pb).map(|(x, y)| y - x).sum::<f32>() / a.w.max(1) as f32;
    pa.iter()
        .zip(&pb)
        .map(|(x, y)| (y - x - overall).abs())
        .fold(0.0, f32::max)
}

fn lit_columns(a: &Gray, b: &Gray) -> (usize, usize) {
    let w = a.w;
    let (mut lo, mut hi) = (0, w);
    for img in [a, b] {
        let cols = column_means(img, 0, img.h, |v| v);
        let level = MASK_LEVEL.max(0.15 * percentile(&cols, 95.0));
        let mut lit = (0..w).filter(|&x| cols[x] > level);
        if let Some(first) = lit.next() {
            lo = lo.max(first);
            hi = hi.min(lit.next_back().unwrap_or(first) + 1);
        }
    }
    let margin = (0.01 * w as f64) as usize;
    if (hi as i64 - lo as i64 - 2 * margin as i64) < (w / 4) as i64 {
        return (0, w); // too little left to compare: use everything
    }
    (lo + margin, hi - margin)
}

/// How tall the film shows in the pressure frame's window, in pixels: the picture's height,
/// since the window is made to its size. `None` when the window's top or bottom isn't in
/// the picture. The camera is taken to be level with the film.
pub fn film_height_px(img: &Gray) -> Option<f64> {
    let (lo, hi) = lit_columns(img, img);
    // A row of film gets light somewhere, however dense the picture: in the gaps at least.
    // So a row is as bright as its brightest few pixels, not as its average.
    let rows: Vec<f32> = (0..img.h)
        .map(|y| percentile(&img.row(y)[lo..hi], 97.0))
        .collect();
    let level = MASK_LEVEL.max(0.5 * percentile(&rows, 95.0));
    // The window is the tallest stretch of lit rows: a reflection elsewhere is not film.
    let lit: Vec<bool> = rows.iter().map(|&v| v > level).collect();
    let (first, end) = runs(&lit, 1).into_iter().max_by_key(|&(s, e)| e - s)?;
    let last = end - 1;
    if first == 0 || last == img.h - 1 || last - first < img.h / 4 {
        return None; // the window's edge isn't in the picture, or this isn't a window
    }
    // where the light crosses the level, between the last dark row and the first lit one
    let cross = |dark: usize, lit: usize| ((rows[lit] - level) / (rows[lit] - rows[dark])) as f64;
    let top = first as f64 - cross(first - 1, first);
    let bottom = last as f64 + cross(last + 1, last);
    Some(bottom - top)
}

/// Column means over all rows of columns `lo..hi`, with the mean of the whole area taken off.
fn centered_profile(img: &Gray, lo: usize, hi: usize) -> Vec<f32> {
    let cols = &column_means(img, 0, img.h, |v| v)[lo..hi];
    let total: f64 = (0..img.h)
        .flat_map(|y| &img.row(y)[lo..hi])
        .map(|&v| v as f64)
        .sum();
    let mean = (total / ((hi - lo) * img.h) as f64) as f32;
    cols.iter().map(|&c| c - mean).collect()
}

/// How many pixels the strip moved along x from preview a to preview b (+ = right).
pub fn measure_shift(a: &Gray, b: &Gray) -> f64 {
    let (lo, hi) = lit_columns(a, b);
    let (pa, pb) = (centered_profile(a, lo, hi), centered_profile(b, lo, hi));
    let n = pa.len() as i64;
    // Cross-correlation at every lag from -(n-1) to n-1; index k is lag k - (n-1).
    let corr: Vec<f32> = (0..2 * n - 1)
        .map(|k| {
            let lag = k - (n - 1);
            let sum: f64 = (0.max(-lag)..n.min(n - lag))
                .map(|i| pb[(i + lag) as usize] as f64 * pa[i as usize] as f64)
                .sum();
            sum as f32
        })
        .collect();
    let mut k = 0;
    for (i, &c) in corr.iter().enumerate() {
        if c > corr[k] {
            k = i;
        }
    }
    let mut lag = (k as i64 - (n - 1)) as f32;
    if 0 < k && k < corr.len() - 1 {
        // parabolic sub-pixel refinement
        let (y0, y1, y2) = (corr[k - 1], corr[k], corr[k + 1]);
        let denom = y0 - 2.0 * y1 + y2;
        if denom != 0.0 {
            lag += 0.5 * (y0 - y2) / denom;
        }
    }
    lag as f64
}

#[cfg(test)]
mod tests {
    use super::Polarity::{Negative, Positive};
    use super::*;
    use crate::testing::synth::{Rng, roll, strip, strip_1024, strip_sized};

    const R0: usize = 115; // int(0.15 * 768): the picture's first row in a synthetic strip
    const R1: usize = 652; // int(0.85 * 768)

    fn close(value: Option<f64>, to: f64, tolerance: f64) -> bool {
        value.is_some_and(|v| (v - to).abs() <= tolerance)
    }

    #[test]
    fn centered_frame() {
        let d = detect_frame(&strip_1024(&[(0, 80), (944, 1024)]), Negative, None, None);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 2.0));
        assert!(close(d.frame_width_px, 864.0, 4.0));
    }

    #[test]
    fn frame_shifted_right() {
        let d = detect_frame(&strip_1024(&[(40, 120), (984, 1024)]), Negative, None, None);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 40.0, 2.0));
    }

    #[test]
    fn positive_polarity() {
        let img = strip(1024, 768, &[(0, 80), (944, 1024)], Positive);
        let d = detect_frame(&img, Positive, None, None);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 2.0));
    }

    #[test]
    fn thin_shadow_band_is_not_a_gap() {
        let mut img = strip_1024(&[(0, 80), (944, 1024)]);
        img.fill(230..460, 500..560, |_| 0.88); // thin, bright patch inside the frame
        let d = detect_frame(&img, Negative, None, None);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 2.0));
    }

    #[test]
    fn single_gap_uses_expected_width() {
        let d = detect_frame(&strip_1024(&[(0, 100)]), Negative, Some(864.0), None);
        assert_eq!(d.status, Status::Partial);
        assert!(close(d.offset_px, 20.0, 3.0));
    }

    #[test]
    fn bright_run_wider_than_any_gap_is_not_used() {
        // Thin negative: the left of the picture is as clear as the base and merges with the gap
        // into one wide run, whose edge is not where the picture starts. The right gap is right.
        let d = detect_frame(
            &strip_1024(&[(170, 400), (812, 850)]),
            Negative,
            Some(600.0),
            None,
        );
        assert_eq!(d.status, Status::Partial);
        assert!(close(d.offset_px, 0.0, 3.0));
    }

    #[test]
    fn lone_gap_implying_a_frame_far_off_center_is_not_trusted() {
        // More likely a bright stripe in the picture than a gap: say so rather than move the
        // film by a third of a frame.
        let d = detect_frame(&strip_1024(&[(600, 640)]), Negative, Some(864.0), None);
        assert_eq!(d.status, Status::None);
    }

    #[test]
    fn lone_gaps_that_disagree_are_ambiguous() {
        // not a frame width apart, and each puts the frame somewhere else near the center
        let d = detect_frame(
            &strip_1024(&[(60, 100), (900, 940)]),
            Negative,
            Some(700.0),
            None,
        );
        assert_eq!(d.status, Status::None);
    }

    #[test]
    fn neighbouring_frame_places_a_frame_whose_own_edge_is_clear() {
        // Thin negative, as on a real roll: the previous frame ends in dense picture at x=100,
        // then come the gap and a part of this frame as clear as the base, in one bright run.
        // This frame starts a gap's width after the previous one ends.
        let img = strip_1024(&[(100, 300)]);
        let d = detect_frame(&img, Negative, Some(700.0), Some(40.0));
        assert_eq!(d.status, Status::Partial);
        assert!(close(d.offset_px, 100.0 + 40.0 + 350.0 - 512.0, 1.0));
        // without the gap's width (a calibration made before it was recorded): no telling
        assert_eq!(
            detect_frame(&img, Negative, Some(700.0), None).status,
            Status::None
        );
    }

    #[test]
    fn bright_stripe_that_fades_into_the_picture_is_not_an_edge() {
        // A clear band inside a thin picture is as bright and even as a gap, and can be as
        // wide. But a gap is bordered by the picture's edge from top to bottom; this band is
        // only bordered by something dense in a third of the rows.
        let mut img = strip_1024(&[(130, 150)]);
        let trusted = detect_frame(&img, Negative, Some(700.0), Some(40.0));
        assert_eq!(trusted.status, Status::Partial); // a real gap: the frame starts at 150
        assert!(close(trusted.offset_px, 150.0 + 350.0 - 512.0, 1.0));
        let mut rng = Rng::new(4);
        for cols in [100..130, 150..180] {
            img.fill(0..460, cols, |_| 0.9 + rng.normal(0.0, 0.008));
        }
        let d = detect_frame(&img, Negative, Some(700.0), Some(40.0));
        assert_eq!(d.gaps, [(130, 150)]);
        assert_eq!(d.status, Status::None);
    }

    #[test]
    fn soft_fringe_between_a_gap_and_the_picture_does_not_hide_the_edge() {
        // Seen in a live view: a few columns between the gap and the picture that are as
        // bright as the base but uneven (the lens's softness, the camera's own sharpening
        // and focus marks). The picture is dense right after them.
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        let mut rng = Rng::new(6);
        for cols in [140..146, 878..884] {
            img.fill(0..768, cols, |_| rng.normal(0.9, 0.04).clamp(0.0, 1.0));
        }
        let d = detect_frame(&img, Negative, Some(732.0), Some(40.0));
        assert_eq!(d.gaps, [(100, 140), (884, 924)]);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 1.0));
        assert!(close(d.frame_width_px, 732.0, 1.0)); // the picture, without the fringe
    }

    /// A strip whose one gap is at 100..`gap_end`, and whose frame after it starts as clear
    /// as the base: bright, but uneven like a picture, so not part of the bright run.
    fn clear_start_after_gap(gap_end: usize) -> Gray {
        let mut img = strip_1024(&[(100, gap_end as i64)]);
        let mut rng = Rng::new(7);
        img.fill(0..768, gap_end..gap_end + 60, |_| {
            rng.normal(0.9, 0.04).clamp(0.0, 1.0)
        });
        img
    }

    #[test]
    fn gap_wide_band_after_a_frame_s_dense_end_is_the_gap() {
        // Seen on a real thin negative: the previous frame ends in dense picture, then comes
        // a bright band as wide as a gap, then this frame, as clear as the base where it
        // starts. The band is the gap: this frame starts where it stops.
        let d = detect_frame(
            &clear_start_after_gap(140),
            Negative,
            Some(700.0),
            Some(40.0),
        );
        assert_eq!(d.gaps, [(100, 140)]);
        assert_eq!(d.status, Status::Partial); // one edge, and not a seen one: never more
        assert!(close(d.offset_px, 140.0 + 350.0 - 512.0, 1.0));
        // without the gap's width in the calibration: no telling
        let d = detect_frame(&clear_start_after_gap(140), Negative, Some(700.0), None);
        assert_eq!(d.status, Status::None);
    }

    #[test]
    fn band_that_is_not_a_gap_s_width_is_not_taken_for_the_gap() {
        // Too wide for a gap, too narrow to be a gap merged with clear picture: a clear
        // stripe in a picture, next to something dense.
        let d = detect_frame(
            &clear_start_after_gap(155),
            Negative,
            Some(700.0),
            Some(40.0),
        );
        assert_eq!(d.gaps, [(100, 155)]);
        assert_eq!(d.status, Status::None);
        // and too narrow
        let d = detect_frame(
            &clear_start_after_gap(125),
            Negative,
            Some(700.0),
            Some(40.0),
        );
        assert_eq!(d.gaps, [(100, 125)]);
        assert_eq!(d.status, Status::None);
    }

    #[test]
    fn gap_wide_band_with_no_dense_picture_beside_it_is_not_trusted() {
        // The same band, but what is left of it is the window's edge, not a frame: nothing
        // says it is a gap.
        let mut img = clear_start_after_gap(140);
        img.fill(0..768, 0..100, |_| 0.0);
        let d = detect_frame(&img, Negative, Some(700.0), Some(40.0));
        assert_eq!(d.gaps, [(100, 140)]);
        assert_eq!(d.status, Status::None);
    }

    #[test]
    fn gap_seen_from_both_sides_outweighs_a_lone_edge_inside_the_picture() {
        // Seen on a real thin negative: the left gap has dense picture on both sides, a gap's
        // width apart. Further right the picture turns as clear as the base and stays so up
        // to the window's edge: where it turns clear looks like a frame's end, and says the
        // frame is somewhere else. The gap is believed.
        let mut img = strip_1024(&[(100, 140), (780, 900)]);
        img.fill(0..768, 900..1024, |_| 0.0);
        let d = detect_frame(&img, Negative, Some(700.0), Some(40.0));
        assert_eq!(d.gaps, [(100, 140), (780, 900)]);
        assert_eq!(d.status, Status::Partial);
        assert!(close(d.offset_px, 140.0 + 350.0 - 512.0, 1.0));
    }

    #[test]
    fn grain_and_a_speck_of_dust_do_not_cut_a_gap_in_two() {
        // Seen in a live view: the gap's columns are close to too uneven, and from one
        // picture to the next a few of them are. What is left of the gap next to the frame
        // can then be too narrow to count, and the frame's edge is lost.
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        let mut rng = Rng::new(8);
        img.fill(0..768, 127..132, |_| rng.normal(0.9, 0.03).clamp(0.0, 1.0));
        let d = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        assert_eq!(d.gaps, [(100, 140), (884, 924)]);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 1.0));
        // a break that wide in a gap is not grain: picture, and the gap stays cut
        img.fill(0..768, 120..132, |_| rng.normal(0.9, 0.03).clamp(0.0, 1.0));
        let d = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        assert_eq!(d.gaps, [(100, 120), (884, 924)]);
    }

    /// A strip seen through a pressure frame whose window shows rows `top..bottom`.
    fn through_a_window(mut img: Gray, top: usize, bottom: usize) -> Gray {
        let (w, h) = (img.w, img.h);
        img.fill(0..top, 0..w, |_| 0.01);
        img.fill(bottom..h, 0..w, |_| 0.01);
        img
    }

    #[test]
    fn film_height_is_the_window_s() {
        let img = through_a_window(strip_1024(&[(100, 140), (884, 924)]), 120, 648);
        let height = film_height_px(&img);
        assert!(close(height, 528.0, 1.0), "{height:?}");
    }

    #[test]
    fn dense_band_along_the_picture_s_edge_does_not_shorten_the_film() {
        // A bright sky on a negative: the picture's first rows are nearly black from one
        // side of the frame to the other. The gaps beside it still show the film is there.
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        img.fill(120..260, 140..884, |_| 0.06);
        let height = film_height_px(&through_a_window(img, 120, 648));
        assert!(close(height, 528.0, 1.0), "{height:?}");
    }

    #[test]
    fn stray_light_outside_the_window_is_not_film() {
        // a reflection on the pressure frame: a few bright rows well away from the window
        let mut img = through_a_window(strip_1024(&[(100, 140), (884, 924)]), 120, 648);
        img.fill(30..33, 300..500, |_| 0.8);
        let height = film_height_px(&img);
        assert!(close(height, 528.0, 1.0), "{height:?}");
    }

    #[test]
    fn film_height_is_unknown_when_the_window_s_edge_is_not_in_the_picture() {
        // the film fills the picture from top to bottom: where it ends can't be seen
        assert_eq!(film_height_px(&strip_1024(&[(100, 140)])), None);
        let img = through_a_window(strip_1024(&[(100, 140)]), 0, 648);
        assert_eq!(film_height_px(&img), None);
    }

    #[test]
    fn bright_fringes_along_sharp_edges_are_not_the_base_level() {
        // Seen in a live view: the camera sharpens what it shows, which leaves a column or
        // two brighter than anything on the film beside every sharp dark edge (the window's,
        // and each dense bar in the picture). Enough of them and the brightest columns of
        // the picture are fringes: the bare base, a little darker, must still be found.
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        for x in (200..800).step_by(40) {
            img.fill(0..768, x..x + 2, |_| 0.97);
        }
        let d = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        assert_eq!(d.gaps, [(100, 140), (884, 924)]);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 1.0));
    }

    #[test]
    fn two_fading_bands_a_frame_apart_are_not_a_frame() {
        // Seen on a real thin negative: a wide clear run on the left, ending where the picture
        // slowly gets denser, and a thin clear stripe on the right, happened to be a frame's
        // width apart. Neither is bordered by an edge, so they place nothing.
        let mut img = strip_1024(&[(100, 200), (880, 895)]);
        img.fill(0..768, 0..100, |_| 0.0); // the window's edge, not the previous frame
        assert_eq!(
            detect_frame(&img, Negative, Some(700.0), Some(40.0)).status,
            Status::Ok
        );
        let mut rng = Rng::new(5);
        for cols in [200..230, 850..880, 895..925] {
            img.fill(0..460, cols, |_| 0.9 + rng.normal(0.0, 0.008));
        }
        let d = detect_frame(&img, Negative, Some(700.0), Some(40.0));
        assert_eq!(d.gaps, [(100, 200), (880, 895)]);
        assert_eq!(d.status, Status::None);
    }

    #[test]
    fn the_window_s_edge_is_not_a_frame_s() {
        // Dense picture left of a wide run is the previous frame: this one starts a gap later.
        let mut img = strip_1024(&[(60, 260)]);
        let d = detect_frame(&img, Negative, Some(864.0), Some(40.0));
        assert_eq!(d.status, Status::Partial);
        assert!(close(d.offset_px, 60.0 + 40.0 + 432.0 - 512.0, 1.0));
        // The pressure frame's window is black beyond its edge, like very dense picture,
        // but it is no frame.
        img.fill(0..768, 0..60, |_| 0.0);
        img.fill(0..768, 1000..1024, |_| 0.0);
        let d = detect_frame(&img, Negative, Some(864.0), Some(40.0));
        assert_eq!(d.gaps, [(60, 260)]);
        assert_eq!(d.status, Status::None);
    }

    #[test]
    fn single_gap_without_expected_width_is_none() {
        let d = detect_frame(&strip_1024(&[(0, 100)]), Negative, None, None);
        assert_eq!(d.status, Status::None);
    }

    #[test]
    fn blank_backlight_is_empty() {
        let mut rng = Rng::new(1);
        let mut img = strip_1024(&[]);
        img.fill(0..768, 0..1024, |_| {
            (0.9 + rng.normal(0.0, 0.008)).clamp(0.0, 1.0)
        });
        assert_eq!(
            detect_frame(&img, Negative, None, None).status,
            Status::Empty
        );
    }

    #[test]
    fn a_picture_that_moved_differs_and_one_that_only_got_brighter_does_not() {
        let still = strip_1024(&[(100, 140), (880, 920)]);
        assert_eq!(profile_change(&still, &still), 0.0);
        let mut brighter = still.clone();
        brighter.px.iter_mut().for_each(|v| *v += 0.03);
        assert!(profile_change(&still, &brighter) < 0.001);
        assert!(profile_change(&still, &roll(&still, 1)) > 0.05);
        let other = strip_sized(512, 384, &[(50, 70)]);
        assert_eq!(profile_change(&still, &other), f32::INFINITY);
    }

    #[test]
    fn measures_a_shift() {
        for shift in [37, -23] {
            let a = strip_1024(&[(0, 80), (944, 1024)]);
            let b = roll(&a, shift);
            assert!((measure_shift(&a, &b) - shift as f64).abs() <= 0.5);
        }
    }

    #[test]
    fn full_height_thin_band_rejected_with_expected_width() {
        // A near-base stripe inside the picture (dark doorway, night sky) spanning the rows
        // the detector looks at: bright and even, so it looks like a gap.
        let mut img = strip_1024(&[(0, 80), (944, 1024)]);
        img.fill(0..768, 300..320, |_| 0.9);
        let d = detect_frame(&img, Negative, Some(864.0), None);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 2.0));
        assert!(close(d.frame_width_px, 864.0, 4.0));
    }

    #[test]
    fn measure_shift_ignores_the_mask() {
        // The pressure frame's window is black and stays put while the film moves under it.
        // On a thin, low-contrast negative its edges outweigh the picture in the profile.
        let mut a = strip_1024(&[(0, 80), (944, 1024)]);
        a.fill(0..768, 0..1024, |v| 0.6 + 0.15 * (v - 0.5));
        let mut b = roll(&a, -120);
        for img in [&mut a, &mut b] {
            img.fill(0..768, 0..20, |_| 0.0);
            img.fill(0..768, 1004..1024, |_| 0.0);
        }
        assert!((measure_shift(&a, &b) + 120.0).abs() <= 0.5);
    }

    #[test]
    fn bright_low_contrast_negative_has_no_false_gaps() {
        // A thin negative (shade, night): the picture is nearly as bright as the bare base,
        // and some of its columns are smooth. Measured on a real X-T5 shot at 1024 px: bare base
        // varies by about 0.01 along a column, the smoothest picture columns by 0.03 or more.
        let mut img = strip_1024(&[(0, 60), (964, 1024)]);
        let mut rng = Rng::new(1);
        img.fill(R0..R1, 60..964, |v| 0.62 + 0.25 * (v - 0.45)); // high-key, flat
        img.fill(R0..R1, 300..340, |_| rng.normal(0.85, 0.035)); // a smooth bright patch
        let d = detect_frame(&img, Negative, None, None);
        assert_eq!(d.gaps, [(0, 60), (964, 1024)]);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 2.0));
    }

    #[test]
    fn smooth_sky_is_not_a_gap() {
        // A clear sky on a negative is dense: smooth like the bare base, but clearly darker.
        // Measured on a real shot: base 0.73, sky 0.66-0.69, both varying by 0.02 or less.
        let mut img = strip_1024(&[(0, 60)]);
        let (mut base, mut sky) = (Rng::new(2), Rng::new(3));
        img.fill(0..768, 0..60, |_| 0.73 + base.normal(0.0, 0.003));
        img.fill(R0..R1, 60..400, |_| 0.675 + sky.normal(0.0, 0.012));
        let d = detect_frame(&img, Negative, Some(900.0), None);
        assert_eq!(d.gaps, [(0, 60)]);
        assert_eq!(d.status, Status::Partial);
        assert!(close(d.offset_px, 60.0 + 450.0 - 512.0, 2.0));
    }
}

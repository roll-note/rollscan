//! Find the frame in a backlit preview of the film strip.
//!
//! The film runs along the image x axis. Between two frames the film is unexposed:
//! bare base, which on a negative is the most transparent (brightest) part of the
//! strip, and on a slide the darkest. A real gap is that bright from top to bottom;
//! a thin shadow inside a picture is not, which is how the two are told apart.
//!
//! The thresholds are tuned to pixel values, so the arithmetic is kept in f32 and in
//! the same order as the numpy code this was ported from.
use serde::{Deserialize, Serialize};

use crate::Gray;

pub const BASE_MARGIN: f32 = 0.04; // a gap column is within this of the bare-base level (sky: 0.05+ below)...
pub const GAP_MAX_STD: f32 = 0.02; // ...and this uniform along the column (bare base: ~0.01, picture: 0.03+)
// In a live view the bare base is grainier (0.015, some columns to 0.03), and a speck of dust
// on it makes a few columns more uneven still: a break of at most `MAX_BREAK` columns, all
// as bright as the base and this even, doesn't cut a gap in two.
pub const NEARLY_EVEN_STD: f32 = 0.04;
pub const MAX_BREAK: usize = 6;
// With the base's grain measured on this film, a gap column may be this many times as uneven.
pub const GRAIN_MARGIN: f32 = 1.5;
// ...and no more than this many times, when that is under `GAP_MAX_STD`: picture as clear as
// the base is still grainier than it, and must not join the gap (measured in an X-T5's live
// view on a disposable camera's roll: base 0.0046, clear picture 0.016 and up, which the
// fixed 0.02 let into the gaps and so lost the frames' edges).
pub const BASE_GRAINS: f32 = 3.0;
pub const BLANK_SPREAD: f32 = 0.1; // a blank frame's columns are within this of one another (the lamp falls off)
pub const MIN_PICKED: (usize, usize) = (4, 16); // columns and rows a gap picked by hand must have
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
// Two runs as even as a measured base, each from this many gap widths up to `WIDE_RUN`, a
// frame's width apart, are the gaps either side of a frame too thin to show its edges (a
// disposable camera spaces its frames unevenly: gaps of 26 to 46 px where the calibration
// said 44).
pub const TWIN_GAP: f64 = 0.5;
pub const EDGE_PROBE: i64 = 4; // columns looked at just outside a run, to see what borders it
// ...or up to this many columns further out: between a gap and the picture there can be a
// soft fringe, as bright as the base but too uneven to be part of the run (measured in the
// live view of an X-T5: 3 to 8 columns).
pub const EDGE_REACH: i64 = 8;
// A run borders a picture's edge if the picture is dense there in this share of the rows
// (measured on real thin negatives: a frame's edge 0.6-1.0, the fading edge of a clear area
// inside a picture 0.35 or less).
pub const DENSE_SHARE: f64 = 0.5;
// A bright run is cut where it steps down by this much, three columns against the three
// before the two ahead of them: a frame's edge, in picture as even as the base but a little
// darker (measured: a pond's water 0.024 under the gap beside it, a thin frame's picture
// 0.014 under it over three columns). The lamp's fall-off is gradual (0.05 across the
// picture), grain is averaged away in a column's mean.
pub const EDGE_STEP: f32 = 0.01;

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

/// A run cut where its brightness steps down sharply, and only its clearer side kept: a
/// frame's edge in picture as clear and even as the base, which nothing on a film is clearer
/// than. A side narrower than `min_width` is a fringe or a speck, not cut off for.
fn cut_at_steps(runs: Vec<(usize, usize)>, mean: &[f32], min_width: usize) -> Vec<(usize, usize)> {
    // How much brighter the three columns after `b` are than the three before `b - 1`: the
    // two between are left out, an edge in the live view being soft over a column or two.
    let three = |x: usize| (mean[x] + mean[x + 1] + mean[x + 2]) / 3.0;
    let step = |b: usize| three(b + 1) - three(b - 4);
    runs.into_iter()
        .map(|(mut s, mut e)| {
            while e >= s + 2 * min_width {
                let sharpest = (s + min_width..=e - min_width)
                    .max_by(|&a, &b| step(a).abs().total_cmp(&step(b).abs()))
                    .filter(|&b| step(b).abs() >= EDGE_STEP);
                let Some(b) = sharpest else { break };
                let (before, after) = (three(b - 4), three(b + 1));
                // the edge: the first column past halfway between the two sides
                let past = |x: &usize| (mean[*x] < (before + after) / 2.0) == (after < before);
                let edge = (b - 1..=b + 1).find(past).unwrap_or(b);
                if after < before {
                    e = edge; // darker after it: kept up to it
                } else {
                    s = edge;
                }
            }
            (s, e)
        })
        .collect()
}

/// The bare base as measured on the film being scanned, in place of a guess made from each
/// picture: an unexposed frame, or a gap, looked at during the calibration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FilmBase {
    pub level: f32, // how bright it is (as the detector reads it: a slide's is inverted)
    pub grain: f32, // how uneven a column of it is, top to bottom
    /// How bright it is column by column across the picture, where a whole blank frame was
    /// measured: the lamp and the lens are not even.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<Vec<f32>>,
}

impl FilmBase {
    /// The base's brightness at column `x` of a picture `w` wide.
    fn level_at(&self, x: usize, w: usize) -> f32 {
        match &self.profile {
            Some(profile) if profile.len() == w => profile[x],
            _ => self.level,
        }
    }
}

/// Whether a picture shows the measured base is no longer the film's: something on the film
/// is clearly brighter than it, and nothing on a film is clearer than its base. Another
/// film, another exposure or another lamp since it was measured. (A picture all darker than
/// the base says nothing: a dense frame with no gap in view is that too. And with no film
/// in the window the lamp is brighter than any base: ask this of film.)
pub fn base_out_of_date(img: &Gray, polarity: Polarity, base: &FilmBase) -> bool {
    let (mean, _) = profiles(img, polarity);
    let brightest = match &base.profile {
        Some(profile) => profile.iter().copied().fold(base.level, f32::max),
        None => base.level,
    };
    base_level(&mean) > brightest + BASE_MARGIN
}

/// The bare base, measured in a picture of it: a whole unexposed frame (`area` is `None`),
/// or the part of a picture picked by hand, columns `x0..x1` of rows `y0..y1`. `None` when
/// what is there is not all bare base, or too little of it to measure.
pub fn measure_base(
    img: &Gray,
    polarity: Polarity,
    area: Option<(usize, usize, usize, usize)>,
) -> Option<FilmBase> {
    let Some((x0, x1, y0, y1)) = area else {
        let (mean, std) = profiles(img, polarity);
        let (lo, hi) = lit_columns(img, img);
        let level = percentile(&mean[lo..hi], 50.0);
        let grain = percentile(&std[lo..hi], 50.0);
        // Blank from one side of the window to the other: every column about as bright
        // (the lamp falls off a little) and as even as the others.
        let even = GAP_MAX_STD.max(2.0 * grain);
        let bare = (lo..hi)
            .filter(|&x| (mean[x] - level).abs() < BLANK_SPREAD && std[x] < even)
            .count();
        if grain >= NEARLY_EVEN_STD || (bare as f64) < EMPTY_FRACTION * (hi - lo) as f64 {
            return None;
        }
        // The light across the picture: the level column by column, without what a speck of
        // dust does to one column. Outside the window, what the nearest column inside has.
        let profile = (0..img.w)
            .map(|x| {
                let x = x.clamp(lo + 4, hi - 5);
                percentile(&mean[x - 4..x + 5], 50.0)
            })
            .collect();
        return Some(FilmBase {
            level,
            grain,
            profile: Some(profile),
        });
    };
    let (x1, y1) = (x1.min(img.w), y1.min(img.h));
    if x1 < x0 + MIN_PICKED.0 || y1 < y0 + MIN_PICKED.1 {
        return None;
    }
    let value = |v: f32| value(polarity, v);
    let mean = &column_means(img, y0, y1, value)[x0..x1];
    let std: Vec<f32> = (x0..x1)
        .zip(mean)
        .map(|(x, &m)| {
            let sum: f32 = (y0..y1).map(|y| (value(img.row(y)[x]) - m).powi(2)).sum();
            (sum / (y1 - y0) as f32).sqrt()
        })
        .collect();
    let (level, grain) = (percentile(mean, 50.0), percentile(&std, 50.0));
    let even = GAP_MAX_STD.max(2.0 * grain);
    // Nearly all of it bare base: a speck of dust spoils a column or two, and the level and
    // the grain, being medians, are those of the columns it didn't touch.
    let bare = mean
        .iter()
        .zip(&std)
        .filter(|&(&m, &s)| (m - level).abs() < BASE_MARGIN / 2.0 && s < even)
        .count();
    let all_bare = bare as f64 >= EMPTY_FRACTION * mean.len() as f64;
    (grain < NEARLY_EVEN_STD && all_bare).then_some(FilmBase {
        level,
        grain,
        profile: None,
    })
}

/// The bare base as a picture shows it in the gaps on either side of a frame found with
/// both its edges: what a scan learns it from, when it wasn't measured.
pub fn learn_base(img: &Gray, polarity: Polarity, found: &Detection) -> Option<FilmBase> {
    let (Status::Ok, Some(offset), Some(width)) =
        (found.status, found.offset_px, found.frame_width_px)
    else {
        return None;
    };
    let center = img.w as f64 / 2.0 + offset;
    let (left, right) = (center - width / 2.0, center + width / 2.0);
    const INSIDE: usize = 2; // columns kept clear of a gap's ends
    let seen: Vec<FilmBase> = found
        .gaps
        .iter()
        .filter(|&&(s, e)| (e as f64 - left).abs() <= 12.0 || (s as f64 - right).abs() <= 12.0)
        .filter_map(|&(s, e)| {
            let rows = (img.h / 4, 3 * img.h / 4);
            measure_base(
                img,
                polarity,
                Some((s + INSIDE, e.saturating_sub(INSIDE), rows.0, rows.1)),
            )
        })
        .collect();
    let n = seen.len() as f32;
    (!seen.is_empty()).then(|| FilmBase {
        level: seen.iter().map(|b| b.level).sum::<f32>() / n,
        grain: seen.iter().map(|b| b.grain).sum::<f32>() / n,
        profile: None,
    })
}

/// Whether a view of a slide film shows the lamp alone. A slide's base is the darkest thing
/// on it, so where the film ends nothing looks like the base: it is bright, and even from
/// side to side.
fn only_lamp(img: &Gray, gap_cols: &[bool]) -> bool {
    let (lo, hi) = lit_columns(img, img);
    !gap_cols[lo..hi].contains(&true)
        && measure_base(img, Polarity::Positive, None)
            .is_some_and(|seen| seen.level < 0.5 && seen.grain < GAP_MAX_STD)
}

/// `expected_width_px` and `gap_px` come from the calibration: how wide a frame is in the
/// picture, and how wide the gap between two frames.
pub fn detect_frame(
    img: &Gray,
    polarity: Polarity,
    expected_width_px: Option<f64>,
    gap_px: Option<f64>,
) -> Detection {
    detect_frame_with(img, polarity, expected_width_px, gap_px, None)
}

/// The same, with the bare base as it was measured on this film (when it was): its level
/// then isn't guessed from the picture's brightest columns, and a gap may be as grainy as
/// the base was found to be.
pub fn detect_frame_with(
    img: &Gray,
    polarity: Polarity,
    expected_width_px: Option<f64>,
    gap_px: Option<f64>,
    base: Option<&FilmBase>,
) -> Detection {
    let w = img.w;
    let expected_width_px = expected_width_px.filter(|&width| width != 0.0);
    let (mean, std) = profiles(img, polarity);
    let guess = base_level(&mean);
    let level = |x: usize| base.map_or(guess, |measured| measured.level_at(x, w));
    let even = base.map_or(GAP_MAX_STD, |measured| {
        (BASE_GRAINS * measured.grain)
            .min(GAP_MAX_STD)
            .max(GRAIN_MARGIN * measured.grain)
    });
    let nearly_even = NEARLY_EVEN_STD.max(2.0 * even);
    let bright_and = |limit: f32| -> Vec<bool> {
        (0..w)
            .map(|x| mean[x] > level(x) - BASE_MARGIN && std[x] < limit)
            .collect()
    };
    let gap_cols = bright_and(even);
    let share = gap_cols.iter().filter(|&&g| g).count() as f64 / w as f64;
    let past_a_slide =
        || polarity == Polarity::Positive && base.is_some() && only_lamp(img, &gap_cols);
    if share >= EMPTY_FRACTION || past_a_slide() {
        return Detection::without_frame(Status::Empty, Vec::new());
    }

    let min_width = ((0.01 * w as f64) as usize).max(4);
    let nearly = bright_and(nearly_even);
    let mut gaps = cut_at_steps(
        bridge(runs(&gap_cols, 1), &nearly, MAX_BREAK),
        &mean,
        min_width,
    );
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
            (sum / (x1 - x0) as f32) < level(x0) - BASE_MARGIN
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

    // No edge to go on, or edges that disagree: a frame too thin to show where it ends. With
    // the base measured, a run is as even as bare film, not merely as clear: two runs about a
    // gap's width, a frame's width apart and around the middle, are this frame's gaps.
    if let (Some(_), Some(gap)) = (base, gap_px) {
        let gap_sized = |&&(s, e): &&(usize, usize)| {
            let run = (e - s) as f64;
            (TWIN_GAP * gap..=WIDE_RUN * gap).contains(&run)
        };
        let off = |f: (f64, f64)| ((f.0 + f.1) / 2.0 - center).abs();
        let mut twins: Option<(f64, f64)> = None;
        for &(_, x0) in gaps.iter().filter(gap_sized) {
            for &(x1, _) in gaps.iter().filter(gap_sized) {
                let found = (x0 as f64, x1 as f64);
                let fits = ((found.1 - found.0) - width).abs() <= WIDTH_TOLERANCE * width;
                if fits
                    && off(found) <= LONE_GAP_RANGE * width
                    && twins.is_none_or(|best| off(found) < off(best))
                {
                    twins = Some(found);
                }
            }
        }
        if let Some((x0, x1)) = twins {
            return Detection {
                status: Status::Ok,
                offset_px: Some((x0 + x1) / 2.0 - center),
                frame_width_px: Some(x1 - x0),
                gaps,
            };
        }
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

/// How many pixels the strip moved along x from preview a to preview b (+ = right): the lag
/// at which the two pictures' column profiles are most alike, as in most correlated over the
/// columns they share, at lags where they share at least half. A plain sum of products grows
/// with the overlap and so pulls the match towards small lags: on a thin negative, flat but
/// for a gap or two, it found 71 px for a move of 142.
pub fn measure_shift(a: &Gray, b: &Gray) -> f64 {
    let (lo, hi) = lit_columns(a, b);
    let profile = |img: &Gray| -> Vec<f64> {
        column_means(img, 0, img.h, |v| v)[lo..hi]
            .iter()
            .map(|&v| v as f64)
            .collect()
    };
    let (pa, pb) = (profile(a), profile(b));
    let n = pa.len() as i64;
    let reach = n / 2; // at lag ±reach, the two still share n - reach columns: half or more
    // index k is lag k - reach
    let corr: Vec<f64> = (-reach..=reach)
        .map(|lag| {
            let (i0, i1) = (0.max(-lag), n.min(n - lag));
            let (a, b) = (
                i0 as usize..i1 as usize,
                (i0 + lag) as usize..(i1 + lag) as usize,
            );
            correlation(&pa[a], &pb[b])
        })
        .collect();
    let mut k = 0;
    for (i, &c) in corr.iter().enumerate() {
        if c > corr[k] {
            k = i;
        }
    }
    let mut lag = (k as i64 - reach) as f64;
    if 0 < k && k < corr.len() - 1 {
        // parabolic sub-pixel refinement
        let (y0, y1, y2) = (corr[k - 1], corr[k], corr[k + 1]);
        let denom = y0 - 2.0 * y1 + y2;
        if denom != 0.0 {
            lag += 0.5 * (y0 - y2) / denom;
        }
    }
    lag
}

/// How alike two series of the same length are (Pearson's correlation): 1 when one is the
/// other made brighter or more contrasted, 0 when either is flat.
fn correlation(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len() as f64;
    let (mx, my) = (x.iter().sum::<f64>() / n, y.iter().sum::<f64>() / n);
    let (mut xy, mut xx, mut yy) = (0.0, 0.0, 0.0);
    for (&x, &y) in x.iter().zip(y) {
        let (dx, dy) = (x - mx, y - my);
        xy += dx * dy;
        xx += dx * dx;
        yy += dy * dy;
    }
    let spread = (xx * yy).sqrt();
    if spread > 0.0 { xy / spread } else { 0.0 }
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
    fn what_is_printed_along_the_film_s_edge_does_not_hide_the_gaps() {
        // edge markings, dark on a negative, across the top of the picture
        let mut img = strip_1024(&[(0, 80), (944, 1024)]);
        img.fill(20..60, 0..1024, |_| 0.3);
        let d = detect_frame(&img, Negative, None, None);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 2.0));
    }

    #[test]
    fn percentiles_are_numpy_s() {
        // numpy.percentile, linear: the value at (n - 1) * q, between its two neighbours
        let five = [5.0, 1.0, 4.0, 2.0, 3.0];
        for (q, expected) in [
            (0.0, 1.0),
            (25.0, 2.0),
            (50.0, 3.0),
            (99.0, 4.96),
            (100.0, 5.0),
        ] {
            assert!((percentile(&five, q) - expected).abs() < 1e-5, "{q}");
        }
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0], 50.0), 2.5);
        assert!((percentile(&[1.0, 2.0, 3.0, 4.0], 10.0) - 1.3).abs() < 1e-5);
    }

    #[test]
    fn before_calibration_the_frame_is_the_one_nearest_the_middle_wide_enough_to_be_one() {
        // three spaces between four bright runs: 360 px, 40 px (too narrow: a stripe in the
        // picture) and 310 px, the nearest the middle of the two wide enough
        let img = strip_1024(&[(0, 40), (400, 440), (480, 520), (830, 870)]);
        let d = detect_frame(&img, Negative, None, None);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 675.0 - 512.0, 2.0), "{:?}", d.offset_px);
        assert!(close(d.frame_width_px, 310.0, 2.0));
    }

    #[test]
    fn a_picture_dense_only_near_its_top_has_no_edge_there() {
        // beside the right gap, the picture is dense in the top fifth of the middle rows
        // only, clear below: no frame's edge is seen there, only the left one
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        img.fill(300..768, 860..884, |_| 0.9);
        let d = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        assert_eq!(d.status, Status::Partial);
        assert!(close(d.offset_px, 0.0, 1.0));
        // nor where it is dense only in the film's edge and the top of the middle rows
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        img.fill(330..768, 860..884, |_| 0.9);
        img.fill(0..115, 860..884, |_| 0.3);
        let d = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        assert_eq!(d.status, Status::Partial);
    }

    #[test]
    fn a_frame_s_edge_right_at_the_window_s_is_seen() {
        // the pressure frame's window ends at column 40: lit from 50, past its margin, and
        // the frame starts there
        let mut img = strip_1024(&[(40, 50), (794, 834)]);
        img.fill(0..768, 0..40, |_| 0.01);
        let d = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, -90.0, 0.25), "{d:?}");
        // and the same on the right: lit to 974, where the frame ends
        let mut img = strip_1024(&[(230, 240), (974, 984)]);
        img.fill(0..768, 984..1024, |_| 0.01);
        let d = detect_frame(&img, Negative, Some(734.0), Some(10.0));
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 95.0, 0.25), "{d:?}");
    }

    #[test]
    fn the_base_is_a_gap_s_level_not_a_sharpened_line_s() {
        let profile = |bright: std::ops::Range<usize>, level: f32| -> Vec<f32> {
            (0..100)
                .map(|x| if bright.contains(&x) { level } else { 0.3 })
                .collect()
        };
        // a bright line 4 columns wide, as a camera's sharpening leaves by a dark edge
        assert!((base_level(&profile(50..54, 0.98)) - 0.3).abs() < 1e-5);
        // a gap 12 columns wide is the base
        assert!((base_level(&profile(40..52, 0.8)) - 0.8).abs() < 1e-5);
    }

    #[test]
    fn runs_less_than_three_columns_apart_are_one() {
        let mask: Vec<bool> = "1100110001".chars().map(|c| c == '1').collect();
        assert_eq!(runs(&mask, 1), [(0, 6), (9, 10)]);
        assert_eq!(runs(&mask, 2), [(0, 6)]);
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
        // and the other way round: the next frame starts in dense picture at x=924, this
        // one ends a gap's width before, in picture as clear as the base
        let img = strip_1024(&[(724, 924)]);
        let d = detect_frame(&img, Negative, Some(700.0), Some(40.0));
        assert_eq!(d.status, Status::Partial);
        assert!(
            close(d.offset_px, 924.0 - 40.0 - 350.0 - 512.0, 1.0),
            "{d:?}"
        );
    }

    #[test]
    fn a_gap_seen_from_both_sides_is_believed_over_a_stripe() {
        // a gap 36 px wide (the calibration says 40), dense picture on both sides, and in the
        // picture a stripe 20 px wide: only the gap places the frame
        let img = strip_1024(&[(160, 180), (884, 920)]);
        let d = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        assert_eq!(d.status, Status::Partial, "{d:?}");
        assert!(close(d.offset_px, 0.0, 1.0), "{d:?}");
    }

    #[test]
    fn a_gap_with_the_next_frame_beside_it_ends_this_frame_in_clear_picture() {
        // the only gap in view: dense picture after it, and before it this frame, too clear
        // to show its edge but not a gap (bright, uneven)
        let with_gap = |s: usize, e: usize| {
            let mut img = strip_1024(&[(s as i64, e as i64)]);
            for y in 0..768 {
                let v = if y % 3 == 0 { 0.85 } else { 0.95 };
                img.fill(y..y + 1, s - 22..s, |_| v);
            }
            detect_frame(&img, Negative, Some(900.0), Some(40.0))
        };
        let d = with_gap(962, 1002);
        assert_eq!(d.status, Status::Partial, "{d:?}");
        assert!(close(d.offset_px, 0.0, 1.0), "{d:?}");
        // a run that is no gap's width says nothing of this frame's end
        assert_eq!(with_gap(942, 1002).status, Status::None);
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
        let narrow = img.clone();
        img.fill(0..768, 120..132, |_| rng.normal(0.9, 0.03).clamp(0.0, 1.0));
        let d = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        assert_eq!(d.gaps, [(100, 120), (884, 924)]);
        // and nor is one as narrow as dust but far more uneven: striped across
        let mut striped = narrow;
        for y in 0..768 {
            let v = if y % 2 == 0 { 0.8 } else { 1.0 };
            striped.fill(y..y + 1, 127..132, |_| v);
        }
        let d = detect_frame(&striped, Negative, Some(744.0), Some(40.0));
        assert_eq!(d.gaps[0], (100, 127));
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
        // the edges found where the light crosses half the film's: half a row inside each
        assert!(close(height, 528.0, 0.1), "{height:?}");
    }

    #[test]
    fn a_row_lit_in_part_at_the_window_s_edge_moves_the_edge_out() {
        // The edge is where the light crosses half the film's, between the last dark row and
        // the first lit one. A row a third lit beside the window puts it further out: with
        // half the film's light at 0.46 of 0.92, from 0.5 of a row in to 0.75, on each side.
        let sharp = through_a_window(strip_1024(&[(100, 140), (884, 924)]), 120, 648);
        let mut soft = sharp.clone();
        soft.fill(119..120, 0..1024, |_| 0.3);
        soft.fill(648..649, 0..1024, |_| 0.3);
        let wider = film_height_px(&soft).unwrap() - film_height_px(&sharp).unwrap();
        assert!((wider - 0.5).abs() < 0.05, "{wider}");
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
        img.fill(700..703, 300..500, |_| 0.8); // and one below
        let height = film_height_px(&img);
        assert!(close(height, 528.0, 1.0), "{height:?}");
    }

    #[test]
    fn film_height_is_unknown_when_the_window_s_edge_is_not_in_the_picture() {
        // the film fills the picture from top to bottom: where it ends can't be seen
        assert_eq!(film_height_px(&strip_1024(&[(100, 140)])), None);
        let img = through_a_window(strip_1024(&[(100, 140)]), 0, 648);
        assert_eq!(film_height_px(&img), None);
        let img = through_a_window(strip_1024(&[(100, 140)]), 120, 768);
        assert_eq!(film_height_px(&img), None);
    }

    #[test]
    fn a_window_less_than_a_quarter_of_the_picture_tall_is_no_window() {
        let height =
            |top, bottom| film_height_px(&through_a_window(strip_1024(&[(100, 140)]), top, bottom));
        // rows 300 to 492: 192 apart, a quarter of 768
        assert!(close(height(300, 493), 193.0, 1.0));
        assert_eq!(height(300, 492), None);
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

    // --- the bare base measured on this film, in place of a guess from each picture ---

    /// The bare base as these synthetic strips have it, were it measured.
    fn measured(grain: f32) -> FilmBase {
        FilmBase {
            level: 0.9,
            grain,
            profile: None,
        }
    }

    #[test]
    fn measured_grain_lets_a_grainy_gap_be_a_gap() {
        // A live view grainier than the stills the fixed limit was set on: bare base uneven
        // by 0.03 along a column, where 0.02 is the most a gap is allowed without a measure.
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        let mut rng = Rng::new(9);
        for cols in [100..140, 884..924] {
            img.fill(0..768, cols, |_| rng.normal(0.9, 0.03).clamp(0.0, 1.0));
        }
        let guessed = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        assert_eq!(guessed.status, Status::None);
        let base = measured(0.03);
        let d = detect_frame_with(&img, Negative, Some(744.0), Some(40.0), Some(&base));
        assert_eq!(d.gaps, [(100, 140), (884, 924)]);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 1.0));
    }

    /// Seen on a disposable camera's roll, in an X-T5's live view: bare film with a fine
    /// grain (0.004), gaps of 32 px where the calibration said 44, and a frame whose picture
    /// is as clear as the base along both its edges, but grainier (0.016). The frame is 790
    /// px wide, from 117 to 907, between the dense ends of the frames either side.
    fn thin_frame_between_narrow_gaps() -> Gray {
        let mut img = strip_1024(&[]);
        let mut rng = Rng::new(11);
        for cols in [85..117, 907..939] {
            img.fill(0..768, cols, |_| rng.normal(0.9, 0.004));
        }
        for cols in [117..157, 891..907] {
            img.fill(0..768, cols, |_| rng.normal(0.9, 0.016));
        }
        img
    }

    #[test]
    fn a_fine_grained_base_keeps_picture_as_clear_out_of_the_gaps() {
        let img = thin_frame_between_narrow_gaps();
        let found = |grain: f32| {
            detect_frame_with(
                &img,
                Negative,
                Some(790.0),
                Some(44.0),
                Some(&measured(grain)),
            )
        };
        // held to its own grain, a gap stops where the picture starts, however clear: the
        // two gaps, a frame's width apart, place the frame
        let d = found(0.004);
        assert_eq!(d.gaps, [(85, 117), (907, 939)]);
        assert_eq!(d.status, Status::Ok, "{d:?}");
        assert!(close(d.offset_px, 0.0, 1.0), "{d:?}");
        assert!(close(d.frame_width_px, 790.0, 1.0), "{d:?}");
        // a grainier base lets the clear picture into the gaps, and the edges with it
        assert_eq!(found(0.01).gaps, [(85, 157), (891, 939)]);
    }

    #[test]
    fn two_gaps_with_no_dense_edge_beside_them_place_a_frame_near_the_middle() {
        // the frames either side as clear as this one at their ends: no edge is seen at all
        let mut img = thin_frame_between_narrow_gaps();
        let mut rng = Rng::new(12);
        for cols in [45..85, 939..979] {
            img.fill(0..768, cols, |_| rng.normal(0.9, 0.016));
        }
        let base = measured(0.004);
        let d = detect_frame_with(&img, Negative, Some(790.0), Some(44.0), Some(&base));
        assert_eq!(d.gaps, [(85, 117), (907, 939)]);
        assert_eq!(d.status, Status::Ok, "{d:?}");
        assert!(close(d.offset_px, 0.0, 1.0), "{d:?}");
        // the same two runs far from the middle are not believed
        let d = detect_frame_with(
            &roll(&img, 200),
            Negative,
            Some(790.0),
            Some(44.0),
            Some(&base),
        );
        assert_eq!(d.status, Status::None, "{d:?}");
    }

    #[test]
    fn picture_as_even_as_the_base_but_a_step_darker_is_cut_off_the_gap() {
        // Seen in the averaged live view of the koi frame of a disposable camera's roll: the
        // frame starts in a pond's water as even as the bare film (0.005 along a column) and
        // only 0.024 darker, well within the margin a gap's level is allowed. The edge is a
        // sharp step all the same; the lamp's fall-off across the picture is gradual.
        let mut img = strip_1024(&[]);
        let mut rng = Rng::new(13);
        for cols in [90..125, 916..950] {
            img.fill(0..768, cols, |_| rng.normal(0.9, 0.004));
        }
        img.fill(0..768, 125..170, |_| rng.normal(0.876, 0.005));
        img.fill(0..768, 880..916, |_| rng.normal(0.9, 0.02)); // clear and grainy
        let base = measured(0.005);
        let d = detect_frame_with(&img, Negative, Some(786.0), Some(43.65), Some(&base));
        assert_eq!(d.gaps, [(90, 125), (916, 950)]);
        assert_ne!(d.status, Status::None, "{d:?}");
        assert!(close(d.offset_px, 8.5, 1.5), "{d:?}");
    }

    #[test]
    fn a_soft_step_darker_is_a_frame_s_edge_too() {
        // Seen in the averaged live view of a thin frame of the same roll: the gap at 0.446,
        // the picture after it at 0.432 and as even, the step between spread over three
        // columns. With no dense edge anywhere, the two gaps, cut right, place the frame.
        let mut img = strip_1024(&[]);
        let mut rng = Rng::new(14);
        img.fill(0..768, 30..1000, |_| rng.normal(0.88, 0.03)); // thin all over
        for cols in [64..104, 869..922] {
            img.fill(0..768, cols, |_| rng.normal(0.9, 0.004));
        }
        img.fill(0..768, 104..200, |_| rng.normal(0.886, 0.005));
        for (x, v) in [(103, 0.896), (104, 0.892), (105, 0.889)] {
            img.fill(0..768, x..x + 1, |_| rng.normal(v, 0.004));
        }
        let base = measured(0.005);
        let d = detect_frame_with(&img, Negative, Some(782.0), Some(43.45), Some(&base));
        assert_eq!(d.gaps, [(64, 104), (869, 922)]);
        assert_eq!(d.status, Status::Ok, "{d:?}");
        assert!(close(d.offset_px, -25.5, 1.0), "{d:?}");
    }

    #[test]
    fn measured_level_is_not_replaced_by_the_brightest_of_a_picture_with_no_gap() {
        // No gap in view, and an even band in the picture, the brightest thing there: a
        // guess takes it for the bare base. Measured, the base is known to be brighter.
        let mut img = strip_1024(&[]);
        img.fill(0..768, 300..340, |_| 0.72);
        let guessed = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        assert_eq!(guessed.gaps, [(300, 340)]);
        let base = measured(0.008);
        let d = detect_frame_with(&img, Negative, Some(744.0), Some(40.0), Some(&base));
        assert_eq!(d.gaps, []);
    }

    #[test]
    fn light_that_falls_off_across_the_picture_is_allowed_for() {
        // The lamp is 0.08 darker on the right: the right gap is under the level measured
        // in the middle by more than the margin, but right where a blank frame showed it.
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        img.fill(0..768, 884..924, |v| v - 0.08);
        let flat = measured(0.008);
        let d = detect_frame_with(&img, Negative, Some(744.0), Some(40.0), Some(&flat));
        assert_eq!(d.gaps, [(100, 140)]);
        let lamp = FilmBase {
            profile: Some((0..1024).map(|x| 0.9 - 0.08 * x as f32 / 904.0).collect()),
            ..flat
        };
        let d = detect_frame_with(&img, Negative, Some(744.0), Some(40.0), Some(&lamp));
        assert_eq!(d.gaps, [(100, 140), (884, 924)]);
        assert_eq!(d.status, Status::Ok);
    }

    #[test]
    fn film_brighter_than_the_measured_base_shows_the_measure_is_out_of_date() {
        // Nothing on a film is clearer than its base. Gaps well above the measured level:
        // another film, or another exposure, since it was measured.
        let img = strip_1024(&[(100, 140), (884, 924)]);
        assert!(!base_out_of_date(&img, Negative, &measured(0.008)));
        let other_film = FilmBase {
            level: 0.7,
            ..measured(0.008)
        };
        assert!(base_out_of_date(&img, Negative, &other_film));
        // a dense frame with no gap in view is darker than the base, and says nothing
        let mut dense = strip_1024(&[]);
        dense.fill(0..768, 0..1024, |v| 0.5 * v);
        assert!(!base_out_of_date(&dense, Negative, &measured(0.008)));
    }

    #[test]
    fn blank_frame_gives_the_base_s_level_grain_and_light() {
        // unexposed film from one side of the window to the other, the lamp falling off
        let mut img = strip_1024(&[(0, 1024)]);
        let mut rng = Rng::new(10);
        for x in 0..1024 {
            let level = 0.9 - 0.05 * x as f32 / 1024.0;
            img.fill(0..768, x..x + 1, |_| rng.normal(level as f64, 0.015));
        }
        img.fill(0..768, 0..40, |_| 0.01); // the window's edges
        img.fill(0..768, 984..1024, |_| 0.01);
        let base = measure_base(&img, Negative, None).unwrap();
        assert!((base.level - 0.875).abs() < 0.005, "{}", base.level);
        assert!((base.grain - 0.015).abs() < 0.003, "{}", base.grain);
        let profile = base.profile.unwrap();
        assert!((profile[100] - 0.895).abs() < 0.005 && (profile[900] - 0.856).abs() < 0.005);
        // a frame with a picture in it is not a blank one
        assert_eq!(
            measure_base(&strip_1024(&[(100, 140)]), Negative, None),
            None
        );
    }

    #[test]
    fn a_frame_as_bright_as_the_base_but_uneven_in_places_is_not_blank() {
        // a third of it as bright on average, but striped across: a pale picture, not base
        let mut img = strip_1024(&[(0, 1024)]);
        for y in 0..768 {
            let v = if y % 2 == 0 { 0.85 } else { 0.95 };
            img.fill(y..y + 1, 300..640, |_| v);
        }
        assert_eq!(measure_base(&img, Negative, None), None);
    }

    #[test]
    fn the_light_outside_the_window_is_the_nearest_inside() {
        // a narrow picture, its window from column 20 to 180, the lamp falling off
        let mut img = strip_sized(200, 100, &[(0, 200)]);
        let mut rng = Rng::new(12);
        let level = |x: usize| 0.9 - 0.05 * x as f32 / 200.0;
        for x in 0..200 {
            img.fill(0..100, x..x + 1, |_| rng.normal(level(x) as f64, 0.005));
        }
        img.fill(0..100, 0..20, |_| 0.01);
        img.fill(0..100, 180..200, |_| 0.01);
        img.fill(0..100, 100..101, |_| 0.5); // a hair across the frame
        let profile = measure_base(&img, Negative, None).unwrap().profile.unwrap();
        // the window's lit columns are 22 to 178: the first and last with nine whole
        // columns of film around them are 26 and 173
        assert!((profile[0] - level(26)).abs() < 0.003, "{}", profile[0]);
        assert!(
            (profile[199] - level(173)).abs() < 0.003,
            "{}",
            profile[199]
        );
        // and the hair is not the light, on it or near it
        for (x, &light) in profile.iter().enumerate().take(106).skip(95) {
            assert!((light - level(x)).abs() < 0.003, "{x}: {light}");
        }
    }

    #[test]
    fn a_gap_picked_by_hand_is_at_least_4_columns_by_16_rows_of_even_base() {
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        assert!(measure_base(&img, Negative, Some((110, 114, 200, 216))).is_some());
        assert_eq!(
            measure_base(&img, Negative, Some((110, 113, 200, 560))),
            None
        );
        assert_eq!(
            measure_base(&img, Negative, Some((104, 136, 200, 215))),
            None
        );
        // a third of it 0.03 under the base, even: shadowed, not bare base
        let mut shadowed = img.clone();
        shadowed.fill(0..768, 126..140, |_| 0.87);
        assert_eq!(
            measure_base(&shadowed, Negative, Some((104, 136, 200, 560))),
            None
        );
        // a third of it as bright as the base on average, but striped across: not bare base
        for y in 0..768 {
            let v = if y % 2 == 0 { 0.85 } else { 0.95 };
            img.fill(y..y + 1, 126..140, |_| v);
        }
        assert_eq!(
            measure_base(&img, Negative, Some((104, 136, 200, 560))),
            None
        );
    }

    #[test]
    fn a_base_measured_across_a_picture_of_another_width_is_taken_as_one_level() {
        let base = FilmBase {
            level: 0.9,
            grain: 0.01,
            profile: Some(vec![0.8; 10]),
        };
        assert_eq!(base.level_at(5, 10), 0.8);
        assert_eq!(base.level_at(50, 100), 0.9);
    }

    #[test]
    fn gap_picked_by_hand_gives_the_base_s_level_and_grain() {
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        let mut rng = Rng::new(11);
        img.fill(0..768, 100..140, |_| rng.normal(0.9, 0.015));
        let base = measure_base(&img, Negative, Some((104, 136, 200, 560))).unwrap();
        assert!((base.level - 0.9).abs() < 0.003 && (base.grain - 0.015).abs() < 0.003);
        assert_eq!(base.profile, None); // a strip says nothing of the light elsewhere
        // picked across the gap's edge into the picture: not all bare base
        assert_eq!(
            measure_base(&img, Negative, Some((120, 200, 200, 560))),
            None
        );
        // too small to measure anything
        assert_eq!(
            measure_base(&img, Negative, Some((110, 112, 200, 204))),
            None
        );
    }

    #[test]
    fn speck_of_dust_in_the_gap_picked_does_not_spoil_the_measure() {
        // a black speck a few pixels across: its columns are not bare base, the rest is
        let mut img = strip_1024(&[(100, 140), (884, 924)]);
        img.fill(300..304, 118..121, |_| 0.05);
        let base = measure_base(&img, Negative, Some((104, 136, 200, 560))).unwrap();
        assert!((base.level - 0.9).abs() < 0.003 && (base.grain - 0.008).abs() < 0.002);
    }

    #[test]
    fn base_is_learned_from_the_gaps_beside_a_frame_found_with_both_edges() {
        let img = strip_1024(&[(100, 140), (884, 924)]);
        let found = detect_frame(&img, Negative, Some(744.0), Some(40.0));
        let base = learn_base(&img, Negative, &found).unwrap();
        assert!((base.level - 0.9).abs() < 0.003 && (base.grain - 0.008).abs() < 0.002);
        // a frame placed by one edge is not sure enough to learn from
        let one_edge = detect_frame(&strip_1024(&[(0, 100)]), Negative, Some(864.0), None);
        assert_eq!(one_edge.status, Status::Partial);
        assert_eq!(learn_base(&img, Negative, &one_edge), None);
    }

    #[test]
    fn the_base_is_learned_from_the_frame_s_own_gaps_only() {
        // a frame 30 px right of the middle, between its gaps (the light a little dimmer on
        // the right), and in it an even stripe paler than the picture but darker than the
        // base: a bright run, not a gap
        let mut img = strip_1024(&[(130, 170), (500, 540), (914, 954)]);
        img.fill(0..768, 500..540, |v| v - 0.1);
        img.fill(0..768, 914..954, |v| v - 0.04);
        img.fill(20..60, 0..1024, |_| 0.3); // and markings along both film edges
        img.fill(700..740, 0..1024, |_| 0.3);
        let found = Detection {
            status: Status::Ok,
            offset_px: Some(30.0),
            frame_width_px: Some(744.0),
            gaps: vec![(130, 170), (500, 540), (914, 954)],
        };
        // the two gaps' mean
        let base = learn_base(&img, Negative, &found).unwrap();
        assert!((base.level - 0.88).abs() < 0.003, "{}", base.level);
    }

    #[test]
    fn the_window_s_dim_edge_is_still_lit() {
        // the window's mask to column 40, then 20 columns only a sixth as bright as the film
        // (the light falls off at the window's edge): lit, from 50 past the margin
        let mut img = strip_1024(&[(0, 1024)]);
        img.fill(0..768, 0..40, |_| 0.01);
        img.fill(0..768, 40..60, |_| 0.15);
        assert_eq!(lit_columns(&img, &img).0, 50);
    }

    #[test]
    fn a_window_too_narrow_to_compare_is_taken_whole() {
        // lit from `lo` to `hi`, dark around
        let lit = |lo: usize, hi: usize| {
            let mut img = strip_1024(&[(0, 1024)]);
            img.fill(0..768, 0..lo, |_| 0.01);
            img.fill(0..768, hi..1024, |_| 0.01);
            lit_columns(&img, &img)
        };
        // a quarter of the picture left inside the margins: used
        assert_eq!(lit(100, 376), (110, 366));
        // less, once the margins are off: too little, the whole picture is
        assert_eq!(lit(100, 370), (0, 1024));
        assert_eq!(lit(100, 300), (0, 1024));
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
    fn past_the_end_of_a_slide_film_whose_base_is_known_there_is_no_film() {
        let slide = strip(1024, 768, &[(100, 140), (884, 924)], Positive);
        let found = detect_frame(&slide, Positive, Some(744.0), Some(40.0));
        let base = learn_base(&slide, Positive, &found).unwrap();
        let look =
            |img: &Gray| detect_frame_with(img, Positive, Some(744.0), Some(40.0), Some(&base));

        // the lamp alone, falling off to one side, between the window's edges
        let mut lamp = strip_1024(&[(0, 1024)]);
        for x in 0..1024 {
            lamp.fill(0..768, x..x + 1, |v| v - 0.06 * x as f32 / 1024.0);
        }
        lamp.fill(0..768, 0..40, |_| 0.01);
        lamp.fill(0..768, 984..1024, |_| 0.01);
        assert_eq!(look(&lamp).status, Status::Empty);

        // film: a frame between its gaps, unexposed film, an even picture as dark as a night
        let d = look(&slide);
        assert_eq!(d.status, Status::Ok);
        assert!(close(d.offset_px, 0.0, 2.0));
        let blank = strip(1024, 768, &[(0, 1024)], Positive);
        assert_eq!(look(&blank).status, Status::Empty);
        let mut night = strip_1024(&[(0, 1024)]);
        night.fill(0..768, 0..1024, |v| v - 0.7);
        assert_eq!(look(&night).status, Status::None);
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
    fn pictures_with_nothing_to_match_still_give_a_shift() {
        // no film, an even lamp: every lag matches as badly, and the measure must not fail
        let flat = Gray {
            w: 1024,
            h: 4,
            px: vec![0.9; 1024 * 4],
        };
        assert!(measure_shift(&flat, &flat).is_finite());
    }

    #[test]
    fn a_shift_is_measured_to_a_fraction_of_a_pixel() {
        // half way between 10 and 11 px
        let a = strip_1024(&[(0, 80), (944, 1024)]);
        let (b10, b11) = (roll(&a, 10), roll(&a, 11));
        let mut half = b10.clone();
        for (v, w) in half.px.iter_mut().zip(&b11.px) {
            *v = (*v + w) / 2.0;
        }
        let shift = measure_shift(&a, &half);
        assert!((shift - 10.5).abs() < 0.05, "{shift}");
    }

    #[test]
    fn a_move_past_half_the_picture_reads_as_the_furthest_looked_at() {
        // 1004 columns lit: lags up to 502 either way are looked at
        let a = strip_1024(&[(100, 140)]);
        assert_eq!(measure_shift(&a, &roll(&a, 520)), -502.0);
        assert_eq!(measure_shift(&a, &roll(&a, -520)), 502.0);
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
    fn measures_a_shift_on_a_thin_negative() {
        // A thin negative as the live view showed it, moved three times on the scanner. Its
        // profile is nearly flat but for a gap or two, and the plain sum of products,
        // larger where the two overlap more, found 71 px for the first move and 124 for
        // the last: calibration then read 0.74 px a step where the film moves 0.51.
        let looks: Vec<Gray> = include_str!("testing/thin-negative-profiles.txt")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let px: Vec<f32> = line.split(' ').map(|v| v.parse().unwrap()).collect();
                Gray {
                    w: px.len(),
                    h: 1,
                    px,
                }
            })
            .collect();
        for (pair, moved) in looks.windows(2).zip([-142.0, -193.0, -396.0]) {
            let shift = measure_shift(&pair[0], &pair[1]);
            assert!((shift - moved).abs() <= 3.0, "{shift} for {moved}");
        }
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

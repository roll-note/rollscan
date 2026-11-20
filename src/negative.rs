//! A negative photographed on the scanner, turned into a positive.
//!
//! The picture goes through these steps, in this order, channel by channel:
//!
//! 1. The film's bare base is measured: `base = (Rb, Gb, Bb)`. It gives the white balance
//!    of the negative, `wb = Gb / base`, which makes the base grey: the orange mask goes.
//! 2. Every balanced value `n` becomes a positive by its reciprocal,
//!    `lin = GAIN * 0.01 * (1/n - 1/n_sat)`: the less light came through the film, the
//!    brighter. `n_sat` is what a sensor at its ceiling reads once balanced, so that
//!    nothing comes out below black.
//! 3. `lin` is encoded with a square root, `e = 1.075 * sqrt(lin) - 0.075`, which spreads
//!    the tones the way the eye tells them apart.
//! 4. Each channel is stretched between two of its own values, the ones a small share of
//!    the frame lies below and above, onto `TARGET`. Done channel by channel, this makes
//!    the darkest and the brightest tones neutral.
//! 5. The result is decoded to light, `w ^ 1.8`.
//! 6. The sRGB curve is applied last, and the result is kept on 16 bits.
//!
//! The constants were measured with a Fujifilm X-T5 and may differ a little on other
//! cameras.
use std::io::Write;
use std::path::Path;

use rayon::prelude::*;

use serde::Deserialize;

use crate::{Error, Result};

/// How much brighter the positive is than the bare reciprocal of the light.
pub const GAIN: f32 = 1.04;
const SCALE: f32 = 0.01;
/// The least light told apart from none: one step of a 16-bit sensor.
const FLOOR: f32 = 1.0 / 65535.0;
/// Where the black and the white points of a channel land, once stretched.
pub const TARGET: (f32, f32) = (0.02, 0.98);
/// The exponent that turns a stretched value back into light.
const DECODE: f32 = 1.8;
/// A frame whose encoded values span less than this in a channel is not stretched
/// further: what would be stretched is grain and noise.
pub const MIN_SPAN: f32 = 0.05;
/// The levels are measured on the picture shrunk until its long side is this at most.
pub const LEVELS_SIDE: usize = 2000;
/// No film is this bright once inverted: what lets so little light through in a channel
/// is the film holder, and is left out of the levels.
const HOLDER: f32 = 10.0;
/// A channel is read as clipped when more than this share of the frame sits at the
/// sensor's ceiling, and its brightest tones as lost when more than this share of it is
/// brighter than the positive can hold.
const CLIPPED_SHARE: f64 = 0.001;
const CEILING: f32 = 0.995;
/// The share of the frame's area that can be film holder before it is told.
const HOLDER_SHARE: f64 = 0.005;
/// Encoded values are counted in bins this wide.
const BIN: f32 = 0.0005;

/// A part of a picture: columns `x0..x1` of rows `y0..y1`.
pub type Area = (usize, usize, usize, usize);

/// A colour picture in linear light, as the sensor measured it: black level taken off,
/// no curve applied, 1.0 the sensor's ceiling. Rows top to bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Linear {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 3]>,
}

impl Linear {
    fn check(&self, (x0, x1, y0, y1): Area, what: &str) -> Result<()> {
        if x0 < x1 && y0 < y1 && x1 <= self.w && y1 <= self.h {
            Ok(())
        } else {
            Err(Error::Invalid(format!(
                "The {what} area {x0},{x1},{y0},{y1} is not inside the picture \
                 ({} x {}): give it as x0,x1,y0,y1.",
                self.w, self.h
            )))
        }
    }

    fn pixels(&self, (x0, x1, y0, y1): Area) -> impl Iterator<Item = &[f32; 3]> {
        (y0..y1).flat_map(move |y| self.px[y * self.w + x0..y * self.w + x1].iter())
    }

    /// The picture `k` times smaller: each pixel the mean of `k` by `k` of this one's.
    pub fn shrunk(&self, k: usize) -> Linear {
        let k = k.max(1);
        let (w, h) = ((self.w / k).max(1), (self.h / k).max(1));
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0.0f32; 3];
                let mut n = 0.0;
                for yy in (y * k..(y * k + k).min(self.h)).take(k) {
                    for p in &self.px[yy * self.w + x * k..yy * self.w + (x * k + k).min(self.w)] {
                        for c in 0..3 {
                            sum[c] += p[c];
                        }
                        n += 1.0;
                    }
                }
                px.push(sum.map(|v| v / n));
            }
        }
        Linear { w, h, px }
    }

    /// The middle of the picture, a tenth of it left out on every side: where the frame
    /// is when nobody said, without the rebate and the gaps around it.
    pub fn middle(&self) -> Area {
        let (mx, my) = (self.w / 10, self.h / 10);
        (mx, (self.w - mx).max(mx + 1), my, (self.h - my).max(my + 1))
    }
}

/// The values a channel is stretched between, encoded, 0 to 1: `lo` lands on the black
/// target, `hi` on the white one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

/// What a person changes on the positive, once it is converted. Every value is 0 for
/// "no change" and is held between -1 and 1; one that is not a number counts as 0.
/// `black_and_white` is off for "no change".
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Adjust {
    /// Above 0, a deeper black: the black point moves up into the picture.
    pub black: f32,
    /// Above 0, a brighter white: the white point moves down into the picture.
    pub white: f32,
    /// Above 0, warmer mid-tones: more red, less blue.
    pub warmth: f32,
    /// Above 0, more magenta in the mid-tones; below, more green.
    pub tint: f32,
    /// -1 is no colour at all, 1 twice as much.
    pub saturation: f32,
    /// Above 0, brighter mid-tones.
    pub brightness: f32,
    /// No colour left at all, whatever cast the film had. Warmth and tint still change
    /// how bright each colour comes out in grey, as a filter on the lens would;
    /// saturation has nothing left to do.
    pub black_and_white: bool,
}

/// How far the black or the white point moves when its adjustment is at 1, as a share
/// of what lies between the two.
const POINT_REACH: f32 = 0.25;
/// How much warmth and tint bend a channel: at 1, its exponent is 2 to this power.
const COLOUR_REACH: f32 = 0.5;

impl Adjust {
    /// The same adjustments, each one held in its range.
    pub fn held(self) -> Adjust {
        let hold = |v: f32| if v.is_nan() { 0.0 } else { v.clamp(-1.0, 1.0) };
        Adjust {
            black: hold(self.black),
            white: hold(self.white),
            warmth: hold(self.warmth),
            tint: hold(self.tint),
            saturation: hold(self.saturation),
            brightness: hold(self.brightness),
            black_and_white: self.black_and_white,
        }
    }

    /// The levels once the black and the white points are moved, all channels alike.
    pub fn levels(&self, levels: Levels) -> Levels {
        let it = self.held();
        let mut moved = levels;
        for c in 0..3 {
            let span = levels.hi[c] - levels.lo[c];
            moved.lo[c] += it.black * POINT_REACH * span;
            moved.hi[c] -= it.white * POINT_REACH * span;
        }
        moved
    }

    /// A stretched colour, 0..1 in each channel, once adjusted: warmth and tint, then
    /// saturation, then brightness. The picture's black and white stay where they are.
    pub fn apply(&self, w: [f32; 3]) -> [f32; 3] {
        let it = self.held();
        if it
            == (Adjust {
                black: it.black,
                white: it.white,
                ..Adjust::default()
            })
        {
            return w;
        }
        // Everything is done between the picture's black and white, the two targets,
        // counted as 0 and 1: raised to a power, the two ends stay and the middle moves.
        // What was clipped past them is left as it is.
        let span = TARGET.1 - TARGET.0;
        let bend = |u: f32, power: f32| {
            if u > 0.0 && u < 1.0 { u.powf(power) } else { u }
        };
        let colour = [
            -COLOUR_REACH * it.warmth - COLOUR_REACH / 2.0 * it.tint,
            COLOUR_REACH * it.tint,
            COLOUR_REACH * it.warmth - COLOUR_REACH / 2.0 * it.tint,
        ];
        let u: [f32; 3] =
            std::array::from_fn(|c| bend((w[c] - TARGET.0) / span, 2f32.powf(colour[c])));
        let grey = 0.299 * u[0] + 0.587 * u[1] + 0.114 * u[2];
        let brightness = 2f32.powf(-it.brightness);
        let saturation = if it.black_and_white {
            -1.0
        } else {
            it.saturation
        };
        u.map(|v| {
            let v = bend(grey + (1.0 + saturation) * (v - grey), brightness);
            (TARGET.0 + v * span).clamp(0.0, 1.0)
        })
    }
}

/// What a conversion found on the way, to tell the person who asked for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub base: [f32; 3],
    /// The white balance of the negative: what each channel is multiplied by.
    pub wb: [f32; 3],
    pub levels: Levels,
    /// Things that make the result doubtful, each one a sentence.
    pub warnings: Vec<String>,
}

/// What a conversion is asked to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The film's bare base as the sensor sees it; `None` to measure it in `base_area`,
    /// or failing that to take the clearest film in the picture.
    pub base: Option<[f32; 3]>,
    /// Where the bare base is in the picture: a gap between frames, the rebate.
    pub base_area: Option<Area>,
    /// The frame, without rebate, gaps or holes: where the levels are measured.
    /// `None` for the middle of the picture.
    pub frame: Option<Area>,
    /// The share of the frame, in percent, left to clip to black in every channel.
    pub clip_shadows: f32,
    /// The share of the frame, in percent, left to clip to white in every channel.
    pub clip_highlights: f32,
    /// How many times the picture is shrunk before the levels are measured: what
    /// `levels_shrink` gives for a RAW file as it is, 1 for a copy already that much
    /// smaller, so that both get the same.
    pub shrink: usize,
    /// Encoded values, 0 to 1, to use as black and white instead of the measured ones.
    pub black: Option<[f32; 3]>,
    pub white: Option<[f32; 3]>,
    /// What is changed on the positive after that.
    pub adjust: Adjust,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            base: None,
            base_area: None,
            frame: None,
            clip_shadows: 0.5,
            clip_highlights: 0.001,
            shrink: 4,
            black: None,
            white: None,
            adjust: Adjust::default(),
        }
    }
}

/// The white balance that makes the film's base grey: green is kept as it is.
pub fn white_balance(base: [f32; 3]) -> [f32; 3] {
    base.map(|b| base[1] / b)
}

/// The positive of a sensor value `v`, in linear light: the reciprocal of the balanced
/// value, less that of a sensor at its ceiling (`n_sat`, the largest term of the white
/// balance). Never below 0, and not held at 1: the film holder is told by how far above
/// it is. No light at all reads as one step of the sensor.
pub fn positive(v: f32, wb: f32, n_sat: f32) -> f32 {
    let n = wb * v.max(FLOOR);
    (GAIN * SCALE * (1.0 / n - 1.0 / n_sat)).max(0.0)
}

/// A positive held in 0..1 and encoded: a square root with a straight toe.
pub fn encode(lin: f32) -> f32 {
    let lin = lin.clamp(0.0, 1.0);
    if lin > 0.01947 {
        1.075 * lin.sqrt() - 0.075
    } else {
        3.8521 * lin
    }
}

/// A stretched value, 0..1, turned back into linear light.
pub fn decode(w: f32) -> f32 {
    w.clamp(0.0, 1.0).powf(DECODE)
}

/// Where an encoded value `e` lands when its channel is stretched between `lo` and `hi`.
pub fn stretch(e: f32, lo: f32, hi: f32) -> f32 {
    (TARGET.0 + (e - lo) / (hi - lo) * (TARGET.1 - TARGET.0)).clamp(0.0, 1.0)
}

/// How many times a picture of `w` by `h` is shrunk before its levels are measured:
/// grain is averaged out, and a small copy made this way gets the levels of the whole.
pub fn levels_shrink(w: usize, h: usize) -> usize {
    w.max(h).div_ceil(LEVELS_SIDE).max(1)
}

/// The encoded value of a colour picked on the negative, the film's base being `base`:
/// what to give as a black or a white point.
pub fn level(rgb: [f32; 3], base: [f32; 3]) -> [f32; 3] {
    let wb = white_balance(base);
    let n_sat = wb.into_iter().fold(f32::MIN_POSITIVE, f32::max);
    std::array::from_fn(|c| encode(positive(rgb[c], wb[c], n_sat)))
}

fn median(values: &mut [f32]) -> f32 {
    let mid = values.len() / 2;
    *values.select_nth_unstable_by(mid, f32::total_cmp).1
}

/// The bare base in an area of nothing else: the median of each channel, which a speck
/// of dust or a scratch in the area does not move.
pub fn measure_base(img: &Linear, area: Area) -> Result<[f32; 3]> {
    img.check(area, "base")?;
    let mut base = [0.0; 3];
    for (c, level) in base.iter_mut().enumerate() {
        let mut values: Vec<f32> = img.pixels(area).map(|p| p[c]).collect();
        *level = median(&mut values);
    }
    usable_base(base)
}

/// The bare base when nobody pointed at it: the clearest film in the picture, in each
/// channel the level only a thousandth of the picture is brighter than. Right when a
/// gap or the rebate is in view and nothing brighter is: bare light around the film,
/// or through a sprocket hole, would be taken for the base.
pub fn guess_base(img: &Linear) -> Result<[f32; 3]> {
    let mut base = [0.0; 3];
    let step = (img.px.len() / 2_000_000).max(1);
    for (c, level) in base.iter_mut().enumerate() {
        let mut values: Vec<f32> = img.px.iter().step_by(step).map(|p| p[c]).collect();
        let at = ((values.len() as f64 * 0.999) as usize).min(values.len() - 1);
        *level = *values.select_nth_unstable_by(at, f32::total_cmp).1;
    }
    usable_base(base)
}

fn usable_base(base: [f32; 3]) -> Result<[f32; 3]> {
    if base.iter().all(|&b| b.is_finite() && b > 0.0) {
        Ok(base)
    } else {
        Err(Error::Invalid(
            "No light reaches the sensor where the film's base was measured: \
             pick an area of bare film, lit from behind."
                .into(),
        ))
    }
}

/// What the frame holds, measured once: its levels and what is doubtful about it.
struct Measured {
    levels: Levels,
    /// The share of the frame that is film holder.
    holder: f64,
    /// For each channel, the share of the film at the sensor's ceiling, and the share
    /// brighter than the positive can hold.
    clipped: [f64; 3],
    lost: [f64; 3],
}

/// What `measure` counts over the blocks of a frame: a histogram per channel, the blocks
/// of film and of holder, and the film's clipped and lost ones.
struct Tally {
    counts: Vec<[u32; 3]>,
    film: u64,
    holder: u64,
    clipped: [u64; 3],
    lost: [u64; 3],
}

impl Tally {
    fn new(bins: usize) -> Tally {
        Tally {
            counts: vec![[0; 3]; bins],
            film: 0,
            holder: 0,
            clipped: [0; 3],
            lost: [0; 3],
        }
    }

    fn add(mut self, other: Tally) -> Tally {
        for (mine, theirs) in self.counts.iter_mut().zip(&other.counts) {
            for c in 0..3 {
                mine[c] += theirs[c];
            }
        }
        self.film += other.film;
        self.holder += other.holder;
        for c in 0..3 {
            self.clipped[c] += other.clipped[c];
            self.lost[c] += other.lost[c];
        }
        self
    }
}

fn measure(
    img: &Linear,
    base: [f32; 3],
    frame: Area,
    clip_shadows: f32,
    clip_highlights: f32,
    shrink: usize,
) -> Result<Measured> {
    img.check(frame, "frame")?;
    for clip in [clip_shadows, clip_highlights] {
        if !(0.0..50.0).contains(&clip) {
            return Err(Error::Invalid(format!(
                "The clipping is a percentage of the frame, from 0 to less than 50: {clip} is not."
            )));
        }
    }
    let (x0, x1, y0, y1) = frame;
    // a frame too small to shrink that much is shrunk as much as it can be
    let k = shrink.clamp(1, (x1 - x0).min(y1 - y0));
    // The blocks averaged are those of the whole picture shrunk, not ones that start at
    // the frame's corner: a copy shrunk beforehand then gets the same levels. A frame
    // with no whole block inside is measured from its own corner.
    let (ax, ay) = (x0.div_ceil(k) * k, y0.div_ceil(k) * k);
    let (x0, y0) = if ax + k <= x1 && ay + k <= y1 {
        (ax, ay)
    } else {
        (x0, y0)
    };
    let (w, h) = ((x1 - x0) / k, (y1 - y0) / k);
    let wb = white_balance(base);
    let n_sat = wb.into_iter().fold(f32::MIN_POSITIVE, f32::max);
    let bins = (1.0 / BIN) as usize + 1;
    // Each row of blocks is counted on whichever core is free, and the counts added up:
    // the same counts whatever the order.
    let Tally {
        counts,
        film,
        holder,
        clipped,
        lost,
    } = (0..h)
        .into_par_iter()
        .fold(
            || Tally::new(bins),
            |mut tally, y| {
                for x in 0..w {
                    let mut sum = [0.0f32; 3];
                    for yy in 0..k {
                        let row = (y0 + y * k + yy) * img.w + x0 + x * k;
                        for p in &img.px[row..row + k] {
                            for c in 0..3 {
                                sum[c] += p[c];
                            }
                        }
                    }
                    let v = sum.map(|s| s / (k * k) as f32);
                    let lin: [f32; 3] = std::array::from_fn(|c| positive(v[c], wb[c], n_sat));
                    if lin.iter().any(|&l| l >= HOLDER) {
                        tally.holder += 1; // the holder, not the film
                        continue;
                    }
                    tally.film += 1;
                    for (c, &l) in lin.iter().enumerate() {
                        tally.counts[((encode(l) / BIN) as usize).min(bins - 1)][c] += 1;
                        tally.clipped[c] += (v[c] >= CEILING) as u64;
                        tally.lost[c] += (l >= 1.0) as u64;
                    }
                }
                tally
            },
        )
        .reduce(|| Tally::new(bins), Tally::add);
    if film == 0 {
        return Err(Error::Invalid(
            "No light comes through the frame: there is no film to convert there.".into(),
        ));
    }
    // The bin where `percent` of the frame is left behind in channel `c`, counting from
    // the bottom or from the top.
    let at = |c: usize, percent: f32, from_top: bool| {
        let target = (film as f64 * percent as f64 / 100.0) as u64;
        let mut seen = 0u64;
        let mut found = |i: &usize| {
            seen += counts[*i][c] as u64;
            seen > target
        };
        if from_top {
            (0..bins).rev().find(&mut found)
        } else {
            (0..bins).find(&mut found)
        }
        .unwrap_or(0) as f32
            * BIN
    };
    let levels = Levels {
        lo: std::array::from_fn(|c| at(c, clip_shadows, false)),
        hi: std::array::from_fn(|c| at(c, clip_highlights, true) + BIN),
    };
    let share = |n: u64, of: u64| n as f64 / of as f64;
    Ok(Measured {
        levels,
        holder: share(holder, film + holder),
        clipped: clipped.map(|n| share(n, film)),
        lost: lost.map(|n| share(n, film)),
    })
}

/// The encoded values each channel of the frame lies between, measured on the frame
/// shrunk `shrink` times: `clip_shadows` percent of it left out below, `clip_highlights`
/// percent above, and the film holder left out altogether. Specks of dust (opaque, so
/// white in the positive) and scratches fall in what is left out, as long as they cover
/// less than that.
pub fn auto_levels(
    img: &Linear,
    base: [f32; 3],
    frame: Area,
    clip_shadows: f32,
    clip_highlights: f32,
    shrink: usize,
) -> Result<Levels> {
    Ok(measure(img, base, frame, clip_shadows, clip_highlights, shrink)?.levels)
}

/// The sRGB curve: linear light, 0..1, to the value written in a file.
pub fn srgb(light: f32) -> f32 {
    if light <= 0.0031308 {
        12.92 * light
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

/// A positive picture, sRGB, 16 bits a channel, rows top to bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Positive {
    pub w: usize,
    pub h: usize,
    /// red, green, blue of the first pixel, then of the next
    pub px: Vec<u16>,
    /// Black and white: the three channels are the same, and the file keeps only one.
    pub grey: bool,
}

impl Positive {
    /// As an uncompressed TIFF, which every editor opens, written to `out` as it is made:
    /// red, green and blue, or a single grey channel for a black and white picture.
    pub fn write_tiff(&self, out: &mut impl Write) -> std::io::Result<()> {
        let samples: u32 = if self.grey { 1 } else { 3 };
        let data_len = (self.w * self.h) as u32 * samples * 2;
        // bits per sample: one short fits in its entry, three go after the data
        let after_data: u32 = if self.grey { 0 } else { 6 };
        let bits = if self.grey { 16 } else { 8 + data_len };
        let mut entries: Vec<(u16, u16, u32, u32)> = vec![
            (256, 4, 1, self.w as u32),                 // width
            (257, 4, 1, self.h as u32),                 // height
            (258, 3, samples, bits),                    // bits per sample
            (259, 3, 1, 1),                             // no compression
            (262, 3, 1, if self.grey { 1 } else { 2 }), // black is zero, or RGB
            (273, 4, 1, 8),                             // the data starts after the header
            (277, 3, 1, samples),                       // samples per pixel
            (278, 4, 1, self.h as u32),                 // one strip
            (279, 4, 1, data_len),                      // its length
            (284, 3, 1, 1),                             // samples stored pixel by pixel
        ];
        if !self.grey {
            entries.push((40961, 3, 1, 1)); // sRGB
        }
        let ifd_at = 8 + data_len + after_data;
        out.write_all(b"II")?;
        out.write_all(&42u16.to_le_bytes())?;
        out.write_all(&ifd_at.to_le_bytes())?;
        // the pixels through a small buffer: a whole copy of a full-size picture weighs
        // hundreds of megabytes
        let mut bytes = Vec::with_capacity(1 << 17);
        let step = if self.grey { 3 } else { 1 };
        for chunk in self.px.chunks(3 << 16) {
            bytes.clear();
            for v in chunk.iter().step_by(step) {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            out.write_all(&bytes)?;
        }
        if !self.grey {
            for _ in 0..3 {
                out.write_all(&16u16.to_le_bytes())?;
            }
        }
        out.write_all(&(entries.len() as u16).to_le_bytes())?;
        for (tag, kind, count, value) in entries {
            out.write_all(&tag.to_le_bytes())?;
            out.write_all(&kind.to_le_bytes())?;
            out.write_all(&count.to_le_bytes())?;
            if kind == 3 && count == 1 {
                out.write_all(&(value as u16).to_le_bytes())?;
                out.write_all(&0u16.to_le_bytes())?;
            } else {
                out.write_all(&value.to_le_bytes())?;
            }
        }
        out.write_all(&0u32.to_le_bytes())
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
        self.write_tiff(&mut file)?;
        Ok(file.flush()?)
    }
}

/// The positive of a negative, and what was found on the way.
pub fn convert(img: &Linear, options: &Options) -> Result<(Positive, Report)> {
    let mut warnings = Vec::new();
    let base = match (options.base, options.base_area) {
        (Some(base), _) => usable_base(base)?,
        (None, Some(area)) => measure_base(img, area)?,
        (None, None) => {
            warnings.push(
                "The film's base was not pointed at: the clearest film in the picture was \
                 taken for it. Give the area of a gap between frames for a sure result."
                    .into(),
            );
            guess_base(img)?
        }
    };
    let frame = options.frame.unwrap_or_else(|| img.middle());
    let measured = measure(
        img,
        base,
        frame,
        options.clip_shadows,
        options.clip_highlights,
        options.shrink,
    )?;
    let mut levels = measured.levels;
    let names = ["red", "green", "blue"];

    if measured.holder > HOLDER_SHARE {
        warnings.push(
            "Part of the area the levels were measured in is not film but the holder \
             around it. It was left out, but its edges may still weigh on the result: \
             give the frame's area to be sure."
                .into(),
        );
    }
    for (c, name) in names.iter().enumerate() {
        if measured.clipped[c] > CLIPPED_SHARE || base[c] >= CEILING {
            warnings.push(format!(
                "The {name} channel is clipped in the scan: the shadows of the picture are \
                 lost there. Shoot the negative with less exposure."
            ));
        }
        if measured.lost[c] > CLIPPED_SHARE {
            warnings.push(format!(
                "The brightest tones are lost in the {name} channel: the film lets too \
                 little light through there. Shoot the negative with more exposure."
            ));
        }
    }
    if let Some(black) = options.black {
        levels.lo = black;
    }
    if let Some(white) = options.white {
        levels.hi = white;
    }
    let by_hand = options.black.is_some() && options.white.is_some();
    if !by_hand && (0..3).any(|c| levels.hi[c] - levels.lo[c] < MIN_SPAN) {
        warnings.push(
            "The negative is thin or flat: its tones span very little in a channel. It was \
             not stretched further, to keep the grain from showing."
                .into(),
        );
    }
    for (c, name) in names.iter().enumerate() {
        let given = options.black.is_some() || options.white.is_some();
        if given && levels.hi[c].partial_cmp(&levels.lo[c]) != Some(std::cmp::Ordering::Greater) {
            return Err(Error::Invalid(format!(
                "The white point must be above the black point in every channel: {} is not \
                 above {} in the {name} one.",
                levels.hi[c], levels.lo[c]
            )));
        }
        if !by_hand && levels.hi[c] - levels.lo[c] < MIN_SPAN {
            // A flat frame stays flat instead of turning to grain. A point given by hand
            // stays where it was put; measured ones are widened around their middle.
            if options.black.is_some() {
                levels.hi[c] = levels.lo[c] + MIN_SPAN;
            } else if options.white.is_some() {
                levels.lo[c] = levels.hi[c] - MIN_SPAN;
            } else {
                let middle = (levels.hi[c] + levels.lo[c]) / 2.0;
                levels.lo[c] = (middle - MIN_SPAN / 2.0).max(0.0);
                levels.hi[c] = levels.lo[c] + MIN_SPAN;
            }
        }
    }

    let wb = white_balance(base);
    let n_sat = wb.into_iter().fold(f32::MIN_POSITIVE, f32::max);
    // Decoding and the sRGB curve, read from a table: 65536 steps of stretched value.
    let table: Vec<u16> = (0..=u16::MAX)
        .map(|i| (srgb(decode(i as f32 / 65535.0)).clamp(0.0, 1.0) * 65535.0).round() as u16)
        .collect();
    let adjust = options.adjust.held();
    let used = adjust.levels(levels);
    let mut px = vec![0u16; img.px.len() * 3];
    // row by row, on whichever core is free
    let width = img.w.max(1);
    px.par_chunks_mut(width * 3)
        .zip(img.px.par_chunks(width))
        .for_each(|(out, row)| {
            for (o, p) in out.as_chunks_mut::<3>().0.iter_mut().zip(row) {
                let w = std::array::from_fn(|c| {
                    stretch(encode(positive(p[c], wb[c], n_sat)), used.lo[c], used.hi[c])
                });
                for (o, v) in o.iter_mut().zip(adjust.apply(w)) {
                    *o = table[(v * 65535.0).round() as usize];
                }
            }
        });
    let positive = Positive {
        w: img.w,
        h: img.h,
        px,
        grey: adjust.black_and_white,
    };
    Ok((
        positive,
        Report {
            base,
            wb,
            levels,
            warnings,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: [f32; 3] = [0.60, 0.30, 0.15];
    /// What a sensor at its ceiling reads once balanced on `BASE`: the white balance is
    /// `[0.5, 1, 2]`.
    const N_SAT: f32 = 2.0;
    const GAMMA: [f32; 3] = [0.55, 0.65, 0.75];

    /// What the sensor sees of a film exposed to `log_h` (0 for none), through an orange
    /// base and three layers of contrasts `gamma`.
    fn exposed(log_h: f32, gamma: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|c| BASE[c] * 10f32.powf(-gamma[c] * log_h))
    }

    fn film(log_h: f32) -> [f32; 3] {
        exposed(log_h, GAMMA)
    }

    /// A step wedge: 21 steps side by side, 2 log units from first to last, with a gap
    /// of bare base on the left.
    fn wedge_of(gamma: [f32; 3]) -> Linear {
        let (w, h) = (22 * 10, 40);
        let mut px = Vec::new();
        for _ in 0..h {
            for x in 0..w {
                let step = x / 10;
                px.push(if step == 0 {
                    exposed(0.0, gamma)
                } else {
                    exposed(0.2 + (step - 1) as f32 * 0.1, gamma)
                });
            }
        }
        Linear { w, h, px }
    }

    /// A colour film: its three layers do not have the same contrast.
    fn wedge() -> Linear {
        wedge_of(GAMMA)
    }

    /// A film that is grey from end to end under its orange base.
    fn grey_wedge() -> Linear {
        wedge_of([0.6; 3])
    }

    const GAP: Area = (0, 10, 0, 40);
    const STEPS: Area = (10, 220, 0, 40);

    fn options() -> Options {
        Options {
            base_area: Some(GAP),
            frame: Some(STEPS),
            clip_shadows: 0.0,
            clip_highlights: 0.0,
            shrink: 1,
            ..Options::default()
        }
    }

    fn at(p: &Positive, x: usize) -> [u16; 3] {
        let i = (20 * p.w + x) * 3;
        [p.px[i], p.px[i + 1], p.px[i + 2]]
    }

    fn written(w: f32) -> f32 {
        srgb(decode(w)) * 65535.0
    }

    #[test]
    fn the_base_is_its_median_whatever_dust_lies_on_it() {
        let mut img = wedge();
        for y in 0..12 {
            img.px[y * img.w + 3] = [0.01, 0.01, 0.01]; // a hair across the gap
        }
        assert_eq!(measure_base(&img, GAP).unwrap(), BASE);
        assert!(measure_base(&img, (0, 300, 0, 40)).is_err());
    }

    #[test]
    fn the_clearest_film_is_taken_for_the_base_when_none_is_given() {
        let base = guess_base(&wedge()).unwrap();
        assert_eq!(base, BASE);
    }

    #[test]
    fn the_base_gives_a_white_balance_that_keeps_green() {
        assert_eq!(white_balance(BASE), [0.5, 1.0, 2.0]);
    }

    #[test]
    fn the_positive_is_the_reciprocal_of_the_light_and_never_infinite() {
        // n = 0.1, n_sat = 2: 1.04 * 0.01 * (10 - 0.5)
        assert!((positive(0.1, 1.0, 2.0) - 0.0988).abs() < 1e-6);
        assert_eq!(positive(2.0, 1.0, 2.0), 0.0); // a clipped photosite is black
        assert_eq!(positive(5.0, 1.0, 2.0), 0.0); // brighter still: never negative
        for v in [0.0, -0.01] {
            let lin = positive(v, 1.0, 2.0); // noise under the black level
            assert!(lin.is_finite() && lin > 100.0);
        }
    }

    #[test]
    fn the_encoding_is_a_square_root_with_a_straight_toe() {
        assert_eq!(encode(0.0), 0.0);
        assert!((encode(0.01) - 0.038521).abs() < 1e-6);
        assert!((encode(0.25) - 0.4625).abs() < 1e-6);
        assert!((encode(1.0) - 1.0).abs() < 1e-6);
        assert_eq!(encode(7.0), encode(1.0)); // held at the brightest
        assert!((encode(0.01947) - (1.075 * 0.01947f32.sqrt() - 0.075)).abs() < 1e-4); // the two parts meet
        assert!((decode(0.5) - 0.5f32.powf(1.8)).abs() < 1e-6);
        assert_eq!(decode(1.5), 1.0);
        assert_eq!(decode(-0.2), 0.0);
    }

    #[test]
    fn a_colour_picked_on_the_negative_is_its_encoded_positive() {
        let picked = level(film(1.0), BASE);
        let wb = white_balance(BASE);
        for (c, &value) in picked.iter().enumerate() {
            assert_eq!(value, encode(positive(film(1.0)[c], wb[c], N_SAT)));
        }
    }

    #[test]
    fn levels_are_the_ends_of_each_channel_of_the_frame() {
        let img = wedge();
        let levels = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 1).unwrap();
        let wb = white_balance(BASE);
        for (c, &balance) in wb.iter().enumerate() {
            let at = |log_h| encode(positive(film(log_h)[c], balance, N_SAT));
            assert!((levels.lo[c] - at(0.2)).abs() < 2e-3, "{levels:?}");
            assert!((levels.hi[c] - at(2.2)).abs() < 2e-3, "{levels:?}");
        }
        assert!(auto_levels(&img, BASE, STEPS, 50.0, 0.0, 1).is_err());
        assert!(auto_levels(&img, BASE, STEPS, 0.0, 50.0, 1).is_err());
    }

    #[test]
    fn dust_smaller_than_the_clipping_does_not_move_the_levels() {
        let mut img = wedge();
        let clean = auto_levels(&img, BASE, STEPS, 0.5, 0.5, 1).unwrap();
        for x in 100..104 {
            img.px[20 * img.w + x] = [0.9, 0.9, 0.9]; // clear specks
            img.px[21 * img.w + x] = [0.004, 0.004, 0.004]; // and dense ones
        }
        assert_eq!(auto_levels(&img, BASE, STEPS, 0.5, 0.5, 1).unwrap(), clean);
    }

    #[test]
    fn levels_are_found_in_a_frame_too_small_to_shrink() {
        let img = wedge();
        let tiny = (100, 103, 10, 12); // 3 x 2 pixels, to shrink 4 times
        let levels = auto_levels(&img, BASE, tiny, 0.1, 0.001, 4).unwrap();
        assert!(levels.lo.iter().chain(&levels.hi).all(|v| v.is_finite()));
        for c in 0..3 {
            assert!(levels.hi[c] > levels.lo[c]);
        }
    }

    #[test]
    fn shrinking_first_takes_the_grain_out_of_the_levels() {
        let mut img = grey_wedge();
        for (i, p) in img.px.iter_mut().enumerate() {
            let grain = if (i + i / img.w).is_multiple_of(2) {
                1.2
            } else {
                0.8
            };
            *p = p.map(|v| v * grain);
        }
        let fine = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 1).unwrap();
        let shrunk = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 2).unwrap();
        assert!(shrunk.hi[1] < fine.hi[1] && shrunk.lo[1] > fine.lo[1]);
    }

    #[test]
    fn a_shrunk_copy_gets_the_levels_of_the_whole_picture() {
        let mut img = wedge();
        for (i, p) in img.px.iter_mut().enumerate() {
            let grain = 0.7 + 0.6 * ((i * 7919) % 13) as f32 / 12.0;
            *p = p.map(|v| v * grain);
        }
        // a frame that does not start on a multiple of 3, measured on the whole picture
        // shrunk 3 times, and on a copy 3 times smaller with the frame rounded inward
        let whole = auto_levels(&img, BASE, (13, 207, 4, 38), 0.5, 0.5, 3).unwrap();
        let copy = auto_levels(&img.shrunk(3), BASE, (5, 69, 2, 12), 0.5, 0.5, 1).unwrap();
        assert_eq!(whole, copy);
        assert_eq!(levels_shrink(7752, 5184), 4);
        assert_eq!(levels_shrink(6000, 4000), 3);
        assert_eq!(levels_shrink(1200, 800), 1);
    }

    #[test]
    fn a_point_given_by_hand_is_never_moved() {
        let flat = Options {
            black: Some([0.5; 3]),
            white: None,
            base: Some(BASE),
            frame: Some((0, 8, 0, 8)),
            ..Options::default()
        };
        let img = Linear {
            w: 8,
            h: 8,
            px: vec![[0.069, 0.0345, 0.01725]; 64], // encodes to 0.51
        };
        let (_, report) = convert(&img, &flat).unwrap();
        assert_eq!(report.levels.lo, [0.5; 3]);
        for c in 0..3 {
            assert!(
                (report.levels.hi[c] - 0.5 - MIN_SPAN).abs() < 1e-6,
                "{report:?}"
            );
        }
    }

    #[test]
    fn the_holder_is_left_out_of_the_levels() {
        let film_only = auto_levels(&wedge(), BASE, (10, 200, 0, 40), 0.0, 0.0, 1).unwrap();
        let mut img = wedge();
        for y in 0..40 {
            for x in 200..220 {
                img.px[y * img.w + x] = [1e-5; 3]; // the holder
            }
        }
        let with_holder = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 1).unwrap();
        assert_eq!(with_holder, film_only);
        let (_, report) = convert(&img, &options()).unwrap();
        assert!(report.warnings.iter().any(|w| w.contains("the holder")));
        let nothing = Linear {
            w: 4,
            h: 4,
            px: vec![[0.0; 3]; 16],
        };
        assert!(auto_levels(&nothing, BASE, (0, 4, 0, 4), 0.1, 0.1, 1).is_err());
    }

    #[test]
    fn stretching_puts_the_ends_on_the_targets() {
        assert!((stretch(0.2, 0.2, 0.7) - 0.02).abs() < 1e-6);
        assert!((stretch(0.7, 0.2, 0.7) - 0.98).abs() < 1e-6);
        assert_eq!(stretch(5.0, 0.2, 0.7), 1.0);
        assert_eq!(stretch(-5.0, 0.2, 0.7), 0.0);
    }

    #[test]
    fn a_grey_wedge_comes_out_grey_from_black_to_white() {
        let (positive, report) = convert(&grey_wedge(), &options()).unwrap();
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert_eq!(report.wb, [0.5, 1.0, 2.0]);
        let mut last = 0;
        for step in 1..22 {
            let [r, g, b] = at(&positive, step * 10 + 5);
            let spread = r.max(g).max(b) - r.min(g).min(b);
            assert!(spread < 600, "step {step} is not neutral: {r} {g} {b}");
            assert!(g > last, "step {step} is not brighter than the one before");
            last = g;
        }
        // the least and the most exposed steps land on the two targets
        let darkest = at(&positive, 15)[1] as f32;
        let brightest = at(&positive, 215)[1] as f32;
        assert!((darkest - written(TARGET.0)).abs() < 300.0, "{darkest}");
        assert!((brightest - written(TARGET.1)).abs() < 300.0, "{brightest}");
    }

    #[test]
    fn a_flat_negative_is_told_and_not_stretched_to_grain() {
        let px = (0..400)
            .map(|i| film(1.0 + 0.0005 * (i % 20) as f32))
            .collect();
        let img = Linear { w: 20, h: 20, px };
        let flat = Options {
            base: Some(BASE),
            frame: Some((0, 20, 0, 20)),
            shrink: 1,
            ..Options::default()
        };
        let (positive, report) = convert(&img, &flat).unwrap();
        assert!(report.warnings.iter().any(|w| w.contains("thin or flat")));
        for c in 0..3 {
            let span = report.levels.hi[c] - report.levels.lo[c];
            assert!((span - MIN_SPAN).abs() < 1e-5);
        }
        let (lo, hi) = (
            positive.px.iter().min().unwrap(),
            positive.px.iter().max().unwrap(),
        );
        assert!(
            hi - lo < 6000,
            "a flat frame came out with contrast: {lo}..{hi}"
        );
    }

    #[test]
    fn a_channel_that_is_the_same_everywhere_is_widened_not_divided_by_zero() {
        let img = Linear {
            w: 8,
            h: 8,
            px: vec![film(1.0); 64],
        };
        let one_colour = Options {
            base: Some(BASE),
            frame: Some((0, 8, 0, 8)),
            ..Options::default()
        };
        let (positive, report) = convert(&img, &one_colour).unwrap();
        assert!(report.warnings.iter().any(|w| w.contains("thin or flat")));
        assert!(
            report
                .levels
                .lo
                .iter()
                .chain(&report.levels.hi)
                .all(|v| v.is_finite())
        );
        assert!(positive.px.iter().all(|&v| v > 0 && v < u16::MAX));
    }

    #[test]
    fn a_clipped_channel_and_a_base_nobody_pointed_at_are_told() {
        let mut img = wedge();
        for p in img.px.iter_mut() {
            p[0] = (p[0] * 4.0).min(1.0); // red overexposed in the scan
        }
        let guessed = Options {
            frame: Some(STEPS),
            ..Options::default()
        };
        let (_, report) = convert(&img, &guessed).unwrap();
        let told = |what: &str| report.warnings.iter().any(|w| w.contains(what));
        assert!(told("not pointed at"));
        assert!(told("red channel is clipped"));
        assert!(!told("green channel is clipped"));
    }

    #[test]
    fn tones_brighter_than_the_positive_can_hold_are_told() {
        let mut img = grey_wedge();
        let (_, report) = convert(&img, &options()).unwrap();
        assert!(
            !report
                .warnings
                .iter()
                .any(|w| w.contains("brightest tones"))
        );
        for y in 0..40 {
            for x in 180..220 {
                let p = &mut img.px[y * img.w + x];
                *p = p.map(|v| v * 0.3); // a film too dense for the light behind it
            }
        }
        let (_, report) = convert(&img, &options()).unwrap();
        for name in ["red", "green", "blue"] {
            let lost = format!("brightest tones are lost in the {name} channel");
            assert!(report.warnings.iter().any(|w| w.contains(&lost)), "{name}");
        }
    }

    #[test]
    fn black_and_white_points_given_by_hand_replace_the_measured_ones() {
        let by_hand = Options {
            black: Some([0.2, 0.2, 0.2]),
            white: Some([0.6, 0.7, 0.8]),
            ..options()
        };
        let (_, report) = convert(&wedge(), &by_hand).unwrap();
        assert_eq!(report.levels.lo, [0.2, 0.2, 0.2]);
        assert_eq!(report.levels.hi, [0.6, 0.7, 0.8]);
        let upside_down = Options {
            white: Some([0.1, 0.7, 0.8]),
            ..by_hand
        };
        assert!(convert(&wedge(), &upside_down).is_err());
    }

    #[test]
    fn no_adjustment_changes_nothing() {
        for w in [[0.0, 0.3, 1.0], [0.4, 0.5, 0.6]] {
            assert_eq!(Adjust::default().apply(w), w);
        }
        let plain = convert(&wedge(), &options()).unwrap();
        let adjusted = Options {
            adjust: Adjust::default(),
            ..options()
        };
        assert_eq!(convert(&wedge(), &adjusted).unwrap(), plain);
    }

    #[test]
    fn each_adjustment_moves_the_picture_its_own_way() {
        let w = [0.4, 0.5, 0.6];
        let with = |adjust: Adjust| adjust.apply(w);
        let brighter = with(Adjust {
            brightness: 0.5,
            ..Adjust::default()
        });
        assert!((0..3).all(|c| brighter[c] > w[c]), "{brighter:?}");
        let warmer = with(Adjust {
            warmth: 0.5,
            ..Adjust::default()
        });
        assert!(
            warmer[0] > w[0] && warmer[1] == w[1] && warmer[2] < w[2],
            "{warmer:?}"
        );
        let magenta = with(Adjust {
            tint: 0.5,
            ..Adjust::default()
        });
        assert!(
            magenta[0] > w[0] && magenta[1] < w[1] && magenta[2] > w[2],
            "{magenta:?}"
        );
        let grey = with(Adjust {
            saturation: -1.0,
            ..Adjust::default()
        });
        assert!((grey[0] - grey[1]).abs() < 1e-6 && (grey[1] - grey[2]).abs() < 1e-6);
        let vivid = with(Adjust {
            saturation: 0.5,
            ..Adjust::default()
        });
        assert!(vivid[2] - vivid[0] > w[2] - w[0], "{vivid:?}");
    }

    #[test]
    fn black_and_white_leaves_no_colour_whatever_the_cast() {
        let sepia = [0.6, 0.5, 0.35];
        let grey = |adjust: Adjust| {
            let v = adjust.apply(sepia);
            assert!(
                (v[0] - v[1]).abs() < 1e-6 && (v[1] - v[2]).abs() < 1e-6,
                "{adjust:?} gave {v:?}"
            );
            v[0]
        };
        let plain = grey(Adjust {
            black_and_white: true,
            ..Adjust::default()
        });
        // saturation has nothing left to do
        let vivid = grey(Adjust {
            black_and_white: true,
            saturation: 1.0,
            ..Adjust::default()
        });
        assert!((plain - vivid).abs() < 1e-6);
        // warmth works as a filter would: the red of the scene comes out lighter
        let warm = grey(Adjust {
            black_and_white: true,
            warmth: 0.8,
            ..Adjust::default()
        });
        assert!(warm > plain, "{warm} after a warm filter, {plain} without");
        // and the picture's black and white stay where they are
        for end in [TARGET.0, TARGET.1] {
            let v = Adjust {
                black_and_white: true,
                ..Adjust::default()
            }
            .apply([end; 3]);
            assert!((v[0] - end).abs() < 1e-6, "{end} became {v:?}");
        }
    }

    #[test]
    fn a_black_and_white_conversion_makes_a_grey_positive() {
        let colour = convert(&wedge(), &options()).unwrap().0;
        assert!(!colour.grey);
        let (grey, _) = convert(
            &wedge(),
            &Options {
                adjust: Adjust {
                    black_and_white: true,
                    ..Adjust::default()
                },
                ..options()
            },
        )
        .unwrap();
        assert!(grey.grey);
        for p in grey.px.chunks(3) {
            assert!(p[0] == p[1] && p[1] == p[2], "{p:?}");
        }
    }

    #[test]
    fn the_black_and_the_white_of_the_picture_stay_where_they_are() {
        let all = Adjust {
            black: 0.0,
            white: 0.0,
            warmth: 0.7,
            tint: -0.4,
            saturation: 0.9,
            brightness: 0.8,
            black_and_white: false,
        };
        // the two targets are the picture's black and white: neither moves, in any channel
        for end in [TARGET.0, TARGET.1] {
            for v in all.apply([end; 3]) {
                assert!((v - end).abs() < 1e-6, "{end} became {v}");
            }
        }
        // nor does what was clipped past them
        for end in [0.0, 1.0] {
            for v in all.apply([end; 3]) {
                assert!((v - end).abs() < 1e-6, "{end} became {v}");
            }
        }
        // while the middle does
        assert!(all.apply([0.5; 3])[1] > 0.5);
    }

    #[test]
    fn the_black_and_white_points_move_with_their_sliders() {
        let levels = Levels {
            lo: [0.2; 3],
            hi: [0.6; 3],
        };
        let deeper = Adjust {
            black: 1.0,
            ..Adjust::default()
        }
        .levels(levels);
        let brighter = Adjust {
            white: 1.0,
            ..Adjust::default()
        }
        .levels(levels);
        for c in 0..3 {
            assert!((deeper.lo[c] - 0.3).abs() < 1e-6 && deeper.hi[c] == 0.6);
            assert!((brighter.hi[c] - 0.5).abs() < 1e-6 && brighter.lo[c] == 0.2);
        }
        // in the picture: a deeper black darkens it, and the report keeps what was measured
        let (plain, measured) = convert(&grey_wedge(), &options()).unwrap();
        let adjusted = Options {
            adjust: Adjust {
                black: 1.0,
                ..Adjust::default()
            },
            ..options()
        };
        let (darker, report) = convert(&grey_wedge(), &adjusted).unwrap();
        assert!(at(&darker, 105)[1] < at(&plain, 105)[1]);
        assert_eq!(report.levels, measured.levels);
    }

    #[test]
    fn a_value_out_of_range_or_not_a_number_is_held() {
        let wild = Adjust {
            brightness: f32::NAN,
            saturation: 40.0,
            black: -9.0,
            ..Adjust::default()
        };
        let held = wild.held();
        assert_eq!(
            (held.brightness, held.saturation, held.black),
            (0.0, 1.0, -1.0)
        );
        let asked = Options {
            adjust: wild,
            ..options()
        };
        let (positive, _) = convert(&wedge(), &asked).unwrap();
        assert_eq!(positive.px.len(), wedge().px.len() * 3);
        let parsed: Adjust = serde_json::from_str(r#"{"brightness": 0.5}"#).unwrap();
        assert_eq!(
            parsed,
            Adjust {
                brightness: 0.5,
                ..Adjust::default()
            }
        );
    }

    #[test]
    fn the_tiff_holds_the_picture_on_16_bits() {
        let positive = Positive {
            w: 2,
            h: 1,
            px: vec![0, 1, 2, 0xFFFF, 0x1234, 3],
            grey: false,
        };
        let mut tiff = Vec::new();
        positive.write_tiff(&mut tiff).unwrap();
        assert_eq!(&tiff[..4], b"II\x2a\x00");
        assert_eq!(
            &tiff[8..20],
            &[0, 0, 1, 0, 2, 0, 0xFF, 0xFF, 0x34, 0x12, 3, 0]
        );
        assert_eq!(&tiff[20..26], &[16, 0, 16, 0, 16, 0]);
        let ifd = u32::from_le_bytes(tiff[4..8].try_into().unwrap()) as usize;
        assert_eq!(ifd, 26);
        assert_eq!(u16::from_le_bytes([tiff[ifd], tiff[ifd + 1]]), 11);
        assert_eq!(tiff.len(), ifd + 2 + 11 * 12 + 4);
    }

    #[test]
    fn a_grey_tiff_holds_one_channel() {
        let positive = Positive {
            w: 2,
            h: 1,
            px: vec![7, 7, 7, 0x1234, 0x1234, 0x1234],
            grey: true,
        };
        let mut tiff = Vec::new();
        positive.write_tiff(&mut tiff).unwrap();
        assert_eq!(&tiff[..4], b"II\x2a\x00");
        assert_eq!(&tiff[8..12], &[7, 0, 0x34, 0x12]);
        let ifd = u32::from_le_bytes(tiff[4..8].try_into().unwrap()) as usize;
        assert_eq!(ifd, 12);
        let entries = u16::from_le_bytes([tiff[ifd], tiff[ifd + 1]]) as usize;
        assert_eq!(tiff.len(), ifd + 2 + entries * 12 + 4);
        let tag = |wanted: u16| {
            (0..entries)
                .map(|i| &tiff[ifd + 2 + i * 12..ifd + 14 + i * 12])
                .find(|e| u16::from_le_bytes([e[0], e[1]]) == wanted)
                .map(|e| u16::from_le_bytes([e[8], e[9]]))
        };
        assert_eq!(tag(258), Some(16), "16 bits");
        assert_eq!(tag(262), Some(1), "black is zero");
        assert_eq!(tag(277), Some(1), "one sample per pixel");
        assert_eq!(tag(279), Some(4), "the strip's length");
    }
}

//! A colour negative photographed on the scanner, turned into a positive.
//!
//! The picture goes through these steps, in this order:
//!
//! 1. The film's bare base is measured, per channel: `base = (Rb, Gb, Bb)`.
//! 2. Every value becomes a transmittance, `T = I / base`, held in `[EPSILON, 1]`.
//! 3. And then a density above the base, `D = -log10(T)`. The orange mask is a constant
//!    density in each channel, so dividing by the base takes it away; and on the straight
//!    part of the film's curve `D = gamma * log10(H) + constant`, so `D` follows the
//!    logarithm of the light that reached the film.
//! 4. Each channel is stretched between two of its own densities,
//!    `N = (D - lo) / (hi - lo)`: the percentiles `clip` and `100 - clip` of the frame.
//!    Done channel by channel, this evens out the three dye layers' contrasts and makes
//!    the darkest and the brightest tones neutral.
//! 5. `N` is a logarithmic value. It is rendered as a print would be (`Look::Print`, an
//!    S-shaped paper curve) or as the light of the scene (`Look::Linear`).
//! 6. The sRGB curve is applied last, and the result is kept on 16 bits.
//!
//! Everything a person adjusts (the look, the black and white points) acts after the
//! inversion, so that brighter means brighter.
use std::io::Write;
use std::path::Path;

use crate::{Error, Result};

/// The least transmittance told apart from none: a density of 4 above the base, far
/// more than film reaches and about where a camera's noise starts.
pub const EPSILON: f32 = 1e-4;
/// The highest density above the base, `-log10(EPSILON)`.
pub const MAX_DENSITY: f32 = 4.0;
/// A frame whose densities span less than this in a channel is not stretched further:
/// what would be stretched is grain and noise.
pub const MIN_SPAN: f32 = 0.15;
/// No film is this dense above its base: what lets this little light through in a channel
/// is the film holder, and is left out of the levels.
pub const OPAQUE: f32 = 3.0;
/// A channel is read as clipped when more than this share of the frame sits at the
/// sensor's ceiling.
const CLIPPED_SHARE: f64 = 0.001;
const CEILING: f32 = 0.995;
/// The share of the frame's area that can be film holder before it is told.
const HOLDER_SHARE: f64 = 0.005;
/// Densities are counted in bins this wide.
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

/// How the stretched densities are turned into a picture to look at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// As a print: the negative exposes a paper whose curve has a toe and a shoulder.
    /// `contrast` is the steepness of the curve's middle, `dmax` the density of the
    /// paper's black.
    Print { contrast: f32, dmax: f32 },
    /// As the scene's light: `E = 10^((N - 1) * range)`, `range` being the logarithm of
    /// the ratio between the brightest and the darkest tone kept (0.3 for each stop).
    Linear { range: f32 },
}

impl Look {
    pub const PRINT: Look = Look::Print {
        contrast: 4.5,
        dmax: 1.7,
    };
    pub const LINEAR: Look = Look::Linear { range: 1.8 };

    /// Linear light, 0..1, for a stretched density `n` in 0..1.
    pub fn light(&self, n: f32) -> f32 {
        let n = n.clamp(0.0, 1.0);
        match *self {
            Look::Linear { range } => 10f32.powf((n - 1.0) * range),
            Look::Print { contrast, dmax } => {
                let s = |x: f32| 1.0 / (1.0 + (-contrast * (x - 0.5)).exp());
                let curve = (s(n) - s(0.0)) / (s(1.0) - s(0.0));
                let black = 10f32.powf(-dmax);
                // the paper's density falls from dmax to none as the negative gets denser
                let light = 10f32.powf(-dmax * (1.0 - curve));
                (light - black) / (1.0 - black)
            }
        }
    }
}

/// The densities a channel is stretched between: `lo` becomes black, `hi` white.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

/// What a conversion found on the way, to tell the person who asked for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub base: [f32; 3],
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
    /// The share of the frame, in percent, left to clip at each end of every channel.
    pub clip: f32,
    /// Densities to use as black and white instead of the measured ones.
    pub black: Option<[f32; 3]>,
    pub white: Option<[f32; 3]>,
    pub look: Look,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            base: None,
            base_area: None,
            frame: None,
            clip: 0.1,
            black: None,
            white: None,
            look: Look::PRINT,
        }
    }
}

/// The density above the base of a sensor value `v`, the base being `base` there.
/// Light brighter than the base (noise, a leak, a hole) reads as the base itself, and
/// no light at all as `MAX_DENSITY`.
pub fn density(v: f32, base: f32) -> f32 {
    -(v / base).clamp(EPSILON, 1.0).log10()
}

fn is_holder(p: &[f32; 3], base: [f32; 3]) -> bool {
    (0..3).any(|c| density(p[c], base[c]) >= OPAQUE)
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

/// The densities each channel of the frame lies between, `clip` percent of the frame
/// left out at each end, and the film holder left out altogether: specks of dust (clear, so dense in the positive's shadows) and
/// scratches fall in what is left out, as long as they cover less than that.
pub fn auto_levels(img: &Linear, base: [f32; 3], frame: Area, clip: f32) -> Result<Levels> {
    img.check(frame, "frame")?;
    if !(0.0..50.0).contains(&clip) {
        return Err(Error::Invalid(format!(
            "The clipping is a percentage of the frame, from 0 to less than 50: {clip} is not."
        )));
    }
    let bins = (MAX_DENSITY / BIN) as usize + 1;
    let mut levels = Levels {
        lo: [0.0; 3],
        hi: [0.0; 3],
    };
    for c in 0..3 {
        let mut counts = vec![0u32; bins];
        let mut total = 0u64;
        for p in img.pixels(frame) {
            if is_holder(p, base) {
                continue; // the holder, not the film
            }
            counts[((density(p[c], base[c]) / BIN) as usize).min(bins - 1)] += 1;
            total += 1;
        }
        if total == 0 {
            return Err(Error::Invalid(
                "No light comes through the frame: there is no film to convert there.".into(),
            ));
        }
        let left_out = (total as f64 * clip as f64 / 100.0) as u64;
        let at = |target: u64, from_top: bool| {
            let mut seen = 0u64;
            let mut order: Box<dyn Iterator<Item = usize>> = if from_top {
                Box::new((0..bins).rev())
            } else {
                Box::new(0..bins)
            };
            order
                .find(|&i| {
                    seen += counts[i] as u64;
                    seen > target
                })
                .unwrap_or(0) as f32
                * BIN
        };
        levels.lo[c] = at(left_out, false);
        levels.hi[c] = at(left_out, true) + BIN;
    }
    Ok(levels)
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
}

impl Positive {
    /// An uncompressed TIFF, which every editor opens.
    pub fn to_tiff(&self) -> Vec<u8> {
        let data_len = (self.px.len() * 2) as u32;
        let entries: [(u16, u16, u32, u32); 11] = [
            (256, 4, 1, self.w as u32), // width
            (257, 4, 1, self.h as u32), // height
            (258, 3, 3, 8 + data_len),  // bits per sample: three shorts, after the data
            (259, 3, 1, 1),             // no compression
            (262, 3, 1, 2),             // RGB
            (273, 4, 1, 8),             // the data starts after the header
            (277, 3, 1, 3),             // samples per pixel
            (278, 4, 1, self.h as u32), // one strip
            (279, 4, 1, data_len),      // its length
            (284, 3, 1, 1),             // samples stored pixel by pixel
            (40961, 3, 1, 1),           // sRGB
        ];
        let ifd_at = 8 + data_len + 6;
        let mut out = Vec::with_capacity(ifd_at as usize + 2 + entries.len() * 12 + 4);
        out.extend(b"II");
        out.extend(42u16.to_le_bytes());
        out.extend(ifd_at.to_le_bytes());
        for v in &self.px {
            out.extend(v.to_le_bytes());
        }
        for _ in 0..3 {
            out.extend(16u16.to_le_bytes());
        }
        out.extend((entries.len() as u16).to_le_bytes());
        for (tag, kind, count, value) in entries {
            out.extend(tag.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend(count.to_le_bytes());
            if kind == 3 && count == 1 {
                out.extend((value as u16).to_le_bytes());
                out.extend(0u16.to_le_bytes());
            } else {
                out.extend(value.to_le_bytes());
            }
        }
        out.extend(0u32.to_le_bytes());
        out
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
        file.write_all(&self.to_tiff())?;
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
    let mut levels = auto_levels(img, base, frame, options.clip)?;
    let names = ["red", "green", "blue"];

    let total = img.pixels(frame).count() as f64;
    let holder = img.pixels(frame).filter(|p| is_holder(p, base)).count() as f64;
    if holder > HOLDER_SHARE * total {
        warnings.push(
            "Part of the area the levels were measured in is not film but the holder \
             around it. It was left out, but its edges may still weigh on the result: \
             give the frame's area to be sure."
                .into(),
        );
    }
    for (c, name) in names.iter().enumerate() {
        let clipped = img.pixels(frame).filter(|p| p[c] >= CEILING).count() as f64;
        if clipped > CLIPPED_SHARE * total || base[c] >= CEILING {
            warnings.push(format!(
                "The {name} channel is clipped in the scan: the shadows of the picture are \
                 lost there. Shoot the negative with less exposure."
            ));
        }
        if levels.hi[c] >= OPAQUE - 0.5 {
            warnings.push(format!(
                "Almost no light comes through the film in the {name} channel: the \
                 highlights are made of noise there. Shoot the negative with more exposure."
            ));
        }
    }
    if let Some(black) = options.black {
        levels.lo = black;
    }
    if let Some(white) = options.white {
        levels.hi = white;
    }
    let measured = options.black.is_none() || options.white.is_none();
    if measured && (0..3).any(|c| levels.hi[c] - levels.lo[c] < MIN_SPAN) {
        warnings.push(format!(
            "The negative is thin or flat: its densities span less than {MIN_SPAN} in a \
             channel. It was not stretched further, to keep the grain from showing."
        ));
    }
    for (c, name) in names.iter().enumerate() {
        if levels.hi[c].partial_cmp(&levels.lo[c]) != Some(std::cmp::Ordering::Greater) {
            return Err(Error::Invalid(format!(
                "The white point's density must be above the black point's in every \
                 channel: {} is not above {} in the {name} one.",
                levels.hi[c], levels.lo[c]
            )));
        }
        if measured && levels.hi[c] - levels.lo[c] < MIN_SPAN {
            // widened around its middle: a flat frame stays flat instead of turning to grain
            let middle = (levels.hi[c] + levels.lo[c]) / 2.0;
            levels.lo[c] = (middle - MIN_SPAN / 2.0).max(0.0);
            levels.hi[c] = levels.lo[c] + MIN_SPAN;
        }
    }

    // Tone and sRGB curves, read from a table: 65536 steps of stretched density.
    let table: Vec<u16> = (0..=u16::MAX)
        .map(|i| {
            let light = options.look.light(i as f32 / 65535.0);
            (srgb(light).clamp(0.0, 1.0) * 65535.0).round() as u16
        })
        .collect();
    let mut px = Vec::with_capacity(img.px.len() * 3);
    for p in &img.px {
        for c in 0..3 {
            let n = (density(p[c], base[c]) - levels.lo[c]) / (levels.hi[c] - levels.lo[c]);
            px.push(table[(n.clamp(0.0, 1.0) * 65535.0).round() as usize]);
        }
    }
    let positive = Positive {
        w: img.w,
        h: img.h,
        px,
    };
    Ok((
        positive,
        Report {
            base,
            levels,
            warnings,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: [f32; 3] = [0.60, 0.30, 0.15];
    const GAMMA: [f32; 3] = [0.55, 0.65, 0.75];

    /// What the sensor sees of a film exposed to `log_h` (0 for none), through an orange
    /// base and three dye layers of different contrasts.
    fn film(log_h: f32) -> [f32; 3] {
        std::array::from_fn(|c| BASE[c] * 10f32.powf(-GAMMA[c] * log_h))
    }

    /// A step wedge: 21 grey steps side by side, 2 log units from first to last, with a
    /// gap of bare base on the left.
    fn wedge() -> Linear {
        let (w, h) = (22 * 10, 40);
        let mut px = Vec::new();
        for _ in 0..h {
            for x in 0..w {
                let step = x / 10;
                px.push(if step == 0 {
                    film(0.0)
                } else {
                    film(0.2 + (step - 1) as f32 * 0.1)
                });
            }
        }
        Linear { w, h, px }
    }

    const GAP: Area = (0, 10, 0, 40);
    const STEPS: Area = (10, 220, 0, 40);

    fn options() -> Options {
        Options {
            base_area: Some(GAP),
            frame: Some(STEPS),
            clip: 0.0,
            ..Options::default()
        }
    }

    fn at(p: &Positive, x: usize) -> [u16; 3] {
        let i = (20 * p.w + x) * 3;
        [p.px[i], p.px[i + 1], p.px[i + 2]]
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
    fn density_is_none_at_the_base_and_never_infinite() {
        assert_eq!(density(0.3, 0.3), 0.0);
        assert_eq!(density(0.5, 0.3), 0.0); // brighter than the base: a leak, noise
        assert!((density(0.03, 0.3) - 1.0).abs() < 1e-6);
        assert_eq!(density(0.0, 0.3), MAX_DENSITY);
        assert_eq!(density(-0.01, 0.3), MAX_DENSITY); // noise under the black level
    }

    #[test]
    fn levels_are_the_densities_of_the_frame_channel_by_channel() {
        let img = wedge();
        let levels = auto_levels(&img, BASE, STEPS, 0.0).unwrap();
        for (c, gamma) in GAMMA.iter().enumerate() {
            assert!((levels.lo[c] - gamma * 0.2).abs() < 2.0 * BIN, "{levels:?}");
            assert!((levels.hi[c] - gamma * 2.2).abs() < 2.0 * BIN, "{levels:?}");
        }
        assert!(auto_levels(&img, BASE, STEPS, 50.0).is_err());
    }

    #[test]
    fn dust_smaller_than_the_clipping_does_not_move_the_levels() {
        let mut img = wedge();
        let clean = auto_levels(&img, BASE, STEPS, 0.5).unwrap();
        for x in 100..104 {
            img.px[20 * img.w + x] = [0.9, 0.9, 0.9]; // clear specks
            img.px[21 * img.w + x] = [0.0, 0.0, 0.0]; // and opaque ones
        }
        assert_eq!(auto_levels(&img, BASE, STEPS, 0.5).unwrap(), clean);
    }

    #[test]
    fn a_grey_wedge_comes_out_grey_and_evenly_spaced() {
        let img = wedge();
        let linear = Options {
            look: Look::Linear { range: 2.0 },
            ..options()
        };
        let (positive, report) = convert(&img, &linear).unwrap();
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        let mut last = 0.0;
        for step in 1..22 {
            let [r, g, b] = at(&positive, step * 10 + 5);
            let spread = r.max(g).max(b) - r.min(g).min(b);
            assert!(spread < 200, "step {step} is not neutral: {r} {g} {b}");
            // 2 log units of exposure over 20 steps, shown over a range of 2: 0.1 a step
            let unsrgb = |v: u16| {
                let v = v as f32 / 65535.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            let log = unsrgb(g).log10();
            if step > 1 {
                assert!(
                    (log - last - 0.1).abs() < 0.01,
                    "step {step}: {log} after {last}"
                );
            }
            last = log;
        }
        // the least exposed step is the darkest, the most exposed is white
        assert!(at(&positive, 15)[1] < at(&positive, 215)[1]);
        assert!(at(&positive, 215).iter().all(|&v| v > 65300));
    }

    #[test]
    fn a_print_goes_from_black_to_white_through_a_soft_toe_and_shoulder() {
        let look = Look::PRINT;
        assert!(look.light(0.0).abs() < 1e-6);
        assert!((look.light(1.0) - 1.0).abs() < 1e-6);
        let mut last = -1.0;
        for i in 0..=100 {
            let light = look.light(i as f32 / 100.0);
            assert!(light > last, "the curve goes back at {i}");
            last = light;
        }
        // the paper's density is steeper in its middle than at its ends
        let Look::Print { dmax, .. } = look else {
            unreachable!()
        };
        let black = 10f32.powf(-dmax);
        let d = |n: f32| -(look.light(n) * (1.0 - black) + black).log10();
        let slope = |n: f32| (d(n - 0.02) - d(n + 0.02)).abs();
        assert!(slope(0.5) > 1.5 * slope(0.95));
        assert!(slope(0.5) > 1.5 * slope(0.05));

        let (positive, _) = convert(&wedge(), &options()).unwrap();
        let [r, g, b] = at(&positive, 115);
        assert!(r.max(g).max(b) - r.min(g).min(b) < 300, "{r} {g} {b}");
        assert!(at(&positive, 15).iter().all(|&v| v < 100));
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
        assert!(report.warnings.iter().any(|w| w.contains("not pointed at")));
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("red channel is clipped"))
        );
        assert!(
            !report
                .warnings
                .iter()
                .any(|w| w.contains("green channel is clipped"))
        );
    }

    #[test]
    fn black_and_white_points_given_by_hand_replace_the_measured_ones() {
        let by_hand = Options {
            black: Some([0.2, 0.2, 0.2]),
            white: Some([1.0, 1.2, 1.4]),
            ..options()
        };
        let (_, report) = convert(&wedge(), &by_hand).unwrap();
        assert_eq!(report.levels.lo, [0.2, 0.2, 0.2]);
        assert_eq!(report.levels.hi, [1.0, 1.2, 1.4]);
        let upside_down = Options {
            white: Some([0.1, 1.2, 1.4]),
            ..by_hand
        };
        assert!(convert(&wedge(), &upside_down).is_err());
    }

    #[test]
    fn the_tiff_holds_the_picture_on_16_bits() {
        let positive = Positive {
            w: 2,
            h: 1,
            px: vec![0, 1, 2, 0xFFFF, 0x1234, 3],
        };
        let tiff = positive.to_tiff();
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
}

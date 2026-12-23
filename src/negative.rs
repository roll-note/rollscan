//! A negative photographed on the scanner, turned into a positive.
//!
//! The picture goes through these steps, in this order, channel by channel:
//!
//! 1. The film's bare base is measured: `base = (Rb, Gb, Bb)`. Every value is divided by
//!    it, `t = v / base`: the orange mask goes, and how bright the negative was shot no
//!    longer counts.
//! 2. Each dye layer's contrast is brought to green's: `t' = t ^ (1 / layer)`, `layer`
//!    being how much more contrast the channel's layer has than green's, measured on the
//!    frame or given. Without it, a grey comes out grey at both ends and coloured between.
//! 3. Every value becomes a positive by its reciprocal,
//!    `lin = GAIN * 0.01 * (1/n - 1/n_sat)` with `n = REF_BASE * t'`: the less light came
//!    through the film, the brighter. `n_sat`, the largest term of the base's white
//!    balance, keeps a clipped photosite black. Nothing is held at 1: no tone is lost
//!    before the levels.
//! 4. `lin` is encoded with a square root, `e = 1.075 * sqrt(lin) - 0.075`, which spreads
//!    the tones the way the eye tells them apart.
//! 5. Each channel is stretched between two of its own values onto `TARGET`. Its black
//!    point is the value a small share of the frame lies below. The white points come
//!    from a sure highlight, the one 1 % of the frame lies above in each channel, pushed
//!    up by the same share of each channel's span until one of them reaches the value a
//!    small share of the frame lies above. The darkest tones and the sure highlights come
//!    out neutral; a speck that is bright in one channel alone casts no colour.
//! 6. The adjustments, in the order `Adjust` gives, then the curves.
//! 7. The result is decoded to light, `w ^ 1.8`, the sRGB curve applied last, and kept on
//!    16 bits.
//!
//! No camera colour profile is used: the sensor's colours are written as they are. The
//! constants were measured with a Fujifilm X-T5 and may differ a little on other cameras.
use std::io::Write;
use std::path::Path;

use rayon::prelude::*;

use serde::Deserialize;

use crate::files::write_whole;
use crate::{Error, Result};

/// How much brighter the positive is than the bare reciprocal of the light.
pub const GAIN: f32 = 1.04;
const SCALE: f32 = 0.01;
/// What the film's base read in green on the scans the constants were measured on. Every
/// scan is brought to it, so how bright a negative was shot changes nothing.
pub const REF_BASE: f32 = 0.124;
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
/// No film is this bright once inverted, the sensor's values taken as they are: what lets
/// so little light through in a channel is the film holder, and is left out of the levels.
const HOLDER: f32 = 10.0;
/// A channel is read as clipped when more than this share of the frame sits at the
/// sensor's ceiling.
const CLIPPED_SHARE: f64 = 0.001;
const CEILING: f32 = 0.995;
/// The share of the frame's area that can be film holder before it is told.
const HOLDER_SHARE: f64 = 0.005;
/// Encoded values are counted in bins this wide, up to `E_MAX`; brighter ones fall in
/// the last bin.
const BIN: f32 = 0.0005;
const E_MAX: f32 = 16.0;
/// The share of the frame, in percent, that lies above a channel's sure highlight: what
/// the white points are widened from, all channels alike.
pub const SURE_HIGHLIGHTS: f32 = 1.0;
/// A layer's contrast, as a share of green's, is held between these.
pub const LAYER_RANGE: (f32, f32) = (0.5, 2.0);
/// The layers are measured on a frame only when its green densities spread at least this
/// much (their standard deviation): on a flatter one, what would be measured is grain.
const LAYER_SPREAD: f64 = 0.03;
/// A base whose brightest channel reads less than this share of the sensor's ceiling was
/// shot too dark: 4 stops below it.
const DARK_BASE: f32 = 1.0 / 16.0;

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

    /// The picture turned `degrees` clockwise about its middle, to straighten it: the
    /// same size, each pixel read between the four nearest. Where it falls outside the
    /// negative it lets no light through, as the film holder does, and is left out of the
    /// levels the same way.
    pub fn straightened(&self, degrees: f32) -> Linear {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (cx, cy) = (self.w as f32 / 2.0, self.h as f32 / 2.0);
        let (right, bottom) = ((self.w - 1) as f32, (self.h - 1) as f32);
        let mut px = vec![[0.0f32; 3]; self.w * self.h];
        px.par_chunks_mut(self.w).enumerate().for_each(|(y, row)| {
            let dy = y as f32 + 0.5 - cy;
            for (x, out) in row.iter_mut().enumerate() {
                let dx = x as f32 + 0.5 - cx;
                // where this pixel was before the turn, counted from the first one
                let sx = cx + dx * cos + dy * sin - 0.5;
                let sy = cy - dx * sin + dy * cos - 0.5;
                if !(0.0..=right).contains(&sx) || !(0.0..=bottom).contains(&sy) {
                    continue;
                }
                let (x0, y0) = (sx as usize, sy as usize);
                let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
                let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
                let at = |x: usize, y: usize| self.px[y * self.w + x];
                let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
                for k in 0..3 {
                    let top = a[k] + (b[k] - a[k]) * fx;
                    let low = c[k] + (d[k] - c[k]) * fx;
                    out[k] = top + (low - top) * fy;
                }
            }
        });
        Linear {
            w: self.w,
            h: self.h,
            px,
        }
    }
}

/// How far a negative can be turned to straighten it, either way, in degrees.
pub const MAX_ANGLE: f32 = 45.0;

/// An angle to straighten a negative by, as it is kept: held between -45 and 45 degrees,
/// to a tenth.
pub fn angle(degrees: f32) -> f32 {
    let held = if degrees.is_finite() { degrees } else { 0.0 };
    (held.clamp(-MAX_ANGLE, MAX_ANGLE) * 10.0).round() / 10.0
}

/// The values a channel is stretched between, encoded, from 0: `lo` lands on the black
/// target, `hi` on the white one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

/// A black or a white point given instead of the measured one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Point {
    /// Encoded values, from 0, as a conversion's report gives them.
    Encoded([f32; 3]),
    /// A colour of the negative as the sensor read it, encoded with the film the
    /// conversion uses: it stays right when the base or the layers change, and means the
    /// same on any negative of that film.
    OnNegative([f32; 3]),
}

/// The white points of the three channels from their black points `lo`, their sure
/// highlights `sure` and the values a small share of the frame lies above, `top`. Each
/// channel's span from black to sure highlight is widened by one share for all, the
/// largest one that takes a channel to its `top`, short of the last value counted. The
/// sure highlights then come out with the same value in every channel: a highlight
/// bright in one channel alone, from dust or a scratch, widens all three alike instead
/// of tinting the picture.
fn widened_highlights(lo: [f32; 3], sure: [f32; 3], top: [f32; 3]) -> [f32; 3] {
    let span: [f32; 3] = std::array::from_fn(|c| (sure[c] - lo[c]).max(0.0));
    let spread = (0..3).filter(|&c| span[c] > 0.0);
    let needed = spread
        .clone()
        .map(|c| (top[c] - sure[c]) / span[c])
        .fold(f32::NEG_INFINITY, f32::max);
    let room = spread
        .map(|c| (E_MAX - sure[c]) / span[c])
        .fold(f32::INFINITY, f32::min);
    // none spread: nothing to widen, as when none needs it
    let share = if needed.is_finite() {
        needed.min(room).max(0.0)
    } else {
        0.0
    };
    std::array::from_fn(|c| (sure[c] + share * span[c]).clamp(0.0, E_MAX))
}

/// The film a negative is on: its bare base and the contrast of its dye layers, which
/// together turn what the sensor saw into a positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Film {
    pub base: [f32; 3],
    /// The white balance that makes the base grey: green is kept as it is.
    pub wb: [f32; 3],
    /// Each layer's contrast as a share of green's: `[red, 1, blue]`.
    pub layers: [f32; 3],
    n_sat: f32,
    evened: [f32; 3],
}

impl Film {
    pub fn new(base: [f32; 3], layers: [f32; 3]) -> Film {
        let wb = white_balance(base);
        Film {
            base,
            wb,
            layers,
            n_sat: wb.into_iter().fold(f32::MIN_POSITIVE, f32::max),
            evened: layers.map(|l| 1.0 / l),
        }
    }

    /// The positive of a sensor value `v` of channel `c`, in linear light: the reciprocal
    /// of the light the film let through, its base counted as `REF_BASE`, its layer's
    /// contrast brought to green's. Never below 0, and not held at 1. No light at all
    /// reads as one step of the sensor.
    pub fn positive(&self, v: f32, c: usize) -> f32 {
        let t = v.max(FLOOR) / self.base[c];
        let t = if self.evened[c] == 1.0 {
            t
        } else {
            t.powf(self.evened[c])
        };
        (GAIN * SCALE * (1.0 / (REF_BASE * t) - 1.0 / self.n_sat)).max(0.0)
    }

    /// The encoded positive of a colour on the negative: what to give as a black or a
    /// white point.
    pub fn encoded(&self, rgb: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|c| encode(self.positive(rgb[c], c)))
    }

    /// Film holder rather than film: a channel lets almost no light through. Judged on
    /// the sensor's values as they are, balanced on the base.
    fn holds_back(&self, v: [f32; 3]) -> bool {
        (0..3).any(|c| {
            GAIN * SCALE * (1.0 / (self.wb[c] * v[c].max(FLOOR)) - 1.0 / self.n_sat) >= HOLDER
        })
    }
}

/// What a person changes on the positive, once it is converted. Every number is 0 for
/// "no change" and is held between -1 and 1; one that is not a number counts as 0.
/// `black_and_white` is off and the curves are empty for "no change".
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Adjust {
    /// Above 0, a deeper black: the black point moves up into the picture.
    pub black: f32,
    /// Above 0, a brighter white: the white point moves down into the picture.
    pub white: f32,
    /// Above 0, warmer shadows; below, cooler: each channel's black point moves its own way.
    pub shadow_warmth: f32,
    /// Above 0, more magenta in the shadows; below, more green.
    pub shadow_tint: f32,
    /// Above 0, warmer highlights; below, cooler: each channel's white point moves its own way.
    pub highlight_warmth: f32,
    /// Above 0, more magenta in the highlights; below, more green.
    pub highlight_tint: f32,
    /// Above 0, warmer mid-tones: more red, less blue.
    pub warmth: f32,
    /// Above 0, more magenta in the mid-tones; below, more green.
    pub tint: f32,
    /// -1 is no colour at all, 1 twice as much.
    pub saturation: f32,
    /// Above 0, more contrast around mid-grey; below, less.
    pub contrast: f32,
    /// Above 0, brighter mid-tones.
    pub brightness: f32,
    /// Above 0, more light on the whole picture, its black included: 1 is two stops more.
    pub exposure: f32,
    /// No colour left at all, whatever cast the film had. Warmth and tint still change
    /// how bright each colour comes out in grey, as a filter on the lens would;
    /// saturation and the channels' own curves have nothing left to do.
    pub black_and_white: bool,
    pub curves: Curves,
}

/// Curves through points `[x, y]` between 0 and 1, applied last to the picture's values,
/// 0 its black and 1 its white. A curve is flat before its first point and after its last:
/// a first point moved right clips the shadows to its height, a last one moved left the
/// highlights. Fewer than two points change nothing. A channel's own curve comes first,
/// then the master one.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Curves {
    pub master: Vec<[f32; 2]>,
    pub red: Vec<[f32; 2]>,
    pub green: Vec<[f32; 2]>,
    pub blue: Vec<[f32; 2]>,
}

/// How far the black or the white point moves when its adjustment is at 1, as a share
/// of what lies between the two.
const POINT_REACH: f32 = 0.25;
/// How far a channel's black or white point moves for the shadows' or the highlights'
/// colour at 1, the same way.
const SHADE_REACH: f32 = 0.05;
/// How much warmth and tint bend a channel: at 1, its exponent is 2 to this power.
const COLOUR_REACH: f32 = 0.5;
/// At 1, contrast makes the slope at mid-grey 2 to this power.
const CONTRAST_REACH: f32 = 1.0;
/// Exposure at 1, in stops.
const EXPOSURE_STOPS: f32 = 2.0;
/// The most points a curve keeps.
const CURVE_POINTS: usize = 16;

/// How much more of each channel a colour shift gives: warmth trades red for blue, tint
/// (magenta above 0) green for the two others.
fn shift(warmth: f32, tint: f32) -> [f32; 3] {
    [warmth + tint / 2.0, -tint, -warmth + tint / 2.0]
}

/// Mid-grey, 18 % of white in light, as a share of what lies between the two targets:
/// where the contrast curve turns.
fn pivot() -> f32 {
    (0.18f32.powf(1.0 / DECODE) - TARGET.0) / (TARGET.1 - TARGET.0)
}

/// A value between 0 and 1 on an S-curve that keeps 0, `pivot` and 1 where they are, its
/// slope `slope` at the pivot. Outside 0..1 it is left as it is.
fn s_curve(u: f32, pivot: f32, slope: f32) -> f32 {
    if u <= 0.0 || u >= 1.0 {
        u
    } else if u < pivot {
        pivot * (u / pivot).powf(slope)
    } else {
        1.0 - (1.0 - pivot) * ((1.0 - u) / (1.0 - pivot)).powf(slope)
    }
}

/// A curve's points as they are used: in 0..1, in order, one for each x, at most
/// `CURVE_POINTS` (the last always kept). Empty when it changes nothing: fewer than two
/// points, or the straight line from (0, 0) to (1, 1).
fn held_curve(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut held: Vec<[f32; 2]> = points
        .iter()
        .filter(|p| p.iter().all(|v| v.is_finite()))
        .map(|p| p.map(|v| v.clamp(0.0, 1.0)))
        .collect();
    held.sort_by(|a, b| a[0].total_cmp(&b[0]));
    held.dedup_by(|later, earlier| later[0] - earlier[0] < 1e-4);
    if held.len() > CURVE_POINTS {
        let last = held[held.len() - 1];
        held.truncate(CURVE_POINTS - 1);
        held.push(last);
    }
    if held.len() < 2 || held == [[0.0, 0.0], [1.0, 1.0]] {
        held.clear();
    }
    held
}

/// A smooth curve through points, never overshooting them between two (a monotone
/// cubic); the points as `held_curve` gives them.
struct Curve {
    x: Vec<f32>,
    y: Vec<f32>,
    slope: Vec<f32>,
}

impl Curve {
    fn new(points: &[[f32; 2]]) -> Curve {
        let (x, y): (Vec<f32>, Vec<f32>) = points.iter().map(|p| (p[0], p[1])).unzip();
        let n = x.len();
        if n < 2 {
            return Curve {
                x: Vec::new(),
                y: Vec::new(),
                slope: Vec::new(),
            };
        }
        let d: Vec<f32> = (0..n - 1)
            .map(|k| (y[k + 1] - y[k]) / (x[k + 1] - x[k]))
            .collect();
        let mut m = vec![0.0; n];
        m[0] = d[0];
        m[n - 1] = d[n - 2];
        for k in 1..n - 1 {
            m[k] = if d[k - 1] * d[k] <= 0.0 {
                0.0
            } else {
                (d[k - 1] + d[k]) / 2.0
            };
        }
        for k in 0..n - 1 {
            if d[k] == 0.0 {
                m[k] = 0.0;
                m[k + 1] = 0.0;
                continue;
            }
            let (a, b) = (m[k] / d[k], m[k + 1] / d[k]);
            let r = a * a + b * b;
            if r > 9.0 {
                let t = 3.0 / r.sqrt();
                m[k] = t * a * d[k];
                m[k + 1] = t * b * d[k];
            }
        }
        Curve { x, y, slope: m }
    }

    fn at(&self, v: f32) -> f32 {
        let n = self.x.len();
        if n == 0 {
            return v;
        }
        if v <= self.x[0] {
            return self.y[0];
        }
        if v >= self.x[n - 1] {
            return self.y[n - 1];
        }
        let k = self.x.partition_point(|&x| x <= v) - 1;
        let h = self.x[k + 1] - self.x[k];
        let t = (v - self.x[k]) / h;
        let (t2, t3) = (t * t, t * t * t);
        let y = (2.0 * t3 - 3.0 * t2 + 1.0) * self.y[k]
            + (t3 - 2.0 * t2 + t) * h * self.slope[k]
            + (-2.0 * t3 + 3.0 * t2) * self.y[k + 1]
            + (t3 - t2) * h * self.slope[k + 1];
        y.clamp(0.0, 1.0)
    }
}

impl Adjust {
    /// The same adjustments, each one held in its range.
    pub fn held(&self) -> Adjust {
        let hold = |v: f32| if v.is_nan() { 0.0 } else { v.clamp(-1.0, 1.0) };
        Adjust {
            black: hold(self.black),
            white: hold(self.white),
            shadow_warmth: hold(self.shadow_warmth),
            shadow_tint: hold(self.shadow_tint),
            highlight_warmth: hold(self.highlight_warmth),
            highlight_tint: hold(self.highlight_tint),
            warmth: hold(self.warmth),
            tint: hold(self.tint),
            saturation: hold(self.saturation),
            contrast: hold(self.contrast),
            brightness: hold(self.brightness),
            exposure: hold(self.exposure),
            black_and_white: self.black_and_white,
            curves: Curves {
                master: held_curve(&self.curves.master),
                red: held_curve(&self.curves.red),
                green: held_curve(&self.curves.green),
                blue: held_curve(&self.curves.blue),
            },
        }
    }

    /// The levels once the black and the white points are moved: all channels alike for
    /// the black and white points, each its own way for the shadows' and the highlights'
    /// colours.
    pub fn levels(&self, levels: Levels) -> Levels {
        let it = self.held();
        let shadows = shift(it.shadow_warmth, it.shadow_tint);
        let highlights = shift(it.highlight_warmth, it.highlight_tint);
        let mut moved = levels;
        for c in 0..3 {
            let span = levels.hi[c] - levels.lo[c];
            // more of a channel in the shadows: its black point lower, so it rises sooner;
            // in the highlights: its white point lower, so it reaches white sooner
            moved.lo[c] += (it.black * POINT_REACH - shadows[c] * SHADE_REACH) * span;
            moved.hi[c] -= (it.white * POINT_REACH + highlights[c] * SHADE_REACH) * span;
        }
        moved
    }

    /// What turns a stretched colour into the adjusted one, the adjustments already held:
    /// warmth and tint, then saturation, contrast, brightness and exposure. Warmth, tint,
    /// contrast and brightness are powers between the picture's black and white (the two
    /// targets), which stay put; exposure moves everything. Not held between 0 and 1. The
    /// powers are worked out here once, for every pixel of a picture.
    pub fn applied(&self) -> impl Fn([f32; 3]) -> [f32; 3] + Sync {
        let unchanged = !self.black_and_white
            && [
                self.warmth,
                self.tint,
                self.saturation,
                self.contrast,
                self.brightness,
                self.exposure,
            ]
            .iter()
            .all(|&v| v == 0.0);
        // Counted between the two targets as 0 and 1: raised to a power, the two ends stay
        // and the middle moves. What was clipped past them is left as it is.
        let span = TARGET.1 - TARGET.0;
        let bend = |u: f32, power: f32| {
            if u > 0.0 && u < 1.0 && power != 1.0 {
                u.powf(power)
            } else {
                u
            }
        };
        let colour = shift(self.warmth, self.tint).map(|more| 2f32.powf(-COLOUR_REACH * more));
        let saturation = if self.black_and_white {
            -1.0
        } else {
            self.saturation
        };
        let contrast =
            (self.contrast != 0.0).then(|| (pivot(), 2f32.powf(CONTRAST_REACH * self.contrast)));
        let brightness = 2f32.powf(-self.brightness);
        // more light by a gain: on the encoded value, the gain on light to the 1/1.8
        let gain = 2f32.powf(EXPOSURE_STOPS * self.exposure / DECODE);
        move |w: [f32; 3]| {
            if unchanged {
                return w;
            }
            let mut u: [f32; 3] =
                std::array::from_fn(|c| bend((w[c] - TARGET.0) / span, colour[c]));
            if saturation != 0.0 {
                let grey = 0.299 * u[0] + 0.587 * u[1] + 0.114 * u[2];
                u = u.map(|v| grey + (1.0 + saturation) * (v - grey));
            }
            if let Some((at, slope)) = contrast {
                u = u.map(|v| s_curve(v, at, slope));
            }
            u.map(|v| (TARGET.0 + bend(v, brightness) * span) * gain)
        }
    }

    /// What each channel's value, 0..1 in 65536 steps, is written as: through its curves,
    /// decoded and given the sRGB curve. On adjustments already held.
    fn tables(&self) -> [Vec<u16>; 3] {
        let master = Curve::new(&self.curves.master);
        let own = [&self.curves.red, &self.curves.green, &self.curves.blue].map(|points| {
            let points: &[[f32; 2]] = if self.black_and_white { &[] } else { points };
            Curve::new(points)
        });
        std::array::from_fn(|c| {
            (0..=u16::MAX)
                .map(|i| {
                    let y = master.at(own[c].at(i as f32 / 65535.0));
                    (srgb(decode(y)).clamp(0.0, 1.0) * 65535.0).round() as u16
                })
                .collect()
        })
    }
}

/// What a conversion found on the way, to tell the person who asked for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub base: [f32; 3],
    /// The white balance of the negative: what each channel is multiplied by.
    pub wb: [f32; 3],
    /// Each layer's contrast as a share of green's, as used.
    pub layers: [f32; 3],
    /// The layers were measured on the frame, not given.
    pub layers_measured: bool,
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
    /// Each layer's contrast as a share of green's, `[red, 1, blue]`; `None` to measure
    /// it on the frame.
    pub layers: Option<[f32; 3]>,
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
    /// Black and white points to use instead of the measured ones.
    pub black: Option<Point>,
    pub white: Option<Point>,
    /// What is changed on the positive after that.
    pub adjust: Adjust,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            base: None,
            base_area: None,
            layers: None,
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

/// A positive, from 0, encoded: a square root with a straight toe. Not held at 1.
pub fn encode(lin: f32) -> f32 {
    let lin = lin.max(0.0);
    if lin > 0.01947 {
        1.075 * lin.sqrt() - 0.075
    } else {
        3.8521 * lin
    }
}

/// A stretched value, held in 0..1, turned back into linear light.
pub fn decode(w: f32) -> f32 {
    w.clamp(0.0, 1.0).powf(DECODE)
}

/// Where an encoded value `e` lands when its channel is stretched between `lo` and `hi`:
/// on the black target at `lo`, the white one at `hi`, and past them beyond.
pub fn stretch(e: f32, lo: f32, hi: f32) -> f32 {
    TARGET.0 + (e - lo) / (hi - lo) * (TARGET.1 - TARGET.0)
}

/// How many times a picture of `w` by `h` is shrunk before its levels are measured:
/// grain is averaged out, and a small copy made this way gets the levels of the whole.
pub fn levels_shrink(w: usize, h: usize) -> usize {
    w.max(h).div_ceil(LEVELS_SIDE).max(1)
}

fn median(values: &mut [f32]) -> f32 {
    let mid = values.len() / 2;
    *values.select_nth_unstable_by(mid, f32::total_cmp).1
}

/// The colour of an area, each channel's median: a speck of dust or a scratch in it does
/// not move it.
fn median_of(img: &Linear, area: Area, what: &str) -> Result<[f32; 3]> {
    img.check(area, what)?;
    let mut colour = [0.0; 3];
    for (c, level) in colour.iter_mut().enumerate() {
        let mut values: Vec<f32> = img.pixels(area).map(|p| p[c]).collect();
        *level = median(&mut values);
    }
    Ok(colour)
}

/// The bare base in an area of nothing else: the median of each channel, which a speck
/// of dust or a scratch in the area does not move.
pub fn measure_base(img: &Linear, area: Area) -> Result<[f32; 3]> {
    usable_base(median_of(img, area, "base")?)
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

/// The film's base a conversion with these options uses.
pub fn film_base(img: &Linear, options: &Options) -> Result<[f32; 3]> {
    match (options.base, options.base_area) {
        (Some(base), _) => usable_base(base),
        (None, Some(area)) => measure_base(img, area),
        (None, None) => guess_base(img),
    }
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

/// A layer contrast as used: held in `LAYER_RANGE`, 1 when it is not a number.
fn held_layer(layer: f32) -> f32 {
    if layer.is_finite() {
        layer.clamp(LAYER_RANGE.0, LAYER_RANGE.1)
    } else {
        1.0
    }
}

/// How dense the film is over its base in each channel, in log units.
fn density(v: [f32; 3], base: [f32; 3]) -> [f64; 3] {
    std::array::from_fn(|c| (base[c] as f64 / v[c].max(FLOOR) as f64).log10())
}

/// Each layer's contrast as a share of green's, as the frame shows it: the slope of the
/// channel's density against green's, fitted across the frame's film (a total least
/// squares line, which takes neither channel for exact). 1 when the frame's greens spread
/// too little to tell.
fn layers_of(px: &[[f32; 3]], base: [f32; 3]) -> [f32; 3] {
    // the count, then the sums of r, g, b, r², g², b², g·r and g·b
    let sums = px
        .par_iter()
        .filter(|v| v.iter().all(|&x| x < CEILING))
        .map(|&v| {
            let [r, g, b] = density(v, base);
            [1.0, r, g, b, r * r, g * g, b * b, g * r, g * b]
        })
        .reduce(|| [0.0; 9], |a, b| std::array::from_fn(|i| a[i] + b[i]));
    let n = sums[0];
    if n < 2.0 {
        return [1.0; 3];
    }
    let mean = |i: usize| sums[i] / n;
    let covariance = |sum: usize, a: usize, b: usize| sums[sum] / n - mean(a) * mean(b);
    let gg = covariance(5, 2, 2);
    if gg.max(0.0).sqrt() < LAYER_SPREAD {
        return [1.0; 3];
    }
    let slope = |cc: f64, gc: f64| {
        if gc <= 0.0 {
            return 1.0;
        }
        let diff = cc - gg;
        ((diff + (diff * diff + 4.0 * gc * gc).sqrt()) / (2.0 * gc)) as f32
    };
    [
        held_layer(slope(covariance(4, 1, 1), covariance(7, 2, 1))),
        1.0,
        held_layer(slope(covariance(6, 3, 3), covariance(8, 2, 3))),
    ]
}

/// Each layer's contrast as a share of green's, from areas of the negative that were grey
/// in the scene. A grey is as dense in every layer once their contrasts are evened out,
/// and so is the bare base: the line goes through it, `layer = Σ d·d_g / Σ d_g²`.
pub fn layers_from_greys(img: &Linear, base: [f32; 3], greys: &[Area]) -> Result<[f32; 3]> {
    if greys.is_empty() {
        return Err(Error::Invalid(
            "Pick at least one area that was grey in the scene.".into(),
        ));
    }
    let mut sums = [0.0f64; 3];
    for &area in greys {
        let d = density(median_of(img, area, "grey")?, base);
        if d[1] < 0.05 {
            return Err(Error::Invalid(
                "That is about as clear as the film's base: pick greys of the scene, from \
                 a mid-grey to a white, not bare film."
                    .into(),
            ));
        }
        for c in 0..3 {
            sums[c] += d[c] * d[1];
        }
    }
    Ok([
        held_layer((sums[0] / sums[1]) as f32),
        1.0,
        held_layer((sums[2] / sums[1]) as f32),
    ])
}

/// What a conversion measures on a negative before anything is adjusted: its base, and
/// what its frame holds. Black and white points given by hand and the adjustments change
/// nothing here, so it serves again as long as only they move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    base: [f32; 3],
    levels: Levels,
    layers: [f32; 3],
    /// The share of the frame that is film holder.
    holder: f64,
    /// For each channel, the share of the film at the sensor's ceiling.
    clipped: [f64; 3],
}

/// Measures the base when it is not given, then the encoded values each channel of the
/// frame is stretched between, on the frame shrunk `shrink` times, the film holder left
/// out altogether. The black points leave `clip_shadows` percent of it out below. The
/// white points are widened from the sure highlights alike, until one of them leaves
/// `clip_highlights` percent out above (`widened_highlights`). Specks of dust (opaque, so
/// white in the positive) and scratches fall in what is left out, as long as they cover
/// less than that. The layers' contrasts are measured there too when not given.
pub fn measure(img: &Linear, options: &Options) -> Result<Measured> {
    let base = film_base(img, options)?;
    let frame = options.frame.unwrap_or_else(|| img.middle());
    let (clip_shadows, clip_highlights) = (options.clip_shadows, options.clip_highlights);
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
    let k = options.shrink.clamp(1, (x1 - x0).min(y1 - y0));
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
    // each block's mean, rows on whichever core is free
    let blocks: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            (0..w).map(move |x| {
                let mut sum = [0.0f32; 3];
                for yy in 0..k {
                    let row = (y0 + y * k + yy) * img.w + x0 + x * k;
                    for p in &img.px[row..row + k] {
                        for c in 0..3 {
                            sum[c] += p[c];
                        }
                    }
                }
                sum.map(|s| s / (k * k) as f32)
            })
        })
        .collect();
    let probe = Film::new(base, [1.0; 3]);
    let film_px: Vec<[f32; 3]> = blocks
        .par_iter()
        .copied()
        .filter(|&v| !probe.holds_back(v))
        .collect();
    if film_px.is_empty() {
        return Err(Error::Invalid(
            "No light comes through the frame: there is no film to convert there.".into(),
        ));
    }
    let layers = options
        .layers
        .map(|l| l.map(held_layer))
        .unwrap_or_else(|| layers_of(&film_px, base));
    let film = Film::new(base, layers);
    let bins = (E_MAX / BIN) as usize + 1;
    let empty = || (vec![[0u32; 3]; bins], [0u64; 3]);
    // a histogram per chunk of blocks, added up: the same counts whatever the order
    let (counts, clipped) = film_px
        .par_chunks(1 << 16)
        .map(|chunk| {
            let (mut counts, mut clipped) = empty();
            for &v in chunk {
                for (c, e) in film.encoded(v).into_iter().enumerate() {
                    counts[((e / BIN) as usize).min(bins - 1)][c] += 1;
                    clipped[c] += (v[c] >= CEILING) as u64;
                }
            }
            (counts, clipped)
        })
        .reduce(empty, |(mut counts, mut clipped), (more, more_clipped)| {
            for (mine, theirs) in counts.iter_mut().zip(&more) {
                for c in 0..3 {
                    mine[c] += theirs[c];
                }
            }
            for c in 0..3 {
                clipped[c] += more_clipped[c];
            }
            (counts, clipped)
        });
    let film_n = film_px.len() as u64;
    // The bin where `percent` of the frame is left behind in channel `c`, counting from
    // the bottom or from the top.
    let at = |c: usize, percent: f32, from_top: bool| {
        let target = (film_n as f64 * percent as f64 / 100.0) as u64;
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
    let lo = std::array::from_fn(|c| at(c, clip_shadows, false));
    // the sure highlights never clip less than the white points asked for
    let sure = std::array::from_fn(|c| at(c, SURE_HIGHLIGHTS.max(clip_highlights), true) + BIN);
    let top = std::array::from_fn(|c| at(c, clip_highlights, true) + BIN);
    let levels = Levels {
        lo,
        hi: widened_highlights(lo, sure, top),
    };
    let share = |n: u64, of: u64| n as f64 / of as f64;
    Ok(Measured {
        base,
        levels,
        layers,
        holder: share(blocks.len() as u64 - film_n, blocks.len() as u64),
        clipped: clipped.map(|n| share(n, film_n)),
    })
}

/// The sRGB curve: linear light, 0..1, to the value written in a file.
pub fn srgb(light: f32) -> f32 {
    if light <= 0.0031308 {
        12.92 * light
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

/// How a positive is written to a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    /// TIFF, 16 bits a channel: every tone the conversion made, to edit further.
    Tiff16,
    /// TIFF, 8 bits a channel: half the size, as many tones as a screen shows.
    Tiff8,
    /// JPEG, at a quality from 1 to 100: small, to share.
    Jpeg(u8),
}

impl FileType {
    pub fn extension(self) -> &'static str {
        match self {
            FileType::Tiff16 | FileType::Tiff8 => "tif",
            FileType::Jpeg(_) => "jpg",
        }
    }
}

/// A 16-bit value on 8 bits, rounded.
fn to_8_bits(v: u16) -> u8 {
    ((v as u32 * 255 + 32767) / 65535) as u8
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
    /// As an uncompressed TIFF of `bits` (8 or 16) a channel, which every editor opens,
    /// written to `out` as it is made: red, green and blue, or a single grey channel for a
    /// black and white picture.
    pub fn write_tiff(&self, out: &mut impl Write, bits: u16) -> std::io::Result<()> {
        debug_assert!(bits == 8 || bits == 16);
        let samples: u32 = if self.grey { 1 } else { 3 };
        let data_len = (self.w * self.h) as u32 * samples * (bits as u32 / 8);
        // what follows the data starts on an even offset, as TIFF asks
        let pad = data_len % 2;
        // bits per sample: one short fits in its entry, three go after the data
        let after_data: u32 = if self.grey { 0 } else { 6 };
        let bits_at = if self.grey {
            bits as u32
        } else {
            8 + data_len + pad
        };
        let mut entries: Vec<(u16, u16, u32, u32)> = vec![
            (256, 4, 1, self.w as u32),                 // width
            (257, 4, 1, self.h as u32),                 // height
            (258, 3, samples, bits_at),                 // bits per sample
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
        let ifd_at = 8 + data_len + pad + after_data;
        out.write_all(b"II")?;
        out.write_all(&42u16.to_le_bytes())?;
        out.write_all(&ifd_at.to_le_bytes())?;
        // the pixels through a small buffer: a whole copy of a full-size picture weighs
        // hundreds of megabytes
        let mut bytes = Vec::with_capacity(1 << 17);
        let step = if self.grey { 3 } else { 1 };
        for chunk in self.px.chunks(3 << 16) {
            bytes.clear();
            for &v in chunk.iter().step_by(step) {
                if bits == 16 {
                    bytes.extend_from_slice(&v.to_le_bytes());
                } else {
                    bytes.push(to_8_bits(v));
                }
            }
            out.write_all(&bytes)?;
        }
        if pad == 1 {
            out.write_all(&[0])?;
        }
        if !self.grey {
            for _ in 0..3 {
                out.write_all(&bits.to_le_bytes())?;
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

    /// As a JPEG at `quality` (1 to 100), 8 bits a channel: grey for a black and white
    /// picture. JPEG holds 65,535 pixels a side at most.
    pub fn write_jpeg(&self, out: &mut impl Write, quality: u8) -> Result<()> {
        let side = |n: usize| {
            u16::try_from(n).map_err(|_| {
                Error::Invalid(format!(
                    "the picture is {} × {} pixels: a JPEG holds 65,535 a side at most, save a TIFF",
                    self.w, self.h
                ))
            })
        };
        let (w, h) = (side(self.w)?, side(self.h)?);
        let step = if self.grey { 3 } else { 1 };
        let px: Vec<u8> = self
            .px
            .iter()
            .step_by(step)
            .map(|&v| to_8_bits(v))
            .collect();
        let colour = if self.grey {
            jpeg_encoder::ColorType::Luma
        } else {
            jpeg_encoder::ColorType::Rgb
        };
        jpeg_encoder::Encoder::new(out, quality.clamp(1, 100))
            .encode(&px, w, h, colour)
            .map_err(|e| Error::Invalid(format!("couldn't make the JPEG: {e}")))
    }

    /// Written whole or not at all: a positive saved there before stays until this one is
    /// complete.
    pub fn save(&self, path: &Path, kind: FileType) -> Result<()> {
        write_whole(path, |file| match kind {
            FileType::Tiff16 => Ok(self.write_tiff(file, 16)?),
            FileType::Tiff8 => Ok(self.write_tiff(file, 8)?),
            FileType::Jpeg(quality) => self.write_jpeg(file, quality),
        })
    }

    /// The part of the picture inside `area` (all of it for `None`), turned `quarters`
    /// quarter turns clockwise: made in one pass, the crop taken in the picture as it was.
    pub fn oriented(&self, area: Option<Area>, quarters: u8) -> Positive {
        let (x0, x1, y0, y1) = area.unwrap_or((0, self.w, 0, self.h));
        let (x1, y1) = (x1.min(self.w), y1.min(self.h));
        let (x0, y0) = (x0.min(x1), y0.min(y1));
        let (w, h) = (x1 - x0, y1 - y0);
        let quarters = quarters % 4;
        let row = |y: usize| &self.px[((y0 + y) * self.w + x0) * 3..((y0 + y) * self.w + x1) * 3];
        let mut px = Vec::with_capacity(w * h * 3);
        let (w, h) = match quarters {
            0 => {
                (0..h).for_each(|y| px.extend_from_slice(row(y)));
                (w, h)
            }
            2 => {
                for y in (0..h).rev() {
                    px.extend(row(y).as_chunks::<3>().0.iter().rev().flatten());
                }
                (w, h)
            }
            // a quarter clockwise: each new row is a column read upwards; anticlockwise,
            // the columns from the right, read downwards
            _ => {
                for x in 0..w {
                    let x = if quarters == 1 { x } else { w - 1 - x };
                    let pick = |y: usize| &self.px[((y0 + y) * self.w + x0 + x) * 3..][..3];
                    if quarters == 1 {
                        (0..h).rev().for_each(|y| px.extend_from_slice(pick(y)));
                    } else {
                        (0..h).for_each(|y| px.extend_from_slice(pick(y)));
                    }
                }
                (h, w)
            }
        };
        Positive {
            w,
            h,
            px,
            grey: self.grey,
        }
    }
}

/// Everything a conversion settles before it touches a pixel: the film, the levels as
/// used (moved by the adjustments) and the report.
struct Prepared {
    film: Film,
    used: Levels,
    report: Report,
}

fn prepare(measured: &Measured, options: &Options) -> Result<Prepared> {
    let mut warnings = Vec::new();
    if options.base.is_none() && options.base_area.is_none() {
        warnings.push(
            "The film's base was not pointed at: the clearest film in the picture was \
             taken for it. Give the area of a gap between frames for a sure result."
                .into(),
        );
    }
    let base = measured.base;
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
    }
    if base.iter().all(|&b| b < DARK_BASE) {
        warnings.push(
            "The scan is dark: the film's base reads less than a sixteenth of what the \
             sensor holds. Shoot the negatives with more exposure: the densest parts of \
             the film would show less noise."
                .into(),
        );
    }
    let film = Film::new(base, measured.layers);
    let encoded = |point: Point| match point {
        Point::Encoded(values) => values,
        Point::OnNegative(rgb) => film.encoded(rgb),
    };
    if let Some(black) = options.black {
        levels.lo = encoded(black);
    }
    if let Some(white) = options.white {
        levels.hi = encoded(white);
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
    Ok(Prepared {
        film,
        used: options.adjust.levels(levels),
        report: Report {
            base,
            wb: film.wb,
            layers: film.layers,
            layers_measured: options.layers.is_none(),
            levels,
            warnings,
        },
    })
}

/// The warmth and the tint that make an area of the negative come out grey, with
/// everything else as asked: what the grey picker sets. Warmth and tint come first among
/// the adjustments, and the others keep a grey grey. Held between -1 and 1. `measured` is
/// what `measure` gives with the same options.
pub fn neutral(
    img: &Linear,
    measured: &Measured,
    options: &Options,
    area: Area,
) -> Result<(f32, f32)> {
    let Prepared { film, used, .. } = prepare(measured, options)?;
    let e = film.encoded(median_of(img, area, "grey")?);
    let u: [f32; 3] = std::array::from_fn(|c| {
        (stretch(e[c], used.lo[c], used.hi[c]) - TARGET.0) / (TARGET.1 - TARGET.0)
    });
    if u.iter().any(|u| !(0.001..0.999).contains(u)) {
        return Err(Error::Invalid(
            "That comes out black or white in the positive: pick a mid-tone that was grey \
             in the scene."
                .into(),
        ));
    }
    // Each channel raised to 2^x, the three made equal: x = (mean - a) / ln 2 with
    // a = ln(-ln u). Warmth and tint give x = -COLOUR_REACH * shift(warmth, tint).
    let a = u.map(|u| (-u.ln()).ln());
    let mean = (a[0] + a[1] + a[2]) / 3.0;
    let x = a.map(|a| (mean - a) / std::f32::consts::LN_2);
    let tint = x[1] / COLOUR_REACH;
    let warmth = (x[2] - x[0]) / (2.0 * COLOUR_REACH);
    Ok((warmth.clamp(-1.0, 1.0), tint.clamp(-1.0, 1.0)))
}

/// The colour of an area of the negative, as the sensor read it, to be its black point
/// (`white` false) or its white point: what the level pickers set, channel by channel.
/// Refused when, with everything else as asked, it would not leave black below white in
/// every channel. `measured` is what `measure` gives with the same options.
pub fn picked_point(
    img: &Linear,
    measured: &Measured,
    options: &Options,
    area: Area,
    white: bool,
) -> Result<[f32; 3]> {
    let colour = median_of(img, area, if white { "white point" } else { "black point" })?;
    let mut others = options.clone();
    if white {
        others.white = None;
    } else {
        others.black = None;
    }
    let Prepared { film, report, .. } = prepare(measured, &others)?;
    let e = film.encoded(colour);
    let names = ["red", "green", "blue"];
    for (c, name) in names.iter().enumerate() {
        if white && e[c] <= report.levels.lo[c] {
            return Err(Error::Invalid(format!(
                "That is no brighter than black in the {name} channel: pick the brightest \
                 part of the positive, which should come out white."
            )));
        }
        if !white && e[c] >= report.levels.hi[c] {
            return Err(Error::Invalid(format!(
                "That is no darker than white in the {name} channel: pick the darkest part \
                 of the positive, which should come out black."
            )));
        }
    }
    Ok(colour)
}

/// The positive of a negative, and what was found on the way.
pub fn convert(img: &Linear, options: &Options) -> Result<(Positive, Report)> {
    convert_measured(img, &measure(img, options)?, options)
}

/// `convert`, with what `measure` gave for the same options, not measured again.
pub fn convert_measured(
    img: &Linear,
    measured: &Measured,
    options: &Options,
) -> Result<(Positive, Report)> {
    let Prepared { film, used, report } = prepare(measured, options)?;
    let adjust = options.adjust.held();
    let applied = adjust.applied();
    // the curves, the decoding and the sRGB curve, read from a table per channel
    let tables = adjust.tables();
    let mut px = vec![0u16; img.px.len() * 3];
    // row by row, on whichever core is free
    let width = img.w.max(1);
    px.par_chunks_mut(width * 3)
        .zip(img.px.par_chunks(width))
        .for_each(|(out, row)| {
            for (o, p) in out.as_chunks_mut::<3>().0.iter_mut().zip(row) {
                let e = film.encoded(*p);
                let w = std::array::from_fn(|c| stretch(e[c], used.lo[c], used.hi[c]));
                for (c, (o, v)) in o.iter_mut().zip(applied(w)).enumerate() {
                    *o = tables[c][(v.clamp(0.0, 1.0) * 65535.0).round() as usize];
                }
            }
        });
    let positive = Positive {
        w: img.w,
        h: img.h,
        px,
        grey: adjust.black_and_white,
    };
    Ok((positive, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: [f32; 3] = [0.60, 0.30, 0.15];
    /// The layers taken as they are, for tests of something else than their contrast.
    const EVEN: Option<[f32; 3]> = Some([1.0; 3]);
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

    fn auto_levels(
        img: &Linear,
        base: [f32; 3],
        frame: Area,
        clip_shadows: f32,
        clip_highlights: f32,
        shrink: usize,
        layers: Option<[f32; 3]>,
    ) -> Result<Levels> {
        let asked = Options {
            base: Some(base),
            frame: Some(frame),
            clip_shadows,
            clip_highlights,
            shrink,
            layers,
            ..Options::default()
        };
        Ok(measure(img, &asked)?.levels)
    }

    fn neutral(img: &Linear, options: &Options, area: Area) -> Result<(f32, f32)> {
        super::neutral(img, &measure(img, options)?, options, area)
    }

    fn picked_point(img: &Linear, options: &Options, area: Area, white: bool) -> Result<[f32; 3]> {
        super::picked_point(img, &measure(img, options)?, options, area, white)
    }

    impl Adjust {
        fn apply(&self, w: [f32; 3]) -> [f32; 3] {
            self.applied()(w)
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
    fn an_area_with_nothing_in_it_is_refused() {
        let img = wedge();
        assert!(measure_base(&img, (5, 5, 0, 40)).is_err());
        assert!(measure_base(&img, (0, 10, 7, 7)).is_err());
    }

    #[test]
    fn a_picture_shrunk_is_the_mean_of_each_block() {
        // 5 x 4, each pixel worth x + 10 y: by 2, the last column is left out
        let px = (0..4)
            .flat_map(|y| (0..5).map(move |x| [(x + 10 * y) as f32; 3]))
            .collect();
        let small = Linear { w: 5, h: 4, px }.shrunk(2);
        assert_eq!((small.w, small.h), (2, 2));
        let means: Vec<f32> = small.px.iter().map(|p| p[0]).collect();
        assert_eq!(means, [5.5, 7.5, 25.5, 27.5]);
    }

    #[test]
    fn the_middle_leaves_a_tenth_out_on_every_side() {
        let middle = |w, h| Linear { w, h, px: vec![] }.middle();
        assert_eq!(middle(100, 50), (10, 90, 5, 45));
        assert_eq!(middle(5, 5), (0, 5, 0, 5)); // too small to leave anything out
        assert_eq!(middle(0, 0), (0, 1, 0, 1)); // never empty
    }

    #[test]
    fn a_channel_with_no_span_does_not_keep_the_others_from_widening() {
        // blue's sure highlight is its black: nothing to widen there; red needs half its
        // span more to reach its top, so green gets half its span more too
        let white = widened_highlights([0.1, 0.1, 0.5], [0.5, 0.6, 0.5], [0.7, 0.7, 0.6]);
        for (got, want) in white.iter().zip([0.7, 0.85, 0.5]) {
            assert!((got - want).abs() < 1e-6, "{white:?}");
        }
    }

    #[test]
    fn film_holder_is_what_lets_through_ten_times_less_than_any_film() {
        // balanced on the base, 1 / 500 of the light in every channel is film (the
        // positive at 5.2); 1 / 1100 is past 10, the film holder's
        let film = Film::new(BASE, [1.0; 3]);
        assert!(!film.holds_back([0.004, 0.002, 0.001]));
        assert!(film.holds_back([0.0018, 0.0009, 0.00045]));
        // to the limit: in green, which the white balance keeps as it is, the holder starts
        // where 1.04 % of (1 / v - 1 / 2) reaches 10, 2 being the most any channel is
        // multiplied by: at 1 / v = 962.04
        let green = |inverse: f32| [0.1, 1.0 / inverse, 0.1];
        assert!(!film.holds_back(green(961.8)));
        assert!(film.holds_back(green(962.3)));
    }

    #[test]
    fn warmth_trades_red_for_blue_and_tint_green_for_both() {
        assert_eq!(shift(0.4, 0.2), [0.5, -0.2, -0.3]);
    }

    #[test]
    fn contrast_turns_about_mid_grey() {
        // where it lands once stretched, decoded: 18 % of white
        let at = TARGET.0 + pivot() * (TARGET.1 - TARGET.0);
        assert!((decode(at) - 0.18).abs() < 1e-5, "{}", decode(at));
    }

    #[test]
    fn the_s_curve_bends_each_side_of_the_pivot_its_own_way() {
        // slope 2 at a pivot of 0.4: below it, 0.4 (u / 0.4)²; above, 1 - 0.6 ((1 - u) / 0.6)²
        for (u, want) in [
            (0.0, 0.0),
            (0.2, 0.1),
            (0.4, 0.4),
            (0.7, 0.85),
            (1.0, 1.0),
            (1.2, 1.2),
        ] {
            let got = s_curve(u, 0.4, 2.0);
            assert!((got - want).abs() < 1e-6, "{u}: {got}");
        }
    }

    #[test]
    fn a_curve_between_its_points_is_the_hermite_cubic_of_their_slopes() {
        // through (0, 0), (0.5, 0.6), (1, 1): slopes 1.2, 1 (the mean of the two sides')
        // and 0.8; half way between two points, half of each value and an eighth of the
        // difference of the two slopes over the step
        let curve = Curve::new(&held_curve(&[[0.0, 0.0], [0.5, 0.6], [1.0, 1.0]]));
        for (v, want) in [(0.25, 0.3125), (0.75, 0.8125)] {
            assert!((curve.at(v) - want).abs() < 1e-6, "{v}: {}", curve.at(v));
        }
    }

    #[test]
    fn black_white_and_their_colours_move_each_channel_s_points() {
        // on levels 0 to 1: black and white at 0.4 move both points in by a tenth; warmth
        // at 1 in the shadows lowers red's black and raises blue's by 0.05, in the
        // highlights lowers red's white and raises blue's by as much
        let adjust = Adjust {
            black: 0.4,
            white: 0.4,
            shadow_warmth: 1.0,
            highlight_warmth: 1.0,
            ..Adjust::default()
        };
        let moved = adjust.levels(Levels {
            lo: [0.0; 3],
            hi: [1.0; 3],
        });
        for c in 0..3 {
            assert!(
                (moved.lo[c] - [0.05, 0.1, 0.15][c]).abs() < 1e-6,
                "{moved:?}"
            );
            assert!(
                (moved.hi[c] - [0.85, 0.9, 0.95][c]).abs() < 1e-6,
                "{moved:?}"
            );
        }
    }

    #[test]
    fn contrast_at_a_half_makes_the_slope_at_mid_grey_the_square_root_of_two() {
        let adjust = Adjust {
            contrast: 0.5,
            ..Adjust::default()
        };
        let span = TARGET.1 - TARGET.0;
        let at = |u: f32| (adjust.apply([TARGET.0 + u * span; 3])[1] - TARGET.0) / span;
        let e = 1e-3;
        let slope = (at(pivot() + e) - at(pivot() - e)) / (2.0 * e);
        assert!((slope - 2f32.sqrt()).abs() < 0.01, "{slope}");
    }

    #[test]
    fn the_clearest_film_is_taken_for_the_base_when_none_is_given() {
        let base = guess_base(&wedge()).unwrap();
        assert_eq!(base, BASE);
    }

    #[test]
    fn a_few_specks_of_bare_light_are_not_taken_for_the_base() {
        // four pixels of 8800 (under a thousandth) let the lamp through: a sprocket hole
        let mut img = wedge();
        for p in &mut img.px[..4] {
            *p = [0.9; 3];
        }
        assert_eq!(guess_base(&img).unwrap(), BASE);
        // and a base that lets no light through in a channel is none
        let mut dark = wedge();
        dark.px.iter_mut().for_each(|p| p[1] = 0.0);
        assert!(guess_base(&dark).is_err());
    }

    #[test]
    fn two_pixels_of_film_are_enough_to_measure_the_layers() {
        let layers = layers_of(&[film(0.2), film(1.0)], BASE);
        let want = [0.55 / 0.65, 1.0, 0.75 / 0.65];
        for c in 0..3 {
            assert!((layers[c] - want[c]).abs() < 1e-4, "{layers:?}");
        }
        assert_eq!(layers_of(&[film(0.2)], BASE), [1.0; 3]);
    }

    #[test]
    fn the_base_gives_a_white_balance_that_keeps_green() {
        assert_eq!(white_balance(BASE), [0.5, 1.0, 2.0]);
    }

    #[test]
    fn the_positive_is_the_reciprocal_of_the_light_and_never_infinite() {
        // a grey base read as REF_BASE: t = v / REF_BASE, n = v, n_sat = 1
        let film = Film::new([REF_BASE; 3], [1.0; 3]);
        // 1.04 * 0.01 * (1 / (REF_BASE * 0.1) - 1)
        let lin = film.positive(0.1 * REF_BASE, 1);
        assert!(
            (lin - 0.0104 * (1.0 / (REF_BASE * 0.1) - 1.0)).abs() < 1e-6,
            "{lin}"
        );
        assert!(lin > 0.8, "not held at 1 nor anywhere near it: {lin}");
        assert_eq!(film.positive(1.0, 1), 0.0); // a clipped photosite is black
        assert_eq!(film.positive(5.0, 1), 0.0); // brighter still: never negative
        for v in [0.0, -0.01] {
            let lin = film.positive(v, 1); // noise under the black level
            assert!(lin.is_finite() && lin > 100.0);
        }
        // a layer of twice green's contrast is as bright at a hundredth of the light as
        // green at a tenth
        let layered = Film::new([REF_BASE; 3], [2.0, 1.0, 1.0]);
        let (red, green) = (
            layered.positive(0.01 * REF_BASE, 0),
            film.positive(0.1 * REF_BASE, 1),
        );
        assert!((red - green).abs() < 1e-4, "{red} {green}");
    }

    #[test]
    fn the_encoding_is_a_square_root_with_a_straight_toe() {
        assert_eq!(encode(0.0), 0.0);
        assert!((encode(0.01) - 0.038521).abs() < 1e-6);
        assert!((encode(0.25) - 0.4625).abs() < 1e-6);
        assert!((encode(1.0) - 1.0).abs() < 1e-6);
        assert!(encode(7.0) > 2.7); // not held at the brightest
        assert!((encode(0.01947) - (1.075 * 0.01947f32.sqrt() - 0.075)).abs() < 1e-4); // the two parts meet
        assert!((decode(0.5) - 0.5f32.powf(1.8)).abs() < 1e-6);
        assert_eq!(decode(1.5), 1.0);
        assert_eq!(decode(-0.2), 0.0);
    }

    #[test]
    fn layers_are_measured_on_the_frame_and_held_when_given() {
        // GAMMA over green's: 0.846 and 1.154
        let (_, report) = convert(&wedge(), &options()).unwrap();
        assert!(report.layers_measured);
        assert!(
            (report.layers[0] - 0.55 / 0.65).abs() < 0.01,
            "{:?}",
            report.layers
        );
        assert_eq!(report.layers[1], 1.0);
        assert!(
            (report.layers[2] - 0.75 / 0.65).abs() < 0.01,
            "{:?}",
            report.layers
        );
        // a grey film measures as even
        let (_, grey) = convert(&grey_wedge(), &options()).unwrap();
        for l in grey.layers {
            assert!((l - 1.0).abs() < 1e-3, "{:?}", grey.layers);
        }
        // given by hand, they are used as they are, out of range held
        let given = Options {
            layers: Some([0.9, 1.0, 7.0]),
            ..options()
        };
        let (_, report) = convert(&wedge(), &given).unwrap();
        assert!(!report.layers_measured);
        assert_eq!(report.layers, [0.9, 1.0, LAYER_RANGE.1]);
    }

    #[test]
    fn layers_are_solved_from_greys_picked_on_the_negative() {
        let img = wedge();
        let greys = [(55, 65, 0, 40), (155, 165, 0, 40)];
        let layers = layers_from_greys(&img, BASE, &greys).unwrap();
        assert!((layers[0] - 0.55 / 0.65).abs() < 1e-3, "{layers:?}");
        assert!((layers[2] - 0.75 / 0.65).abs() < 1e-3, "{layers:?}");
        // one grey is enough: the base is the other
        let one = layers_from_greys(&img, BASE, &greys[..1]).unwrap();
        assert!((one[2] - layers[2]).abs() < 1e-3, "{one:?}");
        assert!(
            layers_from_greys(&img, BASE, &[GAP]).is_err(),
            "bare film is no grey"
        );
        assert!(
            layers_from_greys(&img, BASE, &[greys[0], GAP]).is_err(),
            "nor is it among real greys"
        );
        assert!(layers_from_greys(&img, BASE, &[]).is_err());
    }

    #[test]
    fn greys_that_disagree_give_the_line_through_the_base_that_fits_them_best() {
        // two areas, densities (red, green) of (0.1, 0.2) and (0.5, 0.4): the line through
        // the base fits red at Σ r·g / Σ g² = 0.22 / 0.2 = 1.1 of green; blue follows green
        let area = |d: [f32; 3]| std::array::from_fn::<f32, 3, _>(|c| BASE[c] * 10f32.powf(-d[c]));
        let (a, b) = (area([0.1, 0.2, 0.2]), area([0.5, 0.4, 0.4]));
        let px = (0..10)
            .flat_map(|_| (0..20).map(move |x| if x < 10 { a } else { b }))
            .collect();
        let img = Linear { w: 20, h: 10, px };
        let layers = layers_from_greys(&img, BASE, &[(0, 10, 0, 10), (10, 20, 0, 10)]).unwrap();
        assert!(
            (layers[0] - 1.1).abs() < 1e-4 && (layers[2] - 1.0).abs() < 1e-4,
            "{layers:?}"
        );
    }

    #[test]
    fn the_grey_picker_makes_what_it_picks_come_out_grey() {
        // a film read with even layers comes out tinted in its mid-tones
        let tinted = Options {
            layers: EVEN,
            ..options()
        };
        let step = (105, 115, 0, 40);
        let grey_after_picking = |tinted: &Options| {
            let (warmth, tint) = neutral(&wedge(), tinted, step).unwrap();
            let picked = Options {
                adjust: Adjust {
                    warmth,
                    tint,
                    ..Adjust::default()
                },
                ..tinted.clone()
            };
            let (positive, _) = convert(&wedge(), &picked).unwrap();
            let [r, g, b] = at(&positive, 110);
            let spread = r.max(g).max(b) - r.min(g).min(b);
            assert!(spread < 150, "the step picked is not grey: {r} {g} {b}");
            (warmth, tint)
        };
        let (warmth, tint) = grey_after_picking(&tinted);
        assert!(warmth.abs() > 0.01 || tint.abs() > 0.01, "{warmth} {tint}");
        // read with blue's layer as green's, only blue is off: green against the other two
        // calls for some tint
        let blue_off = Options {
            layers: Some([0.55 / 0.65, 1.0, 1.0]),
            ..options()
        };
        let (_, tint) = grey_after_picking(&blue_off);
        assert!(tint.abs() > 0.05, "{tint}");
        // a cast past what warmth reaches is taken as far as it goes
        let far_off = Options {
            layers: Some([LAYER_RANGE.1, 1.0, LAYER_RANGE.0]),
            ..options()
        };
        let (warmth, _) = neutral(&wedge(), &far_off, step).unwrap();
        assert_eq!(warmth, -1.0);
        // black or white is no mid-tone
        assert!(neutral(&wedge(), &tinted, (215, 220, 0, 40)).is_err());
    }

    #[test]
    fn levels_are_the_ends_of_each_channel_of_the_frame() {
        let img = wedge();
        let levels = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 1, EVEN).unwrap();
        let even = Film::new(BASE, [1.0; 3]);
        for c in 0..3 {
            let at = |log_h| even.encoded(film(log_h))[c];
            assert!((levels.lo[c] - at(0.2)).abs() < 2e-3, "{levels:?}");
            assert!((levels.hi[c] - at(2.2)).abs() < 2e-3, "{levels:?}");
        }
        assert!(auto_levels(&img, BASE, STEPS, 50.0, 0.0, 1, EVEN).is_err());
        assert!(auto_levels(&img, BASE, STEPS, 0.0, 50.0, 1, EVEN).is_err());
    }

    #[test]
    fn dust_smaller_than_the_clipping_does_not_move_the_levels() {
        let mut img = wedge();
        let clean = auto_levels(&img, BASE, STEPS, 0.5, 0.5, 1, EVEN).unwrap();
        for x in 100..104 {
            img.px[20 * img.w + x] = [0.9, 0.9, 0.9]; // clear specks
            img.px[21 * img.w + x] = [0.004, 0.004, 0.004]; // and dense ones
        }
        assert_eq!(
            auto_levels(&img, BASE, STEPS, 0.5, 0.5, 1, EVEN).unwrap(),
            clean
        );
    }

    #[test]
    fn levels_are_found_in_a_frame_too_small_to_shrink() {
        let img = wedge();
        let tiny = (100, 103, 10, 12); // 3 x 2 pixels, to shrink 4 times
        let levels = auto_levels(&img, BASE, tiny, 0.1, 0.001, 4, None).unwrap();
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
        let fine = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 1, EVEN).unwrap();
        let shrunk = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 2, EVEN).unwrap();
        assert!(shrunk.hi[1] < fine.hi[1] && shrunk.lo[1] > fine.lo[1]);
    }

    #[test]
    fn a_negative_shot_askew_is_straightened_by_its_angle() {
        // bare base above a line through the middle, film below: the line goes down 3
        // degrees to the right, as a level one turned 3 degrees clockwise would
        let (w, h) = (400, 200);
        let slope = 3f32.to_radians().tan();
        let px = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                if y < 100.0 + slope * (x - 200.0) {
                    film(0.0)
                } else {
                    film(1.0)
                }
            })
            .collect();
        let askew = Linear { w, h, px };
        // the row where the film starts in a column, past what was outside the negative
        let edge = |img: &Linear, x: usize| {
            (0..img.h)
                .find(|&y| {
                    let green = img.px[y * img.w + x][1];
                    green > 0.0 && green < 0.2
                })
                .unwrap()
        };
        assert_eq!(edge(&askew, 60), 93);
        assert_eq!(edge(&askew, 340), 107);
        let level = askew.straightened(-3.0);
        for x in (60..=340).step_by(40) {
            assert!(
                edge(&level, x).abs_diff(100) <= 1,
                "{x}: {}",
                edge(&level, x)
            );
        }
        // turned the other way, it is twice as askew
        let worse = askew.straightened(3.0);
        assert!(edge(&worse, 340) - edge(&worse, 60) > 25);
    }

    #[test]
    fn not_straightened_the_picture_is_the_same() {
        assert_eq!(wedge().straightened(0.0), wedge());
    }

    #[test]
    fn an_angle_is_kept_to_a_tenth_and_held_within_45_degrees() {
        assert_eq!(angle(1.26), 1.3);
        assert_eq!(angle(-0.04), 0.0);
        assert_eq!(angle(-50.0), -45.0);
        assert_eq!(angle(f32::NAN), 0.0);
    }

    #[test]
    fn the_corners_a_straightened_negative_brings_in_stay_out_of_the_levels() {
        // rings of film around the middle, the same whichever way it is turned: the
        // least exposed in the middle, the most from 80 pixels out to the corners
        let (w, h) = (200, 200);
        let px = (0..w * h)
            .map(|i| {
                let (dx, dy) = ((i % w) as f32 - 99.5, (i / w) as f32 - 99.5);
                film(0.2 + 1.4 * (dx.hypot(dy) / 80.0).min(1.0))
            })
            .collect();
        let img = Linear { w, h, px };
        let turned = img.straightened(10.0);
        // the corners now lie outside the negative: no light through them
        assert_eq!(turned.px[0], [0.0; 3]);
        assert_eq!(turned.px[w * h - 1], [0.0; 3]);
        let whole = (0, w, 0, h);
        let before = auto_levels(&img, BASE, whole, 0.0, 0.0, 1, EVEN).unwrap();
        let after = auto_levels(&turned, BASE, whole, 0.0, 0.0, 1, EVEN).unwrap();
        for c in 0..3 {
            assert!(
                (after.lo[c] - before.lo[c]).abs() < 0.01,
                "{after:?} {before:?}"
            );
            assert!(
                (after.hi[c] - before.hi[c]).abs() < 0.01,
                "{after:?} {before:?}"
            );
        }
    }

    #[test]
    fn a_shrunk_copy_gets_the_levels_of_the_whole_picture() {
        let mut img = wedge();
        for (i, p) in img.px.iter_mut().enumerate() {
            let grain = 0.7 + 0.6 * ((i * 7919) % 13) as f32 / 12.0;
            *p = p.map(|v| v * grain);
        }
        // a frame that does not start on a multiple of 3, measured on the whole picture
        // shrunk 3 times, and on a copy 3 times smaller with the frame rounded inward: the
        // same levels, from the same layers
        let whole = auto_levels(&img, BASE, (13, 207, 4, 38), 0.5, 0.5, 3, None).unwrap();
        let copy = auto_levels(&img.shrunk(3), BASE, (5, 69, 2, 12), 0.5, 0.5, 1, None).unwrap();
        assert_eq!(whole, copy);
        // the same with a frame just wide enough for its blocks (from 6 to 15 of 5 to 17)
        let whole = auto_levels(&img, BASE, (5, 17, 2, 12), 0.5, 0.5, 3, None).unwrap();
        let copy = auto_levels(&img.shrunk(3), BASE, (2, 5, 1, 4), 0.5, 0.5, 1, None).unwrap();
        assert_eq!(whole, copy);
        // a frame with no whole block of the picture in it is measured from its corner, and
        // one narrower than the shrinking is shrunk as much as it can be
        assert!(auto_levels(&img, BASE, (5, 12, 1, 5), 0.5, 0.5, 4, None).is_ok());
        assert!(auto_levels(&img, BASE, (5, 9, 0, 40), 0.5, 0.5, 50, None).is_ok());
        assert_eq!(levels_shrink(7752, 5184), 4);
        assert_eq!(levels_shrink(6000, 4000), 3);
        assert_eq!(levels_shrink(1200, 800), 1);
    }

    #[test]
    fn a_point_given_by_hand_is_never_moved() {
        let flat = Options {
            black: Some(Point::Encoded([0.5; 3])),
            white: None,
            base: Some(BASE),
            frame: Some((0, 8, 0, 8)),
            ..Options::default()
        };
        let img = Linear {
            w: 8,
            h: 8,
            px: vec![[0.167, 0.0835, 0.04175]; 64], // encodes to 0.51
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
        let film_only = auto_levels(&wedge(), BASE, (10, 200, 0, 40), 0.0, 0.0, 1, EVEN).unwrap();
        let mut img = wedge();
        for y in 0..40 {
            for x in 200..220 {
                img.px[y * img.w + x] = [1e-5; 3]; // the holder
            }
        }
        let with_holder = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 1, EVEN).unwrap();
        assert_eq!(with_holder, film_only);
        let (_, report) = convert(&img, &options()).unwrap();
        assert!(report.warnings.iter().any(|w| w.contains("the holder")));
        let nothing = Linear {
            w: 4,
            h: 4,
            px: vec![[0.0; 3]; 16],
        };
        assert!(auto_levels(&nothing, BASE, (0, 4, 0, 4), 0.1, 0.1, 1, None).is_err());
    }

    #[test]
    fn stretching_puts_the_ends_on_the_targets() {
        assert!((stretch(0.2, 0.2, 0.7) - 0.02).abs() < 1e-6);
        assert!((stretch(0.7, 0.2, 0.7) - 0.98).abs() < 1e-6);
        // past them, beyond: what is held at black or white is held at the very end
        assert!(stretch(5.0, 0.2, 0.7) > 1.0);
        assert!(stretch(-5.0, 0.2, 0.7) < 0.0);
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
            .map(|i| film(1.0 + 0.0002 * (i % 20) as f32))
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
        let e = Film::new(BASE, [1.0; 3]).encoded(film(1.002));
        for c in 0..3 {
            let span = report.levels.hi[c] - report.levels.lo[c];
            assert!((span - MIN_SPAN).abs() < 1e-5);
            // widened around the frame's middle
            let middle = (report.levels.hi[c] + report.levels.lo[c]) / 2.0;
            assert!((middle - e[c]).abs() < 0.002, "{middle} {}", e[c]);
        }
        // a white point given stays where it is put: the black is widened from it
        let white = report.levels.hi;
        let given = Options {
            white: Some(Point::Encoded(white)),
            ..flat.clone()
        };
        let (_, report) = convert(&img, &given).unwrap();
        for c in 0..3 {
            assert_eq!(report.levels.hi[c], white[c]);
            assert!((report.levels.lo[c] - (white[c] - MIN_SPAN)).abs() < 1e-6);
        }
        // and one given below the black point measured is refused
        let below = Options {
            white: Some(Point::Encoded([0.0; 3])),
            ..flat.clone()
        };
        assert!(convert(&img, &below).is_err());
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
    fn clipping_and_holder_are_told_past_their_share_of_the_frame() {
        let told = |img: &Linear, what: &str| {
            let (_, report) = convert(img, &options()).unwrap();
            report.warnings.iter().any(|w| w.contains(what))
        };
        // one photosite of the frame clipped in red, and one pixel of holder: too few
        let mut img = wedge();
        img.px[20 * img.w + 100][0] = 1.0;
        img.px[20 * img.w + 101] = [1e-5; 3];
        assert!(!told(&img, "red channel is clipped"));
        assert!(!told(&img, "the holder"));
        // a tenth of the frame clipped in red, the base not
        for p in img.px.iter_mut().skip(10).step_by(10) {
            p[0] = 1.0;
        }
        assert!(told(&img, "red channel is clipped"));
    }

    #[test]
    fn with_nothing_clipped_the_white_point_reaches_the_brightest_part_of_the_frame() {
        // past the wedge's densest step, a speck denser still, under 1 % of the frame: the
        // sure highlights are the step's, and the white points are widened from them alike
        // until one channel's reaches the speck, to the top of its bin
        let mut img = wedge();
        for y in 0..10 {
            for x in 215..220 {
                img.px[y * img.w + x] = film(2.5);
            }
        }
        let levels = auto_levels(&img, BASE, STEPS, 0.0, 0.0, 1, EVEN).unwrap();
        let speck = Film::new(BASE, [1.0; 3]).encoded(film(2.5));
        let reaches = |c: usize| levels.hi[c] >= speck[c] && levels.hi[c] <= speck[c] + BIN;
        assert!((0..3).any(reaches), "{levels:?} {speck:?}");
    }

    #[test]
    fn a_scan_shot_far_too_dark_is_told() {
        let (_, usual) = convert(&wedge(), &options()).unwrap();
        assert!(!usual.warnings.iter().any(|w| w.contains("scan is dark")));
        let dark = Linear {
            px: wedge().px.iter().map(|p| p.map(|v| v * 0.1)).collect(),
            ..wedge()
        };
        let (_, report) = convert(&dark, &options()).unwrap();
        assert!(
            report.warnings.iter().any(|w| w.contains("scan is dark")),
            "{:?}",
            report.warnings
        );
    }

    #[test]
    fn black_and_white_points_given_by_hand_replace_the_measured_ones() {
        let by_hand = Options {
            black: Some(Point::Encoded([0.2, 0.2, 0.2])),
            white: Some(Point::Encoded([0.6, 0.7, 0.8])),
            ..options()
        };
        let (_, report) = convert(&wedge(), &by_hand).unwrap();
        assert_eq!(report.levels.lo, [0.2, 0.2, 0.2]);
        assert_eq!(report.levels.hi, [0.6, 0.7, 0.8]);
        let upside_down = Options {
            white: Some(Point::Encoded([0.1, 0.7, 0.8])),
            ..by_hand
        };
        assert!(convert(&wedge(), &upside_down).is_err());
    }

    #[test]
    fn the_white_points_widen_alike_from_the_sure_highlights() {
        let lo = [0.2; 3];
        // red needs a quarter more of its span to reach its top: all three get it, so the
        // sure highlights land together, and no channel's top is cut
        let hi = widened_highlights(lo, [0.6, 0.7, 0.8], [0.7, 0.7, 0.9]);
        for (c, want) in [0.7, 0.825, 0.95].into_iter().enumerate() {
            assert!((hi[c] - want).abs() < 1e-6, "{hi:?}");
        }
        // tops no higher than the sure highlights: those are the white points
        assert_eq!(widened_highlights(lo, [0.6; 3], [0.5; 3]), [0.6; 3]);
        // never past the last value counted, whichever channel gets there first
        let hi = widened_highlights([0.0; 3], [15.0, 1.0, 1.0], [15.0, 3.0, 1.0]);
        assert_eq!(hi[0], E_MAX);
        assert!((hi[1] - 16.0 / 15.0).abs() < 1e-5, "{hi:?}");
        // a channel with no span is left where its sure highlight is
        assert_eq!(widened_highlights([0.5; 3], [0.5; 3], [0.9; 3]), [0.5; 3]);
    }

    #[test]
    fn a_highlight_bright_in_one_channel_alone_casts_no_colour() {
        let mut img = grey_wedge();
        // a few specks denser in blue alone than anything else on the film: the brightest
        // blue of the positive, a hundredth of a percent of the frame
        for x in 100..103 {
            for y in [20, 21] {
                let [r, g, _] = exposed(2.2, [0.6; 3]);
                img.px[y * img.w + x] = [r, g, exposed(2.8, [0.6; 3])[2]];
            }
        }
        let (positive, report) = convert(&img, &options()).unwrap();
        let hi = report.levels.hi;
        assert!(
            (hi[0] - hi[2]).abs() < 0.01 && (hi[1] - hi[2]).abs() < 0.01,
            "{hi:?}"
        );
        // blue's speck reached its white point, the others widened the same way with it
        let densest = Film::new(BASE, [1.0; 3]).encoded(exposed(2.2, [0.6; 3]));
        assert!(
            hi.iter().zip(densest).all(|(h, d)| h > &(d + 0.01)),
            "{hi:?}"
        );
        for step in 1..22 {
            let [r, g, b] = at(&positive, step * 10 + 5);
            let spread = r.max(g).max(b) - r.min(g).min(b);
            assert!(spread < 600, "step {step} is not neutral: {r} {g} {b}");
        }
    }

    #[test]
    fn a_point_picked_on_the_negative_is_black_or_white_in_each_channel() {
        let img = wedge();
        // the third step as black, the next to last as white
        let black = picked_point(&img, &options(), (30, 40, 0, 40), false).unwrap();
        let picked = Options {
            black: Some(Point::OnNegative(black)),
            ..options()
        };
        let white = picked_point(&img, &picked, (200, 210, 0, 40), true).unwrap();
        let picked = Options {
            white: Some(Point::OnNegative(white)),
            ..picked
        };
        let (positive, _) = convert(&img, &picked).unwrap();
        let (black_out, white_out) = (at(&positive, 35), at(&positive, 205));
        for c in 0..3 {
            assert!(
                (black_out[c] as f32 - written(TARGET.0)).abs() < 300.0,
                "{black_out:?}"
            );
            assert!(
                (white_out[c] as f32 - written(TARGET.1)).abs() < 300.0,
                "{white_out:?}"
            );
        }
        // what lies beyond them is clipped
        assert_eq!(at(&positive, 15), [at(&positive, 15)[0]; 3]);
        assert!(at(&positive, 15).iter().all(|&v| v < black_out[1]));
        // white picked on the bare base, below black, or black on the densest film, above
        // the white point picked: refused
        assert!(picked_point(&img, &options(), GAP, true).is_err());
        assert!(picked_point(&img, &picked, (210, 220, 0, 40), false).is_err());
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
    fn exposure_lights_the_whole_picture_and_contrast_turns_on_mid_grey() {
        let plain = |w: f32| [w; 3];
        // one stop more is twice the light everywhere, black included
        let brighter = Adjust {
            exposure: 0.5,
            ..Adjust::default()
        };
        for w in [TARGET.0, 0.3, 0.6] {
            let [v, _, _] = brighter.apply(plain(w));
            assert!((decode(v) / decode(w) - 2.0).abs() < 1e-3, "{w} became {v}");
        }
        // contrast keeps mid-grey, black and white, and pushes the rest away from it
        let mid = TARGET.0 + pivot() * (TARGET.1 - TARGET.0);
        let harder = Adjust {
            contrast: 0.5,
            ..Adjust::default()
        };
        let softer = Adjust {
            contrast: -0.5,
            ..Adjust::default()
        };
        for end in [TARGET.0, mid, TARGET.1] {
            assert!((harder.apply(plain(end))[0] - end).abs() < 1e-5, "{end}");
        }
        assert!(harder.apply(plain(mid - 0.1))[0] < mid - 0.1);
        assert!(harder.apply(plain(mid + 0.1))[0] > mid + 0.1);
        assert!(softer.apply(plain(mid - 0.1))[0] > mid - 0.1);
        assert!(softer.apply(plain(mid + 0.1))[0] < mid + 0.1);
    }

    #[test]
    fn the_shadows_and_the_highlights_take_their_own_colour() {
        let levels = Levels {
            lo: [0.2; 3],
            hi: [0.6; 3],
        };
        let moved = |adjust: Adjust| adjust.levels(levels);
        // warmer shadows: red's black point lower, blue's higher, green's where it was
        let warm_shadows = moved(Adjust {
            shadow_warmth: 1.0,
            ..Adjust::default()
        });
        assert!(warm_shadows.lo[0] < 0.2 && warm_shadows.lo[1] == 0.2 && warm_shadows.lo[2] > 0.2);
        assert_eq!(warm_shadows.hi, levels.hi);
        // greener highlights: green's white point lower, the others' higher
        let green_highlights = moved(Adjust {
            highlight_tint: -1.0,
            ..Adjust::default()
        });
        assert!(green_highlights.hi[1] < 0.6 && green_highlights.hi[0] > 0.6);
        assert_eq!(green_highlights.lo, levels.lo);
        // in the picture: the darkest step of a grey film turns warm, its brightest stays grey
        let (positive, _) = convert(
            &grey_wedge(),
            &Options {
                adjust: Adjust {
                    shadow_warmth: 1.0,
                    ..Adjust::default()
                },
                ..options()
            },
        )
        .unwrap();
        let [r, _, b] = at(&positive, 15);
        assert!(r > b + 500, "{r} {b}");
        let [r, _, b] = at(&positive, 215);
        assert!(r.abs_diff(b) < 300, "{r} {b}");
    }

    #[test]
    fn curves_bend_the_picture_last_channel_by_channel() {
        let with = |curves: Curves| {
            let options = Options {
                adjust: Adjust {
                    curves,
                    ..Adjust::default()
                },
                ..options()
            };
            convert(&grey_wedge(), &options).unwrap().0
        };
        let plain = convert(&grey_wedge(), &options()).unwrap().0;
        // a straight line changes nothing
        let straight = with(Curves {
            master: vec![[0.0, 0.0], [1.0, 1.0]],
            red: vec![[0.5, 0.5]],
            ..Curves::default()
        });
        assert_eq!(straight, plain);
        // a raised middle brightens the mid-tones and keeps the ends
        let lifted = with(Curves {
            master: vec![[0.0, 0.0], [0.5, 0.65], [1.0, 1.0]],
            ..Curves::default()
        });
        assert!(at(&lifted, 105)[1] > at(&plain, 105)[1] + 1000);
        assert_eq!(at(&lifted, 1)[1], 0);
        // a curve on red moves red alone
        let redder = with(Curves {
            red: vec![[0.0, 0.0], [0.5, 0.65], [1.0, 1.0]],
            ..Curves::default()
        });
        let ([r, g, b], [r0, g0, b0]) = (at(&redder, 105), at(&plain, 105));
        assert!(r > r0 + 1000 && g == g0 && b == b0);
        // ends moved inward clip: the darkest steps go black, the brightest white
        let clipped = with(Curves {
            master: vec![[0.3, 0.0], [0.7, 1.0]],
            ..Curves::default()
        });
        assert_eq!(at(&clipped, 25)[1], 0);
        assert_eq!(at(&clipped, 215)[1], u16::MAX);
        // and nothing in black and white, where there is no channel left of its own
        let grey = |curves: Curves| {
            let options = Options {
                adjust: Adjust {
                    black_and_white: true,
                    curves,
                    ..Adjust::default()
                },
                ..options()
            };
            convert(&grey_wedge(), &options).unwrap().0
        };
        let red_in_grey = grey(Curves {
            red: vec![[0.0, 0.0], [0.5, 0.65], [1.0, 1.0]],
            ..Curves::default()
        });
        assert_eq!(red_in_grey, grey(Curves::default()));
    }

    #[test]
    fn a_curve_is_held_whatever_points_it_is_given() {
        assert!(held_curve(&[]).is_empty());
        assert!(
            held_curve(&[[0.5, 0.6]]).is_empty(),
            "one point is no curve"
        );
        assert!(held_curve(&[[0.0, 0.0], [1.0, 1.0]]).is_empty());
        // in order, in range, one point for each x; the ends are where they are given
        assert_eq!(
            held_curve(&[[0.7, 2.0], [f32::NAN, 0.1], [0.3, -1.0], [0.3, 0.4]]),
            vec![[0.3, 0.0], [0.7, 1.0]]
        );
        let many: Vec<[f32; 2]> = (0..40).map(|i| [i as f32 / 39.0, 0.5]).collect();
        let kept = held_curve(&many);
        assert_eq!(kept.len(), CURVE_POINTS);
        assert_eq!(
            kept[kept.len() - 1],
            [1.0, 0.5],
            "the last point is never dropped"
        );
        // flat before the first point and after the last
        let ends_in = Curve::new(&held_curve(&[[0.2, 0.0], [0.8, 1.0]]));
        assert_eq!(ends_in.at(0.1), 0.0);
        assert_eq!(ends_in.at(0.9), 1.0);
        assert!((ends_in.at(0.5) - 0.5).abs() < 1e-6);
        // a curve through points never overshoots them
        let curve = Curve::new(&held_curve(&[
            [0.0, 0.0],
            [0.2, 0.1],
            [0.3, 0.9],
            [0.8, 0.95],
            [1.0, 1.0],
        ]));
        for i in 0..=100 {
            let y = curve.at(i as f32 / 100.0);
            assert!((0.0..=1.0).contains(&y));
        }
        assert!((curve.at(0.3) - 0.9).abs() < 1e-6);
        assert!(curve.at(0.55) <= 0.95 && curve.at(0.55) >= 0.9);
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
            warmth: 0.7,
            tint: -0.4,
            saturation: 0.9,
            contrast: 0.6,
            brightness: 0.8,
            ..Adjust::default()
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
    fn a_colour_film_comes_out_grey_in_its_mid_tones_too() {
        // three layers of contrasts 0.55, 0.65 and 0.75: grey in the scene, grey on paper
        let (positive, _) = convert(&wedge(), &options()).unwrap();
        for step in 1..22 {
            let [r, g, b] = at(&positive, step * 10 + 5);
            let spread = r.max(g).max(b) - r.min(g).min(b);
            assert!(spread < 600, "step {step} is not neutral: {r} {g} {b}");
        }
    }

    #[test]
    fn a_negative_shot_darker_gives_the_same_positive() {
        let darker = |img: Linear, by: f32| Linear {
            px: img.px.iter().map(|p| p.map(|v| v * by)).collect(),
            ..img
        };
        let (plain, _) = convert(&wedge(), &options()).unwrap();
        let (two_stops, _) = convert(&darker(wedge(), 0.25), &options()).unwrap();
        for (a, b) in plain.px.iter().zip(&two_stops.px) {
            assert!(
                a.abs_diff(*b) <= 1,
                "{a} shot as usual, {b} two stops darker"
            );
        }
    }

    #[test]
    fn nothing_dense_is_cut_before_the_levels() {
        // a film far too dense for the light behind it: its densest steps are still told
        // apart, and the white point lands on the densest one
        let img = Linear {
            px: grey_wedge().px.iter().map(|p| p.map(|v| v * 0.2)).collect(),
            ..grey_wedge()
        };
        let (positive, report) = convert(&img, &options()).unwrap();
        assert!(
            !report.warnings.iter().any(|w| w.contains("lost")),
            "{:?}",
            report.warnings
        );
        let mut last = 0;
        for step in 15..22 {
            let g = at(&positive, step * 10 + 5)[1];
            assert!(g > last, "step {step} is no brighter than the one before");
            last = g;
        }
        assert!((last as f32 - written(TARGET.1)).abs() < 300.0, "{last}");
    }

    #[test]
    fn a_positive_turns_a_quarter_at_a_time_with_or_without_its_crop() {
        // 3 x 2 pixels, each grey at its own number: 0 1 2 / 3 4 5
        let picture = Positive {
            w: 3,
            h: 2,
            px: (0..6u16).flat_map(|k| [k; 3]).collect(),
            grey: false,
        };
        let numbers = |p: &Positive| -> (usize, usize, Vec<u16>) {
            (p.w, p.h, p.px.iter().step_by(3).copied().collect())
        };
        assert_eq!(
            numbers(&picture.oriented(None, 0)),
            (3, 2, vec![0, 1, 2, 3, 4, 5])
        );
        // clockwise: the left column, read upwards, becomes the top row
        assert_eq!(
            numbers(&picture.oriented(None, 1)),
            (2, 3, vec![3, 0, 4, 1, 5, 2])
        );
        assert_eq!(
            numbers(&picture.oriented(None, 2)),
            (3, 2, vec![5, 4, 3, 2, 1, 0])
        );
        assert_eq!(
            numbers(&picture.oriented(None, 3)),
            (2, 3, vec![2, 5, 1, 4, 0, 3])
        );
        assert_eq!(picture.oriented(None, 4), picture);
        // the crop is taken first, in the picture as it was
        assert_eq!(
            numbers(&picture.oriented(Some((1, 3, 0, 2)), 0)),
            (2, 2, vec![1, 2, 4, 5])
        );
        assert_eq!(
            numbers(&picture.oriented(Some((1, 3, 0, 2)), 1)),
            (2, 2, vec![4, 1, 5, 2])
        );
        assert_eq!(
            numbers(&picture.oriented(Some((0, 3, 1, 2)), 0)),
            (3, 1, vec![3, 4, 5])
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
        positive.write_tiff(&mut tiff, 16).unwrap();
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
    fn a_tiff_larger_than_a_short_holds_its_offsets_whole() {
        // 100 x 120 RGB on 16 bits: 72,000 bytes of data, past what a 16-bit field holds
        let positive = Positive {
            w: 100,
            h: 120,
            px: vec![0x1234; 100 * 120 * 3],
            grey: false,
        };
        let mut tiff = Vec::new();
        positive.write_tiff(&mut tiff, 16).unwrap();
        let ifd = u32::from_le_bytes(tiff[4..8].try_into().unwrap()) as usize;
        assert_eq!(ifd, 8 + 72_000 + 6);
        let entries = u16::from_le_bytes([tiff[ifd], tiff[ifd + 1]]) as usize;
        let entry = |wanted: u16| {
            (0..entries)
                .map(|i| &tiff[ifd + 2 + i * 12..ifd + 14 + i * 12])
                .find(|e| u16::from_le_bytes([e[0], e[1]]) == wanted)
                .map(|e| u32::from_le_bytes([e[8], e[9], e[10], e[11]]))
        };
        assert_eq!(entry(256), Some(100));
        assert_eq!(entry(257), Some(120));
        assert_eq!(entry(279), Some(72_000), "the strip's length");
        let bits = entry(258).unwrap() as usize;
        assert_eq!(bits, 8 + 72_000, "where the bits per sample are");
        assert_eq!(&tiff[bits..bits + 6], &[16, 0, 16, 0, 16, 0]);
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
        positive.write_tiff(&mut tiff, 16).unwrap();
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

    #[test]
    fn an_8_bit_tiff_rounds_each_value_and_keeps_what_follows_on_an_even_offset() {
        // 1 × 1 RGB on 8 bits: 3 bytes of data, odd, so one byte pads it
        let positive = Positive {
            w: 1,
            h: 1,
            px: vec![0, 0x8080, 0xFFFF],
            grey: false,
        };
        let mut tiff = Vec::new();
        positive.write_tiff(&mut tiff, 8).unwrap();
        assert_eq!(&tiff[8..11], &[0, 0x80, 0xFF]);
        assert_eq!(
            &tiff[12..18],
            &[8, 0, 8, 0, 8, 0],
            "bits per sample after the pad"
        );
        let ifd = u32::from_le_bytes(tiff[4..8].try_into().unwrap()) as usize;
        assert_eq!(ifd, 18);
        let entries = u16::from_le_bytes([tiff[ifd], tiff[ifd + 1]]) as usize;
        let entry = |wanted: u16| {
            (0..entries)
                .map(|i| &tiff[ifd + 2 + i * 12..ifd + 14 + i * 12])
                .find(|e| u16::from_le_bytes([e[0], e[1]]) == wanted)
                .map(|e| u32::from_le_bytes([e[8], e[9], e[10], e[11]]))
        };
        assert_eq!(entry(258), Some(12), "where the bits per sample are");
        assert_eq!(entry(279), Some(3), "the strip's length");
    }

    #[test]
    fn a_save_that_fails_leaves_the_positive_that_was_there() {
        let path = crate::testing::tmp_dir().join("a.jpg");
        std::fs::write(&path, b"the one before").unwrap();
        // wider than a JPEG can be
        let wide = Positive {
            w: 70_000,
            h: 1,
            px: vec![0; 70_000 * 3],
            grey: false,
        };
        assert!(wide.save(&path, FileType::Jpeg(90)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"the one before");
    }

    #[test]
    fn a_jpeg_keeps_the_picture_and_its_size() {
        let (w, h) = (16, 8);
        let positive = Positive {
            w,
            h,
            px: (0..w * h).flat_map(|_| [0x8000u16; 3]).collect(),
            grey: true,
        };
        let mut jpeg = Vec::new();
        positive.write_jpeg(&mut jpeg, 95).unwrap();
        let luma = crate::image::jpeg_luma(&jpeg, None).unwrap();
        assert_eq!((luma.w, luma.h), (w, h));
        assert!(
            luma.px.iter().all(|&v| v.abs_diff(128) <= 1),
            "{:?}",
            luma.px
        );
    }
}

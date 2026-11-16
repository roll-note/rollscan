//! Synthetic film-strip previews for tests.
use std::ops::Range;

use crate::Gray;
use crate::detect::Polarity;

/// Small seeded random numbers (splitmix64), so the pictures are the same on every run.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    /// Uniform in 0..1.
    pub fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn normal(&mut self, mean: f64, sigma: f64) -> f32 {
        let (u, v) = (1.0 - self.uniform(), self.uniform());
        (mean + sigma * (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()) as f32
    }
}

impl Gray {
    /// Replace every pixel of a block with `f(old value)`.
    pub fn fill(&mut self, rows: Range<usize>, cols: Range<usize>, mut f: impl FnMut(f32) -> f32) {
        for y in rows {
            for x in cols.clone() {
                let px = &mut self.px[y * self.w + x];
                *px = f(*px);
            }
        }
    }
}

/// A backlit strip as the camera sees it: frames with textured content, gaps and
/// sprocket margins at the bare film-base level. `gaps` are (x0, x1) column ranges.
pub fn strip(w: usize, h: usize, gaps: &[(i64, i64)], polarity: Polarity) -> Gray {
    let mut rng = Rng::new(0);
    let base = if polarity == Polarity::Negative {
        0.9
    } else {
        0.05
    };
    // blobby content: coarse random grid scaled up, values 0.2..0.7
    let grid_w = w / 32 + 2;
    let coarse: Vec<f32> = (0..grid_w * (h / 32 + 2))
        .map(|_| (0.2 + 0.5 * rng.uniform()) as f32)
        .collect();
    let mut img = Gray {
        w,
        h,
        px: vec![base; w * h],
    };
    let (r0, r1) = ((0.15 * h as f64) as usize, (0.85 * h as f64) as usize);
    for y in r0..r1 {
        for x in 0..w {
            img.px[y * w + x] = coarse[(y / 32) * grid_w + x / 32];
        }
    }
    for &(x0, x1) in gaps {
        img.fill(
            0..h,
            x0.clamp(0, w as i64) as usize..x1.clamp(0, w as i64) as usize,
            |_| base,
        );
    }
    img.fill(0..h, 0..w, |v| (v + rng.normal(0.0, 0.008)).clamp(0.0, 1.0));
    img
}

/// A negative strip.
pub fn strip_sized(w: usize, h: usize, gaps: &[(i64, i64)]) -> Gray {
    strip(w, h, gaps, Polarity::Negative)
}

/// A negative strip of the size the camera previews are analysed at.
pub fn strip_1024(gaps: &[(i64, i64)]) -> Gray {
    strip_sized(1024, 768, gaps)
}

/// The picture moved `shift` columns to the right, wrapping around.
pub fn roll(img: &Gray, shift: i64) -> Gray {
    let w = img.w as i64;
    let mut out = img.clone();
    for y in 0..img.h {
        for x in 0..w {
            out.px[y * img.w + x as usize] = img.px[y * img.w + (x - shift).rem_euclid(w) as usize];
        }
    }
    out
}

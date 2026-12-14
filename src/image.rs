//! Reading the camera's JPEGs the way the Python app did with Pillow.
//!
//! The detection thresholds are tuned to pixel values, so the picture handed to the
//! detector has to be the one Pillow produced: the JPEG decoded at reduced size (Pillow's
//! `draft`), luma only, then resized with Pillow's bicubic filter. When it was ported, the
//! resize gave the same bytes as Pillow and the decode was within one level (1/255).
use std::path::Path;

use zune_jpeg::JpegDecoder;
use zune_jpeg::errors::DecodeErrors;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::{Error, Gray, Result};

/// An 8-bit grayscale picture, rows top to bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Luma {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Luma {
    pub fn to_gray(&self) -> Gray {
        Gray {
            w: self.w,
            h: self.h,
            px: self.px.iter().map(|&v| v as f32 / 255.0).collect(),
        }
    }
}

/// The luma of a JPEG. With `at_least`, the picture comes back at 1/2, 1/4 or 1/8 of its
/// size, as long as both sides stay at least that long: Pillow's `draft("L", (at_least,
/// at_least))`.
///
/// libjpeg does that reduction inside the decoder, and what it computes there is the mean
/// of each 2x2, 4x4 or 8x8 block of the full-size picture. So the picture is decoded whole
/// and the blocks averaged. (jpeg-decoder can decode at reduced size, but it drops the
/// terms that make it a mean and lands up to 4 levels away; this stays within 1.)
pub fn jpeg_luma(data: &[u8], at_least: Option<usize>) -> std::result::Result<Luma, DecodeErrors> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::Luma);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(data), options);
    let px = decoder.decode()?;
    let info = decoder.info().expect("decode succeeded");
    let full = Luma {
        w: info.width as usize,
        h: info.height as usize,
        px,
    };
    let reduce = match at_least
        .filter(|&s| s > 0)
        .map(|s| (full.w / s).min(full.h / s))
    {
        Some(8..) => 8,
        Some(4..) => 4,
        Some(2..) => 2,
        _ => return Ok(full),
    };
    Ok(block_means(&full, reduce))
}

/// The mean of each n x n block, to the nearest level (halves to the even one, so the
/// picture doesn't come out brighter overall).
fn block_means(src: &Luma, n: usize) -> Luma {
    let (w, h) = (src.w.div_ceil(n), src.h.div_ceil(n));
    let mut px = Vec::with_capacity(w * h);
    for by in 0..h {
        let rows = by * n..((by + 1) * n).min(src.h);
        for bx in 0..w {
            let cols = bx * n..((bx + 1) * n).min(src.w);
            let count = (rows.len() * cols.len()) as u32;
            let sum: u32 = rows
                .clone()
                .flat_map(|y| &src.px[y * src.w..][cols.clone()])
                .map(|&v| v as u32)
                .sum();
            let (mean, rest) = (sum / count, 2 * (sum % count));
            let up = rest > count || (rest == count && mean % 2 == 1);
            px.push((mean + up as u32) as u8);
        }
    }
    Luma { w, h, px }
}

fn read_jpeg(path: &Path, at_least: Option<usize>) -> Result<Luma> {
    let data = std::fs::read(path)?;
    jpeg_luma(&data, at_least)
        .map_err(|e| Error::Camera(format!("couldn't read the picture {}: {e}", path.display())))
}

/// A JPEG as a grayscale picture, at its own size.
pub fn load_gray(path: &Path) -> Result<Gray> {
    Ok(read_jpeg(path, None)?.to_gray())
}

/// A shot's JPEG scaled down to `analysis_width` for the detector.
pub fn load_shot(path: &Path, analysis_width: usize) -> Result<Gray> {
    let mut img = read_jpeg(path, Some(analysis_width))?; // fast scaled JPEG decode
    if img.w > analysis_width {
        let h = (img.h as f64 * analysis_width as f64 / img.w as f64).round_ties_even() as usize;
        img = resize_bicubic(&img, analysis_width, h);
    }
    Ok(img.to_gray())
}

const PRECISION_BITS: u32 = 32 - 8 - 2;

fn bicubic(x: f64) -> f64 {
    const A: f64 = -0.5;
    let x = x.abs();
    if x < 1.0 {
        ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * A
    } else {
        0.0
    }
}

/// For each output pixel: the first input pixel it reads, and the fixed-point weights of
/// that pixel and the ones after it.
fn coefficients(in_size: usize, out_size: usize) -> Vec<(usize, Vec<i32>)> {
    let scale = in_size as f64 / out_size as f64;
    let filter_scale = scale.max(1.0);
    let support = 2.0 * filter_scale;
    (0..out_size)
        .map(|i| {
            let center = (i as f64 + 0.5) * scale;
            let first = ((center - support + 0.5) as i64).max(0) as usize;
            let end = ((center + support + 0.5) as i64).min(in_size as i64) as usize;
            let weights: Vec<f64> = (first..end)
                .map(|x| bicubic((x as f64 - center + 0.5) / filter_scale))
                .collect();
            let total: f64 = weights.iter().sum();
            let fixed = weights
                .iter()
                .map(|&w| {
                    let w = if total != 0.0 { w / total } else { w } * (1 << PRECISION_BITS) as f64;
                    (if w < 0.0 { w - 0.5 } else { w + 0.5 }) as i32
                })
                .collect();
            (first, fixed)
        })
        .collect()
}

fn clip8(sum: i32) -> u8 {
    (sum >> PRECISION_BITS).clamp(0, 255) as u8
}

/// Pillow's `Image.resize` with its default (bicubic) filter, for 8-bit grayscale: the
/// filter widens when shrinking, weights are fixed-point, columns are done before rows.
pub fn resize_bicubic(src: &Luma, w: usize, h: usize) -> Luma {
    const HALF: i32 = 1 << (PRECISION_BITS - 1);
    let mut wide = vec![0u8; w * src.h];
    if w == src.w {
        wide.copy_from_slice(&src.px);
    } else {
        let coeffs = coefficients(src.w, w);
        for y in 0..src.h {
            let row = &src.px[y * src.w..(y + 1) * src.w];
            for (x, (first, weights)) in coeffs.iter().enumerate() {
                let sum = weights
                    .iter()
                    .zip(&row[*first..])
                    .fold(HALF, |s, (&k, &v)| s + v as i32 * k);
                wide[y * w + x] = clip8(sum);
            }
        }
    }
    if h == src.h {
        return Luma { w, h, px: wide };
    }
    let mut out = vec![0u8; w * h];
    for (y, (first, weights)) in coefficients(src.h, h).iter().enumerate() {
        for x in 0..w {
            let sum = weights
                .iter()
                .enumerate()
                .fold(HALF, |s, (i, &k)| s + wide[(first + i) * w + x] as i32 * k);
            out[y * w + x] = clip8(sum);
        }
    }
    Luma { w, h, px: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_means_round_to_nearest_and_halves_to_even() {
        let src = Luma {
            w: 5,
            h: 2,
            px: vec![0, 1, 2, 2, 9, 0, 0, 2, 4, 10],
        };
        // means 0.25, 2.5, 9.5 (the last block is cut short by the edge)
        assert_eq!(
            block_means(&src, 2),
            Luma {
                w: 3,
                h: 1,
                px: vec![0, 2, 10]
            }
        );
        // two rows of blocks: the second averages the rows below the first's
        let src = Luma {
            w: 2,
            h: 4,
            px: vec![0, 0, 0, 0, 100, 100, 100, 100],
        };
        assert_eq!(block_means(&src, 2).px, [0, 100]);
        // a 3 x 3 block with five ones in it: 5/9 is past a half, so 1
        let src = Luma {
            w: 3,
            h: 3,
            px: vec![1, 1, 1, 1, 1, 0, 0, 0, 0],
        };
        assert_eq!(block_means(&src, 3).px, [1]);
    }

    #[test]
    fn resize_keeps_a_flat_picture_flat() {
        let src = Luma {
            w: 1932,
            h: 1288,
            px: vec![200; 1932 * 1288],
        };
        let out = resize_bicubic(&src, 1024, 683);
        assert_eq!((out.w, out.h), (1024, 683));
        assert!(out.px.iter().all(|&v| v == 200));
    }

    #[test]
    fn resize_matches_pillow_on_a_small_ramp() {
        // Image.frombytes("L", (8, 2), bytes(range(0, 160, 10))).resize((4, 1)).tobytes()
        let src = Luma {
            w: 8,
            h: 2,
            px: (0..16).map(|i| i * 10).collect(),
        };
        assert_eq!(resize_bicubic(&src, 4, 1).px, [45, 65, 85, 105]);
    }

    #[test]
    fn resize_matches_pillow_on_a_thin_bright_line() {
        // a ramp comes out the same whatever the filter's shape; a line does not
        // Image.frombytes("L", (8, 2), line at x = 3, 255).resize((4, 1)).tobytes()
        let line = |w: usize, h: usize, x: usize, v: u8| Luma {
            w,
            h,
            px: (0..w * h).map(|i| if i % w == x { v } else { 0 }).collect(),
        };
        assert_eq!(
            resize_bicubic(&line(8, 2, 3, 255), 4, 1).px,
            [0, 109, 29, 0]
        );
        // ... and (10, 3), at x = 4, 200, .resize((7, 2)): not a whole ratio
        assert_eq!(
            resize_bicubic(&line(10, 3, 4, 200), 7, 2).px,
            [0, 0, 50, 106, 0, 0, 0, 0, 0, 50, 106, 0, 0, 0]
        );
        // ... and (16, 2), at x = 5, 255, .resize((3, 1)): shrunk more than twice, where
        // the filter reaches furthest
        assert_eq!(resize_bicubic(&line(16, 2, 5, 255), 3, 1).px, [27, 28, 0]);
    }

    #[test]
    fn weights_are_rounded_half_away_from_zero_as_pillow_does() {
        // 8 to 4: the first output pixel sits at 1.0 and reads pixels 0 to 4, at -0.25,
        // 0.25, 0.75, 1.25 and 1.75 of the doubled filter; their bicubic weights over
        // their sum, in 22-bit fixed point: 1947982.19, 1947982.19, 508932.28,
        // -157944.50, -52648.17
        let (first, weights) = &coefficients(8, 4)[0];
        assert_eq!(*first, 0);
        assert_eq!(weights, &[1_947_982, 1_947_982, 508_932, -157_945, -52_648]);
    }

    /// A JPEG of a ramp from black on the left to white on the right.
    fn ramp_jpeg(w: usize, h: usize) -> Vec<u8> {
        let px: Vec<u8> = (0..h)
            .flat_map(|_| (0..w).map(|x| (x * 255 / (w - 1)) as u8))
            .collect();
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 95)
            .encode(&px, w as u16, h as u16, jpeg_encoder::ColorType::Luma)
            .unwrap();
        jpeg
    }

    #[test]
    fn a_jpeg_is_decoded_as_small_as_both_its_sides_allow() {
        let jpeg = ramp_jpeg(800, 600);
        let size = |at_least| {
            let luma = jpeg_luma(&jpeg, at_least).unwrap();
            (luma.w, luma.h)
        };
        assert_eq!(size(None), (800, 600));
        assert_eq!(size(Some(0)), (800, 600));
        assert_eq!(size(Some(75)), (100, 75));
        // 1/8 would make the short side 75, shorter than asked
        assert_eq!(size(Some(100)), (200, 150));
        assert_eq!(size(Some(300)), (400, 300));
        assert_eq!(size(Some(301)), (800, 600));
        // standing up, its width is the short side
        let standing = ramp_jpeg(600, 800);
        let luma = jpeg_luma(&standing, Some(100)).unwrap();
        assert_eq!((luma.w, luma.h), (150, 200));
    }

    #[test]
    fn a_shot_comes_to_the_detector_at_the_analysis_width_never_wider() {
        let path = crate::testing::tmp_dir().join("shot.jpg");
        std::fs::write(&path, ramp_jpeg(800, 600)).unwrap();

        let shot = load_shot(&path, 160).unwrap();
        assert_eq!((shot.w, shot.h), (160, 120));
        let row = &shot.px[60 * 160..61 * 160];
        assert!(row[0] < 0.02 && row[159] > 0.98, "{row:?}");
        assert!((row[80] - 0.5).abs() < 0.02, "{row:?}");

        let shot = load_shot(&path, 1000).unwrap();
        assert_eq!((shot.w, shot.h), (800, 600));
    }
}

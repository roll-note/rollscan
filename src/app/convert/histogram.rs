//! The histogram of the frame of the positive shown, with how much of it is clipped, and
//! the clipped pixels themselves, to paint over the picture.
use gpui_kit::*;

use super::geometry::{Area, turned};
use crate::app::pixels::Picture;
use crate::operations::Rgb;

/// The share of the frame clipped at one end above which its mark over the histogram
/// lights up: the black and the white points clip a little by design.
pub const LIT: f32 = 0.01;

/// The clipped highlights, painted red over the picture, and the shadows, blue: the
/// histogram's red and blue.
const HIGHLIGHTS: [u8; 3] = [0xff, 0x45, 0x3a];
const SHADOWS: [u8; 3] = [0x0a, 0x84, 0xff];

/// The end of the range a pixel is clipped at: a channel at 255, or else one at 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clipped {
    Shadows,
    Highlights,
}

pub fn clipped(p: [u8; 3]) -> Option<Clipped> {
    if p.contains(&255) {
        Some(Clipped::Highlights)
    } else if p.contains(&0) {
        Some(Clipped::Shadows)
    } else {
        None
    }
}

/// The pixels of `picture` that are clipped, red and blue, the others see-through: turned
/// as the picture is shown, to be painted over it in the same place.
pub fn overlay(picture: &Rgb, turns: u8) -> Picture {
    let marks = Rgb {
        w: picture.w,
        h: picture.h,
        px: picture
            .px
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&p| match clipped(p) {
                Some(Clipped::Highlights) => HIGHLIGHTS,
                Some(Clipped::Shadows) => SHADOWS,
                None => [0; 3],
            })
            .collect(),
    };
    let marks = if turns.is_multiple_of(4) {
        marks
    } else {
        turned(&marks, None, turns, 1.0)
    };
    // black is no mark: neither colour is black
    let bgra = marks
        .px
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|&[r, g, b]| {
            if [r, g, b] == [0; 3] {
                [0; 4]
            } else {
                [b, g, r, 255]
            }
        })
        .collect();
    Picture::from_bgra(marks.w as u32, marks.h as u32, bgra)
}

/// The longest side the frame is counted at: enough to see its shape.
const SIDE: f32 = 512.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Histogram {
    /// How many pixels of each value, red, green and blue.
    pub bins: [[u32; 256]; 3],
    /// The share of the frame with a channel at 0, and with one at 255.
    pub black: f32,
    pub white: f32,
}

impl Histogram {
    /// Counted in `part` of the picture, made smaller first.
    pub fn of(picture: &Rgb, part: Area) -> Histogram {
        let [x0, x1, y0, y1] = part;
        let (x1, y1) = (x1.min(picture.w), y1.min(picture.h));
        let (x0, y0) = (x0.min(x1.saturating_sub(1)), y0.min(y1.saturating_sub(1)));
        let (pw, ph) = (x1 - x0, y1 - y0);
        let k = (SIDE / pw.max(ph).max(1) as f32).min(1.0);
        let (cw, ch) = (
            ((pw as f32 * k).round() as usize).max(1),
            ((ph as f32 * k).round() as usize).max(1),
        );
        let mut bins = [[0u32; 256]; 3];
        let (mut black, mut white) = (0u32, 0u32);
        for cy in 0..ch {
            let y = y0 + (((cy as f32 + 0.5) / k) as usize).min(ph - 1);
            for cx in 0..cw {
                let x = x0 + (((cx as f32 + 0.5) / k) as usize).min(pw - 1);
                let p = picture.pixel(x, y);
                for c in 0..3 {
                    bins[c][p[c] as usize] += 1;
                }
                if p.contains(&0) {
                    black += 1;
                }
                if p.contains(&255) {
                    white += 1;
                }
            }
        }
        let total = (cw * ch) as f32;
        Histogram {
            bins,
            black: black as f32 / total,
            white: white as f32 / total,
        }
    }
}

/// A share as the histogram's ends show it: two decimals when it is small but not none.
pub fn share(v: f32) -> String {
    if v > 0.0 && v < 0.001 {
        format!("{:.2}%", 100.0 * v)
    } else {
        format!("{:.1}%", 100.0 * v)
    }
}

/// Red, green and blue from black at the left to white at the right, each one's height
/// the square root of its count: the clipped ends, which would flatten the rest, are left
/// out of the scale. Each one is faintly filled and outlined, so that the three show
/// where they overlap.
pub fn paint(bounds: Bounds<Pixels>, histogram: &Histogram, window: &mut Window) {
    let (w, h): (f32, f32) = (bounds.size.width.into(), bounds.size.height.into());
    let peak = histogram
        .bins
        .iter()
        .flat_map(|bin| bin[1..255].iter().copied())
        .max()
        .unwrap_or(0)
        .max(1) as f32;
    let colours = [rgb(0xff453a), rgb(0x30d158), rgb(0x0a84ff)];
    let at = |x: f32, y: f32| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
    for (bin, colour) in histogram.bins.iter().zip(colours) {
        let heights: Vec<Point<Pixels>> = bin
            .iter()
            .enumerate()
            .map(|(v, &count)| {
                let tall = (count as f32 / peak).sqrt().min(1.0) * (h - 4.0);
                at(v as f32 / 255.0 * w, h - tall)
            })
            .collect();
        let mut shape = PathBuilder::fill();
        shape.move_to(at(0.0, h));
        heights.iter().for_each(|&p| shape.line_to(p));
        shape.line_to(at(w, h));
        shape.close();
        if let Ok(path) = shape.build() {
            window.paint_path(path, Hsla::from(colour).opacity(0.3));
        }
        let mut line = PathBuilder::stroke(px(1.5));
        line.add_polygon(&heights, false);
        if let Ok(path) = line.build() {
            window.paint_path(path, Hsla::from(colour));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Clipped, Histogram, clipped, overlay, share};
    use crate::operations::Rgb;

    #[test]
    fn the_frame_alone_is_counted_and_its_clipped_share_told() {
        // a black left half, a white right half, and grey around the frame
        let (w, h) = (40, 20);
        let mut px = vec![128u8; w * h * 3];
        for y in 5..15 {
            for x in 10..30 {
                let v = if x < 20 { 0 } else { 255 };
                px[(y * w + x) * 3..][..3].copy_from_slice(&[v, v, v]);
            }
        }
        let picture = Rgb { w, h, px };
        let frame = Histogram::of(&picture, [10, 30, 5, 15]);
        assert_eq!(frame.black, 0.5);
        assert_eq!(frame.white, 0.5);
        assert_eq!(frame.bins[1][0], 100);
        assert_eq!(frame.bins[2][128], 0);
        let whole = Histogram::of(&picture, [0, 40, 0, 20]);
        assert_eq!(whole.bins[0][128], 600);
        assert_eq!(share(0.5), "50.0%");
        assert_eq!(share(0.0002), "0.02%");
        assert_eq!(share(0.0), "0.0%");
    }

    #[test]
    fn a_large_frame_is_counted_at_512_on_its_long_side_down_to_its_last_row() {
        // 2048 by 1026, counted at 512 by 257 (a quarter, the short side rounded up): black
        // to the left of 512, white below 768 to its right, grey elsewhere; then the same
        // picture lying the other way
        let pattern = |along: usize, across: usize| match (along, across) {
            (a, _) if a < 512 => 0,
            (_, b) if b >= 768 => 255,
            _ => 128,
        };
        for wide in [true, false] {
            let (w, h) = if wide { (2048, 1026) } else { (1026, 2048) };
            let px = (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .flat_map(|(x, y)| {
                    let v = if wide { pattern(x, y) } else { pattern(y, x) };
                    [v, v, v]
                })
                .collect();
            let counted = Histogram::of(&Rgb { w, h, px }, [0, w, 0, h]);
            // 128 columns of 257 rows black; 384 columns, of which 65 rows white (the last
            // one at 1025) and 192 grey
            let bins = counted.bins[0];
            assert_eq!(
                (bins[0], bins[255], bins[128]),
                (32_896, 24_960, 73_728),
                "{wide}"
            );
            assert_eq!(counted.black, 0.25);
        }
    }

    #[test]
    fn a_pixel_is_clipped_when_a_channel_is_at_an_end_of_the_range() {
        assert_eq!(clipped([255, 120, 30]), Some(Clipped::Highlights));
        assert_eq!(clipped([0, 120, 30]), Some(Clipped::Shadows));
        assert_eq!(
            clipped([0, 255, 30]),
            Some(Clipped::Highlights),
            "white is said first"
        );
        assert_eq!(clipped([1, 254, 128]), None);
    }

    #[test]
    fn the_clipping_is_painted_red_and_blue_and_turned_as_the_picture() {
        // white, mid-grey, black, left to right; turned a quarter right: top to bottom
        let picture = Rgb {
            w: 3,
            h: 1,
            px: vec![255, 255, 255, 128, 128, 128, 0, 0, 0],
        };
        let shown = overlay(&picture, 1);
        assert_eq!((shown.w, shown.h), (1, 3));
        assert_eq!(
            shown.image.as_bytes(0).unwrap(),
            [0x3a, 0x45, 0xff, 255, 0, 0, 0, 0, 0xff, 0x84, 0x0a, 255]
        );
    }
}

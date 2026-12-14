//! The marks drawn over the live view, as on a still: the gaps the frame was placed by,
//! the other bright bands, the frame's edges and center, the middle of the picture, and
//! the rectangle drawn by hand. All in the pixels of the picture the frame is looked for
//! in (the detector's), which may be smaller than the camera's picture.
use serde::Deserialize;

use crate::session::Area;

/// What the session found in a frame of the live view.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Found {
    /// The size of the picture the frame is looked for in.
    pub w: f32,
    pub h: f32,
    /// "ok", "partial", "none" or "empty".
    pub status: String,
    /// The frame's center minus the picture's: + is right of it.
    pub offset_px: Option<f64>,
    pub frame_width_px: Option<f64>,
    /// Bright bands, from and to.
    pub gaps: Vec<(f32, f32)>,
    /// The film is clearer than the base measured at the calibration.
    pub base_out_of_date: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    /// A gap the frame was placed by.
    Gap,
    /// Another bright band.
    Faint,
    Frame,
    Middle,
    Picked,
}

impl Colour {
    pub fn rgb(self) -> u32 {
        match self {
            Colour::Gap => 0xff3b30,
            Colour::Faint => 0x967878,
            Colour::Frame => 0x30d158,
            Colour::Middle => 0xffffff,
            Colour::Picked => 0xffd60a,
        }
    }
}

/// One mark, in the detector's pixels; widths in the camera picture's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// A rectangle's outline drawn inside `x0..x1`, the whole height.
    Band {
        x0: f32,
        x1: f32,
        colour: Colour,
        width: f32,
    },
    /// A line the whole height, centred on `x`.
    Line { x: f32, colour: Colour, width: f32 },
    /// A rectangle's outline centred on its edges.
    Rect {
        x0: f32,
        x1: f32,
        y0: f32,
        y1: f32,
        colour: Colour,
        width: f32,
    },
}

/// The marks over a frame, in the order they are drawn.
pub fn marks(found: &Found, picked: Option<Area>) -> Vec<Mark> {
    let center = found.w / 2.0;
    let frame = match (found.offset_px, found.frame_width_px) {
        (Some(offset), Some(width)) if width != 0.0 => {
            Some((center + offset as f32, width as f32 / 2.0))
        }
        _ => None,
    };
    let mut marks: Vec<Mark> = found
        .gaps
        .iter()
        .map(|&(x0, x1)| {
            let used = frame.is_some_and(|(c, half)| {
                [c - half, c + half]
                    .iter()
                    .any(|&x| x0 - 2.0 <= x && x <= x1 + 2.0)
            });
            Mark::Band {
                x0,
                x1,
                colour: if used { Colour::Gap } else { Colour::Faint },
                width: if used { 3.0 } else { 1.0 },
            }
        })
        .collect();
    marks.push(Mark::Line {
        x: center,
        colour: Colour::Middle,
        width: 1.0,
    });
    if let Some((c, half)) = frame {
        for (x, width) in [(c - half, 1.0), (c + half, 1.0), (c, 3.0)] {
            marks.push(Mark::Line {
                x,
                colour: Colour::Frame,
                width,
            });
        }
    }
    if let Some((x0, x1, y0, y1)) = picked {
        marks.push(Mark::Rect {
            x0: x0 as f32,
            x1: x1 as f32,
            y0: y0 as f32,
            y1: y1 as f32,
            colour: Colour::Picked,
            width: 2.0,
        });
    }
    marks
}

/// A point of the picture (fractional, possibly outside it) as a whole pixel of the
/// detector's picture, `w` by `h`, kept on it.
pub fn detector_pixel((x, y): (f32, f32), w: f32, h: f32) -> (usize, usize) {
    let on = |v: f32, max: f32| (v + 0.5).floor().clamp(0.0, max.max(0.0)) as usize;
    (on(x, w), on(y, h))
}

/// The rectangle between where a drag started and where it is now.
pub fn area_between(from: (usize, usize), to: (usize, usize)) -> Area {
    (
        from.0.min(to.0),
        from.0.max(to.0),
        from.1.min(to.1),
        from.1.max(to.1),
    )
}

/// A rectangle big enough to measure the film in: a click draws none.
pub fn is_drawn(area: Area) -> bool {
    let (x0, x1, y0, y1) = area;
    x1 - x0 >= 4 && y1 - y0 >= 16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found() -> Found {
        Found {
            w: 200.0,
            h: 100.0,
            status: "ok".into(),
            offset_px: Some(10.0),
            frame_width_px: Some(120.0),
            // the frame runs 50..170: the first and the last gap hold its edges
            gaps: vec![(40.0, 49.0), (90.0, 95.0), (171.0, 180.0)],
            base_out_of_date: false,
        }
    }

    #[test]
    fn the_gaps_holding_the_frames_edges_are_marked_bold_and_the_others_faint() {
        let marks = marks(&found(), None);
        let bands: Vec<(Colour, f32)> = marks
            .iter()
            .filter_map(|m| match *m {
                Mark::Band { colour, width, .. } => Some((colour, width)),
                _ => None,
            })
            .collect();
        assert_eq!(
            bands,
            [(Colour::Gap, 3.0), (Colour::Faint, 1.0), (Colour::Gap, 3.0)]
        );
        let lines: Vec<(f32, Colour, f32)> = marks
            .iter()
            .filter_map(|m| match *m {
                Mark::Line { x, colour, width } => Some((x, colour, width)),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines,
            [
                (100.0, Colour::Middle, 1.0),
                (50.0, Colour::Frame, 1.0),
                (170.0, Colour::Frame, 1.0),
                (110.0, Colour::Frame, 3.0),
            ]
        );
    }

    #[test]
    fn without_a_frame_only_the_middle_is_marked_and_every_gap_is_faint() {
        let mut nothing = found();
        nothing.status = "none".into();
        nothing.offset_px = None;
        let marks = marks(&nothing, Some((1, 5, 2, 30)));
        assert!(marks.iter().all(|m| !matches!(
            m,
            Mark::Band {
                colour: Colour::Gap,
                ..
            } | Mark::Line {
                colour: Colour::Frame,
                ..
            }
        )));
        assert_eq!(
            marks.last(),
            Some(&Mark::Rect {
                x0: 1.0,
                x1: 5.0,
                y0: 2.0,
                y1: 30.0,
                colour: Colour::Picked,
                width: 2.0
            })
        );
        // a frame found with no width is no frame either
        let mut flat = found();
        flat.frame_width_px = Some(0.0);
        assert!(super::marks(&flat, None).iter().all(|m| !matches!(
            m,
            Mark::Line {
                colour: Colour::Frame,
                ..
            }
        )));
    }

    #[test]
    fn a_rectangle_is_drawn_either_way_and_kept_on_the_picture() {
        assert_eq!(detector_pixel((-3.0, 40.4), 200.0, 100.0), (0, 40));
        assert_eq!(detector_pixel((250.0, 99.5), 200.0, 100.0), (200, 100));
        let area = area_between((30, 80), (10, 20));
        assert_eq!(area, (10, 30, 20, 80));
        assert!(is_drawn(area));
        assert!(!is_drawn(area_between((10, 10), (12, 60))));
        assert!(!is_drawn(area_between((10, 10), (40, 20))));
    }
}

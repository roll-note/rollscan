//! What the scanner can do, shared by the command line and the app.
use std::path::{Path, PathBuf};

use crate::arduino::{Arduino, TAKE_UP_STEPS};
use crate::camera::Camera;
use crate::centering::{Calibration, source_of};
use crate::detect::{
    Detection, FilmBase, Polarity, Status, detect_frame, detect_frame_with, film_height_px,
    measure_base, measure_shift,
};
use crate::formats;
use crate::{Error, Gray, Result};

pub const MIN_CAL_SHIFT_PX: f64 = 10.0;
pub const CAL_STEPS: i64 = 200; // how far calibration moves the film between its two shots
// The film's height in the picture and the motor's scale give about the same pixels in a
// millimetre (the real scanner: 1 to 2.5% apart, 5% on a thin roll); further apart than
// this, the calibration warns that one of them is wrong.
pub const HEIGHT_AGREEMENT: f64 = 0.10;
pub const NUDGE_STEPS: i64 = 20; // about 0.5 mm of film

/// Measure how far the picture moves per motor step, for the format being scanned, and
/// what the rig loses between the motor and the film.
///
/// Four shots. Two moves forwards, one of `steps` and one three times as long: a move
/// loses the same few steps at its start whatever its length (the film relaxes while the
/// motor is at rest), so the difference between the two gives the true scale, and the
/// short one gives what was lost. Then one move back, for the play on turning round.
/// The real scanner reads 0.46 px a step over 200 steps and 0.49 over 600.
///
/// With the calibration comes a warning to show, when what it measured doesn't add up.
pub fn calibrate(
    camera: &mut dyn Camera,
    arduino: &mut Arduino,
    polarity: Polarity,
    format: Option<&str>,
    steps: i64,
) -> Result<(Calibration, Option<String>)> {
    let nothing_moved = |shift: f64, steps: i64| {
        Error::Calibration(format!(
            "The picture only moved {shift:.1} px for {steps} motor steps. \
             Is film loaded and the motor turning? Calibration not saved."
        ))
    };
    let far_steps = 3 * steps;
    // Forwards first, further than any play: the film may have last moved backwards (the
    // motor test ends that way).
    arduino.move_steps(TAKE_UP_STEPS)?;
    let a = camera.preview()?;
    arduino.move_steps(steps)?;
    let b = camera.preview()?;
    let near = measure_shift(&a, &b);
    if near.abs() < MIN_CAL_SHIFT_PX {
        return Err(nothing_moved(near, steps));
    }
    arduino.move_steps(far_steps)?;
    let c = camera.preview()?;
    let far = measure_shift(&b, &c);
    if (far - near).abs() < MIN_CAL_SHIFT_PX {
        return Err(nothing_moved(far, far_steps));
    }
    let px_per_step = (far - near) / (far_steps - steps) as f64;
    let lost = |asked: i64, shift: f64| {
        let asked = asked.unsigned_abs() as f64; // a calibration may be run backwards
        let moved = (shift / px_per_step).abs();
        (asked - moved).round_ties_even().clamp(0.0, asked) as i64
    };
    let dead_steps = lost(steps, near);

    // Backwards: what the picture comes back short is the play on turning round.
    arduino.move_steps(-steps)?;
    let d = camera.preview()?;
    let play_steps = lost(steps, measure_shift(&c, &d));

    let mut warning = None;
    let (frame_width_px, gap_px) = match format.and_then(formats::by_name) {
        // The format says how wide a frame and a gap are, in millimetres. How many pixels
        // that is comes from the film's height in the picture: the pressure frame's window
        // is made as tall as the frame, so the format gives its height too. The scale just
        // measured says about the same, less exactly (the steps in a millimetre are the
        // drive's on paper), and is only used when the window's top or bottom isn't in the
        // picture. When the two disagree, the height still stands, being what the detector
        // will see, and the calibration says so: the film slipped, or the window isn't one
        // made to the frame's height.
        // A width measured between two gaps isn't trusted over either: on a thin negative
        // the two "gaps" can be anything bright.
        Some(f) => {
            let by_motor = px_per_step.abs() * f.steps_per_mm;
            let px_per_mm = match film_height_px(&a) {
                Some(height) => {
                    let by_height = height / f.height_mm;
                    let apart = by_motor / by_height - 1.0;
                    if apart.abs() > HEIGHT_AGREEMENT {
                        warning = Some(format!(
                            "The motor and the picture disagree on the scale: the film's height \
                             says {by_height:.1} px a millimetre, the motor {by_motor:.1} \
                             ({:+.0}%). Frames will be looked for {:.0} px wide, as the height \
                             says. If the film slipped, calibrate again; if the pressure \
                             frame's window isn't as tall as a frame, frames won't be found.",
                            100.0 * apart,
                            by_height * f.frame_mm
                        ));
                    }
                    by_height
                }
                None => by_motor,
            };
            (
                Some(px_per_mm * f.frame_mm),
                Some(px_per_mm * (f.pitch_mm - f.frame_mm)),
            )
        }
        None => {
            let seen = detect_frame(&a, polarity, None, None);
            (
                seen.frame_width_px.filter(|_| seen.status == Status::Ok),
                None,
            )
        }
    };
    let cal = Calibration {
        px_per_step,
        frame_width_px,
        format: format.map(String::from),
        gap_px,
        play_steps: Some(play_steps),
        dead_steps: Some(dead_steps),
        source: Some(source_of(camera).into()),
        film_base: None,
        film: None,
        reversed: arduino.reversed,
    };
    // Back to about where it all started, with the play taken up as after every move of a
    // scan: the film has come back `steps - play_steps` of the way already.
    arduino.move_settled(-(TAKE_UP_STEPS + far_steps + play_steps), cal.play())?;
    Ok((cal, warning))
}

/// Measures the film's bare base in a look at the film: a whole unexposed frame, or (`area`,
/// columns `x0..x1` of rows `y0..y1`) a part of the picture picked by hand, such as a gap.
pub fn film_base(
    camera: &mut dyn Camera,
    polarity: Polarity,
    area: Option<(usize, usize, usize, usize)>,
) -> Result<FilmBase> {
    let img = camera.preview()?;
    measure_base(&img, polarity, area).ok_or_else(|| {
        Error::Calibration(
            match area {
                None => {
                    "That is not a blank frame: something is in the picture. Put unexposed \
                     film in front of the camera, or pick a gap instead. Film base not measured."
                }
                Some(_) => {
                    "What you picked is not all bare film, or is too small: pick inside a gap \
                     between two frames. Film base not measured."
                }
            }
            .into(),
        )
    })
}

pub fn test_shot(
    camera: &mut dyn Camera,
    polarity: Polarity,
    cal: Option<&Calibration>,
) -> Result<(Gray, Detection)> {
    let img = camera.preview()?;
    let detection = detect_frame_with(
        &img,
        polarity,
        cal.and_then(|c| c.frame_width_px),
        cal.and_then(|c| c.gap_px),
        cal.and_then(|c| c.film_base.as_ref()),
    );
    Ok((img, detection))
}

/// An 8-bit color picture, 3 bytes a pixel, rows top to bottom.
pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Rgb {
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.px[i], self.px[i + 1], self.px[i + 2]]
    }

    /// Paints the block of columns `x0..x1` and rows `y0..y1` that falls inside the picture.
    fn fill(&mut self, x0: i64, x1: i64, y0: i64, y1: i64, color: [u8; 3]) {
        for y in y0.max(0)..y1.min(self.h as i64) {
            for x in x0.max(0)..x1.min(self.w as i64) {
                let i = (y as usize * self.w + x as usize) * 3;
                self.px[i..i + 3].copy_from_slice(&color);
            }
        }
    }

    /// A full-height line `width` columns wide, ending on column `x`.
    fn vertical_line(&mut self, x: f64, color: [u8; 3], width: i64) {
        let x = x.floor() as i64;
        self.fill(x + 1 - width, x + 1, 0, self.h as i64, color);
    }

    /// The outline of columns `x0..x1` over the full height, drawn inwards.
    fn outline(&mut self, x0: i64, x1: i64, color: [u8; 3], width: i64) {
        let h = self.h as i64;
        self.fill(x0, x1, 0, width, color);
        self.fill(x0, x1, h - width, h, color);
        self.fill(x0, (x0 + width).min(x1), 0, h, color);
        self.fill((x1 - width).max(x0), x1, 0, h, color);
    }

    pub fn to_jpeg(&self, quality: u8) -> Result<Vec<u8>> {
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, quality)
            .encode(
                &self.px,
                self.w as u16,
                self.h as u16,
                jpeg_encoder::ColorType::Rgb,
            )
            .map_err(|e| Error::Io(std::io::Error::other(e)))?;
        Ok(jpeg)
    }

    /// As a PNG file, pixels stored as they are (no compression: it is a picture to look
    /// at once, and this is all the format asks for).
    pub fn to_png(&self) -> Vec<u8> {
        fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
            png.extend((data.len() as u32).to_be_bytes());
            let start = png.len();
            png.extend(kind);
            png.extend(data);
            let mut crc = u32::MAX;
            for &byte in &png[start..] {
                crc ^= byte as u32;
                for _ in 0..8 {
                    crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
                }
            }
            png.extend((!crc).to_be_bytes());
        }
        let mut raw = Vec::with_capacity(self.px.len() + self.h);
        for row in self.px.chunks(self.w * 3) {
            raw.push(0); // this row is not filtered
            raw.extend(row);
        }
        let mut data = vec![0x78, 0x01]; // zlib
        let blocks = raw.chunks(0xFFFF).count();
        for (i, block) in raw.chunks(0xFFFF).enumerate() {
            data.push((i + 1 == blocks) as u8); // last block?
            data.extend((block.len() as u16).to_le_bytes());
            data.extend((!(block.len() as u16)).to_le_bytes());
            data.extend(block);
        }
        let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), &v| {
            ((a + v as u32) % 65521, (b + a + v as u32) % 65521)
        });
        data.extend((b << 16 | a).to_be_bytes()); // Adler-32 of the pixels
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut header = Vec::new();
        header.extend((self.w as u32).to_be_bytes());
        header.extend((self.h as u32).to_be_bytes());
        header.extend([8, 2, 0, 0, 0]); // 8 bits a channel, RGB
        chunk(&mut png, b"IHDR", &header);
        chunk(&mut png, b"IDAT", &data);
        chunk(&mut png, b"IEND", &[]);
        png
    }
}

const RED: [u8; 3] = [255, 0, 0];
const FAINT: [u8; 3] = [150, 120, 120];
const GREEN: [u8; 3] = [0, 255, 0];
const WHITE: [u8; 3] = [255, 255, 255];

/// The shot with the gaps the frame was placed by (red), other bright bands that were
/// looked at and not used (faint), the frame's edges and center (green) and the image
/// center (white) drawn on it.
pub fn annotate(img: &Gray, d: &Detection) -> Rgb {
    let px = img
        .px
        .iter()
        .flat_map(|&v| [(v.clamp(0.0, 1.0) * 255.0) as u8; 3])
        .collect();
    let mut rgb = Rgb {
        w: img.w,
        h: img.h,
        px,
    };
    let center = img.w as f64 / 2.0;
    let frame = match (d.offset_px, d.frame_width_px) {
        (Some(offset), Some(width)) if width != 0.0 => Some((center + offset, width / 2.0)),
        _ => None,
    };
    for &(x0, x1) in &d.gaps {
        // used: one of the frame's edges is at this run's edge, or (a wide run) inside it
        let used = frame.is_some_and(|(frame_center, half)| {
            [frame_center - half, frame_center + half]
                .iter()
                .any(|&x| x0 as f64 - 2.0 <= x && x <= x1 as f64 + 2.0)
        });
        rgb.outline(
            x0 as i64,
            x1 as i64,
            if used { RED } else { FAINT },
            if used { 2 } else { 1 },
        );
    }
    rgb.vertical_line(center, WHITE, 1);
    if let Some((frame_center, half)) = frame {
        rgb.vertical_line(frame_center - half, GREEN, 1);
        rgb.vertical_line(frame_center + half, GREEN, 1);
        rgb.vertical_line(frame_center, GREEN, 2);
    }
    rgb
}

/// `img` shrunk to `width` pixels wide at most, each pixel the mean of those it covers,
/// as 8-bit levels: its width, its height and its levels.
fn shrink(img: &Gray, width: usize) -> (usize, usize, Vec<u8>) {
    let scale = (img.w as f64 / width.max(1) as f64).max(1.0);
    let w = ((img.w as f64 / scale).round() as usize).max(1);
    let h = ((img.h as f64 / scale).round() as usize).max(1);
    // the source columns or rows one of `n` covers out of `total`
    let span = |i: usize, n: usize, total: usize| {
        let from = i * total / n;
        (from, ((i + 1) * total / n).max(from + 1).min(total))
    };
    let mut levels = Vec::with_capacity(w * h);
    for y in 0..h {
        let (y0, y1) = span(y, h, img.h);
        for x in 0..w {
            let (x0, x1) = span(x, w, img.w);
            let sum: f32 = (y0..y1)
                .map(|r| img.row(r)[x0..x1].iter().sum::<f32>())
                .sum();
            let mean = sum / ((y1 - y0) * (x1 - x0)) as f32;
            levels.push((mean.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    (w, h, levels)
}

/// A small JPEG of `img`, `width` pixels wide at most: the filmstrip's picture of a frame.
pub fn thumbnail(img: &Gray, width: usize) -> Result<Vec<u8>> {
    let (w, h, levels) = shrink(img, width);
    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, 80)
        .encode(&levels, w as u16, h as u16, jpeg_encoder::ColorType::Luma)
        .map_err(|e| Error::Io(std::io::Error::other(e)))?;
    Ok(jpeg)
}

/// Lift, nudge forward, lower; then the same backwards. The film ends where it started.
pub fn transport_test(arduino: &mut Arduino) -> Result<()> {
    arduino.move_steps(NUDGE_STEPS)?;
    arduino.move_steps(-NUDGE_STEPS)
}

/// The files a scan of `frames` frames from number `start` would write that are already
/// there. Capitals don't count: on Windows and macOS, `Paris_01.RAF` replaces `paris_01.raf`.
pub fn existing_files(out: &Path, name: &str, start: u32, frames: u32) -> Vec<PathBuf> {
    let prefix = format!("{name}_").to_lowercase();
    let numbers = start..start.saturating_add(frames);
    let in_the_way = |file: &str| {
        let file = file.to_lowercase();
        let Some((number, extension)) = file
            .strip_prefix(&prefix)
            .and_then(|rest| rest.split_once('.'))
        else {
            return false;
        };
        !extension.is_empty()
            && number
                .parse::<u32>()
                .is_ok_and(|n| numbers.contains(&n) && number == format!("{n:02}"))
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(out)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| in_the_way(&entry.file_name().to_string_lossy()))
        .map(|entry| entry.path())
        .collect();
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Polarity::Negative;
    use crate::testing::rig::{Rig, RigSpec};
    use crate::testing::synth::{roll, strip_1024};
    use crate::testing::tmp_dir;

    fn calibrate_rig_warning(rig: &mut Rig, format: &str) -> Result<(Calibration, Option<String>)> {
        calibrate(
            &mut rig.camera,
            &mut rig.arduino,
            Negative,
            Some(format),
            CAL_STEPS,
        )
    }

    fn calibrate_rig(rig: &mut Rig, format: &str) -> Result<Calibration> {
        calibrate_rig_warning(rig, format).map(|(cal, _)| cal)
    }

    /// A rig loaded with `format` film, seen through a window `height` rows tall (the
    /// frame's height), with the motor's scale 3% under what the height says.
    fn windowed_rig(format: &str, height: usize) -> Rig {
        let f = formats::by_name(format).unwrap();
        let px_per_mm = height as f64 / f.height_mm;
        let top = (768 - height) / 2;
        Rig::new(RigSpec {
            px_per_step: 0.97 * px_per_mm / f.steps_per_mm,
            pitch_steps: f.pitch_steps(),
            frame_px: f.frame_mm * px_per_mm,
            window_rows: Some((top, top + height)),
            ..Default::default()
        })
    }

    #[test]
    fn frame_width_comes_from_the_film_s_height_and_the_format_s_shape() {
        // The window is as tall as the picture: 24 mm on 35mm film. 528 px for 24 mm is
        // 22 px a mm, where the motor's scale says 3% less: the height is what is seen.
        let width = |format: &str, height: usize| {
            let cal = calibrate_rig(&mut windowed_rig(format, height), format).unwrap();
            (cal.frame_width_px.unwrap(), cal.gap_px.unwrap())
        };
        let (frame, gap) = width("35mm", 528);
        assert!((frame - 36.0 * 22.0).abs() <= 2.0, "{frame}");
        assert!((gap - 2.0 * 22.0).abs() <= 0.2, "{gap}");
        // a panoramic frame on the same film: as tall, 65 mm long
        let (frame, _) = width("pano", 264);
        assert!((frame - 65.0 * 11.0).abs() <= 2.0, "{frame}");
        // 120 film is 56 mm tall: 504 px for 56 mm is 9 px a mm, whatever the frame's length
        for (format, mm) in [("6x45", 41.5), ("6x6", 56.0), ("6x7", 69.5), ("6x9", 84.0)] {
            let (frame, _) = width(format, 504);
            assert!((frame - mm * 9.0).abs() <= 2.0, "{format}: {frame}");
        }
    }

    #[test]
    fn height_that_disagrees_with_the_motor_s_scale_stands_with_a_warning() {
        // A window 300 px tall makes 35mm film 12.5 px a mm, when the motor says 21.4: the
        // film slipped, or the window isn't made to the frame's height. Frames are looked for
        // at the width the height gives, being what the picture shows, and the calibration
        // says that the two disagree.
        let mut rig = Rig::new(RigSpec {
            window_rows: Some((234, 534)),
            ..Default::default()
        });
        let (cal, warning) = calibrate_rig_warning(&mut rig, "35mm").unwrap();
        let frame = cal.frame_width_px.unwrap();
        assert!((frame - 36.0 * 300.0 / 24.0).abs() <= 3.0, "{frame}");
        assert!(warning.is_some());
        // 3% apart: nothing to say
        let (_, warning) = calibrate_rig_warning(&mut windowed_rig("35mm", 528), "35mm").unwrap();
        assert_eq!(warning, None);
    }

    #[test]
    fn film_base_is_measured_in_a_blank_frame_or_a_gap_picked_by_hand() {
        // frame 0 is unexposed: bare base from one side of the picture to the other
        let mut rig = Rig::new(RigSpec {
            blank: &[0],
            n_frames: 1,
            ..Default::default()
        });
        let base = film_base(&mut rig.camera, Negative, None).unwrap();
        assert!((base.level - 0.9).abs() < 0.01 && base.profile.is_some());
        // a frame with a picture in it: only the gap beside it will do
        let mut rig = Rig::new(RigSpec::default());
        let err = film_base(&mut rig.camera, Negative, None).unwrap_err();
        assert!(err.to_string().contains("not a blank frame"), "{err}");
        let gap = (900, 920, 200, 560); // right of the frame, which ends at 898
        let base = film_base(&mut rig.camera, Negative, Some(gap)).unwrap();
        assert!((base.level - 0.9).abs() < 0.01 && base.profile.is_none());
        let err = film_base(&mut rig.camera, Negative, Some((400, 440, 200, 560))).unwrap_err();
        assert!(err.to_string().contains("not all bare film"), "{err}");
    }

    #[test]
    fn calibrate_records_format() {
        let cal = calibrate_rig(&mut Rig::new(RigSpec::default()), "6x7").unwrap();
        assert_eq!(cal.format.as_deref(), Some("6x7"));
        assert!((cal.px_per_step - 0.5).abs() <= 0.02);
    }

    #[test]
    fn calibrate_is_not_fooled_by_what_the_rig_loses() {
        // The motor test ends backwards: the next steps forwards first take up the play and
        // move nothing. And the real scanner loses about 14 steps at the start of every move,
        // even forwards after forwards, on top of 45 or so on turning round.
        for (slop, dead) in [(6, 0), (45, 0), (45, 14)] {
            let mut rig = Rig::new(RigSpec {
                slop,
                dead,
                ..Default::default()
            });
            transport_test(&mut rig.arduino).unwrap();
            let start = rig.state().film_pos;
            let cal = calibrate_rig(&mut rig, "35mm").unwrap();
            assert!(
                (cal.px_per_step - 0.5).abs() <= 0.005,
                "{}",
                cal.px_per_step
            );
            assert!(
                (cal.play_steps.unwrap() - slop).abs() <= 4,
                "{:?}",
                cal.play_steps
            );
            assert!(
                (cal.dead_steps.unwrap() - dead).abs() <= 4,
                "{:?}",
                cal.dead_steps
            );
            assert_eq!(
                cal.play().backlash,
                (cal.play_steps.unwrap() * 3 / 2).max(30)
            );
            // the film is left about where it was (what the first move lost isn't known)...
            let moved = rig.state().film_pos - start;
            assert!(moved.abs() <= 110.0, "{moved}");
            // ...and a move now takes it as far as asked, to within what calibration can measure
            let before = rig.state().film_pos;
            rig.arduino.move_settled(40, cal.play()).unwrap();
            assert!((rig.state().film_pos - before - 40.0).abs() <= 4.0);
            rig.arduino.move_settled(-40, cal.play()).unwrap();
            assert!((rig.state().film_pos - before).abs() <= 4.0);
        }
    }

    #[test]
    fn calibrate_takes_the_frame_and_gap_widths_from_the_format() {
        // A whole frame is in view and measures 772 px, but what is measured in the picture
        // isn't trusted (on a thin negative it can be anything): 36 mm and 2 mm at the scale.
        let cal = calibrate_rig(&mut Rig::new(RigSpec::default()), "35mm").unwrap();
        let px_per_mm = cal.px_per_step * formats::SPROCKET;
        assert!((cal.frame_width_px.unwrap() - 36.0 * px_per_mm).abs() < 1e-9);
        assert!((cal.gap_px.unwrap() - 2.0 * px_per_mm).abs() < 1e-9);
        assert!((cal.frame_width_px.unwrap() - 772.0).abs() <= 12.0);
    }

    #[test]
    fn calibrate_refuses_tiny_shift() {
        let mut rig = Rig::new(RigSpec {
            px_per_step: 0.0,
            ..Default::default()
        });
        let err = calibrate_rig(&mut rig, "35mm").unwrap_err();
        assert!(matches!(err, Error::Calibration(_)));
        assert_eq!(
            err.to_string(),
            "The picture only moved 0.0 px for 200 motor steps. Is film loaded and the motor turning? \
             Calibration not saved."
        );
    }

    /// A camera that hands back the pictures it was given, in turn.
    struct Shots(Vec<Gray>);

    impl Camera for Shots {
        fn preview(&mut self) -> Result<Gray> {
            Ok(self.0.remove(0))
        }
        fn capture(&mut self, _stem: &Path) -> Result<Vec<PathBuf>> {
            unreachable!()
        }
    }

    #[test]
    fn calibrate_works_out_the_frame_width_when_no_frame_is_whole() {
        // The pressure frame hides the gaps of a centered frame: calibration never sees a
        // whole frame, so the width comes from the format and the measured scale instead.
        let a = strip_1024(&[(250, 350)]); // one gap only: no whole frame
        let mut camera = Shots(vec![a.clone(), roll(&a, 90), roll(&a, 380), roll(&a, 300)]); // 200 steps: 90 px. 600 more: 290 px. So 0.5 px a step, and 20 steps lost each
        // time. 200 back: 80 px, 40 steps short.
        let mut rig = Rig::new(RigSpec::default());
        let (cal, _) = calibrate(
            &mut camera,
            &mut rig.arduino,
            Negative,
            Some("35mm"),
            CAL_STEPS,
        )
        .unwrap();
        let format = formats::by_name("35mm").unwrap();
        let expected = 0.5 * format.steps_per_mm * format.frame_mm;
        assert!((cal.px_per_step - 0.5).abs() <= 0.01);
        assert!((cal.frame_width_px.unwrap() / expected - 1.0).abs() <= 0.02);
        assert_eq!((cal.dead_steps, cal.play_steps), (Some(20), Some(40)));
        // it must be saveable
        let path = tmp_dir().join("calibration.json");
        cal.save(&path).unwrap();
        assert!((Calibration::load(&path).unwrap().px_per_step - 0.5).abs() <= 0.01);
    }

    #[test]
    fn calibrate_without_a_format_or_a_whole_frame_leaves_the_width_out() {
        let a = strip_1024(&[(250, 350)]);
        let mut camera = Shots(vec![a.clone(), roll(&a, 90), roll(&a, 380), roll(&a, 300)]);
        let mut rig = Rig::new(RigSpec::default());
        let (cal, _) = calibrate(&mut camera, &mut rig.arduino, Negative, None, CAL_STEPS).unwrap();
        assert_eq!((cal.frame_width_px, cal.format), (None, None));
    }

    #[test]
    fn calibrate_refuses_a_long_move_that_goes_no_further_than_the_short_one() {
        // 90 px for 200 steps, then 90 px again for 600: the film slips, or the motor stalls
        let a = strip_1024(&[(250, 350)]);
        let mut camera = Shots(vec![a.clone(), roll(&a, 90), roll(&a, 180)]);
        let mut rig = Rig::new(RigSpec::default());
        let err = calibrate(&mut camera, &mut rig.arduino, Negative, None, CAL_STEPS).unwrap_err();
        assert!(
            err.to_string()
                .starts_with("The picture only moved 90.0 px for 600 motor steps."),
            "{err}"
        );
    }

    #[test]
    fn transport_test_moves_forward_then_back() {
        let mut rig = Rig::new(RigSpec::default());
        transport_test(&mut rig.arduino).unwrap();
        assert_eq!(rig.state().moves, [20, -20]);
        assert_eq!(rig.arduino.position, 0);
    }

    #[test]
    fn test_shot_returns_image_and_detection() {
        let mut rig = Rig::new(RigSpec::default());
        let cal = Calibration {
            px_per_step: 0.5,
            frame_width_px: Some(772.0),
            format: None,
            gap_px: None,
            play_steps: None,
            dead_steps: None,
            source: None,
            film_base: None,
            film: None,
            reversed: false,
        };
        let (img, d) = test_shot(&mut rig.camera, Negative, Some(&cal)).unwrap();
        assert_eq!((img.w, img.h, d.status), (1024, 768, Status::Ok));
    }

    #[test]
    fn annotate_tells_the_gaps_used_from_the_others() {
        let img = strip_1024(&[(0, 80), (300, 320), (944, 1024)]); // (300, 320): a stripe in the picture
        let out = annotate(&img, &detect_frame(&img, Negative, Some(864.0), None));
        let y = img.h / 2;
        assert_eq!(out.pixel(0, y), RED); // the frame's gaps: red
        assert_eq!(out.pixel(1023, y), RED);
        assert_eq!(out.pixel(300, y), FAINT); // the stripe: faint, all round
        assert_eq!(out.pixel(319, y), FAINT);
        assert_eq!(out.pixel(310, 0), FAINT);
        assert_eq!(out.pixel(310, img.h - 1), FAINT);
        assert_ne!(out.pixel(310, y), FAINT);
        assert_eq!(out.pixel(80, y), GREEN); // the frame's edges: green, one pixel wide
        assert_eq!(out.pixel(79, y), RED);
        assert_eq!(out.pixel(944, y), GREEN);
        assert_eq!(out.pixel(512, y), GREEN); // the frame's center, over the image's
    }

    #[test]
    fn annotate_keeps_the_size_and_makes_a_jpeg() {
        let mut rig = Rig::new(RigSpec::default());
        let img = rig.camera.preview().unwrap();
        let out = annotate(&img, &detect_frame(&img, Negative, None, None));
        assert_eq!((out.w, out.h, out.px.len()), (1024, 768, 1024 * 768 * 3));
        assert_eq!(out.to_jpeg(85).unwrap()[..2], [0xff, 0xd8]);
    }

    #[test]
    fn annotate_draws_on_the_picture_as_it_was() {
        let img = Gray {
            w: 64,
            h: 8,
            px: vec![0.5; 64 * 8],
        };
        let out = annotate(&img, &detect_frame(&img, Negative, None, None));
        assert_eq!(out.pixel(5, 4), [127; 3]);
        assert_eq!(out.pixel(32, 4), WHITE); // the picture's middle
    }

    #[test]
    fn annotate_draws_a_frame_off_center_where_it_is() {
        let img = Gray {
            w: 1024,
            h: 8,
            px: vec![0.5; 1024 * 8],
        };
        // a frame 300 px wide, from column 140 to 440, between two gaps; two more
        // stripes, near its edges but not at them
        let found = Detection {
            status: Status::Ok,
            offset_px: Some(-222.0),
            frame_width_px: Some(300.0),
            gaps: vec![(60, 80), (100, 140), (440, 480), (700, 720)],
        };
        let out = annotate(&img, &found);
        let at = |x| out.pixel(x, 4);
        assert_eq!([at(140), at(290), at(440)], [GREEN; 3]);
        assert_eq!(at(512), WHITE);
        assert_eq!([at(100), at(479)], [RED; 2]);
        assert_eq!([at(60), at(700)], [FAINT; 2]);
        // a frame of no width is no frame
        let none = Detection {
            offset_px: Some(0.0),
            frame_width_px: Some(0.0),
            gaps: vec![],
            ..found
        };
        assert_eq!(annotate(&img, &none).pixel(512, 4), WHITE);
    }

    #[test]
    fn a_png_of_one_red_pixel_is_the_one_every_reader_knows() {
        let png = Rgb {
            w: 1,
            h: 1,
            px: vec![255, 0, 0],
        }
        .to_png();
        assert_eq!(png[..8], *b"\x89PNG\r\n\x1a\n");
        // the header and its checksum, as in any 1 x 1 RGB picture
        assert_eq!(
            png[8..33],
            *b"\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0\x90\x77\x53\xde"
        );
        // the pixels: one stored block of the row's 4 bytes (filter 0, then red), and
        // their Adler-32 (a = 1 + 255 = 0x100, b = 1 + 256 * 3 = 0x301)
        assert_eq!(png[33..41], *b"\0\0\0\x0fIDAT");
        assert_eq!(
            png[41..56],
            [
                0x78, 0x01, 1, 4, 0, 0xfb, 0xff, 0, 255, 0, 0, 0x03, 0x01, 0x01, 0x00
            ]
        );
        // the end, with the checksum every PNG ends on
        assert_eq!(png[60..], *b"\0\0\0\0IEND\xae\x42\x60\x82");
    }

    #[test]
    fn a_png_larger_than_a_stored_block_is_cut_in_two() {
        // 200 rows of 1 + 600 bytes: 120200, one block of 65535 and one of 54665
        let png = Rgb {
            w: 200,
            h: 200,
            px: vec![7; 200 * 200 * 3],
        }
        .to_png();
        let data = &png[41..];
        assert_eq!(data[2..7], [0, 0xff, 0xff, 0, 0]); // not the last
        let second = 7 + 65535;
        assert_eq!(
            data[second..second + 5],
            [1, 0x89, 0xd5, 0x76, 0x2a] // the last: 54665 = 0xd589
        );
    }

    #[test]
    fn existing_files_with_brackets_in_the_name() {
        let out = tmp_dir();
        for name in [
            "Paris [2024]_01.RAF",
            "Paris [2024]_04.RAF",
            "Paris [2024]_011.RAF",
            "Paris_02.RAF",
        ] {
            std::fs::write(out.join(name), b"x").unwrap();
        }
        assert_eq!(
            existing_files(&out, "Paris [2024]", 1, 3),
            [out.join("Paris [2024]_01.RAF")]
        );
        assert!(existing_files(&out.join("missing"), "roll", 1, 3).is_empty());
    }

    #[test]
    fn existing_files_whatever_their_capitals_and_the_length_of_their_number() {
        let out = tmp_dir();
        for name in [
            "paris_09.RAF",
            "Paris_10.jpg",
            "PARIS_100.raf",
            "paris_8.raf",
        ] {
            std::fs::write(out.join(name), b"x").unwrap();
        }
        assert_eq!(
            existing_files(&out, "Paris", 8, 3),
            [out.join("Paris_10.jpg"), out.join("paris_09.RAF")]
        );
        assert_eq!(
            existing_files(&out, "Paris", 99, 2),
            [out.join("PARIS_100.raf")]
        );
    }

    #[test]
    fn a_thumbnail_averages_what_each_of_its_pixels_covers() {
        // 6 × 2: black, grey, white in pairs of columns, shrunk to 3 wide
        let img = Gray {
            w: 6,
            h: 2,
            px: [0.0, 0.0, 0.4, 0.6, 1.0, 1.0].repeat(2),
        };
        assert_eq!(shrink(&img, 3), (3, 1, vec![0, 128, 255]));
        // never grown: a picture narrower than asked stays as it is
        assert_eq!(
            shrink(&img, 600),
            (6, 2, [0, 0, 102, 153, 255, 255].repeat(2))
        );
        assert!(thumbnail(&img, 3).unwrap().starts_with(&[0xFF, 0xD8]));
    }
}

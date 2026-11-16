//! What the scanner can do, shared by the command line and the app.
use std::path::{Path, PathBuf};

use crate::arduino::{Arduino, TAKE_UP_STEPS};
use crate::camera::{Camera, files_of};
use crate::centering::Calibration;
use crate::detect::{Detection, Polarity, Status, detect_frame, measure_shift};
use crate::formats;
use crate::{Error, Gray, Result};

pub const MIN_CAL_SHIFT_PX: f64 = 10.0;
pub const CAL_STEPS: i64 = 200; // how far calibration moves the film between its two shots
pub const NUDGE_STEPS: i64 = 20; // same as the firmware's + / - (about 0.5 mm of film)

/// How far the picture moved between two shots. Measured on the whole picture; a frame
/// found whole in both, at the same width, is the same film seen twice and is more exact
/// than that under an uneven backlight.
fn shift_between(a: &Gray, b: &Gray, polarity: Polarity) -> f64 {
    let (da, db) = (
        detect_frame(a, polarity, None, None),
        detect_frame(b, polarity, None, None),
    );
    match (
        da.status,
        da.offset_px,
        da.frame_width_px,
        db.status,
        db.offset_px,
        db.frame_width_px,
    ) {
        (Status::Ok, Some(before), Some(wa), Status::Ok, Some(after), Some(wb))
            if (wa - wb).abs() <= 2.0 =>
        {
            after - before
        }
        _ => measure_shift(a, b),
    }
}

/// Measure how far the picture moves per motor step, for the format being scanned, and how
/// much play there is between the motor and the film.
pub fn calibrate(
    camera: &mut dyn Camera,
    arduino: &mut Arduino,
    polarity: Polarity,
    format: Option<&str>,
    steps: i64,
) -> Result<Calibration> {
    // Forwards first, further than any play in the gears and the sprocket: if the film last
    // moved backwards (the motor test ends that way), the first steps forwards move nothing,
    // and the scale would come out too small (5 to 11% on the real scanner).
    arduino.move_steps(TAKE_UP_STEPS)?;
    let a = camera.preview()?;
    arduino.move_steps(steps)?;
    let b = camera.preview()?;
    let shift = shift_between(&a, &b, polarity);
    if shift.abs() < MIN_CAL_SHIFT_PX {
        return Err(Error::Calibration(format!(
            "The picture only moved {shift:.1} px for {steps} motor steps. \
             Is film loaded and the motor turning? Calibration not saved."
        )));
    }
    let px_per_step = shift / steps as f64;

    // The same distance backwards: what the picture comes back short of it is the play.
    arduino.move_steps(-steps)?;
    let c = camera.preview()?;
    let came_back = (shift_between(&b, &c, polarity) / px_per_step).abs();
    let play_steps = (steps as f64 - came_back)
        .round_ties_even()
        .clamp(0.0, steps as f64) as i64;
    // Leave the play taken up, as every move of a scan does.
    arduino.move_steps(-TAKE_UP_STEPS)?;
    arduino.move_steps(TAKE_UP_STEPS)?;

    let (frame_width_px, gap_px) = match format.and_then(formats::by_name) {
        // The format says how wide a frame and a gap are; the scale just measured turns that
        // into pixels. A width measured in the picture isn't trusted over it: on a thin
        // negative the two "gaps" it was measured between can be anything bright.
        Some(f) => {
            let px_per_mm = px_per_step.abs() * f.steps_per_mm;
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
    Ok(Calibration {
        px_per_step,
        frame_width_px,
        format: format.map(String::from),
        gap_px,
        play_steps: Some(play_steps),
    })
}

pub fn test_shot(
    camera: &mut dyn Camera,
    polarity: Polarity,
    cal: Option<&Calibration>,
) -> Result<(Gray, Detection)> {
    let img = camera.preview()?;
    let detection = detect_frame(
        &img,
        polarity,
        cal.and_then(|c| c.frame_width_px),
        cal.and_then(|c| c.gap_px),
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

/// Lift, nudge forward, lower; then the same backwards. The film ends where it started.
pub fn transport_test(arduino: &mut Arduino) -> Result<()> {
    arduino.move_steps(NUDGE_STEPS)?;
    arduino.move_steps(-NUDGE_STEPS)
}

/// The files a scan of `frames` frames from number `start` would write that are already there.
pub fn existing_files(out: &Path, name: &str, start: u32, frames: u32) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = (start..start.saturating_add(frames))
        .flat_map(|n| files_of(&out.join(format!("{name}_{n:02}"))))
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

    fn calibrate_rig(rig: &mut Rig, format: &str) -> Result<Calibration> {
        calibrate(
            &mut rig.camera,
            &mut rig.arduino,
            Negative,
            Some(format),
            CAL_STEPS,
        )
    }

    #[test]
    fn calibrate_records_format() {
        let cal = calibrate_rig(&mut Rig::new(RigSpec::default()), "6x7").unwrap();
        assert_eq!(cal.format.as_deref(), Some("6x7"));
        assert!((cal.px_per_step - 0.5).abs() <= 0.02);
    }

    #[test]
    fn calibrate_is_not_fooled_by_the_play_in_the_gears() {
        // The motor test ends backwards: the next steps forwards first take up the play and
        // move nothing, which used to make the scale too small. The real scanner has more
        // play than the 30 steps a correction took up.
        for slop in [6, 45] {
            let mut rig = Rig::new(RigSpec {
                slop,
                ..Default::default()
            });
            transport_test(&mut rig.arduino).unwrap();
            let cal = calibrate_rig(&mut rig, "35mm").unwrap();
            assert!(
                (cal.px_per_step - 0.5).abs() <= 0.005,
                "{}",
                cal.px_per_step
            );
            assert!(
                (cal.play_steps.unwrap() - slop).abs() <= 1,
                "{:?}",
                cal.play_steps
            );
            assert_eq!(cal.backlash(), (cal.play_steps.unwrap() * 3 / 2).max(30));
            // the film is left with the play taken up: the next steps forwards all count
            let before = rig.state().film_pos;
            rig.arduino.move_steps(10).unwrap();
            assert_eq!(rig.state().film_pos - before, 10.0);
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
        let mut camera = Shots(vec![a.clone(), roll(&a, 100), roll(&a, 10)]); // 200 steps later, 100 px further; back again, 10 px short
        let mut rig = Rig::new(RigSpec::default());
        let cal = calibrate(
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
        assert_eq!(cal.play_steps, Some(20)); // 10 px short at 0.5 px a step
        // it must be saveable
        let path = tmp_dir().join("calibration.json");
        cal.save(&path).unwrap();
        assert!((Calibration::load(&path).unwrap().px_per_step - 0.5).abs() <= 0.01);
    }

    #[test]
    fn calibrate_without_a_format_or_a_whole_frame_leaves_the_width_out() {
        let a = strip_1024(&[(250, 350)]);
        let mut camera = Shots(vec![a.clone(), roll(&a, 100), roll(&a, 10)]);
        let mut rig = Rig::new(RigSpec::default());
        let cal = calibrate(&mut camera, &mut rig.arduino, Negative, None, CAL_STEPS).unwrap();
        assert_eq!((cal.frame_width_px, cal.format), (None, None));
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
        assert_eq!(out.pixel(300, y), FAINT); // the stripe: faint
        assert_eq!(out.pixel(80, y), GREEN); // the frame's edges: green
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
}

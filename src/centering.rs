//! Center each frame from the camera preview, and learn the camera's frame spacing.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::arduino::{Arduino, BACKLASH, Play};
use crate::camera::{ANALYSIS_WIDTH, Camera};
use crate::detect::{
    Detection, FilmBase, Polarity, Status, base_out_of_date, detect_frame, detect_frame_with,
    learn_base,
};
use crate::formats::Format;
use crate::image::load_shot;
use crate::{Gray, Result};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    pub px_per_step: f64, // preview pixels the strip moves per motor step (signed)
    #[serde(default)]
    pub frame_width_px: Option<f64>, // frame width in the preview, for half-visible frames
    #[serde(default)]
    pub format: Option<String>, // the format it was made for (35mm, 6x7...)
    #[serde(default)]
    pub gap_px: Option<f64>, // width of the gap between two frames in the preview
    #[serde(default)]
    pub play_steps: Option<i64>, // steps the motor turns before the film follows, on reversing
    #[serde(default)]
    pub dead_steps: Option<i64>, // ...and at the start of a move in the same direction as the last
    #[serde(default)]
    pub source: Option<String>, // what the pixels were measured in: "live" (the live view) or "shot"
    /// The film's bare base, as measured at the start of this calibration (an unexposed
    /// frame, or a gap picked by hand). `None`: it wasn't, and is learned from the gaps of
    /// the frames found as a scan goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub film_base: Option<FilmBase>,
    /// The roll this calibration was made for: one is made for each film.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub film: Option<String>,
    /// Made with the motor turned the other way (`Arduino::reversed`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
}

/// What a camera looks at the film through, as a calibration records it.
pub fn source_of(camera: &dyn Camera) -> &'static str {
    if camera.live().is_some() {
        "live"
    } else {
        "shot"
    }
}

impl Calibration {
    /// What this rig loses between the motor and the film. A move backwards overshoots by
    /// half as much again as the play measured.
    pub fn play(&self) -> Play {
        Play {
            backlash: self
                .play_steps
                .map_or(BACKLASH, |play| (play * 3 / 2).max(BACKLASH)),
            dead_start: self.dead_steps.unwrap_or(0),
        }
    }

    /// This calibration for a motor that turns the other way, or not (`reversed`). The
    /// same steps then move the picture as far, the other way: only the sign of
    /// `px_per_step` changes, so turning the motor round needs no new calibration.
    pub fn facing(mut self, reversed: bool) -> Calibration {
        if self.reversed != reversed {
            self.px_per_step = -self.px_per_step;
            self.reversed = reversed;
        }
        self
    }

    /// Whether it was measured the way the film is looked at now: through the live view
    /// (`live`) or in real shots. One made before there was a live view was made in shots.
    pub fn fits(&self, live: bool) -> bool {
        (self.source.as_deref() == Some("live")) == live
    }

    /// What to tell someone whose calibration doesn't fit the camera as it is used now.
    /// Whether it was made for the roll called `film`: every film gets its own, for its
    /// frames' exact width and its own base.
    pub fn is_for(&self, film: &str) -> bool {
        self.film.as_deref() == Some(film)
    }

    pub fn misfit(live: bool) -> String {
        format!(
            "Calibrate again: the camera is now used {} its live view",
            if live { "with" } else { "without" }
        )
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::files::write_whole(path, |file| Ok(serde_json::to_writer_pretty(file, self)?))
    }

    pub fn load(path: &Path) -> std::io::Result<Calibration> {
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CenterStatus {
    Centered,
    Uncertain,
    Empty,
    Failed,
}

#[derive(Clone, Debug)]
pub struct CenterResult {
    pub status: CenterStatus,
    pub detection: Detection,
    pub corrections: u32,
    pub image: Gray, // the last preview analysed
    pub off_px: f64, // how far the frame was left from where it was wanted
}

pub const MAX_OFFSET_PX: f64 = 4.0; // centering tolerance
pub const MAX_CORRECTIONS: u32 = 4; // moves tried on one frame before giving up on centering it
pub const RETAKE_PX: f64 = 2.0 * MAX_OFFSET_PX; // a photo found further off-center than this is taken again
pub const MOSTLY_BARE: f64 = 0.7; // frame not found and this share of the view is bare film: nothing here
// (thin negatives stay under 0.45; past the strip's end is ~0.85)

fn bare_share(result: &CenterResult) -> f64 {
    let bare: usize = result.detection.gaps.iter().map(|(s, e)| e - s).sum();
    bare as f64 / result.image.w as f64
}

/// Moves the film until the frame's center is `target_px` from the middle of the preview
/// (0 unless the photos are known to come out shifted from the preview).
pub fn center_frame(
    camera: &mut dyn Camera,
    arduino: &mut Arduino,
    cal: &Calibration,
    polarity: Polarity,
    play: Play,
    target_px: f64,
    base: Option<&FilmBase>,
) -> Result<CenterResult> {
    let mut corrections = 0;
    loop {
        let image = camera.preview()?;
        let detection = detect_frame_with(&image, polarity, cal.frame_width_px, cal.gap_px, base);
        let offset = detection.offset_px.map_or(0.0, |found| found - target_px);
        let status = match detection.status {
            Status::Empty => CenterStatus::Empty,
            Status::None => CenterStatus::Failed,
            Status::Ok if offset.abs() <= MAX_OFFSET_PX => CenterStatus::Centered,
            _ if offset.abs() <= MAX_OFFSET_PX || corrections == MAX_CORRECTIONS => {
                CenterStatus::Uncertain
            }
            _ => {
                arduino.move_settled((-offset / cal.px_per_step).round_ties_even() as i64, play)?;
                corrections += 1;
                continue;
            }
        };
        return Ok(CenterResult {
            status,
            detection,
            corrections,
            image,
            off_px: offset,
        });
    }
}

/// Where the frame is in a photo just taken, in pixels from its middle at the size
/// previews are analysed at. `None` when the photo has no JPEG, or the frame isn't found
/// in it with both its edges: only a sure answer is worth acting on.
fn frame_in_photo(files: &[PathBuf], job: &ScanJob) -> Option<f64> {
    let jpeg = files.iter().find(|file| {
        file.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"))
    })?;
    let photo = load_shot(jpeg, ANALYSIS_WIDTH).ok()?;
    let seen = detect_frame(&photo, job.polarity, job.cal.frame_width_px, job.cal.gap_px);
    seen.offset_px.filter(|_| seen.status == Status::Ok)
}

/// How far the photos come out from where the live view showed the frame, learned from
/// the photos themselves: the median of the last few differences.
#[derive(Default)]
pub struct PhotoShift(Vec<f64>);

impl PhotoShift {
    const WINDOW: usize = 5;

    pub fn record(&mut self, px: f64) {
        self.0.push(px);
        let extra = self.0.len().saturating_sub(Self::WINDOW);
        self.0.drain(..extra);
    }

    pub fn px(&self) -> f64 {
        let mut sorted = self.0.clone();
        sorted.sort_by(f64::total_cmp);
        match sorted.len() {
            0 => 0.0,
            n if n % 2 == 1 => sorted[n / 2],
            n => (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0,
        }
    }
}

/// Steps between two centered frames, learned from the strip itself.
pub struct PitchTracker {
    initial: i64,
    records: Vec<i64>,
}

impl PitchTracker {
    const WINDOW: usize = 5; // centered frames the pitch is taken from
    const MAX_DEV: f64 = 0.25; // a spacing further than this from the format's is a slip, not the pitch

    pub fn new(initial_steps: i64) -> Self {
        PitchTracker {
            initial: initial_steps,
            records: Vec::new(),
        }
    }

    pub fn record(&mut self, steps: i64) {
        if (steps - self.initial).abs() as f64 <= Self::MAX_DEV * self.initial as f64 {
            self.records.push(steps);
            let extra = self.records.len().saturating_sub(Self::WINDOW);
            self.records.drain(..extra);
        }
    }

    /// The median of the spacings recorded, or the format's pitch before any is.
    pub fn next_steps(&self) -> i64 {
        let mut sorted = self.records.clone();
        sorted.sort_unstable();
        match sorted.len() {
            0 => self.initial,
            n if n % 2 == 1 => sorted[n / 2],
            n => ((sorted[n / 2 - 1] + sorted[n / 2]) as f64 / 2.0).round_ties_even() as i64,
        }
    }
}

/// The film's bare base, learned from the gaps of the frames a scan finds with both their
/// edges, when it wasn't measured at the calibration: the median of the last few.
#[derive(Default)]
pub struct BaseLearner(Vec<FilmBase>);

impl BaseLearner {
    const WINDOW: usize = 5;

    pub fn record(&mut self, seen: FilmBase) {
        self.0.push(seen);
        let extra = self.0.len().saturating_sub(Self::WINDOW);
        self.0.drain(..extra);
    }

    pub fn base(&self) -> Option<FilmBase> {
        let median = |of: fn(&FilmBase) -> f32| {
            let mut values: Vec<f32> = self.0.iter().map(of).collect();
            values.sort_by(f32::total_cmp);
            values[values.len() / 2]
        };
        (!self.0.is_empty()).then(|| FilmBase {
            level: median(|b| b.level),
            grain: median(|b| b.grain),
            profile: None,
        })
    }
}

/// What to scan and where to save it.
pub struct ScanJob<'a> {
    pub cal: &'a Calibration,
    pub format: &'a Format,
    pub frames: u32,
    pub out_dir: &'a Path,
    pub name: &'a str,
    pub polarity: Polarity,
    pub play: Play,
    pub start: u32, // number of the first file
}

/// What to do where a frame should be and there is only bare film, or no film.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bare {
    /// The end of the roll: the scan ends here.
    End,
    /// A frame all the same (a failed or blank one): shot where it is.
    Shoot,
    /// Nothing to keep: looked for one frame further.
    Skip,
}

/// How a scan talks to whoever started it.
pub trait ScanEvents {
    /// Frame `n` can't be found or won't center: the user lines it up with the buttons
    /// (the Arduino's own, or the app's, which move the film through `arduino`).
    /// True to shoot it, false to stop.
    fn ask_manual(&mut self, n: u32, arduino: &mut Arduino) -> bool;
    /// At frame `n` the film shows the base measured at the calibration is not its own
    /// (another film, exposure or lamp since). True to go on with a guess made from each
    /// picture, as without a measure; false to stop, and calibrate again.
    fn confirm_guess(&mut self, _n: u32, _arduino: &mut Arduino) -> bool {
        true
    }
    /// Where frame `n` should be there is only bare film, or no film: the end of the roll,
    /// or a blank or failed frame. `end` is the scanner's guess: nothing was found before
    /// the first frame, or one frame back either. Without anyone to ask, the guess stands.
    fn ask_bare(&mut self, _n: u32, end: bool, _arduino: &mut Arduino) -> Bare {
        if end { Bare::End } else { Bare::Skip }
    }
    fn log(&mut self, text: &str);
    fn should_stop(&self) -> bool {
        false
    }
    fn on_frame(&mut self, _n: u32, _files: &[PathBuf], _result: &CenterResult) {}
}

/// Center, capture, advance, until `job.frames` frames are saved or the strip ends.
/// Files are numbered from `job.start`.
pub fn scan_strip(
    camera: &mut dyn Camera,
    arduino: &mut Arduino,
    job: &ScanJob,
    tracker: &mut PitchTracker,
    events: &mut dyn ScanEvents,
) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(job.out_dir)?;
    let mut saved = Vec::new();
    let mut captured = 0;
    let mut last_pos: Option<i64> = None; // arduino.position at the previous capture
    let mut last_centered = false;
    let mut skipped = 0; // frame positions with nothing on them since the last capture
    let mut clicks = arduino.clicks;
    // Through a live view the frame is centered without a photo, so the photo that is
    // kept is checked: it is what counts. (Without one, the photo kept is the very
    // picture the frame was centered in.)
    let live = camera.live().is_some();
    let mut photo_shift = PhotoShift::default();
    // The film's base: as measured at the calibration, or else learned as the scan goes.
    let mut base = job.cal.film_base.clone();
    let mut measured = base.is_some();
    let mut learner = BaseLearner::default();

    while captured < job.frames {
        let n = job.start + captured;
        if events.should_stop() {
            events.log("stopped");
            break;
        }
        if let Some(last) = last_pos {
            let target = last + tracker.next_steps() * (1 + skipped);
            arduino.move_settled(target - arduino.position, job.play)?;
        }
        let center = |camera: &mut dyn Camera, arduino: &mut Arduino, base: Option<&FilmBase>| {
            center_frame(
                camera,
                arduino,
                job.cal,
                job.polarity,
                job.play,
                -photo_shift.px(),
                base,
            )
        };
        let mut result = center(camera, arduino, base.as_ref())?;
        let stale = |base: &FilmBase| base_out_of_date(&result.image, job.polarity, base);
        if measured && result.status != CenterStatus::Empty && base.as_ref().is_some_and(stale) {
            events.log(&format!(
                "frame {n}: this film is clearer than the base measured at the calibration: \
                 the measure is not this film's"
            ));
            if !events.confirm_guess(n, arduino) || events.should_stop() {
                events.log("stopped");
                break;
            }
            events.log("going on with a guess of the film's base from each picture");
            (base, measured) = (None, false);
            result = center(camera, arduino, None)?;
        }
        if !measured && let Some(seen) = learn_base(&result.image, job.polarity, &result.detection)
        {
            learner.record(seen);
            base = learner.base();
        }
        if arduino.clicks != clicks {
            clicks = arduino.clicks;
            events.log(
                "FRAME button pressed during the scan: the Arduino moved the film a frame by \
                 itself, one frame may have been skipped or shot twice",
            );
        }

        let went_back = last_pos.is_some_and(|last| {
            ((arduino.position - last) as f64) < tracker.next_steps() as f64 / 2.0
        });
        let bare = result.status == CenterStatus::Failed && bare_share(&result) >= MOSTLY_BARE;
        let nothing = result.status == CenterStatus::Empty || bare;
        // shot where it is, as the user put it: no centering's answer stands
        let mut lined_up_by_hand = false;
        if nothing || went_back {
            let end = skipped > 0 || last_pos.is_none();
            // found back where the last frame was: the film went no further, no question
            let answer = match (nothing, end) {
                (true, _) => events.ask_bare(n, end, arduino),
                (false, true) => Bare::End,
                (false, false) => Bare::Skip,
            };
            if events.should_stop() {
                events.log("stopped");
                break;
            }
            match answer {
                Bare::End => {
                    events.log(&format!("frame {n}: no film in view, end of strip"));
                    break;
                }
                Bare::Skip => {
                    events.log(&format!(
                        "frame {n}: nothing here (blank frame?), looking one frame further"
                    ));
                    match last_pos {
                        Some(_) => skipped += 1,
                        // nothing shot yet to count from: one frame on from here
                        None => arduino.move_settled(tracker.next_steps(), job.play)?,
                    }
                    continue;
                }
                Bare::Shoot => {
                    events.log(&format!("frame {n}: only bare film, shot as it is"));
                    lined_up_by_hand = true;
                    camera.preview()?; // the film may have been moved by hand meanwhile
                }
            }
        } else if result.status == CenterStatus::Failed {
            events.log(&format!("frame {n}: frame not found"));
            lined_up_by_hand = true;
        } else if result.status == CenterStatus::Uncertain {
            let off = result.off_px;
            if off.abs() > 4.0 * MAX_OFFSET_PX {
                events.log(&format!(
                    "frame {n}: won't center ({off:+.0} px off); calibration may be stale"
                ));
                lined_up_by_hand = true;
            } else {
                events.log(&format!("frame {n}: only roughly centered ({off:+.0} px)"));
            }
        }
        skipped = 0;
        if lined_up_by_hand && !nothing {
            if !events.ask_manual(n, arduino) || events.should_stop() {
                events.log("stopped");
                break;
            }
            camera.preview()?; // the film was moved by hand: the last shot is stale
        }

        let centered = result.status == CenterStatus::Centered;
        if let (true, true, Some(last)) = (centered, last_centered, last_pos) {
            tracker.record(arduino.position - last);
        }
        let stem = job.out_dir.join(format!("{}_{n:02}", job.name));
        let mut files = camera.capture(&stem)?;
        if let Some(notice) = camera.notice() {
            events.log(&notice);
        }
        // A frame lined up by hand is shot where it was put, and so is one the photo
        // doesn't show clearly: the live view's answer stands.
        if let (true, false, Some(off)) = (live, lined_up_by_hand, frame_in_photo(&files, job)) {
            if let Some(seen) = result.detection.offset_px {
                photo_shift.record(off - seen);
            }
            if off.abs() > RETAKE_PX {
                events.log(&format!(
                    "frame {n}: the photo came out {off:+.0} px off-center, taking it again"
                ));
                for file in &files {
                    let _ = std::fs::remove_file(file);
                }
                arduino.move_settled(
                    (-off / job.cal.px_per_step).round_ties_even() as i64,
                    job.play,
                )?;
                files = camera.capture(&stem)?;
                if let Some(notice) = camera.notice() {
                    events.log(&notice);
                }
            }
        }
        let names: Vec<_> = files
            .iter()
            .filter_map(|f| f.file_name())
            .map(|f| f.to_string_lossy())
            .collect();
        events.log(&format!("frame {n}: saved {}", names.join(", ")));
        events.on_frame(n, &files, &result);
        saved.extend(files);
        captured += 1;
        (last_pos, last_centered) = (Some(arduino.position), centered);
    }

    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Polarity::Negative;
    use crate::formats;
    use crate::testing::rig::{Rig, RigSpec};
    use crate::testing::synth::{roll, strip_1024};
    use crate::testing::tmp_dir;

    fn cal(px_per_step: f64, frame_width_px: f64) -> Calibration {
        Calibration {
            px_per_step,
            frame_width_px: Some(frame_width_px),
            format: None,
            gap_px: None,
            play_steps: None,
            dead_steps: None,
            source: None,
            film_base: None,
            film: None,
            reversed: false,
        }
    }

    fn default_cal() -> Calibration {
        cal(0.5, 772.0)
    }

    fn center(rig: &mut Rig) -> CenterResult {
        center_frame(
            &mut rig.camera,
            &mut rig.arduino,
            &default_cal(),
            Negative,
            Play::UNMEASURED,
            0.0,
            None,
        )
        .unwrap()
    }

    #[test]
    fn centers_offset_frame() {
        let mut rig = Rig::new(RigSpec {
            start_offset_px: 60.0,
            ..Default::default()
        });
        let r = center(&mut rig);
        assert_eq!(r.status, CenterStatus::Centered);
        assert!(rig.state().nearest_offset().abs() <= 4.0);
        assert!(r.corrections <= 3);
    }

    #[test]
    fn backlash_rig_still_converges() {
        let mut rig = Rig::new(RigSpec {
            start_offset_px: -60.0,
            ..Default::default()
        });
        assert_eq!(center(&mut rig).status, CenterStatus::Centered);
        assert!(rig.state().nearest_offset().abs() <= 4.0);
    }

    #[test]
    fn empty_preview() {
        let mut rig = Rig::new(RigSpec {
            start_offset_px: -5000.0,
            ..Default::default()
        }); // strip is out of view
        let r = center(&mut rig);
        assert_eq!(r.status, CenterStatus::Empty);
        assert_eq!(r.corrections, 0);
    }

    #[test]
    fn failed_detection() {
        let mut rig = Rig::new(RigSpec {
            undetectable: &[0],
            ..Default::default()
        });
        assert_eq!(center(&mut rig).status, CenterStatus::Failed);
    }

    #[test]
    fn center_result_carries_image() {
        let mut rig = Rig::new(RigSpec::default());
        let r = center(&mut rig);
        assert_eq!((r.image.w, r.image.h), (1024, 768));
    }

    #[test]
    fn pitch_tracker_median() {
        let mut t = PitchTracker::new(1630);
        for s in [1640, 1650, 1645] {
            t.record(s);
        }
        assert_eq!(t.next_steps(), 1645);
        // an even count: halfway between the middle two, rounded
        t.record(1655);
        assert_eq!(t.next_steps(), 1648);
    }

    #[test]
    fn pitch_tracker_rejects_outlier() {
        let mut t = PitchTracker::new(1630);
        t.record(3260);
        assert_eq!(t.next_steps(), 1630);
    }

    #[test]
    fn pitch_tracker_keeps_the_last_five() {
        let mut t = PitchTracker::new(1630);
        for s in [1500, 1500, 1500, 1640, 1640, 1650, 1650] {
            t.record(s);
        }
        assert_eq!(t.next_steps(), 1640);
    }

    #[test]
    fn calibration_roundtrip() {
        let path = tmp_dir().join("sub").join("cal.json");
        default_cal().save(&path).unwrap();
        assert_eq!(Calibration::load(&path).unwrap(), default_cal());
    }

    #[test]
    fn calibration_written_by_the_python_app_loads() {
        // json.dumps(asdict(cal), indent=2), plus a key from some other version
        let path = tmp_dir().join("calibration.json");
        let text = "{\n  \"px_per_step\": -0.4553,\n  \"frame_width_px\": null,\n  \"format\": \"6x7\",\n  \"later\": 1\n}";
        std::fs::write(&path, text).unwrap();
        let expected = Calibration {
            px_per_step: -0.4553,
            frame_width_px: None,
            format: Some("6x7".into()),
            gap_px: None,
            play_steps: None,
            dead_steps: None,
            source: None,
            film_base: None,
            film: None,
            reversed: false,
        };
        assert_eq!(Calibration::load(&path).unwrap(), expected);
        std::fs::write(&path, "{\"px_per_step\": 0.5}").unwrap();
        assert_eq!(Calibration::load(&path).unwrap().frame_width_px, None);
    }

    // --- scan_strip -------------------------------------------------------------------

    /// What a scan reported, and how its questions get answered.
    struct Events<'a> {
        asked: Vec<u32>,
        logs: Vec<String>,
        frames: Vec<(u32, usize)>,
        ask: Box<dyn FnMut(u32) -> bool + 'a>,
        stop: Box<dyn Fn() -> bool + 'a>,
        asked_about_base: Vec<u32>,
        guess: bool, // the answer to "go on with a guess of the film's base?"
        /// The frames asked about as bare film, with the scanner's guess.
        asked_bare: Vec<(u32, bool)>,
        /// The answer to the first "bare film here": the scanner's guess when `None`, and
        /// for every one after it.
        bare: Option<Bare>,
    }

    impl Events<'_> {
        fn new() -> Self {
            Events {
                asked: vec![],
                logs: vec![],
                frames: vec![],
                ask: Box::new(|_| true),
                stop: Box::new(|| false),
                asked_about_base: vec![],
                guess: true,
                asked_bare: vec![],
                bare: None,
            }
        }
    }

    impl ScanEvents for Events<'_> {
        fn ask_manual(&mut self, n: u32, _arduino: &mut Arduino) -> bool {
            self.asked.push(n);
            (self.ask)(n)
        }
        fn ask_bare(&mut self, n: u32, end: bool, _arduino: &mut Arduino) -> Bare {
            self.asked_bare.push((n, end));
            self.bare
                .take()
                .unwrap_or(if end { Bare::End } else { Bare::Skip })
        }
        fn confirm_guess(&mut self, n: u32, _arduino: &mut Arduino) -> bool {
            self.asked_about_base.push(n);
            self.guess
        }
        fn log(&mut self, text: &str) {
            self.logs.push(text.to_string());
        }
        fn should_stop(&self) -> bool {
            (self.stop)()
        }
        fn on_frame(&mut self, n: u32, files: &[PathBuf], _result: &CenterResult) {
            self.frames.push((n, files.len()));
        }
    }

    struct Scan<'a> {
        frames: u32,
        cal: Calibration,
        start: u32,
        events: Events<'a>,
    }

    impl Scan<'_> {
        fn of(frames: u32) -> Self {
            Scan {
                frames,
                cal: default_cal(),
                start: 1,
                events: Events::new(),
            }
        }

        /// Runs the scan; the file names saved and the pitch learned.
        fn run(&mut self, rig: &mut Rig) -> (Vec<String>, PitchTracker) {
            let format = formats::by_name("35mm").unwrap();
            let mut tracker = PitchTracker::new(format.pitch_steps());
            let out_dir = tmp_dir();
            let job = ScanJob {
                cal: &self.cal,
                format,
                frames: self.frames,
                out_dir: &out_dir,
                name: "roll",
                polarity: Negative,
                play: self.cal.play(),
                start: self.start,
            };
            let paths = scan_strip(
                &mut rig.camera,
                &mut rig.arduino,
                &job,
                &mut tracker,
                &mut self.events,
            )
            .unwrap();
            let names = paths
                .iter()
                .map(|p| p.file_name().unwrap().to_str().unwrap().to_string())
                .collect();
            (names, tracker)
        }
    }

    fn rig(pitch_steps: i64, n_frames: usize) -> Rig {
        Rig::new(RigSpec {
            pitch_steps,
            n_frames,
            ..Default::default()
        })
    }

    // --- the film's base: measured at the calibration, or learned ---

    /// The base of the rig's film, were it measured (`level` 0.9 is the truth).
    fn base_measured_at(level: f32) -> Option<FilmBase> {
        Some(FilmBase {
            level,
            grain: 0.008,
            profile: None,
        })
    }

    #[test]
    fn scan_with_the_film_s_base_measured_asks_nothing() {
        let mut rig = rig(1630, 3);
        let mut scan = Scan::of(3);
        scan.cal.film_base = base_measured_at(0.9);
        let (names, _) = scan.run(&mut rig);
        assert_eq!(names.len(), 3);
        assert!(scan.events.asked_about_base.is_empty());
        assert!(all_centered(&rig));
    }

    #[test]
    fn base_measured_on_another_film_is_asked_about_before_any_guess() {
        // measured at 0.6: this film's gaps, at 0.9, are clearer than its "base"
        let mut rig = rig(1630, 3);
        let mut scan = Scan::of(3);
        scan.cal.film_base = base_measured_at(0.6);
        let (names, _) = scan.run(&mut rig);
        assert_eq!(scan.events.asked_about_base, [1]); // once, at the first frame
        assert_eq!(names.len(), 3); // yes: the scan goes on, guessing
        assert!(all_centered(&rig));
        assert!(scan.events.logs.iter().any(|l| l.contains("guess")));
    }

    #[test]
    fn scan_stops_when_a_guess_of_the_base_is_refused() {
        let mut rig = rig(1630, 3);
        let mut scan = Scan::of(3);
        scan.cal.film_base = base_measured_at(0.6);
        scan.events.guess = false;
        let (names, _) = scan.run(&mut rig);
        assert_eq!(scan.events.asked_about_base, [1]);
        assert!(names.is_empty());
        assert_eq!(scan.events.logs.last().map(String::as_str), Some("stopped"));
    }

    #[test]
    fn with_no_one_to_ask_a_scan_goes_on_with_a_guess_of_the_base() {
        // the command line asks nothing: it takes the trait's answer
        struct NoOne;
        impl ScanEvents for NoOne {
            fn ask_manual(&mut self, _n: u32, _arduino: &mut Arduino) -> bool {
                false
            }
            fn log(&mut self, _text: &str) {}
        }
        let mut rig = rig(1630, 3);
        let cal = Calibration {
            film_base: base_measured_at(0.6),
            ..default_cal()
        };
        let format = formats::by_name("35mm").unwrap();
        let job = ScanJob {
            cal: &cal,
            format,
            frames: 3,
            out_dir: &tmp_dir(),
            name: "roll",
            polarity: Negative,
            play: cal.play(),
            start: 1,
        };
        let mut tracker = PitchTracker::new(format.pitch_steps());
        let saved = scan_strip(
            &mut rig.camera,
            &mut rig.arduino,
            &job,
            &mut tracker,
            &mut NoOne,
        )
        .unwrap();
        assert_eq!(saved.len(), 3);
    }

    #[test]
    fn a_scan_stops_at_the_frames_asked_for() {
        let mut rig = rig(1660, 5);
        let (names, _) = Scan::of(3).run(&mut rig);
        assert_eq!(names.len(), 3);
        assert_eq!(captured(&rig), 3);
    }

    /// A camera that shows the pictures it was given, in turn, then the last one for good.
    /// Its photos are only names.
    struct Pictures(Vec<Gray>);

    impl Camera for Pictures {
        fn preview(&mut self) -> Result<Gray> {
            Ok(if self.0.len() > 1 {
                self.0.remove(0)
            } else {
                self.0[0].clone()
            })
        }
        fn capture(&mut self, stem: &Path) -> Result<Vec<PathBuf>> {
            Ok(vec![stem.with_extension("RAF")])
        }
    }

    /// A scan of what `pictures` show: the files it saved, and its log.
    fn scan_pictures(pictures: Vec<Gray>, cal: Calibration, frames: u32) -> (usize, Vec<String>) {
        let mut rig = Rig::new(RigSpec::default()); // for its Arduino
        let mut events = Events::new();
        let format = formats::by_name("35mm").unwrap();
        let job = ScanJob {
            cal: &cal,
            format,
            frames,
            out_dir: &tmp_dir(),
            name: "roll",
            polarity: Negative,
            play: cal.play(),
            start: 1,
        };
        let mut tracker = PitchTracker::new(format.pitch_steps());
        let saved = scan_strip(
            &mut Pictures(pictures),
            &mut rig.arduino,
            &job,
            &mut tracker,
            &mut events,
        )
        .unwrap();
        (saved.len(), events.logs)
    }

    /// A frame 300 px wide, 2 px left of the middle, with the bare film either side.
    fn frame_in_the_middle() -> Gray {
        strip_1024(&[(0, 20), (320, 360), (660, 1024)])
    }

    #[test]
    fn a_frame_found_back_where_the_last_one_was_is_not_shot_again() {
        // Past the strip's end, the only frame in view is 222 px back: the one just shot.
        // Centering takes the film back to it, further than half a frame.
        let pictures = vec![
            roll(&frame_in_the_middle(), -98), // 100 px left: centered by moving forwards
            frame_in_the_middle(),
            strip_1024(&[(544, 584), (884, 924)]),
            frame_in_the_middle(),
            strip_1024(&[(0, 1024)]), // and then no film
        ];
        let (saved, logs) = scan_pictures(pictures, cal(0.2, 300.0), 3);
        assert_eq!(saved, 1, "{logs:?}");
        assert_eq!(
            logs[1..],
            [
                "frame 2: nothing here (blank frame?), looking one frame further",
                "frame 2: no film in view, end of strip",
            ]
        );
    }

    #[test]
    fn the_base_learned_on_a_frame_keeps_the_next_from_being_found_in_a_stripe() {
        // The second view has no gap, only a flat stripe of light grey. Guessed from the
        // picture, the base is that stripe, and a frame is found beside it; the base
        // learned from the first frame's gaps says the stripe is no gap.
        let mut stripe = strip_1024(&[]);
        stripe.fill(0..stripe.h, 300..340, |_| 0.7);
        let (saved, logs) = scan_pictures(vec![frame_in_the_middle(), stripe], cal(0.5, 300.0), 2);
        assert_eq!(saved, 2);
        assert_eq!(logs[1], "frame 2: frame not found", "{logs:?}");
    }

    #[test]
    fn a_frame_left_up_to_16_px_off_is_shot_without_asking() {
        // the film doesn't move in these pictures: four moves, and the frame still 16 px off
        let still = vec![roll(&frame_in_the_middle(), 18)];
        let (saved, logs) = scan_pictures(still, cal(0.5, 300.0), 1);
        assert_eq!(saved, 1);
        assert_eq!(
            logs[0], "frame 1: only roughly centered (+16 px)",
            "{logs:?}"
        );
    }

    #[test]
    fn base_that_was_not_measured_is_learned_from_the_frames_found() {
        let mut learner = BaseLearner::default();
        assert_eq!(learner.base(), None);
        for (level, grain) in [(0.90, 0.010), (0.50, 0.050), (0.91, 0.011), (0.89, 0.009)] {
            learner.record(FilmBase {
                level,
                grain,
                profile: None,
            });
        }
        // the median: one frame read wrong doesn't move it
        let base = learner.base().unwrap();
        assert!((base.level - 0.90).abs() < 0.011 && (base.grain - 0.010).abs() < 0.0011);
    }

    #[test]
    fn a_calibration_is_for_one_film() {
        let cal = Calibration {
            film: Some("trip".into()),
            ..default_cal()
        };
        assert!(cal.is_for("trip") && !cal.is_for("roll"));
        assert!(!default_cal().is_for("roll")); // made before calibrations were per film
    }

    // --- through a live view: centered without a photo, and the photo checked ---

    /// A rig whose camera has a live view and saves real photos, `shift` pixels from
    /// where the live view shows the film.
    fn live_rig(n_frames: usize, shift: f64) -> Rig {
        Rig::new(RigSpec {
            n_frames,
            live: true,
            shot_shift_px: Some(shift),
            ..Default::default()
        })
    }

    fn count(rig: &Rig, event: &str) -> usize {
        rig.state().events.iter().filter(|e| **e == event).count()
    }

    #[test]
    fn through_a_live_view_each_frame_costs_one_photo() {
        let mut rig = live_rig(4, 0.0);
        rig.state().film_pos += 60.0; // the first frame starts 30 px off: centered by looking
        let mut scan = Scan::of(4);
        let (names, _) = scan.run(&mut rig);
        assert_eq!(names.len(), 4);
        assert_eq!(count(&rig, "capture"), 4);
        assert!(all_centered(&rig));
        assert!(!scan.events.logs.iter().any(|l| l.contains("again")));
    }

    #[test]
    fn a_photo_that_comes_out_off_center_is_taken_again_and_the_next_ones_allow_for_it() {
        let mut rig = live_rig(4, 20.0);
        let mut scan = Scan::of(4);
        let (names, _) = scan.run(&mut rig);
        assert_eq!(names.len(), 4);
        // only the first frame found out: one more photo than frames
        assert_eq!(count(&rig, "capture"), 5);
        let again: Vec<_> = scan
            .events
            .logs
            .iter()
            .filter(|l| l.contains("again"))
            .collect();
        assert_eq!(
            again,
            ["frame 1: the photo came out +20 px off-center, taking it again"]
        );
        // the photos kept are centered: the film sits 20 px the other way in the live view
        let kept: Vec<f64> = {
            let state = rig.state();
            let mut last = std::collections::BTreeMap::new();
            for (stem, offset) in &state.captured {
                last.insert(stem.clone(), *offset);
            }
            last.into_values().collect()
        };
        assert_eq!(kept.len(), 4);
        assert!(kept.iter().all(|off| (off + 20.0).abs() <= 5.0), "{kept:?}");
    }

    #[test]
    fn a_photo_a_little_off_center_is_kept() {
        // 8 px off is as far as a photo is kept: one photo a frame
        let mut rig = live_rig(3, 8.0);
        let mut scan = Scan::of(3);
        let (names, _) = scan.run(&mut rig);
        assert_eq!(names.len(), 3);
        assert_eq!(count(&rig, "capture"), 3);
        assert!(!scan.events.logs.iter().any(|l| l.contains("again")));
    }

    #[test]
    fn a_frame_lined_up_by_hand_is_shot_where_it_was_put() {
        let mut rig = Rig::new(RigSpec {
            n_frames: 1,
            live: true,
            shot_shift_px: Some(0.0),
            undetectable: &[0],
            ..Default::default()
        });
        rig.state().film_pos += 60.0;
        let mut scan = Scan::of(1);
        let (names, _) = scan.run(&mut rig);
        assert_eq!(names.len(), 1);
        assert_eq!(count(&rig, "capture"), 1);
        assert!((rig.state().captured[0].1 - 30.0).abs() < 2.0);
    }

    #[test]
    fn the_shift_of_the_photos_is_the_median_of_the_last_few() {
        let mut shift = PhotoShift::default();
        assert_eq!(shift.px(), 0.0);
        for px in [20.0, 200.0, 21.0, 19.0, 20.0, 22.0] {
            shift.record(px);
        }
        assert_eq!(shift.px(), 21.0); // of 200, 21, 19, 20, 22
        // an even count: halfway between the middle two
        let mut shift = PhotoShift::default();
        shift.record(10.0);
        shift.record(20.0);
        assert_eq!(shift.px(), 15.0);
    }

    #[test]
    fn a_calibration_fits_the_way_it_was_made() {
        let shots = default_cal(); // made before there was a live view
        assert!(shots.fits(false) && !shots.fits(true));
        let live = Calibration {
            source: Some("live".into()),
            film_base: None,
            film: None,
            ..default_cal()
        };
        assert!(live.fits(true) && !live.fits(false));
        assert_eq!(
            Calibration::misfit(true),
            "Calibrate again: the camera is now used with its live view"
        );
    }

    fn all_centered(rig: &Rig) -> bool {
        rig.state().captured.iter().all(|(_, off)| off.abs() <= 4.0)
    }

    fn captured(rig: &Rig) -> usize {
        rig.state().captured.len()
    }

    #[test]
    fn scan_captures_all_frames() {
        let mut rig = Rig::new(RigSpec {
            pitch_steps: 1660,
            n_frames: 5,
            start_offset_px: 30.0,
            ..Default::default()
        });
        let mut scan = Scan::of(5);
        let (names, _) = scan.run(&mut rig);
        assert_eq!(captured(&rig), 5);
        assert!(all_centered(&rig));
        assert_eq!(
            names,
            [
                "roll_01.RAF",
                "roll_02.RAF",
                "roll_03.RAF",
                "roll_04.RAF",
                "roll_05.RAF"
            ]
        );
        assert!(scan.events.asked.is_empty());
    }

    #[test]
    fn more_play_than_the_usual_take_up_is_no_trouble_once_measured() {
        // The real scanner has more play between motor and film than the 30 steps taken up
        // by default: calibration measures it, and backward corrections overshoot by more.
        let mut rig = Rig::new(RigSpec {
            slop: 45,
            dead: 14,
            pitch_steps: 1660,
            n_frames: 4,
            start_offset_px: -60.0,
            ..Default::default()
        });
        let known = Calibration {
            play_steps: Some(45),
            dead_steps: Some(14),
            ..default_cal()
        };
        assert_eq!(
            known.play(),
            Play {
                backlash: 67,
                dead_start: 14
            }
        );
        let mut scan = Scan {
            cal: known,
            ..Scan::of(4)
        };
        scan.run(&mut rig);
        assert_eq!(captured(&rig), 4);
        assert!(all_centered(&rig));
        assert!(scan.events.asked.is_empty());
    }

    #[test]
    fn pitch_adapts() {
        let mut rig = rig(1660, 5);
        let (_, tracker) = Scan::of(5).run(&mut rig);
        assert!((tracker.next_steps() - 1660).abs() <= 4);
    }

    #[test]
    fn scan_stops_at_empty() {
        let mut rig = rig(1660, 3);
        let mut scan = Scan::of(6);
        scan.run(&mut rig);
        assert_eq!(captured(&rig), 3);
        assert!(scan.events.asked.is_empty());
    }

    #[test]
    fn scan_does_not_recapture_previous_frame() {
        // Framed wide: after the last frame a sliver of it is still in view, so the
        // view is not "empty" and detection points back at the frame already shot.
        let mut rig = Rig::new(RigSpec {
            px_per_step: 0.4,
            pitch_steps: 1660,
            frame_px: 600.0,
            n_frames: 3,
            ..Default::default()
        });
        let mut scan = Scan {
            cal: cal(0.4, 600.0),
            ..Scan::of(6)
        };
        scan.run(&mut rig);
        assert_eq!(captured(&rig), 3);
    }

    #[test]
    fn failed_detection_asks_user() {
        let mut rig = Rig::new(RigSpec {
            pitch_steps: 1660,
            undetectable: &[1],
            ..Default::default()
        });
        let mut scan = Scan::of(3);
        scan.run(&mut rig);
        assert_eq!(scan.events.asked, [2]);
        assert_eq!(captured(&rig), 3);
    }

    #[test]
    fn manual_abort_stops_scan() {
        let mut rig = Rig::new(RigSpec {
            pitch_steps: 1660,
            undetectable: &[1],
            ..Default::default()
        });
        let mut scan = Scan::of(3);
        scan.events.ask = Box::new(|_| false);
        scan.run(&mut rig);
        assert_eq!(captured(&rig), 1);
    }

    #[test]
    fn large_slip_with_one_gap_in_view_asks_the_user() {
        // The film slips 700 steps (~350 px) after the 2nd capture. Only one gap is in view and
        // the frame could be on either side of it; the gap facing the center isn't proof (a bright
        // stripe in a thin negative looks the same), so the scanner asks instead of guessing.
        let mut rig = rig(1660, 6);
        rig.on_capture(|n, rig| {
            if n == 2 {
                rig.film_pos += 700.0;
            }
        });
        let state = rig.state.clone();
        let mut scan = Scan::of(5);
        scan.events.ask = Box::new(move |_| {
            let mut rig = state.lock().unwrap(); // the user centers the frame by hand
            rig.film_pos -= rig.nearest_offset() / rig.px_per_step;
            true
        });
        let (_, tracker) = scan.run(&mut rig);
        assert_eq!(scan.events.asked, [3]);
        assert!(all_centered(&rig));
        assert!((tracker.next_steps() - 1660).abs() <= 4);
    }

    #[test]
    fn large_correction_not_recorded_in_pitch() {
        // Both gaps in view: a slip is corrected without help, and not learned as the pitch.
        let mut rig = Rig::new(RigSpec {
            pitch_steps: 1660,
            n_frames: 6,
            frame_px: 600.0,
            ..Default::default()
        });
        rig.on_capture(|n, rig| {
            if n == 2 {
                rig.film_pos += 400.0;
            }
        });
        let mut scan = Scan {
            cal: cal(0.5, 600.0),
            ..Scan::of(5)
        };
        let (_, tracker) = scan.run(&mut rig);
        assert!(scan.events.asked.is_empty());
        assert!(all_centered(&rig));
        assert!((tracker.next_steps() - 1660).abs() <= 4);
    }

    /// A scan of 5 frames, framed tight enough that a blank frame fills the whole view
    /// (detection says "empty"), the frames `blank` unexposed, the first bare film answered
    /// with `bare` (the scanner's guess when `None`). The files saved.
    fn scan_with_blank(
        blank: &'static [usize],
        bare: Option<Bare>,
    ) -> (Vec<String>, Scan<'static>, Rig) {
        let mut rig = Rig::new(RigSpec {
            px_per_step: 0.6,
            pitch_steps: 1660,
            frame_px: 900.0,
            n_frames: 5,
            blank,
            ..Default::default()
        });
        let mut scan = Scan {
            cal: cal(0.6, 900.0),
            ..Scan::of(5)
        };
        scan.events.bare = bare;
        let (names, _) = scan.run(&mut rig);
        (names, scan, rig)
    }

    #[test]
    fn blank_frame_mid_strip_is_asked_about_then_skipped() {
        let (names, scan, rig) = scan_with_blank(&[2], None);
        // a blank frame, guessed one; past the strip's end the same guess, then, nothing
        // one frame further either, the end
        assert_eq!(scan.events.asked_bare, [(3, false), (5, false), (5, true)]);
        assert_eq!(names.len(), 4);
        assert!(all_centered(&rig));
        assert!(scan.events.asked.is_empty());
    }

    #[test]
    fn blank_frame_said_to_be_one_is_shot_and_the_scan_goes_on() {
        let (names, scan, rig) = scan_with_blank(&[2], Some(Bare::Shoot));
        assert_eq!(names.len(), 5);
        assert_eq!(names[2], "roll_03.RAF");
        assert_eq!(scan.events.asked_bare, [(3, false)]);
        assert!(scan.events.asked.is_empty()); // not asked to line it up as well
        // the frames after it are found and centered as before
        let offsets: Vec<f64> = rig.state().captured.iter().map(|(_, off)| *off).collect();
        assert!(
            offsets[3..].iter().all(|off| off.abs() <= 4.0),
            "{offsets:?}"
        );
    }

    #[test]
    fn bare_film_said_to_be_the_end_of_the_roll_ends_the_scan() {
        let (names, scan, _) = scan_with_blank(&[2], Some(Bare::End));
        assert_eq!(names.len(), 2);
        assert_eq!(
            scan.events.logs.last().map(String::as_str),
            Some("frame 3: no film in view, end of strip")
        );
    }

    #[test]
    fn a_blank_first_frame_is_guessed_the_end_but_can_be_skipped() {
        let (names, scan, rig) = scan_with_blank(&[0], Some(Bare::Skip));
        // nothing before it: the end? Then the strip's end, as above
        assert_eq!(scan.events.asked_bare, [(1, true), (5, false), (5, true)]);
        assert_eq!(names.len(), 4); // the four frames after it
        assert!(all_centered(&rig));
    }

    #[test]
    fn unconverged_frame_asks_user() {
        // Stale calibration: corrections are a quarter of what's needed, never converges.
        let mut rig = Rig::new(RigSpec {
            pitch_steps: 1660,
            n_frames: 1,
            start_offset_px: 100.0,
            ..Default::default()
        });
        let mut scan = Scan {
            cal: cal(2.0, 772.0),
            ..Scan::of(1)
        };
        scan.run(&mut rig);
        assert_eq!(scan.events.asked, [1]);
    }

    #[test]
    fn frame_button_press_is_warned() {
        let mut rig = rig(1660, 3);
        rig.on_capture(|n, rig| {
            if n == 1 {
                rig.button_presses += 1;
            }
        });
        let mut scan = Scan::of(3);
        scan.run(&mut rig);
        assert!(scan.events.logs.iter().any(|m| m.contains("FRAME")));
    }

    #[test]
    fn start_sets_file_numbering() {
        let mut rig = rig(1660, 2);
        let (names, _) = Scan {
            start: 7,
            ..Scan::of(2)
        }
        .run(&mut rig);
        assert_eq!(names, ["roll_07.RAF", "roll_08.RAF"]);
    }

    #[test]
    fn manual_alignment_is_reshot_before_keeping() {
        // After the user jogs the film by hand, the last centering shot is stale:
        // a fresh one must be taken before the frame is kept.
        let mut rig = Rig::new(RigSpec {
            pitch_steps: 1660,
            undetectable: &[1],
            ..Default::default()
        });
        let state = rig.state.clone();
        let mut scan = Scan::of(3);
        scan.events.ask = Box::new(move |_| {
            state.lock().unwrap().events.push("ask");
            true
        });
        scan.run(&mut rig);
        let events = rig.state().events.clone();
        let i = events.iter().position(|&e| e == "ask").unwrap();
        assert_eq!(events[i..i + 3], ["ask", "preview", "capture"]);
    }

    #[test]
    fn should_stop_ends_scan_between_frames() {
        let mut rig = rig(1660, 5);
        let state = rig.state.clone();
        let mut scan = Scan::of(5);
        scan.events.stop = Box::new(move || state.lock().unwrap().captured.len() >= 2);
        scan.run(&mut rig);
        assert_eq!(captured(&rig), 2);
        assert_eq!(scan.events.logs.last().unwrap(), "stopped");
    }

    #[test]
    fn should_stop_after_pause_skips_the_shot() {
        let mut rig = Rig::new(RigSpec {
            pitch_steps: 1660,
            undetectable: &[1],
            ..Default::default()
        });
        let stopped = std::cell::Cell::new(false);
        let mut scan = Scan::of(3);
        scan.events.ask = Box::new(|_| {
            stopped.set(true);
            true
        });
        scan.events.stop = Box::new(|| stopped.get());
        scan.run(&mut rig);
        assert_eq!(captured(&rig), 1);
    }

    #[test]
    fn on_frame_reports_each_kept_frame() {
        let mut rig = rig(1660, 3);
        let mut scan = Scan::of(3);
        scan.run(&mut rig);
        assert_eq!(scan.events.frames, [(1, 1), (2, 1), (3, 1)]);
    }

    #[test]
    fn logs_read_like_the_python_app() {
        let mut rig = Rig::new(RigSpec {
            pitch_steps: 1660,
            n_frames: 2,
            undetectable: &[1],
            ..Default::default()
        });
        let mut scan = Scan::of(3);
        scan.run(&mut rig);
        assert_eq!(
            scan.events.logs,
            [
                "frame 1: saved roll_01.RAF",
                "frame 2: frame not found",
                "frame 2: saved roll_02.RAF",
                "frame 3: nothing here (blank frame?), looking one frame further",
                "frame 3: no film in view, end of strip",
            ]
        );
    }
}

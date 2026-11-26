//! What the Scan side says: each text worked out from the session's snapshot, the same
//! words as the page had.
use crate::rollnote::{Cause, Shoot, numbers_text, outlook};
use crate::session::{CANT_REACH, State};
use crate::settings::Settings;

use super::super::status::{BaseShown, Progress, Snapshot, Waiting, WaitingFor};
use super::overlay::Found;

/// Film -> its frame sizes: the setting, and how the button says it.
pub const FRAMES: &[(&str, &[(&str, &str)])] = &[
    (
        "35mm",
        &[("standard", "36 × 24"), ("panoramic", "Panoramic")],
    ),
    (
        "120",
        &[
            ("6x45", "6 × 4.5"),
            ("6x6", "6 × 6"),
            ("6x7", "6 × 7"),
            ("6x9", "6 × 9"),
        ],
    ),
];

/// The frame sizes of a film.
pub fn frames_of(film: &str) -> &'static [(&'static str, &'static str)] {
    FRAMES
        .iter()
        .find(|(name, _)| *name == film)
        .map_or(&[], |(_, frames)| frames)
}

/// A format ("35mm", "pano", "6x7"...) as a person reads it.
pub fn format_name(format: &str) -> String {
    match format {
        "35mm" => "35mm 36 × 24",
        "pano" => "35mm panoramic",
        "6x45" => "120, 6 × 4.5",
        "6x6" => "120, 6 × 6",
        "6x7" => "120, 6 × 7",
        "6x9" => "120, 6 × 9",
        other => other,
    }
    .to_string()
}

/// What the session is busy with.
pub fn busy_text(state: State) -> Option<&'static str> {
    Some(match state {
        State::Calibrating => "Calibrating…",
        State::Shooting => "Taking a picture to check the framing…",
        State::Testing => "Testing the motor and servo…",
        State::Moving => "Moving the film…",
        State::Scanning => "Scanning…",
        _ => return None,
    })
}

/// Something running that keeps the controls waiting (a scan waiting for the user is not).
pub fn busy(snap: &Snapshot) -> bool {
    !snap.idle() && snap.state != State::WaitingForUser
}

pub fn scanning(snap: &Snapshot) -> bool {
    matches!(snap.state, State::Scanning | State::WaitingForUser)
}

/// The calibration as the Setup group and the ready list say it.
#[derive(Clone, Debug, PartialEq)]
pub struct CalibrationInfo {
    pub ok: bool,
    pub text: String,
    /// Beside Setup's title, folded or not.
    pub short: String,
}

fn info(ok: bool, text: impl Into<String>, short: impl Into<String>) -> CalibrationInfo {
    CalibrationInfo {
        ok,
        text: text.into(),
        short: short.into(),
    }
}

/// "24 Nov" from an ISO 8601 date: the day it was made on, as the calibration file's date
/// says it (UTC).
pub fn short_date(iso: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let part = |range: std::ops::Range<usize>| iso.get(range).and_then(|s| s.parse::<usize>().ok());
    match (part(5..7), part(8..10)) {
        (Some(month @ 1..=12), Some(day)) => format!("{day} {}", MONTHS[month - 1]),
        _ => iso.to_string(),
    }
}

pub fn calibration_info(snap: &Snapshot) -> CalibrationInfo {
    let Some(cal) = &snap.calibration else {
        return info(false, "Not calibrated yet", "Calibrate first");
    };
    let picked = format_name(&snap.settings.format());
    let date = short_date(&cal.date);
    let made = cal.format.as_deref().map(format_name);
    if cal.matches_selection == Some(false) {
        let made = made.unwrap_or_default();
        return info(
            false,
            format!("Calibrated for {made}: calibrate again for {picked}"),
            "Calibrate again",
        );
    }
    if !cal.matches_film {
        return info(
            false,
            "Calibrated for another film: calibrate for this one",
            "Calibrate again",
        );
    }
    if !cal.matches_camera && snap.camera.is_some() {
        let how = if snap.live { "with" } else { "without" };
        return info(
            false,
            format!("Calibrate again: the camera is now used {how} its live view"),
            "Calibrate again",
        );
    }
    let base = if cal.film_base.is_some() {
        "film base measured"
    } else {
        "film base learned while scanning"
    };
    let short = format!("Calibrated {date}");
    match made {
        None => info(true, format!("Calibrated on {date}, {base}"), short),
        Some(made) => info(
            true,
            format!("Calibrated for {made}, {date}, {base}"),
            short,
        ),
    }
}

/// The list over Start scan: what is ready, what is still to do.
pub fn ready_items(snap: &Snapshot, cal: &CalibrationInfo) -> Vec<(bool, String)> {
    let camera = snap.camera.is_some();
    let scanner = snap.arduino.is_some();
    let mut items = vec![
        (
            camera,
            if camera {
                "Camera connected"
            } else {
                "Connect the camera, then Refresh"
            }
            .into(),
        ),
        (
            scanner,
            if scanner {
                "Scanner connected"
            } else {
                "Connect the scanner, then Refresh"
            }
            .into(),
        ),
        (
            cal.ok,
            if cal.ok {
                cal.text.clone()
            } else {
                format!("{}. Open Setup.", cal.text)
            },
        ),
    ];
    items.extend(rollnote_line(snap));
    items
}

/// The checklist's RollNote line: what the scan's pictures will do to the shoot picked,
/// as last read. None when they go nowhere. A warning never stops the scan.
pub fn rollnote_line(snap: &Snapshot) -> Option<(bool, String)> {
    let s = &snap.settings;
    let id = s.sends_now()?;
    let name = &s.rollnote_shoot_name;
    if !s.sends_scans() {
        return Some((
            true,
            format!("RollNote: positives are sent from Convert, to {name}"),
        ));
    }
    let shown = &snap.rollnote;
    if shown.key.is_none() {
        return Some((false, "RollNote: no API key, pictures won't be sent".into()));
    }
    let Some(frames) = shown.frames.as_ref().filter(|frames| frames.shoot == id) else {
        // the group says why, and what to do; the line says what it means for the scan
        let line = match (shown.cause, &shown.error) {
            (Some(Cause::Refused), _) => {
                "RollNote: the key was refused, pictures won't be sent".into()
            }
            (Some(Cause::Said), Some(error)) => {
                format!("RollNote: the shoot's frames can't be read: {error}")
            }
            _ => CANT_REACH.into(),
        };
        return Some((false, line));
    };
    let shoot = shown
        .shoots
        .iter()
        .find(|shoot| shoot.id == id)
        .cloned()
        .unwrap_or_else(|| Shoot {
            id: id.into(),
            name: name.clone(),
            frame_count: 0,
            done: false,
            film: None,
        });
    let last = s.start.saturating_add(s.frames.saturating_sub(1));
    let numbers: Vec<u32> = (s.start..=last).collect();
    let out = outlook(&shoot, &frames.list, &numbers);
    let mut said = Vec::new();
    let frames_of = |n: usize| if n == 1 { "frame" } else { "frames" };
    if let Some((first, end)) = out.added {
        let added = numbers_text(&(first..=end).collect::<Vec<_>>());
        let these = frames_of((end - first + 1) as usize);
        said.push(if out.done {
            let pictures = if first == end {
                "its picture"
            } else {
                "their pictures"
            };
            format!(
                "{name} is marked done: {these} {added} can't be added, {pictures} won't be \
                 sent."
            )
        } else {
            let count = first - 1;
            format!(
                "{name} has {count} {}. This scan goes up to {last}: {these} {added} will be \
                 added.",
                frames_of(count as usize)
            )
        });
    }
    if !out.replaced.is_empty() {
        let one = out.replaced.len() == 1;
        let which = frames_of(out.replaced.len());
        let which = if said.is_empty() {
            which.to_string()
        } else {
            which.replacen('f', "F", 1)
        };
        let have = if one { "has" } else { "have" };
        said.push(format!(
            "{which} {} already {have} a picture: the scan replaces it.",
            numbers_text(&out.replaced)
        ));
    }
    Some(if said.is_empty() {
        (
            true,
            format!(
                "RollNote: sent to {name}, {} {}",
                frames_of(numbers.len()),
                numbers_text(&numbers)
            ),
        )
    } else {
        (false, format!("RollNote: {}", said.join(" ")))
    })
}

/// A shoot as the Shoot list says it: `Paris · Portra 400 (done)`.
pub fn shoot_title(shoot: &Shoot) -> String {
    let mut title = shoot.name.clone();
    if let Some(film) = &shoot.film {
        title += &format!(" · {film}");
    }
    if shoot.done {
        title += " (done)";
    }
    title
}

/// What the group says under the shoot picked: `36 frames · Portra 400`. Its frames as
/// last read, when they were, else its count as listed.
pub fn shoot_details(snap: &Snapshot) -> Option<String> {
    let id = snap.settings.rollnote_shoot.as_deref()?;
    let shown = &snap.rollnote;
    let shoot = shown.shoots.iter().find(|shoot| shoot.id == id)?;
    let count = shown
        .frames
        .as_ref()
        .filter(|frames| frames.shoot == id)
        .map_or(shoot.frame_count, |frames| {
            frames.list.iter().map(|f| f.number).max().unwrap_or(0)
        });
    let mut details = format!("{count} {}", if count == 1 { "frame" } else { "frames" });
    if let Some(film) = &shoot.film {
        details += &format!(" · {film}");
    }
    Some(details)
}

/// What the files of the scan will be called, under the file name.
pub fn file_example(settings: &Settings) -> String {
    let first = format!("{:02}", settings.start);
    let stem = settings.file_stem();
    format!("Files: {stem}_{first}.jpg, {stem}_{first}.raf…")
}

/// How the note under the scan's buttons looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    Info,
    Busy,
    Warn,
    Error,
}

pub fn last_scan_text(progress: Option<Progress>) -> String {
    match progress {
        None => String::new(),
        Some(p) => format!(
            "Last scan: {} of {} frame{} saved.",
            p.n,
            p.of,
            if p.of == 1 { "" } else { "s" }
        ),
    }
}

/// What the app is doing or what state it is in, under the scan's buttons. None: nothing
/// to say.
pub fn status_note(snap: &Snapshot) -> Option<(String, NoteKind)> {
    let (text, kind) = match snap.state {
        State::Error => (snap.message.clone(), NoteKind::Error),
        State::Shooting if snap.live => ("Checking the framing…".into(), NoteKind::Busy),
        State::WaitingForUser => (
            if snap.waiting.as_ref().map(|w| w.kind) == Some(WaitingFor::FilmBase) {
                "Waiting for you: go on with a guess of the film's base, or stop."
            } else {
                "Waiting for you to line up the frame."
            }
            .into(),
            NoteKind::Warn,
        ),
        State::Idle => {
            let text = if snap.message.is_empty() {
                last_scan_text(snap.progress)
            } else {
                snap.message.clone()
            };
            (text, NoteKind::Info)
        }
        state => (busy_text(state)?.into(), NoteKind::Busy),
    };
    (!text.is_empty()).then_some((text, kind))
}

/// The banner over a paused scan: its title, its text, and what its first button says.
pub fn pause_texts(waiting: &Waiting) -> (String, &'static str, &'static str) {
    match waiting.kind {
        WaitingFor::FilmBase => (
            "This film's base looks different".into(),
            "This film is clearer than the base measured at the calibration, so that measure \
             is not this film's. Go on with a guess of the base from each picture, or stop and \
             calibrate again for this film.",
            "Go on with a guess",
        ),
        WaitingFor::LineUp => (
            format!("Frame {} wasn't found", waiting.n),
            "Line it up with the arrows below, then shoot it.",
            "Shoot it",
        ),
    }
}

/// The step before a calibration, where the film's base is measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseStep {
    /// Measure the base, or skip.
    Base,
    /// Now a frame with a picture, then Calibrate.
    Frame,
}

pub fn base_title(step: BaseStep) -> &'static str {
    match step {
        BaseStep::Base => "Calibrate: first, this film's base",
        BaseStep::Frame => "Calibrate: now, a frame",
    }
}

pub fn base_text(step: BaseStep, live: bool) -> String {
    match step {
        BaseStep::Base => format!(
            "The scanner finds the gaps between frames by how clear the bare film is, and that \
             changes with every film. Put unexposed film in front of the camera and measure \
             it{} With neither, skip: the scanner learns it from the frames it finds.",
            if live {
                ", or draw a rectangle on the picture inside a gap between two frames."
            } else {
                "."
            }
        ),
        BaseStep::Frame => "Put a frame with a picture in front of the camera, roughly \
                            centered, with the whole height of the window in the picture. Then \
                            calibrate."
            .into(),
    }
}

/// What came of the base's measure, once on to the frame.
pub fn base_result(measured: Option<BaseShown>) -> String {
    match measured {
        Some(m) => format!(
            "Film base measured in {}: level {:.3}, grain {:.3}.",
            if m.whole_frame {
                "a blank frame"
            } else {
                "what you drew"
            },
            m.level,
            m.grain
        ),
        None => "Film base not measured: it will be learned while scanning.".into(),
    }
}

/// Nothing to show yet: what would put a picture here. The title, the text, and whether
/// the camera is to be set up.
pub fn empty_texts(snap: &Snapshot) -> (&'static str, String, bool) {
    let to_set_up = snap.cameras_to_set_up.join(" and ");
    if snap.camera.is_none() && !to_set_up.is_empty() {
        return (
            "Set up the camera for Rollscan",
            format!(
                "Windows gave the {to_set_up} its own driver, which Rollscan can't use. Setting \
                 it up switches it to the WinUSB driver: Windows asks for administrator rights \
                 once. Afterwards Windows' own apps, like Photos, no longer see this camera."
            ),
            true,
        );
    }
    let (title, text) = if snap.camera.is_none() {
        (
            "No camera yet",
            "Connect it over USB in tethered mode, then press Refresh.",
        )
    } else if snap.live {
        (
            "Waiting for the live view",
            "What the camera sees will show here.",
        )
    } else {
        (
            "Nothing to look at yet",
            "Load a strip, then press Check framing to see what the camera sees.",
        )
    };
    (title, text.into(), false)
}

fn plural(n: u32) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// The counter over the progress bar: before a scan, the plan; during it, its progress.
/// The big number, what follows it, and how full the bar is.
pub fn counter(snap: &Snapshot) -> (String, String, f32) {
    match snap.progress.filter(|_| scanning(snap)) {
        Some(p) => (
            p.n.to_string(),
            format!("of {} frame{}", p.of, plural(p.of)),
            if p.of > 0 {
                p.n as f32 / p.of as f32
            } else {
                0.0
            },
        ),
        None => {
            let frames = snap.settings.frames;
            (
                frames.to_string(),
                format!("frame{} to scan", plural(frames)),
                0.0,
            )
        }
    }
}

/// The window's title: the scan's progress while it runs.
pub fn window_title(snap: &Snapshot) -> String {
    match snap.progress.filter(|_| scanning(snap)) {
        Some(p) => format!("{} / {} · Rollscan", p.n, p.of),
        None => "Rollscan".into(),
    }
}

pub fn to_convert_text(scanned: usize) -> String {
    format!(
        "Convert the {scanned} negative{}",
        if scanned == 1 { "" } else { "s" }
    )
}

/// A line of the activity log, as it is shown: its first letter capitalised.
pub fn log_line(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What the picture shows of the frame found in the live view.
pub fn live_text(found: &Found) -> String {
    if found.base_out_of_date {
        return "This film is clearer than the base measured at the calibration: calibrate \
                again for this film"
            .into();
    }
    match found.status.as_str() {
        "none" => return "Frame not found".into(),
        "empty" => return "No film in view".into(),
        _ => {}
    }
    // rounded as the page did: halves up
    let off = (found.offset_px.unwrap_or(0.0) + 0.5).floor() as i64;
    let side = if off > 0 { "right" } else { "left" };
    match off {
        0 => "Frame found, centered".into(),
        _ => format!("Frame found, {} px {side} of the center", off.abs()),
    }
}

/// Why the live view shows no new frames: over the picture, dimmed.
pub fn live_note(state: &str, reason: Option<&str>) -> Option<String> {
    match state {
        "paused" => Some("Taking a picture…".into()),
        "down" => Some(format!(
            "The live view stopped{}. Check the camera, then press Refresh.",
            reason.map(|r| format!(" ({r})")).unwrap_or_default()
        )),
        _ => None,
    }
}

/// The lengths the arrows move the film by, in millimetres.
pub const STEPS_MM: [f64; 6] = [0.25, 0.5, 1.0, 2.0, 5.0, 10.0];
pub const DEFAULT_STEP_MM: f64 = 0.5;

/// A length as its button says it: ".25", "1".
pub fn step_label(mm: f64) -> String {
    let text = mm.to_string();
    match text.strip_prefix("0.") {
        Some(rest) => format!(".{rest}"),
        None => text,
    }
}

/// The next longer (`longer`) or shorter length than `mm`, if there is one.
pub fn next_step(mm: f64, longer: bool) -> Option<f64> {
    let at = STEPS_MM.iter().position(|&s| s == mm)?;
    if longer {
        STEPS_MM.get(at + 1).copied()
    } else {
        at.checked_sub(1).map(|i| STEPS_MM[i])
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn snap(changes: Value) -> Snapshot {
        let mut snap = json!({
            "state": "idle",
            "message": "",
            "camera": "X-T5",
            "cameras_to_set_up": [],
            "arduino": "/dev/ttyACM0",
            "ports": [],
            "settings": serde_json::to_value(Settings::default()).unwrap(),
            "calibration": {
                "format": "35mm",
                "date": "2026-11-03T21:14:00Z",
                "matches_selection": true,
                "matches_camera": true,
                "matches_film": true,
                "film_base": null,
            },
            "progress": null,
            "scanned_negatives": 0,
            "image_version": 0,
            "live": true,
            "waiting": null,
            "measured_base": null,
        });
        for (key, value) in changes.as_object().unwrap() {
            if let (Some(inner), Value::Object(changes)) = (snap[key].as_object_mut(), value) {
                inner.extend(changes.clone());
            } else {
                snap[key] = value.clone();
            }
        }
        serde_json::from_value(snap).unwrap()
    }

    #[test]
    fn the_calibration_says_what_it_was_made_for_and_what_to_do_when_it_doesnt_fit() {
        let fine = calibration_info(&snap(json!({})));
        assert_eq!(
            fine,
            info(
                true,
                "Calibrated for 35mm 36 × 24, 3 Nov, film base learned while scanning",
                "Calibrated 3 Nov"
            )
        );
        let other = snap(json!({
            "settings": { "film": "120", "frame": "6x7" },
            "calibration": { "matches_selection": false },
        }));
        assert_eq!(
            calibration_info(&other).text,
            "Calibrated for 35mm 36 × 24: calibrate again for 120, 6 × 7"
        );
        let film = snap(json!({ "calibration": { "matches_film": false } }));
        assert_eq!(calibration_info(&film).short, "Calibrate again");
        let camera = snap(json!({ "live": false, "calibration": { "matches_camera": false } }));
        assert_eq!(
            calibration_info(&camera).text,
            "Calibrate again: the camera is now used without its live view"
        );
        // with no camera connected, how it shoots can't be told
        let no_camera = snap(json!({ "camera": null, "calibration": { "matches_camera": false } }));
        assert!(calibration_info(&no_camera).ok);
        let unsaid = snap(json!({
            "calibration": { "format": null, "matches_selection": null, "film_base": { "level": 0.8, "grain": 0.01, "whole_frame": true } },
        }));
        assert_eq!(
            calibration_info(&unsaid).text,
            "Calibrated on 3 Nov, film base measured"
        );
        let none = snap(json!({ "calibration": null }));
        assert_eq!(
            ready_items(&none, &calibration_info(&none))[2],
            (false, "Not calibrated yet. Open Setup.".to_string())
        );
    }

    /// What a snapshot holds while sending to Paris, a shoot of `count` frames, those in
    /// `pictured` with a picture already.
    fn paris(count: u32, pictured: &[u32]) -> Value {
        let list: Vec<Value> = (1..=count)
            .map(|n| json!({ "id": format!("f{n}"), "number": n, "hasPicture": pictured.contains(&n) }))
            .collect();
        json!({
            "settings": { "rollnote_shoot": "s1", "rollnote_shoot_name": "Paris" },
            "rollnote": {
                "key": "rn_abc…",
                "shoots": [{ "id": "s1", "name": "Paris", "frameCount": count, "done": false, "film": "Portra 400" }],
                "frames": { "shoot": "s1", "list": list },
                "error": null,
            },
        })
    }

    fn line(changes: Value) -> Option<(bool, String)> {
        rollnote_line(&snap(changes))
    }

    fn warns(text: &str) -> Option<(bool, String)> {
        Some((false, text.to_string()))
    }

    #[test]
    fn rollnote_line_is_absent_when_pictures_go_nowhere() {
        assert_eq!(line(json!({})), None);
        let mut off = paris(36, &[]);
        off["settings"]["rollnote_send"] = json!(false);
        assert_eq!(line(off), None);
    }

    #[test]
    fn rollnote_line_when_everything_matches() {
        assert_eq!(
            line(paris(36, &[])),
            Some((true, "RollNote: sent to Paris, frames 1 to 36".to_string()))
        );
        let snap = snap(paris(36, &[]));
        assert_eq!(
            ready_items(&snap, &calibration_info(&snap))[3],
            (true, "RollNote: sent to Paris, frames 1 to 36".to_string())
        );
    }

    #[test]
    fn rollnote_line_when_frames_are_added() {
        assert_eq!(
            line(paris(30, &[])),
            warns(
                "RollNote: Paris has 30 frames. This scan goes up to 36: frames 31 to 36 will \
                 be added."
            )
        );
    }

    #[test]
    fn rollnote_line_when_the_shoot_is_done() {
        let mut done = paris(30, &[]);
        done["rollnote"]["shoots"][0]["done"] = json!(true);
        assert_eq!(
            line(done),
            warns(
                "RollNote: Paris is marked done: frames 31 to 36 can't be added, their \
                 pictures won't be sent."
            )
        );
    }

    #[test]
    fn rollnote_line_when_pictures_are_replaced() {
        assert_eq!(
            line(paris(36, &[7, 8, 9, 10, 11, 12])),
            warns("RollNote: frames 7 to 12 already have a picture: the scan replaces it.")
        );
        assert_eq!(
            line(paris(30, &[7, 8, 9])),
            warns(
                "RollNote: Paris has 30 frames. This scan goes up to 36: frames 31 to 36 will \
                 be added. Frames 7 to 9 already have a picture: the scan replaces it."
            )
        );
    }

    #[test]
    fn rollnote_line_in_positives_mode() {
        let mut positives = paris(36, &[1]);
        positives["settings"]["rollnote_sends"] = json!("positives");
        assert_eq!(
            line(positives.clone()),
            Some((
                true,
                "RollNote: positives are sent from Convert, to Paris".to_string()
            ))
        );
        // a slide is its own positive: it is sent as it is shot
        positives["settings"]["polarity"] = json!("positive");
        assert_eq!(
            line(positives),
            warns("RollNote: frame 1 already has a picture: the scan replaces it.")
        );
    }

    #[test]
    fn rollnote_line_when_unreachable() {
        let mut offline = paris(36, &[]);
        offline["rollnote"]["frames"] = Value::Null;
        offline["rollnote"]["error"] = json!("Can't reach RollNote: timed out");
        offline["rollnote"]["cause"] = json!("unreachable");
        assert_eq!(
            line(offline.clone()),
            warns("RollNote: can't reach it, pictures will be sent if it comes back")
        );
        offline["rollnote"]["key"] = Value::Null;
        assert_eq!(
            line(offline),
            warns("RollNote: no API key, pictures won't be sent")
        );
    }

    #[test]
    fn rollnote_line_when_the_frames_were_refused() {
        let mut refused = paris(36, &[]);
        refused["rollnote"]["frames"] = Value::Null;
        refused["rollnote"]["error"] = json!("RollNote refused the key: make a new one");
        refused["rollnote"]["cause"] = json!("refused");
        assert_eq!(
            line(refused.clone()),
            warns("RollNote: the key was refused, pictures won't be sent")
        );
        refused["rollnote"]["error"] = json!("Shoot not found");
        refused["rollnote"]["cause"] = json!("said");
        assert_eq!(
            line(refused),
            warns("RollNote: the shoot's frames can't be read: Shoot not found")
        );
    }

    #[test]
    fn shoot_details_follow_the_frames_read() {
        assert_eq!(shoot_details(&snap(json!({}))), None);
        let mut paris = paris(36, &[]);
        assert_eq!(
            shoot_details(&snap(paris.clone())).as_deref(),
            Some("36 frames · Portra 400")
        );
        // frames not read yet: the count the shoots list gives
        paris["rollnote"]["frames"] = Value::Null;
        paris["rollnote"]["shoots"][0]["frameCount"] = json!(1);
        paris["rollnote"]["shoots"][0]["film"] = Value::Null;
        assert_eq!(shoot_details(&snap(paris)).as_deref(), Some("1 frame"));
    }

    #[test]
    fn rollnote_line_second_strip() {
        let mut strip = paris(3, &[]);
        strip["settings"]["start"] = json!(7);
        strip["settings"]["frames"] = json!(6);
        assert_eq!(
            line(strip),
            warns(
                "RollNote: Paris has 3 frames. This scan goes up to 12: frames 4 to 12 will be \
                 added."
            )
        );
    }

    #[test]
    fn the_status_note_follows_the_state() {
        assert_eq!(status_note(&snap(json!({}))), None);
        let after = snap(json!({ "progress": { "n": 1, "of": 1 } }));
        assert_eq!(
            status_note(&after),
            Some(("Last scan: 1 of 1 frame saved.".into(), NoteKind::Info))
        );
        let broken = snap(json!({ "state": "error", "message": "No camera" }));
        assert_eq!(
            status_note(&broken),
            Some(("No camera".into(), NoteKind::Error))
        );
        let shooting = snap(json!({ "state": "shooting" }));
        assert_eq!(status_note(&shooting).unwrap().0, "Checking the framing…");
        let shooting = snap(json!({ "state": "shooting", "live": false }));
        assert_eq!(
            status_note(&shooting).unwrap().0,
            "Taking a picture to check the framing…"
        );
        let waiting = snap(json!({
            "state": "waiting_for_user",
            "waiting": { "n": 4, "reason": "", "kind": "film_base" },
        }));
        assert_eq!(status_note(&waiting).unwrap().1, NoteKind::Warn);
        assert!(status_note(&waiting).unwrap().0.contains("guess"));
    }

    #[test]
    fn the_counter_shows_the_plan_before_a_scan_and_its_progress_during_it() {
        let before = snap(json!({ "progress": { "n": 3, "of": 4 } }));
        assert_eq!(
            counter(&before),
            ("36".into(), "frames to scan".into(), 0.0)
        );
        assert_eq!(window_title(&before), "Rollscan");
        let during = snap(json!({ "state": "scanning", "progress": { "n": 3, "of": 4 } }));
        assert_eq!(counter(&during), ("3".into(), "of 4 frames".into(), 0.75));
        assert_eq!(window_title(&during), "3 / 4 · Rollscan");
        let one = snap(json!({ "settings": { "frames": 1 } }));
        assert_eq!(counter(&one).1, "frame to scan");
    }

    #[test]
    fn the_file_example_follows_the_file_name_or_else_the_roll() {
        let mut settings = Settings {
            name: "portra".into(),
            start: 7,
            ..Settings::default()
        };
        assert_eq!(
            file_example(&settings),
            "Files: portra_07.jpg, portra_07.raf…"
        );
        settings.file_name = " trip ".into();
        settings.start = 123;
        assert_eq!(
            file_example(&settings),
            "Files: trip_123.jpg, trip_123.raf…"
        );
    }

    #[test]
    fn the_live_view_says_where_the_frame_is() {
        let found = |status: &str, offset: Option<f64>| Found {
            w: 100.0,
            h: 50.0,
            status: status.into(),
            offset_px: offset,
            frame_width_px: None,
            gaps: vec![],
            base_out_of_date: false,
        };
        assert_eq!(live_text(&found("ok", Some(0.3))), "Frame found, centered");
        assert_eq!(
            live_text(&found("ok", Some(-12.6))),
            "Frame found, 13 px left of the center"
        );
        assert_eq!(
            live_text(&found("partial", Some(2.5))),
            "Frame found, 3 px right of the center"
        );
        assert_eq!(live_text(&found("none", None)), "Frame not found");
        assert_eq!(live_text(&found("empty", None)), "No film in view");
        let mut clearer = found("ok", Some(0.0));
        clearer.base_out_of_date = true;
        assert!(live_text(&clearer).starts_with("This film is clearer"));
        assert_eq!(live_note("running", None), None);
        assert_eq!(
            live_note("down", Some("unplugged")).unwrap(),
            "The live view stopped (unplugged). Check the camera, then press Refresh."
        );
    }

    #[test]
    fn the_steps_go_up_and_down_and_stop_at_the_ends() {
        assert_eq!(STEPS_MM.map(step_label), [".25", ".5", "1", "2", "5", "10"]);
        assert_eq!(next_step(0.5, true), Some(1.0));
        assert_eq!(next_step(0.5, false), Some(0.25));
        assert_eq!(next_step(0.25, false), None);
        assert_eq!(next_step(10.0, true), None);
    }

    #[test]
    fn small_texts() {
        assert_eq!(log_line("frame 3 saved"), "Frame 3 saved");
        assert_eq!(log_line(""), "");
        assert_eq!(to_convert_text(1), "Convert the 1 negative");
        assert_eq!(to_convert_text(12), "Convert the 12 negatives");
        assert_eq!(short_date("2026-01-09T00:00:00Z"), "9 Jan");
        assert_eq!(
            base_result(Some(BaseShown {
                level: 0.81234,
                grain: 0.0049,
                whole_frame: false
            })),
            "Film base measured in what you drew: level 0.812, grain 0.005."
        );
        assert!(base_text(BaseStep::Base, true).contains("draw a rectangle"));
        assert!(!base_text(BaseStep::Base, false).contains("draw a rectangle"));
        let set_up = snap(json!({ "camera": null, "cameras_to_set_up": ["X-T5", "X-H2"] }));
        let (title, text, button) = empty_texts(&set_up);
        assert_eq!(title, "Set up the camera for Rollscan");
        assert!(text.starts_with("Windows gave the X-T5 and X-H2 its own driver"));
        assert!(button);
        assert_eq!(frames_of("120").len(), 4);
        assert_eq!(format_name("pano"), "35mm panoramic");
    }
}

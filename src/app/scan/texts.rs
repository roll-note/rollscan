//! What the Scan side says: each text worked out from the session's snapshot, the same
//! words as the page had.
use crate::detect::Polarity;
use crate::rollnote::{Cause, Shoot, free_frames, numbers_text};
use crate::session::{CANT_REACH, State};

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

/// What a line of the checklist offers to do about itself, as a button beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    Refresh,
    Calibrate,
}

/// A line of the checklist over Start scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    pub ok: bool,
    pub text: String,
    pub fix: Option<Fix>,
}

/// The list over Start scan: what is ready, what is still to do, and how.
pub fn ready_items(snap: &Snapshot, cal: &CalibrationInfo) -> Vec<Ready> {
    let device = |on: bool, connected: &str, missing: &str| Ready {
        ok: on,
        text: if on { connected } else { missing }.into(),
        fix: (!on).then_some(Fix::Refresh),
    };
    let mut items = vec![
        device(
            snap.camera.is_some(),
            "Camera connected",
            "Connect the camera in tethered USB mode",
        ),
        device(
            snap.arduino.is_some(),
            "Scanner connected",
            "Connect the scanner",
        ),
        Ready {
            ok: cal.ok,
            text: cal.text.clone(),
            fix: (!cal.ok).then_some(Fix::Calibrate),
        },
    ];
    items.extend(rollnote_line(snap).map(|(ok, text)| Ready {
        ok,
        text,
        fix: None,
    }));
    items
}

/// What a folded group of the left panel says beside its title: what it holds.
pub fn film_summary(snap: &Snapshot) -> String {
    let s = &snap.settings;
    let kind = match s.polarity {
        Polarity::Negative => "negative",
        Polarity::Positive => "slide",
    };
    format!("{}, {kind}", format_name(&s.format()))
}

pub fn roll_summary(snap: &Snapshot) -> String {
    let s = &snap.settings;
    format!("{}, {} frame{}", s.name, s.frames, plural(s.frames))
}

pub fn rollnote_summary(snap: &Snapshot) -> String {
    let s = &snap.settings;
    if snap.rollnote.key.is_none() {
        "No key".into()
    } else if s.sends_now().is_some() {
        s.rollnote_shoot_name.clone()
    } else {
        "Not sending".into()
    }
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
    // the scan's pictures go, in order, to the frames without a picture
    let free = free_frames(&frames.list);
    let count = s.frames as usize;
    let frames_of = |n: usize| if n == 1 { "frame" } else { "frames" };
    Some(if free.is_empty() {
        (
            false,
            format!(
                "RollNote: every frame of {name} has a picture: nothing will be sent. Add \
                 frames in RollNote first."
            ),
        )
    } else if free.len() >= count {
        let to = &free[..count];
        let numbers: Vec<u32> = (0..count as u32)
            .map(|i| s.start.saturating_add(i))
            .collect();
        if to == numbers.as_slice() {
            (
                true,
                format!(
                    "RollNote: sent to {name}, {} {}",
                    frames_of(to.len()),
                    numbers_text(to)
                ),
            )
        } else {
            let (pictures, go) = if count == 1 {
                ("picture", "goes")
            } else {
                ("pictures", "go")
            };
            (
                false,
                format!(
                    "RollNote: {pictures} {} {go} to {} {} of {name}: their numbers don't \
                     match.",
                    numbers_text(&numbers),
                    frames_of(count),
                    numbers_text(to)
                ),
            )
        }
    } else {
        let (k, rest) = (free.len(), count - free.len());
        let first = if k == 1 {
            "the first picture goes there".to_string()
        } else {
            format!("the first {k} pictures go there")
        };
        let others = if rest == 1 { "other" } else { "others" };
        (
            false,
            format!(
                "RollNote: {name} has {k} {} without a picture ({}): {first}, the {rest} \
                 {others} won't be sent.",
                frames_of(k),
                numbers_text(&free),
            ),
        )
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
            match snap.waiting.as_ref().map(|w| w.kind) {
                Some(WaitingFor::FilmBase) => {
                    "Waiting for you: go on with a guess of the film's base, or stop."
                }
                Some(WaitingFor::BareFilm) => {
                    "Waiting for you: the end of the roll, or a frame to skip or shoot?"
                }
                _ => "Waiting for you to line up the frame.",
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

/// What a paused scan can be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Shoot,
    Skip,
    End,
    Stop,
}

/// The banner over a paused scan: its title, its text, and its buttons, the one first the
/// answer expected.
pub fn pause_texts(waiting: &Waiting) -> (String, String, Vec<(Reply, &'static str)>) {
    let n = waiting.n;
    match waiting.kind {
        WaitingFor::FilmBase => (
            "This film's base looks different".into(),
            "This film is clearer than the base measured at the calibration, so that measure \
             is not this film's. Go on with a guess of the base from each picture, or stop and \
             calibrate again for this film."
                .into(),
            vec![
                (Reply::Shoot, "Go on with a guess"),
                (Reply::Stop, "Stop scan"),
            ],
        ),
        WaitingFor::LineUp => (
            format!("Frame {n} wasn't found"),
            "Line it up with the arrows below, then shoot it.".into(),
            vec![(Reply::Shoot, "Shoot it"), (Reply::Stop, "Stop scan")],
        ),
        WaitingFor::BareFilm => {
            let (end, skip, shoot) = (
                (Reply::End, "End of roll"),
                (Reply::Skip, "Skip it"),
                (Reply::Shoot, "Shoot it"),
            );
            (
                if waiting.end {
                    format!("Frame {n}: the end of the roll?")
                } else {
                    format!("Frame {n} is bare film")
                },
                format!(
                    "There is only bare film where frame {n} should be: the end of the roll, \
                     or a blank or failed frame. Skip it to look one frame further, or shoot \
                     it as it is, lined up with the arrows below."
                ),
                if waiting.end {
                    vec![end, skip, shoot]
                } else {
                    vec![skip, shoot, end]
                },
            )
        }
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
        "off" => Some("Starting the live view…".into()),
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

    use crate::settings::Settings;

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
            "last_event_id": 0,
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
        let none = snap(json!({ "calibration": null, "camera": null }));
        let ready = ready_items(&none, &calibration_info(&none));
        assert_eq!(
            ready[2],
            Ready {
                ok: false,
                text: "Not calibrated yet".into(),
                fix: Some(Fix::Calibrate)
            }
        );
        assert_eq!(ready[0].fix, Some(Fix::Refresh));
        assert_eq!(ready[1].fix, None);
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
            Ready {
                ok: true,
                text: "RollNote: sent to Paris, frames 1 to 36".into(),
                fix: None
            }
        );
    }

    #[test]
    fn rollnote_line_warns_when_numbers_do_not_match() {
        assert_eq!(
            line(paris(40, &[1, 2, 5])),
            warns(
                "RollNote: pictures 1 to 36 go to frames 3, 4 and 6 to 39 of Paris: their \
                 numbers don't match."
            )
        );
        let mut one = paris(3, &[1]);
        one["settings"]["frames"] = json!(1);
        assert_eq!(
            line(one),
            warns("RollNote: picture 1 goes to frame 2 of Paris: their numbers don't match.")
        );
    }

    #[test]
    fn rollnote_line_when_frames_are_missing() {
        assert_eq!(
            line(paris(30, &[1])),
            warns(
                "RollNote: Paris has 29 frames without a picture (2 to 30): the first 29 \
                 pictures go there, the 7 others won't be sent."
            )
        );
        assert_eq!(
            line(paris(3, &[1, 2])),
            warns(
                "RollNote: Paris has 1 frame without a picture (3): the first picture goes \
                 there, the 35 others won't be sent."
            )
        );
        assert_eq!(
            line(paris(3, &[1, 2, 3])),
            warns(
                "RollNote: every frame of Paris has a picture: nothing will be sent. Add \
                 frames in RollNote first."
            )
        );
    }

    #[test]
    fn rollnote_line_in_positives_mode() {
        let mut positives = paris(3, &[]);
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
        assert_eq!(line(positives).map(|(ready, _)| ready), Some(false));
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
        // the frames read are another shoot's (the one picked before): the count listed
        let mut rome = paris.clone();
        rome["rollnote"]["frames"]["shoot"] = json!("s2");
        rome["rollnote"]["shoots"][0]["frameCount"] = json!(24);
        assert_eq!(
            shoot_details(&snap(rome)).as_deref(),
            Some("24 frames · Portra 400")
        );
        // frames not read yet: the count the shoots list gives
        paris["rollnote"]["frames"] = Value::Null;
        paris["rollnote"]["shoots"][0]["frameCount"] = json!(1);
        paris["rollnote"]["shoots"][0]["film"] = Value::Null;
        assert_eq!(shoot_details(&snap(paris)).as_deref(), Some("1 frame"));
    }

    #[test]
    fn a_shoot_is_listed_with_its_film_and_whether_it_is_done() {
        let shoot = |film: Option<&str>, done| Shoot {
            id: "s1".into(),
            name: "Paris".into(),
            frame_count: 36,
            done,
            film: film.map(String::from),
        };
        assert_eq!(shoot_title(&shoot(None, false)), "Paris");
        assert_eq!(
            shoot_title(&shoot(Some("Portra 400"), true)),
            "Paris · Portra 400 (done)"
        );
    }

    #[test]
    fn rollnote_line_follows_the_first_number() {
        let mut strip = paris(12, &[1, 2, 3, 4, 5, 6]);
        strip["settings"]["start"] = json!(7);
        strip["settings"]["frames"] = json!(6);
        assert_eq!(
            line(strip),
            Some((true, "RollNote: sent to Paris, frames 7 to 12".to_string()))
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
        // every state that keeps the scanner busy says so, each in its own words
        let busy: Vec<String> = ["calibrating", "testing", "moving", "scanning"]
            .into_iter()
            .map(|state| {
                let (text, kind) = status_note(&snap(json!({ "state": state })))
                    .unwrap_or_else(|| panic!("{state} says nothing"));
                assert_eq!(kind, NoteKind::Busy, "{state}");
                text
            })
            .collect();
        let mut told_apart = busy.clone();
        told_apart.sort();
        told_apart.dedup();
        assert_eq!(told_apart.len(), busy.len(), "{busy:?}");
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
        // a scan of no frames yet: the bar empty, not undefined
        let none = snap(json!({ "state": "scanning", "progress": { "n": 0, "of": 0 } }));
        assert_eq!(counter(&none).2, 0.0);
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
        // paused while a picture is taken: told over the picture
        assert!(live_note("paused", None).is_some());
        assert_eq!(live_note("running", None), None);
        assert_eq!(
            live_note("off", None).as_deref(),
            Some("Starting the live view…")
        );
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
        // no camera and none to set up: only a camera to connect
        let (_, _, button) = empty_texts(&snap(json!({ "camera": null })));
        assert!(!button);
        // the two steps before a calibration each have their own title
        assert_ne!(base_title(BaseStep::Base), base_title(BaseStep::Frame));
        // a paused scan names the frame to line up, and the pauses ask different things
        let waiting = |kind, end| Waiting { n: 7, kind, end };
        let line_up = pause_texts(&waiting(WaitingFor::LineUp, false));
        let base = pause_texts(&waiting(WaitingFor::FilmBase, false));
        assert!(line_up.0.contains('7'), "{line_up:?}");
        assert!(line_up.0 != base.0 && line_up.1 != base.1 && line_up.2 != base.2);
        // bare film: the scanner's guess is the button offered first, and the three answers
        // are always there
        let first = |end| pause_texts(&waiting(WaitingFor::BareFilm, end)).2[0].0;
        assert_eq!(first(true), Reply::End);
        assert_eq!(first(false), Reply::Skip);
        let mut replies: Vec<_> = pause_texts(&waiting(WaitingFor::BareFilm, false))
            .2
            .iter()
            .map(|(reply, _)| format!("{reply:?}"))
            .collect();
        replies.sort();
        assert_eq!(replies, ["End", "Shoot", "Skip"]);
        assert_eq!(frames_of("120").len(), 4);
        assert_eq!(format_name("pano"), "35mm panoramic");
    }
}

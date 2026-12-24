//! Scan settings the app remembers between sessions (settings.json, in `config_dir`).
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::detect::Polarity;
use crate::files::write_whole;
use crate::{Error, Result};

/// film -> frame sizes it can be scanned at, first = default
pub const FILMS: [(&str, &[&str]); 2] = [
    ("35mm", &["standard", "panoramic"]),
    ("120", &["6x45", "6x6", "6x7", "6x9"]),
];

/// Frames on a typical roll, used as the starting frame count for each format.
/// Panoramic depends on the camera: 21 is an XPan on a 36-exposure roll.
pub const USUAL_FRAMES: [(&str, i64); 6] = [
    ("35mm", 36),
    ("pano", 21),
    ("6x45", 15),
    ("6x6", 12),
    ("6x7", 10),
    ("6x9", 8),
];

/// The user's home folder.
pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Where the settings and the calibration are kept: `~/.config/rollscan`, or
/// `%APPDATA%\rollscan` on Windows.
pub fn config_dir() -> PathBuf {
    #[cfg(windows)]
    if let Some(appdata) = dirs::config_dir() {
        return appdata.join("rollscan");
    }
    home().join(".config").join("rollscan")
}

/// The app used to be called film-scanner: the first time it runs under its new name, the
/// settings and the calibration follow it. Does nothing once the new folder exists.
pub fn adopt_old_config() {
    adopt(&home().join(".config").join("film-scanner"), &config_dir());
}

fn adopt(old: &Path, new: &Path) {
    if old.is_dir() && !new.exists() {
        let _ = std::fs::rename(old, new);
    }
}

/// A path as typed, with a leading ~ replaced by the home folder.
pub fn expand_user(path: &str) -> PathBuf {
    match path.strip_prefix('~') {
        Some("") => home(),
        Some(rest) if rest.starts_with(std::path::is_separator) => home().join(&rest[1..]),
        _ => PathBuf::from(path),
    }
}

/// What a roll's or a file's name can't contain: '/' anywhere, and on Windows also what
/// it refuses in file names. A scan would otherwise fail at its first file.
const NOT_IN_NAMES: &[char] = if cfg!(windows) {
    &['/', '\\', '<', '>', ':', '"', '|', '?', '*']
} else {
    &['/', '\\']
};

/// `chars` as a person reads them: 'a', 'b' or 'c'.
fn listed(chars: &[char]) -> String {
    let quoted: Vec<String> = chars.iter().map(|c| format!("'{c}'")).collect();
    match quoted.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

fn frames_of(film: &str) -> Option<&'static [&'static str]> {
    FILMS
        .iter()
        .find(|(name, _)| *name == film)
        .map(|(_, frames)| *frames)
}

/// The format name used by formats::FORMATS and the CLI.
pub fn format_key(film: &str, frame: &str) -> Result<String> {
    if !frames_of(film).is_some_and(|frames| frames.contains(&frame)) {
        return Err(Error::Invalid(format!(
            "'{frame}' is not a frame size for '{film}' film"
        )));
    }
    Ok(match (film, frame) {
        ("35mm", "standard") => "35mm",
        ("35mm", "panoramic") => "pano",
        _ => frame,
    }
    .to_string())
}

/// Where scans go until another folder is chosen: `film-scans` in the Pictures folder, or
/// `Film scans` in Windows' own Pictures folder (wherever OneDrive moved it).
pub fn default_out_dir() -> PathBuf {
    #[cfg(windows)]
    if let Some(pictures) = dirs::picture_dir() {
        return pictures.join("Film scans");
    }
    home().join("Pictures").join("film-scans")
}

/// What RollNote gets of a negative: the camera's picture, or the positive Convert saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sends {
    Scans,
    Positives,
}

// default: a field missing from a snapshot (the window's tests) takes the default's
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub film: String,
    pub frame: String,
    pub polarity: Polarity,
    pub name: String,
    /// What the files are called, when not after the roll: empty means the roll's name.
    pub file_name: String,
    pub out_dir: String,
    pub frames: u32,
    pub start: u32,
    pub port: Option<String>,
    /// The RollNote shoot the pictures go to (its id), and its name, to show.
    pub rollnote_shoot: Option<String>,
    pub rollnote_shoot_name: String,
    /// Sending to RollNote is on: it is, once a shoot is picked, until turned off.
    pub rollnote_send: bool,
    pub rollnote_sends: Sends,
    /// The motor turns the other way, for film fed in from the sprocket's side.
    pub reverse_motor: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            film: "35mm".into(),
            frame: "standard".into(),
            polarity: Polarity::Negative,
            name: "roll".into(),
            file_name: String::new(),
            out_dir: default_out_dir().to_string_lossy().into_owned(),
            frames: 36,
            start: 1,
            port: None,
            rollnote_shoot: None,
            rollnote_shoot_name: String::new(),
            rollnote_send: true,
            rollnote_sends: Sends::Scans,
            reverse_motor: false,
        }
    }
}

impl Settings {
    pub fn format(&self) -> String {
        format_key(&self.film, &self.frame).expect("settings are validated when loaded and saved")
    }

    /// What the scan's files are called, before their number: `<stem>_01.jpg`.
    pub fn file_stem(&self) -> &str {
        match self.file_name.trim() {
            "" => &self.name,
            custom => custom,
        }
    }

    /// The shoot pictures go to, when one is picked and sending is on.
    pub fn sends_now(&self) -> Option<&str> {
        self.rollnote_shoot
            .as_deref()
            .filter(|_| self.rollnote_send)
    }

    /// Whether RollNote gets the camera's pictures as they are shot. Slides always do:
    /// the scan is the picture. Negatives do unless the positives are sent instead.
    pub fn sends_scans(&self) -> bool {
        self.polarity == Polarity::Positive || self.rollnote_sends == Sends::Scans
    }

    fn to_map(&self) -> Map<String, Value> {
        match serde_json::to_value(self) {
            Ok(Value::Object(map)) => map,
            _ => unreachable!("settings are a JSON object"),
        }
    }

    /// The settings in a JSON object, if every one of them makes sense.
    fn from_map(map: &Map<String, Value>) -> Result<Settings> {
        let invalid = |message: &str| Error::Invalid(message.to_string());
        let shown = |v: &Value| {
            v.as_str()
                .map_or_else(|| v.to_string(), |s| format!("'{s}'"))
        };
        let film = map["film"].as_str().filter(|f| frames_of(f).is_some());
        let film =
            film.ok_or_else(|| Error::Invalid(format!("unknown film {}", shown(&map["film"]))))?;
        format_key(film, map["frame"].as_str().unwrap_or(&shown(&map["frame"])))?;
        if !matches!(map["polarity"].as_str(), Some("negative" | "positive")) {
            return Err(Error::Invalid(format!(
                "unknown film type {}",
                shown(&map["polarity"])
            )));
        }
        if !map["frames"]
            .as_i64()
            .is_some_and(|n| (1..=99).contains(&n))
        {
            return Err(invalid("frames must be a number from 1 to 99"));
        }
        if !map["start"]
            .as_i64()
            .is_some_and(|n| (1..=u32::MAX as i64).contains(&n))
        {
            return Err(invalid("the first frame number must be 1 or more"));
        }
        let not_in_names = listed(NOT_IN_NAMES);
        if !map["name"]
            .as_str()
            .is_some_and(|name| !name.trim().is_empty() && !name.contains(NOT_IN_NAMES))
        {
            return Err(invalid(&format!(
                "the roll name can't be empty or contain {not_in_names}"
            )));
        }
        if !map["file_name"]
            .as_str()
            .is_some_and(|name| !name.contains(NOT_IN_NAMES))
        {
            return Err(invalid(&format!(
                "the file name can't contain {not_in_names}"
            )));
        }
        if !map["out_dir"]
            .as_str()
            .is_some_and(|dir| !dir.trim().is_empty())
        {
            return Err(invalid("choose a folder for the scans"));
        }
        if !(map["port"].is_null() || map["port"].is_string()) {
            return Err(invalid("invalid port"));
        }
        if !(map["rollnote_shoot"].is_null() || map["rollnote_shoot"].is_string())
            || !map["rollnote_shoot_name"].is_string()
        {
            return Err(invalid("invalid RollNote shoot"));
        }
        if !map["rollnote_send"].is_boolean() {
            return Err(invalid("sending to RollNote is on or off"));
        }
        if !matches!(map["rollnote_sends"].as_str(), Some("scans" | "positives")) {
            return Err(Error::Invalid(format!(
                "RollNote gets scans or positives, not {}",
                shown(&map["rollnote_sends"])
            )));
        }
        if !map["reverse_motor"].is_boolean() {
            return Err(invalid("the motor turns one way or the other"));
        }
        serde_json::from_value(Value::Object(map.clone()))
            .map_err(|e| Error::Invalid(e.to_string()))
    }
}

/// What was last read of a file, read again only once the file has changed: the live view
/// needs the settings and the calibration at each of its frames.
pub(crate) struct Kept<T>(Option<(SystemTime, u64, T)>);

impl<T: Clone> Kept<T> {
    pub fn new() -> Self {
        Kept(None)
    }

    /// When the file at `path` was written, and what `read` makes of it.
    pub fn get(
        &mut self,
        path: &Path,
        read: impl FnOnce(&Path) -> io::Result<T>,
    ) -> io::Result<(SystemTime, T)> {
        // looked at before it is read: changed in between, it is read again next time
        let file = std::fs::metadata(path)?;
        let (written, len) = (file.modified()?, file.len());
        if let Some((at, was, value)) = &self.0
            && (*at, *was) == (written, len)
        {
            return Ok((written, value.clone()));
        }
        let value = read(path)?;
        self.0 = Some((written, len, value.clone()));
        Ok((written, value))
    }

    /// The file was just written: it is read again, even if its time and length don't tell.
    pub fn forget(&mut self) {
        self.0 = None;
    }
}

/// The settings saved in the file at `path`; anything missing, unknown or invalid falls
/// back to the default. A file that isn't a JSON object is moved aside, to
/// `settings.json.broken`, before the defaults are written over it.
fn read(path: &Path) -> io::Result<Settings> {
    let mut settings = Settings::default();
    let Ok(Value::Object(saved)) = serde_json::from_slice(&std::fs::read(path)?) else {
        std::fs::rename(path, path.with_extension("json.broken"))?;
        return Ok(settings);
    };
    let mut whole = settings.to_map();
    for (key, value) in &mut whole {
        if let Some(saved) = saved.get(key) {
            *value = saved.clone();
        }
    }
    if let Ok(valid) = Settings::from_map(&whole) {
        return Ok(valid);
    }
    // Something in there makes no sense: the rest is kept.
    // film and frame only make sense together, so they are taken (or dropped) as a pair
    let groups: [&[&str]; 12] = [
        &["film", "frame"],
        &["polarity"],
        &["name"],
        &["file_name"],
        &["out_dir"],
        &["frames"],
        &["start"],
        &["port"],
        // the name is only what the window shows of the shoot: it goes with its id
        &["rollnote_shoot", "rollnote_shoot_name"],
        &["rollnote_send"],
        &["rollnote_sends"],
        &["reverse_motor"],
    ];
    for group in groups {
        let mut trial = settings.to_map();
        for &key in group {
            if let Some(value) = saved.get(key) {
                trial.insert(key.to_string(), value.clone());
            }
        }
        if let Ok(valid) = Settings::from_map(&trial) {
            settings = valid;
        }
    }
    Ok(settings)
}

pub struct SettingsStore {
    pub path: PathBuf,
    /// The settings as last read. Held for as long as a change takes.
    kept: Mutex<Kept<Settings>>,
}

impl SettingsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        SettingsStore {
            path: path.into(),
            kept: Mutex::new(Kept::new()),
        }
    }

    fn kept(&self) -> MutexGuard<'_, Kept<Settings>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Saved settings; anything missing, unknown or invalid falls back to the default.
    pub fn load(&self) -> Settings {
        self.kept()
            .get(&self.path, read)
            .map_or_else(|_| Settings::default(), |(_, settings)| settings)
    }

    /// Apply changes, validate, save. Changing the film picks its first frame size if the
    /// current one doesn't fit.
    pub fn update(&self, changes: &Map<String, Value>) -> Result<Settings> {
        // held until saved: of two changes at once, the second would undo the first
        let mut kept = self.kept();
        let current = match kept.get(&self.path, read) {
            Ok((_, settings)) => settings,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(e.into()), // there, but unreadable: not written over
        };
        let mut new = current.to_map();
        // sorted: the order the keys were given in says nothing
        let mut unknown: Vec<&str> = changes
            .keys()
            .filter(|k| !new.contains_key(*k))
            .map(String::as_str)
            .collect();
        unknown.sort_unstable();
        if !unknown.is_empty() {
            return Err(Error::Invalid(format!(
                "unknown setting(s): {}",
                unknown.join(", ")
            )));
        }
        new.extend(changes.clone());
        if changes.contains_key("film")
            && !changes.contains_key("frame")
            && let Some(frames) = new["film"].as_str().and_then(frames_of)
            && !new["frame"]
                .as_str()
                .is_some_and(|frame| frames.contains(&frame))
        {
            new.insert("frame".into(), frames[0].into());
        }
        // follow the format's usual frame count, unless the user typed their own number
        // (any format's usual count counts as "not typed", e.g. 36 left over on panoramic)
        let format_changed = (&new["film"], &new["frame"])
            != (
                &current.film.as_str().into(),
                &current.frame.as_str().into(),
            );
        if format_changed
            && !changes.contains_key("frames")
            && USUAL_FRAMES
                .iter()
                .any(|&(_, usual)| usual == current.frames as i64)
        {
            let format = Settings::from_map(&new)?.format();
            let usual = USUAL_FRAMES
                .iter()
                .find(|(name, _)| *name == format)
                .map(|&(_, n)| n);
            new.insert("frames".into(), usual.into());
        }
        let new = Settings::from_map(&new)?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        write_whole(&self.path, |file| {
            serde_json::to_writer_pretty(file, &new).map_err(io::Error::from)
        })?;
        kept.forget();
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::tmp_dir;

    fn store() -> SettingsStore {
        SettingsStore::new(tmp_dir().join("settings.json"))
    }

    fn update(store: &SettingsStore, changes: Value) -> Result<Settings> {
        store.update(changes.as_object().unwrap())
    }

    #[test]
    fn format_key_maps_frames() {
        assert_eq!(format_key("35mm", "standard").unwrap(), "35mm");
        assert_eq!(format_key("35mm", "panoramic").unwrap(), "pano");
        assert_eq!(format_key("120", "6x7").unwrap(), "6x7");
    }

    #[test]
    fn frame_must_match_film() {
        let err = format_key("35mm", "6x7").unwrap_err();
        assert_eq!(err.to_string(), "'6x7' is not a frame size for '35mm' film");
    }

    #[test]
    fn defaults_on_first_run() {
        let s = store().load();
        assert_eq!(
            (s.film.as_str(), s.frame.as_str(), s.polarity),
            ("35mm", "standard", Polarity::Negative)
        );
        assert_eq!(
            (s.name.as_str(), s.frames, s.start, s.port),
            ("roll", 36, 1, None)
        );
    }

    #[test]
    fn files_are_named_after_the_roll_unless_given_a_name() {
        let store = store();
        assert_eq!(store.load().file_stem(), "roll");
        let s = update(&store, json!({"name": "roll42", "file_name": " paris "})).unwrap();
        assert_eq!((s.name.as_str(), s.file_stem()), ("roll42", "paris"));
        assert_eq!(
            update(&store, json!({"file_name": "  "}))
                .unwrap()
                .file_stem(),
            "roll42"
        );
        assert_eq!(
            update(&store, json!({"file_name": "a/b"}))
                .unwrap_err()
                .to_string(),
            format!("the file name can't contain {}", listed(NOT_IN_NAMES))
        );
    }

    #[test]
    fn update_saves_and_reloads() {
        let store = store();
        update(
            &store,
            json!({"name": "roll42", "frames": 24, "port": "/dev/ttyACM1"}),
        )
        .unwrap();
        let s = SettingsStore::new(&store.path).load();
        assert_eq!(
            (s.name.as_str(), s.frames, s.port.as_deref()),
            ("roll42", 24, Some("/dev/ttyACM1"))
        );
    }

    #[test]
    fn saved_file_is_the_one_the_python_app_wrote_plus_newer_settings() {
        let store = store();
        let saved = update(&store, json!({"out_dir": "/scans"})).unwrap();
        let text = std::fs::read_to_string(&store.path).unwrap();
        assert_eq!(
            text,
            "{\n  \"film\": \"35mm\",\n  \"frame\": \"standard\",\n  \"polarity\": \"negative\",\n  \
             \"name\": \"roll\",\n  \"file_name\": \"\",\n  \"out_dir\": \"/scans\",\n  \"frames\": 36,\n  \"start\": 1,\n  \"port\": null,\n  \
             \"rollnote_shoot\": null,\n  \"rollnote_shoot_name\": \"\",\n  \"rollnote_send\": true,\n  \"rollnote_sends\": \"scans\",\n  \"reverse_motor\": false\n}"
        );
        assert_eq!(store.load(), saved);
    }

    #[test]
    fn update_rejects_what_makes_no_sense() {
        let store = store();
        let roll_name_refused = format!(
            "the roll name can't be empty or contain {}",
            listed(NOT_IN_NAMES)
        );
        for (changes, message) in [
            (
                json!({"frame": "6x7"}),
                "'6x7' is not a frame size for '35mm' film",
            ),
            (json!({"film": "8mm"}), "unknown film '8mm'"),
            (json!({"polarity": "sepia"}), "unknown film type 'sepia'"),
            (json!({"frames": 0}), "frames must be a number from 1 to 99"),
            (
                json!({"frames": "12"}),
                "frames must be a number from 1 to 99",
            ),
            (
                json!({"frames": 12.5}),
                "frames must be a number from 1 to 99",
            ),
            (
                json!({"start": 0}),
                "the first frame number must be 1 or more",
            ),
            (json!({"name": " "}), roll_name_refused.as_str()),
            (json!({"name": "a/b"}), roll_name_refused.as_str()),
            (json!({"out_dir": ""}), "choose a folder for the scans"),
            (json!({"port": 3}), "invalid port"),
            (json!({"rollnote_shoot_name": 3}), "invalid RollNote shoot"),
            (
                json!({"zoom": 2, "colour": 1}),
                "unknown setting(s): colour, zoom",
            ),
        ] {
            assert_eq!(update(&store, changes).unwrap_err().to_string(), message);
        }
        assert!(!store.path.exists());
    }

    #[test]
    fn changes_made_at_once_are_all_kept() {
        let store = store();
        std::thread::scope(|scope| {
            for key in ["name", "file_name"] {
                let store = &store;
                scope.spawn(move || {
                    for i in 0..20 {
                        let value = format!("roll{i}");
                        update(store, json!({ key: value })).unwrap();
                        let saved = store.load();
                        let saved = if key == "name" {
                            saved.name
                        } else {
                            saved.file_name
                        };
                        assert_eq!(saved, value);
                    }
                });
            }
        });
    }

    #[test]
    fn a_file_is_read_again_only_once_it_has_changed() {
        let path = tmp_dir().join("kept.txt");
        std::fs::write(&path, "one").unwrap();
        let mut kept = Kept::new();
        let mut reads = 0;
        let mut get = || {
            let read = |path: &Path| {
                reads += 1;
                std::fs::read_to_string(path)
            };
            kept.get(&path, read).unwrap().1
        };
        assert_eq!((get(), get()), ("one".into(), "one".into()));
        std::fs::write(&path, "three").unwrap();
        assert_eq!(get(), "three");
        assert_eq!(reads, 2);
    }

    #[test]
    fn changing_film_resets_frame_to_first_size() {
        let store = store();
        update(&store, json!({"frame": "panoramic"})).unwrap();
        assert_eq!(
            update(&store, json!({"film": "120"})).unwrap().frame,
            "6x45"
        );
    }

    #[test]
    fn corrupt_settings_fall_back_to_defaults() {
        for content in [
            "{not json",
            r#"{"bogus": 1, "frames": "x", "film": "8mm"}"#,
            "[1, 2]",
        ] {
            let store = store();
            std::fs::write(&store.path, content).unwrap();
            let s = store.load();
            assert_eq!((s.film.as_str(), s.frames), ("35mm", 36));
        }
    }

    #[test]
    fn settings_that_are_not_json_are_kept_aside_before_a_change() {
        let store = store();
        std::fs::write(&store.path, "{\"name\": \"trip\",").unwrap();
        update(&store, json!({"frames": 12})).unwrap();
        let aside = store.path.with_extension("json.broken");
        assert_eq!(
            std::fs::read_to_string(aside).unwrap(),
            "{\"name\": \"trip\","
        );
        assert_eq!(store.load().frames, 12);
    }

    #[test]
    fn what_is_valid_in_a_damaged_file_is_kept() {
        let store = store();
        std::fs::write(
            &store.path,
            r#"{"film": "120", "frame": "standard", "name": "trip", "start": 0}"#,
        )
        .unwrap();
        let s = store.load();
        assert_eq!(
            (s.film.as_str(), s.frame.as_str(), s.name.as_str(), s.start),
            ("35mm", "standard", "trip", 1)
        );
    }

    #[test]
    #[cfg(windows)]
    fn names_windows_cant_save_are_refused() {
        let store = store();
        for changes in [json!({"name": "Trip: Paris"}), json!({"file_name": "a?"})] {
            assert!(matches!(update(&store, changes), Err(Error::Invalid(_))));
        }
    }

    #[test]
    fn saved_120_frame_reloads() {
        let store = store();
        update(&store, json!({"film": "120", "frame": "6x7"})).unwrap();
        let s = SettingsStore::new(&store.path).load();
        assert_eq!(
            (s.film.as_str(), s.frame.as_str(), s.format().as_str()),
            ("120", "6x7", "6x7")
        );
    }

    #[test]
    fn changing_format_sets_its_usual_frame_count() {
        let store = store();
        assert_eq!(update(&store, json!({"film": "120"})).unwrap().frames, 15); // 6x4.5, the first 120 size
        assert_eq!(update(&store, json!({"frame": "6x9"})).unwrap().frames, 8);
        assert_eq!(
            update(&store, json!({"film": "35mm", "frame": "panoramic"}))
                .unwrap()
                .frames,
            21
        );
        assert_eq!(
            update(&store, json!({"frame": "standard"})).unwrap().frames,
            36
        );
    }

    #[test]
    fn a_frame_count_you_typed_is_kept() {
        let store = store();
        update(&store, json!({"frames": 20})).unwrap();
        assert_eq!(
            update(&store, json!({"film": "120", "frame": "6x6"}))
                .unwrap()
                .frames,
            20
        );
    }

    #[test]
    fn frames_given_with_the_format_change_win() {
        let frames = update(
            &store(),
            json!({"film": "120", "frame": "6x7", "frames": 5}),
        )
        .unwrap()
        .frames;
        assert_eq!(frames, 5);
    }

    #[test]
    fn a_usual_count_from_another_format_still_follows() {
        // settings saved before counts followed the format: panoramic with 35mm's 36
        let store = store();
        std::fs::write(
            &store.path,
            r#"{"film": "35mm", "frame": "panoramic", "frames": 36}"#,
        )
        .unwrap();
        assert_eq!(update(&store, json!({"film": "120"})).unwrap().frames, 15);
    }

    #[test]
    fn expand_user_replaces_a_leading_tilde() {
        assert_eq!(expand_user("~"), home());
        assert_eq!(
            expand_user("~/Pictures/scans"),
            home().join("Pictures/scans")
        );
        assert_eq!(expand_user("/mnt/~x"), std::path::Path::new("/mnt/~x"));
        assert_eq!(
            expand_user("~other/scans"),
            std::path::Path::new("~other/scans")
        );
        #[cfg(windows)]
        assert_eq!(expand_user("~\\Pictures"), home().join("Pictures"));
    }

    #[test]
    #[cfg(not(windows))]
    fn settings_are_kept_in_the_home_folder() {
        assert!(home().is_absolute(), "{}", home().display());
        assert_eq!(config_dir(), home().join(".config/rollscan"));
    }

    #[test]
    fn characters_are_listed_as_a_person_reads_them() {
        assert_eq!(listed(&['/']), "'/'");
        assert_eq!(listed(&['/', '\\', '?']), r"'/', '\' or '?'");
        assert_eq!(listed(&[]), "");
    }

    #[test]
    fn the_old_app_s_settings_move_once() {
        let dir = tmp_dir();
        let (old, new) = (dir.join("film-scanner"), dir.join("rollscan"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.json"), "{}").unwrap();
        adopt(&old, &new);
        assert!(new.join("settings.json").exists() && !old.exists());
        // once the new folder is there, even empty, the old one is left alone
        std::fs::remove_file(new.join("settings.json")).unwrap();
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.json"), "{}").unwrap();
        adopt(&old, &new);
        assert!(old.join("settings.json").exists() && !new.join("settings.json").exists());
    }

    #[test]
    fn rollnote_defaults_send_scans_once_a_shoot_is_picked() {
        let store = store();
        let s = store.load();
        assert_eq!(
            (&s.rollnote_shoot, s.rollnote_send, s.rollnote_sends),
            (&None, true, Sends::Scans)
        );
        assert_eq!(s.sends_now(), None);
        let s = update(
            &store,
            json!({"rollnote_shoot": "s1", "rollnote_shoot_name": "Paris"}),
        )
        .unwrap();
        assert_eq!(s.sends_now(), Some("s1"));
        let s = SettingsStore::new(&store.path).load();
        assert_eq!(
            (s.rollnote_shoot.as_deref(), s.rollnote_shoot_name.as_str()),
            (Some("s1"), "Paris")
        );
        let s = update(&store, json!({"rollnote_send": false})).unwrap();
        assert_eq!(s.sends_now(), None);
    }

    #[test]
    fn a_bad_rollnote_sends_falls_back_to_scans() {
        let store = store();
        std::fs::write(
            &store.path,
            r#"{"name": "paris", "rollnote_sends": "prints", "rollnote_send": "yes"}"#,
        )
        .unwrap();
        let s = store.load();
        assert_eq!(
            (s.name.as_str(), s.rollnote_sends, s.rollnote_send),
            ("paris", Sends::Scans, true)
        );
        assert!(update(&store, json!({"rollnote_sends": "prints"})).is_err());
        assert!(update(&store, json!({"rollnote_shoot": 3})).is_err());
    }

    #[test]
    fn the_motor_turns_the_usual_way_unless_told_otherwise() {
        let store = store();
        assert!(!store.load().reverse_motor);
        assert!(
            update(&store, json!({"reverse_motor": true}))
                .unwrap()
                .reverse_motor
        );
        assert!(SettingsStore::new(&store.path).load().reverse_motor);
        assert!(update(&store, json!({"reverse_motor": "yes"})).is_err());
        std::fs::write(&store.path, r#"{"name": "paris", "reverse_motor": 1}"#).unwrap();
        let s = store.load();
        assert_eq!((s.name.as_str(), s.reverse_motor), ("paris", false));
    }

    #[test]
    fn slides_send_their_scans_whatever_negatives_send() {
        let store = store();
        let s = update(&store, json!({"rollnote_sends": "positives"})).unwrap();
        assert!(!s.sends_scans());
        let s = update(&store, json!({"polarity": "positive"})).unwrap();
        assert!(s.sends_scans());
    }
}

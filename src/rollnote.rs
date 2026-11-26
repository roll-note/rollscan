//! RollNote, the notebook of the shots: the shoot a roll belongs to, its frames, and the
//! pictures put on them. Rollscan talks to RollNote's API with a key made in RollNote.
use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::Result;

/// Where the API is, unless `ROLLSCAN_ROLLNOTE_URL` says otherwise (a local API, to develop).
const API: &str = "https://api.roll-note.com";
/// The key's file in the config folder: kept out of settings.json, which the window reads.
pub const KEY_FILE: &str = "rollnote.json";

pub fn base_url() -> String {
    std::env::var("ROLLSCAN_ROLLNOTE_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .map_or_else(|| API.into(), |url| url.trim().trim_end_matches('/').into())
}

/// A shoot: one roll in RollNote. Read from the API (`doneAt`, `film: {name}`) and from
/// the snapshot the window reads (`done`, `film` as a name).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shoot {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub frame_count: u32,
    #[serde(alias = "doneAt", default, deserialize_with = "is_set")]
    pub done: bool,
    #[serde(default, deserialize_with = "film_name")]
    pub film: Option<String>,
}

/// A frame of a shoot: its number, 1 to N without gaps, and whether it has a picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub id: String,
    pub number: u32,
    #[serde(alias = "imageId", default, deserialize_with = "is_set")]
    pub has_picture: bool,
}

/// A flag, or the API's value that stands for it: a date or an id when set, null when not.
fn is_set<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<bool, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Bool(set) => set,
        Value::Null => false,
        _ => true,
    })
}

/// A film's name, or the API's film object holding it.
fn film_name<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::String(name) => Some(name),
        Value::Object(film) => film.get("name").and_then(Value::as_str).map(String::from),
        _ => None,
    })
}

/// The number of a file named `<file_stem>_<number>` (its stem, without the extension).
pub fn frame_number(stem: &str, file_stem: &str) -> Option<u32> {
    let digits = stem.strip_prefix(file_stem)?.strip_prefix('_')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|&n| n > 0)
}

/// What sending pictures numbered `numbers` to a shoot will do there.
#[derive(Debug, PartialEq)]
pub struct Outlook {
    /// The frames that will be added, first and last: the shoot has fewer.
    pub added: Option<(u32, u32)>,
    /// The numbers whose frame already has a picture, which will be replaced.
    pub replaced: Vec<u32>,
    /// The shoot is marked done: frames can't be added to it.
    pub done: bool,
}

pub fn outlook(shoot: &Shoot, frames: &[Frame], numbers: &[u32]) -> Outlook {
    let count = frames.iter().map(|f| f.number).max().unwrap_or(0);
    let last = numbers.iter().copied().max().unwrap_or(0);
    let mut replaced: Vec<u32> = numbers
        .iter()
        .copied()
        .filter(|n| frames.iter().any(|f| f.number == *n && f.has_picture))
        .collect();
    replaced.sort_unstable();
    replaced.dedup();
    Outlook {
        added: (last > count).then_some((count + 1, last)),
        replaced,
        done: shoot.done,
    }
}

/// Frame numbers as a person reads them: `1 to 3, 5 and 7 to 9`.
pub fn numbers_text(numbers: &[u32]) -> String {
    let mut sorted = numbers.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let mut j = i;
        while j + 1 < sorted.len() && sorted[j + 1] == sorted[j] + 1 {
            j += 1;
        }
        // a run of three or more reads better as a range; two stay listed
        if j - i >= 2 {
            parts.push(format!("{} to {}", sorted[i], sorted[j]));
        } else {
            parts.extend(sorted[i..=j].iter().map(u32::to_string));
        }
        i = j + 1;
    }
    match parts.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// A key as the window shows it: its start only.
pub fn key_shown(key: &str) -> String {
    format!("{}…", key.chars().take(6).collect::<String>())
}

/// The key kept in `dir`, if there is one.
pub fn load_key(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(KEY_FILE)).ok()?;
    let saved: Value = serde_json::from_str(&text).ok()?;
    saved["key"]
        .as_str()
        .filter(|key| !key.is_empty())
        .map(String::from)
}

/// Keeps the key in `dir`, readable by this user only.
pub fn save_key(dir: &Path, key: &str) -> Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let path = dir.join(KEY_FILE);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        // a file made before by hand keeps its mode: set it again
        if path.exists() {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        }
    }
    let mut file = options.open(&path)?;
    file.write_all(json!({ "key": key }).to_string().as_bytes())?;
    Ok(())
}

pub fn remove_key(dir: &Path) -> Result<()> {
    match std::fs::remove_file(dir.join(KEY_FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::tmp_dir;

    fn frames(count: u32, with_picture: &[u32]) -> Vec<Frame> {
        (1..=count)
            .map(|number| Frame {
                id: format!("f{number}"),
                number,
                has_picture: with_picture.contains(&number),
            })
            .collect()
    }

    fn shoot(frame_count: u32) -> Shoot {
        Shoot {
            id: "s".into(),
            name: "Paris".into(),
            frame_count,
            done: false,
            film: None,
        }
    }

    #[test]
    fn frame_number_of_stems() {
        assert_eq!(frame_number("paris_07", "paris"), Some(7));
        assert_eq!(frame_number("paris_100", "paris"), Some(100));
        assert_eq!(frame_number("paris_7b", "paris"), None);
        assert_eq!(frame_number("rome_07", "paris"), None);
        assert_eq!(frame_number("paris_00", "paris"), None);
        assert_eq!(frame_number("paris", "paris"), None);
        assert_eq!(frame_number("my_roll_03", "my_roll"), Some(3));
    }

    #[test]
    fn outlook_adds_past_the_shoot() {
        let numbers: Vec<u32> = (1..=36).collect();
        let outlook = outlook(&shoot(30), &frames(30, &[]), &numbers);
        assert_eq!(outlook.added, Some((31, 36)));
        assert!(outlook.replaced.is_empty());
    }

    #[test]
    fn outlook_second_strip_on_short_shoot() {
        let numbers: Vec<u32> = (7..=12).collect();
        assert_eq!(outlook(&shoot(3), &frames(3, &[]), &numbers).added, Some((4, 12)));
    }

    #[test]
    fn outlook_lists_pictures_replaced() {
        let numbers: Vec<u32> = (1..=12).collect();
        let outlook = outlook(&shoot(12), &frames(12, &[7, 8, 9, 11]), &numbers);
        assert_eq!(outlook.replaced, vec![7, 8, 9, 11]);
        assert_eq!(outlook.added, None);
    }

    #[test]
    fn numbers_text_collapses_runs() {
        assert_eq!(numbers_text(&[7]), "7");
        assert_eq!(numbers_text(&[7, 8, 9]), "7 to 9");
        assert_eq!(numbers_text(&[1, 2, 5]), "1, 2 and 5");
        assert_eq!(numbers_text(&[1, 2, 3, 5, 7, 8, 9]), "1 to 3, 5 and 7 to 9");
    }

    #[test]
    fn key_file_round_trip() {
        let dir = tmp_dir();
        save_key(&dir, "rn_abcdef123").unwrap();
        assert_eq!(load_key(&dir).as_deref(), Some("rn_abcdef123"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(KEY_FILE)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        remove_key(&dir).unwrap();
        assert_eq!(load_key(&dir), None);
    }

    #[test]
    fn key_is_shown_by_its_start_only() {
        assert_eq!(key_shown("rn_abcdef123"), "rn_abc…");
    }

    #[test]
    fn shoot_from_api_json() {
        let done: Shoot = serde_json::from_value(json!({
            "id": "s1", "name": "Paris", "frameCount": 36, "doneAt": "2026-05-01T10:00:00.000Z",
            "film": { "id": "f", "name": "Portra 400" }, "isPinned": false,
        }))
        .unwrap();
        assert!(done.done);
        assert_eq!(done.frame_count, 36);
        assert_eq!(done.film.as_deref(), Some("Portra 400"));
        let open: Shoot = serde_json::from_value(json!({
            "id": "s2", "name": "Rome", "frameCount": 0, "doneAt": null, "film": null,
        }))
        .unwrap();
        assert!(!open.done);
        assert_eq!(open.film, None);
    }

    #[test]
    fn frame_from_api_json() {
        let frame: Frame = serde_json::from_value(json!({
            "id": "f1", "number": 3, "imageId": "0190-…", "notes": null,
        }))
        .unwrap();
        assert_eq!(frame.number, 3);
        assert!(frame.has_picture);
    }
}

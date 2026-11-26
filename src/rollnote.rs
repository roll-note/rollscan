//! RollNote, the notebook of the shots: the shoot a roll belongs to, its frames, and the
//! pictures put on them. Rollscan talks to RollNote's API with a key made in RollNote.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::{Error, Result};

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

/// What Convert sends of the negatives it holds, and what it leaves out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sorted {
    /// The negative's id, its frame number and its file's stem, by number.
    pub send: Vec<(u64, u32, String)>,
    /// Of this roll, but with no positive saved.
    pub not_converted: usize,
    /// Not named after this roll: no frame number.
    pub not_this_roll: usize,
    /// The numbers past the end of a shoot marked done, which can't take new frames.
    pub past_done: Vec<u32>,
}

/// Sorts negatives (id, file stem) into what Convert sends: those of the roll named
/// `file_stem` whose positive is saved, by frame number.
pub fn sort_positives(
    raws: &[(u64, String)],
    file_stem: &str,
    positive_exists: impl Fn(&str) -> bool,
) -> Sorted {
    let mut sorted = Sorted::default();
    for (id, stem) in raws {
        match frame_number(stem, file_stem) {
            None => sorted.not_this_roll += 1,
            Some(_) if !positive_exists(stem) => sorted.not_converted += 1,
            Some(n) => sorted.send.push((*id, n, stem.clone())),
        }
    }
    sorted.send.sort_by_key(|&(_, n, _)| n);
    sorted
}

/// What sending `sorted` to a shoot will do there. On a shoot marked done, the pictures
/// past its last frame are taken out of `sorted.send` into `sorted.past_done`.
pub fn fit_to_shoot(sorted: &mut Sorted, shoot: &Shoot, frames: &[Frame]) -> Outlook {
    let numbers: Vec<u32> = sorted.send.iter().map(|&(_, n, _)| n).collect();
    let out = outlook(shoot, frames, &numbers);
    if let (true, Some((first, _))) = (out.done, out.added) {
        let (send, past): (Vec<_>, Vec<_>) = std::mem::take(&mut sorted.send)
            .into_iter()
            .partition(|&(_, n, _)| n < first);
        sorted.send = send;
        sorted.past_done = past.into_iter().map(|(_, n, _)| n).collect();
    }
    out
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

/// Why RollNote didn't do what it was asked.
#[derive(Clone, Debug)]
pub enum ApiError {
    /// No key, or a key RollNote no longer takes (deleted, expired).
    Refused,
    /// RollNote couldn't be reached: no network, a timeout, the API down.
    Unreachable(String),
    /// RollNote answered no, and said why.
    Said(String),
}

/// Which kind of `ApiError` it was, as the window reads it from the snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Refused,
    Unreachable,
    Said,
}

impl ApiError {
    pub fn cause(&self) -> Cause {
        match self {
            ApiError::Refused => Cause::Refused,
            ApiError::Unreachable(_) => Cause::Unreachable,
            ApiError::Said(_) => Cause::Said,
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            ApiError::Refused => f.write_str(
                "RollNote refused the key: make a new one in RollNote, under Profile, Connected \
                 apps, Rollscan",
            ),
            ApiError::Unreachable(why) => write!(f, "Can't reach RollNote: {why}"),
            ApiError::Said(text) => f.write_str(text),
        }
    }
}

/// What an error answer says: its `message`, a text or a list of them.
fn message(body: &Value, status: u16) -> String {
    match &body["message"] {
        Value::String(text) => text.clone(),
        Value::Array(texts) => texts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(". "),
        _ => format!("RollNote answered {status}"),
    }
}

const KEY_HEADER: &str = "x-api-key";
/// Tries again after a 429 or a 503 (RollNote busy), waiting what it asks, or this.
const RETRIES: u32 = 3;
const RETRY_WAIT: u64 = 5;
// No picture holds these bytes at the start of a line, so the boundary can be fixed.
const BOUNDARY: &str = "rollscan-picture-7c1f0e93b2";

/// What a request sends.
enum Body<'a> {
    Nothing,
    Json(Value),
    Picture(&'a [u8]),
}

#[derive(Default)]
struct Kept {
    key: Option<String>,
    shoots: Vec<Shoot>,
    /// The frames last read, of one shoot: the one picked.
    frames: Option<(String, Vec<Frame>)>,
    /// Why the shoots or the frames couldn't be read, last time.
    error: Option<ApiError>,
}

/// RollNote's API, with the key and what was last read from it. Shared by the window
/// and the scan: no lock is held during a request.
pub struct RollNote {
    dir: PathBuf,
    base: String,
    agent: ureq::Agent,
    kept: Mutex<Kept>,
}

impl RollNote {
    /// RollNote at `base`, with the key kept in `dir`, if any.
    pub fn new(dir: PathBuf, base: String) -> RollNote {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .user_agent(concat!("rollscan/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let key = load_key(&dir);
        RollNote {
            dir,
            base,
            agent,
            kept: Mutex::new(Kept {
                key,
                ..Kept::default()
            }),
        }
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn key_shown(&self) -> Option<String> {
        self.kept().key.as_deref().map(key_shown)
    }

    /// The shoot as last read, if it was.
    pub fn shoot(&self, id: &str) -> Option<Shoot> {
        self.kept().shoots.iter().find(|s| s.id == id).cloned()
    }

    /// The shoot's frames as last read, if they were.
    pub fn frames(&self, shoot: &str) -> Option<Vec<Frame>> {
        let kept = self.kept();
        let (of, frames) = kept.frames.as_ref()?;
        (of == shoot).then(|| frames.clone())
    }

    /// Checks a key with RollNote and keeps it only when RollNote takes it.
    pub fn set_key(&self, key: &str) -> std::result::Result<Vec<Shoot>, ApiError> {
        let key = key.trim();
        let shoots = self.read_shoots(key)?;
        save_key(&self.dir, key).map_err(|e| ApiError::Said(format!("Can't keep the key: {e}")))?;
        let mut kept = self.kept();
        kept.key = Some(key.into());
        kept.shoots = shoots.clone();
        kept.error = None;
        Ok(shoots)
    }

    /// Forgets the key, here and on disk.
    pub fn remove_key(&self) -> Result<()> {
        *self.kept() = Kept::default();
        remove_key(&self.dir)
    }

    /// Reads the shoots, and keeps them.
    pub fn shoots(&self) -> std::result::Result<Vec<Shoot>, ApiError> {
        let key = self.kept().key.clone().ok_or(ApiError::Refused)?;
        let read = self.read_shoots(&key);
        let mut kept = self.kept();
        match &read {
            Ok(shoots) => (kept.shoots, kept.error) = (shoots.clone(), None),
            Err(e) => kept.error = Some(e.clone()),
        }
        read
    }

    fn read_shoots(&self, key: &str) -> std::result::Result<Vec<Shoot>, ApiError> {
        let shoots = self.call(key, "/shoot?all=true", Body::Nothing)?;
        serde_json::from_value(shoots)
            .map_err(|e| ApiError::Said(format!("RollNote's shoots: {e}")))
    }

    /// Reads a shoot's frames, and keeps them.
    pub fn read_frames(&self, shoot: &str) -> std::result::Result<Vec<Frame>, ApiError> {
        let key = self.kept().key.clone().ok_or(ApiError::Refused)?;
        let read = self
            .call(&key, &format!("/shoot/{shoot}/frames"), Body::Nothing)
            .and_then(|frames| {
                serde_json::from_value::<Vec<Frame>>(frames)
                    .map_err(|e| ApiError::Said(format!("RollNote's frames: {e}")))
            });
        let mut kept = self.kept();
        match &read {
            Ok(frames) => (kept.frames, kept.error) = (Some((shoot.into(), frames.clone())), None),
            Err(e) => kept.error = Some(e.clone()),
        }
        read
    }

    /// Puts a picture on frame `n` of a shoot, adding the frames up to n it lacks.
    pub fn send(&self, shoot: &str, n: u32, jpeg: Vec<u8>) -> std::result::Result<(), ApiError> {
        let key = self.kept().key.clone().ok_or(ApiError::Refused)?;
        let id = self.frame_id(&key, shoot, n)?;
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"image\"; \
             filename=\"frame.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(&jpeg);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        self.call(&key, &format!("/frame/{id}/image"), Body::Picture(&body))?;
        if let Some((_, frames)) = self.kept().frames.as_mut().filter(|(of, _)| of == shoot) {
            frames
                .iter_mut()
                .filter(|f| f.number == n)
                .for_each(|f| f.has_picture = true);
        }
        Ok(())
    }

    /// The id of frame `n`, added (with the ones before it) when the shoot has fewer.
    fn frame_id(&self, key: &str, shoot: &str, n: u32) -> std::result::Result<String, ApiError> {
        let mut frames = match self.frames(shoot) {
            Some(frames) => frames,
            None => self.read_frames(shoot)?,
        };
        let mut reread = false;
        loop {
            if let Some(frame) = frames.iter().find(|f| f.number == n) {
                return Ok(frame.id.clone());
            }
            if frames.iter().any(|f| f.number > n) {
                // the shoot changed in RollNote meanwhile (a frame added or deleted)
                if reread {
                    return Err(ApiError::Said(format!("Frame {n} isn't in the shoot")));
                }
                frames = self.read_frames(shoot)?;
                reread = true;
                continue;
            }
            let added = self.call(key, "/frame", Body::Json(json!({ "shoot": shoot })))?;
            let added: Frame = serde_json::from_value(added)
                .map_err(|e| ApiError::Said(format!("RollNote's new frame: {e}")))?;
            frames.push(added);
            self.kept().frames = Some((shoot.into(), frames.clone()));
        }
    }

    /// One request, tried again while RollNote is busy. The answer's JSON.
    fn call(&self, key: &str, path: &str, body: Body) -> std::result::Result<Value, ApiError> {
        let url = format!("{}{path}", self.base);
        let mut attempt = 0;
        loop {
            let sent = match &body {
                Body::Nothing => self.agent.get(url.as_str()).header(KEY_HEADER, key).call(),
                Body::Json(json) => self
                    .agent
                    .post(url.as_str())
                    .header(KEY_HEADER, key)
                    .send_json(json),
                Body::Picture(bytes) => self
                    .agent
                    .put(url.as_str())
                    .header(KEY_HEADER, key)
                    .header(
                        "content-type",
                        format!("multipart/form-data; boundary={BOUNDARY}"),
                    )
                    .send(*bytes),
            };
            let mut answer = sent.map_err(|e| ApiError::Unreachable(e.to_string()))?;
            let status = answer.status().as_u16();
            if matches!(status, 429 | 503) && attempt < RETRIES {
                let wait = answer
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(RETRY_WAIT);
                // a long wait would hold the scan's end, or its first frame
                std::thread::sleep(Duration::from_secs(wait.min(30)));
                attempt += 1;
                continue;
            }
            let json: Value = answer.body_mut().read_json().unwrap_or(Value::Null);
            return match status {
                200..=299 => Ok(json),
                // a deleted key gets 401, one RollNote never made (a paste cut short) 403;
                // every route Rollscan calls is open to a key, so 403 is about the key
                401 | 403 => Err(ApiError::Refused),
                _ => Err(ApiError::Said(message(&json, status))),
            };
        }
    }

    /// What the window shows of RollNote: never the key itself.
    pub fn shown(&self) -> Value {
        let kept = self.kept();
        json!({
            "key": kept.key.as_deref().map(key_shown),
            "shoots": kept.shoots,
            "frames": kept.frames.as_ref().map(|(shoot, list)| json!({ "shoot": shoot, "list": list })),
            "error": kept.error.as_ref().map(ApiError::to_string),
            "cause": kept.error.as_ref().map(ApiError::cause),
        })
    }
}

/// The long edge of a picture sent to RollNote: what it keeps of one anyway.
const LONG_EDGE: u32 = 1600;

/// The camera's JPEG, shrunk for RollNote.
pub fn small_jpeg_of_jpeg(bytes: &[u8]) -> Result<Vec<u8>> {
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::bytestream::ZCursor;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    let unreadable =
        |e: &dyn std::fmt::Display| Error::Camera(format!("couldn't read the picture: {e}"));
    let px = decoder.decode().map_err(|e| unreadable(&e))?;
    let info = decoder.info().expect("decode succeeded");
    let rgb = image::RgbImage::from_raw(info.width.into(), info.height.into(), px)
        .ok_or_else(|| unreadable(&"not RGB"))?;
    small_jpeg(rgb)
}

/// A positive saved by Convert (a 16-bit TIFF), shrunk for RollNote.
pub fn small_jpeg_of_tiff(path: &Path) -> Result<Vec<u8>> {
    let unreadable = |e: &dyn std::fmt::Display| {
        Error::Invalid(format!("couldn't read {}: {e}", path.display()))
    };
    let mut reader = image::ImageReader::open(path).map_err(|e| unreadable(&e))?;
    // the app's own positive, one strip: a 40 MP one is past the default 512 MiB limit
    reader.no_limits();
    let picture = reader.decode().map_err(|e| unreadable(&e))?;
    small_jpeg(picture.to_rgb8())
}

fn small_jpeg(rgb: image::RgbImage) -> Result<Vec<u8>> {
    let (w, h) = rgb.dimensions();
    let long = w.max(h);
    let rgb = if long > LONG_EDGE {
        let scaled =
            |side: u32| ((side as f64 * LONG_EDGE as f64 / long as f64).round() as u32).max(1);
        image::imageops::resize(
            &rgb,
            scaled(w),
            scaled(h),
            image::imageops::FilterType::Triangle,
        )
    } else {
        rgb
    };
    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, 90)
        .encode(
            rgb.as_raw(),
            rgb.width() as u16,
            rgb.height() as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .map_err(|e| Error::Invalid(format!("couldn't make the JPEG: {e}")))?;
    Ok(jpeg)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::{fake_api, tmp_dir};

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
    fn sort_positives_by_roll_and_conversion() {
        let raws = [
            (1, "paris_03".to_string()),
            (2, "paris_01".into()),
            (3, "DSCF0012".into()),
            (4, "paris_02".into()),
            (5, "lyon_01".into()),
        ];
        let sorted = sort_positives(&raws, "paris", |stem| stem != "paris_02");
        assert_eq!(
            sorted,
            Sorted {
                send: vec![(2, 1, "paris_01".into()), (1, 3, "paris_03".into())],
                not_converted: 1,
                not_this_roll: 2,
                past_done: vec![],
            }
        );
    }

    #[test]
    fn a_done_shoot_keeps_the_pictures_past_its_end() {
        let send = |numbers: &[u32]| Sorted {
            send: numbers
                .iter()
                .map(|&n| (n.into(), n, format!("paris_{n:02}")))
                .collect(),
            ..Sorted::default()
        };
        let mut open = send(&[2, 4, 5]);
        let out = fit_to_shoot(&mut open, &shoot(3), &frames(3, &[2]));
        assert_eq!(out.added, Some((4, 5)));
        assert_eq!(out.replaced, vec![2]);
        assert_eq!(open, send(&[2, 4, 5]));

        let mut done = send(&[2, 4, 5]);
        let finished = Shoot {
            done: true,
            ..shoot(3)
        };
        let out = fit_to_shoot(&mut done, &finished, &frames(3, &[]));
        assert_eq!(out.added, Some((4, 5)));
        assert_eq!(
            done,
            Sorted {
                past_done: vec![4, 5],
                ..send(&[2])
            }
        );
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
        assert_eq!(
            outlook(&shoot(3), &frames(3, &[]), &numbers).added,
            Some((4, 12))
        );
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
            let mode = std::fs::metadata(dir.join(KEY_FILE))
                .unwrap()
                .permissions()
                .mode();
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

    fn frames_json(count: u32) -> Value {
        Value::Array(
            (1..=count)
                .map(|n| json!({ "id": format!("f{n}"), "number": n, "imageId": null }))
                .collect(),
        )
    }

    fn lines(seen: &Mutex<Vec<crate::testing::Seen>>) -> Vec<String> {
        seen.lock()
            .unwrap()
            .iter()
            .map(|s| s.line.clone())
            .collect()
    }

    fn with_key(base: String) -> RollNote {
        let dir = tmp_dir();
        save_key(&dir, "rn_abc123").unwrap();
        RollNote::new(dir, base)
    }

    #[test]
    fn key_is_trimmed() {
        let (base, seen) = fake_api(vec![(200, "", json!([]))]);
        let dir = tmp_dir();
        let rollnote = RollNote::new(dir.clone(), base);
        rollnote.set_key("  rn_abc123\n").unwrap();
        assert_eq!(load_key(&dir).as_deref(), Some("rn_abc123"));
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].line, "GET /shoot?all=true");
        assert_eq!(seen[0].key.as_deref(), Some("rn_abc123"));
    }

    #[test]
    fn refused_key_is_not_kept() {
        // 401: a deleted key; 403: one RollNote never made
        for status in [401, 403] {
            let (base, _) = fake_api(vec![(status, "", json!({ "message": "Invalid API key." }))]);
            let dir = tmp_dir();
            let rollnote = RollNote::new(dir.clone(), base);
            assert!(matches!(rollnote.set_key("rn_bad"), Err(ApiError::Refused)));
            assert_eq!(load_key(&dir), None);
            assert_eq!(rollnote.key_shown(), None);
        }
    }

    #[test]
    fn send_adds_missing_frames_then_uploads() {
        let (base, seen) = fake_api(vec![
            (200, "", frames_json(2)),
            (201, "", json!({ "id": "f3", "number": 3, "imageId": null })),
            (201, "", json!({ "id": "f4", "number": 4, "imageId": null })),
            (200, "", json!({ "id": "f4", "number": 4, "imageId": "i" })),
        ]);
        let rollnote = with_key(base);
        rollnote.read_frames("s").unwrap();
        rollnote.send("s", 4, b"jpeg".to_vec()).unwrap();
        assert_eq!(
            lines(&seen),
            [
                "GET /shoot/s/frames",
                "POST /frame",
                "POST /frame",
                "PUT /frame/f4/image"
            ]
        );
        let seen = seen.lock().unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&seen[1].body).unwrap(),
            json!({ "shoot": "s" })
        );
        let upload = String::from_utf8_lossy(&seen[3].body);
        assert!(upload.contains("name=\"image\""));
        assert!(upload.contains("Content-Type: image/jpeg\r\n\r\njpeg\r\n"));
        assert!(
            rollnote.shown()["frames"]["list"][3]["hasPicture"]
                .as_bool()
                .unwrap()
        );
    }

    #[test]
    fn send_rereads_when_frames_moved() {
        let (base, seen) = fake_api(vec![
            (200, "", frames_json(2)),
            (201, "", json!({ "id": "f4", "number": 4, "imageId": null })),
            (200, "", frames_json(4)),
            (200, "", json!({ "id": "f3", "number": 3, "imageId": "i" })),
        ]);
        let rollnote = with_key(base);
        rollnote.read_frames("s").unwrap();
        rollnote.send("s", 3, b"jpeg".to_vec()).unwrap();
        assert_eq!(
            lines(&seen),
            [
                "GET /shoot/s/frames",
                "POST /frame",
                "GET /shoot/s/frames",
                "PUT /frame/f3/image"
            ]
        );
    }

    #[test]
    fn send_retries_when_busy() {
        let (base, seen) = fake_api(vec![
            (200, "", frames_json(1)),
            (503, "Retry-After: 0", json!({ "message": "Busy" })),
            (200, "", json!({ "id": "f1", "number": 1, "imageId": "i" })),
        ]);
        let rollnote = with_key(base);
        rollnote.send("s", 1, b"jpeg".to_vec()).unwrap();
        assert_eq!(
            lines(&seen),
            [
                "GET /shoot/s/frames",
                "PUT /frame/f1/image",
                "PUT /frame/f1/image"
            ]
        );
    }

    #[test]
    fn error_message_is_read() {
        let text = "The file is not a JPEG, PNG, WebP or AVIF image.";
        let (base, _) = fake_api(vec![
            (200, "", frames_json(1)),
            (400, "", json!({ "statusCode": 400, "message": text })),
        ]);
        let rollnote = with_key(base);
        match rollnote.send("s", 1, b"jpeg".to_vec()) {
            Err(ApiError::Said(said)) => assert_eq!(said, text),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn error_message_lists_are_joined() {
        let body = json!({ "message": ["shoot must be a UUID", "number is wrong"] });
        assert_eq!(message(&body, 400), "shoot must be a UUID. number is wrong");
        assert_eq!(message(&Value::Null, 500), "RollNote answered 500");
    }

    fn camera_jpeg(w: u16, h: u16) -> Vec<u8> {
        let px: Vec<u8> = (0..w as usize * h as usize * 3)
            .map(|i| (i % 251) as u8)
            .collect();
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 90)
            .encode(&px, w, h, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        jpeg
    }

    fn size(jpeg: &[u8]) -> (usize, usize) {
        let luma = crate::image::jpeg_luma(jpeg, None).unwrap();
        (luma.w, luma.h)
    }

    #[test]
    fn small_jpeg_shrinks_long_edge() {
        let small = small_jpeg_of_jpeg(&camera_jpeg(4000, 2000)).unwrap();
        assert_eq!(size(&small), (1600, 800));
    }

    #[test]
    fn small_jpeg_keeps_small_pictures() {
        let small = small_jpeg_of_jpeg(&camera_jpeg(800, 600)).unwrap();
        assert_eq!(size(&small), (800, 600));
    }

    #[test]
    fn small_jpeg_of_a_saved_positive() {
        let path = tmp_dir().join("paris_07_positive.tif");
        let positive = crate::negative::Positive {
            w: 2000,
            h: 3000,
            px: vec![0x8000; 2000 * 3000 * 3],
            grey: false,
        };
        positive.save(&path).unwrap();
        let (w, h) = size(&small_jpeg_of_tiff(&path).unwrap());
        assert_eq!(h, 1600);
        assert!(w.abs_diff(1067) <= 1, "{w}");
    }
}

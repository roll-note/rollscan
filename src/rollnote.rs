//! RollNote, the notebook of the shots: the shoot a roll belongs to, its frames, and the
//! pictures put on them. Rollscan talks to RollNote's API with a key made in RollNote.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::negative::Positive;
use crate::{Error, Result};

/// Where the API is, unless `ROLLSCAN_ROLLNOTE_URL` says otherwise (a local API, to
/// develop), or a self-hosted RollNote was given with the key.
const API: &str = "https://api.roll-note.com";
/// The key's file in the config folder: kept out of settings.json, which the window reads.
pub const KEY_FILE: &str = "rollnote.json";

/// The API used when no other server is given with the key.
pub fn base_url() -> String {
    base_url_from(std::env::var("ROLLSCAN_ROLLNOTE_URL").ok())
}

/// The API's address, `ROLLSCAN_ROLLNOTE_URL` being `var`.
fn base_url_from(var: Option<String>) -> String {
    var.filter(|url| !url.trim().is_empty())
        .map_or_else(|| API.into(), |url| url.trim().trim_end_matches('/').into())
}

/// A server's address as typed: no slash at its end, `https://` when no scheme is typed.
/// Nothing typed is None: the default server.
pub fn server_of(typed: &str) -> std::result::Result<Option<String>, ApiError> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Ok(None);
    }
    let (scheme, rest) = typed.split_once("://").unwrap_or(("https", typed));
    let rest = rest.trim_end_matches('/');
    if !matches!(scheme, "https" | "http") || rest.is_empty() || rest.contains(char::is_whitespace)
    {
        return Err(ApiError::Said(format!(
            "'{typed}' is not a server's address: https://api.example.org, say"
        )));
    }
    Ok(Some(format!("{scheme}://{rest}")))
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

/// Puts negatives (id, file stem) in the order Convert sends them: those of the roll
/// named `file_stem` by their number, then any others by name.
pub fn in_file_order(raws: &mut [(u64, String)], file_stem: &str) {
    raws.sort_by(|(_, a), (_, b)| {
        let number = |stem: &str| frame_number(stem, file_stem).unwrap_or(u32::MAX);
        number(a).cmp(&number(b)).then_with(|| a.cmp(b))
    });
}

/// The numbers of the frames without a picture, in order: where pictures go. A picture
/// is never put on a frame that has one, and no frame is added.
pub fn free_frames(frames: &[Frame]) -> Vec<u32> {
    let mut free: Vec<u32> = frames
        .iter()
        .filter(|f| !f.has_picture)
        .map(|f| f.number)
        .collect();
    free.sort_unstable();
    free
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

/// What the key file holds: the key, and its server when it isn't the default one.
#[derive(Debug, PartialEq)]
pub struct SavedKey {
    pub key: String,
    pub server: Option<String>,
}

/// The key kept in `dir`, if there is one.
pub fn load_key(dir: &Path) -> Option<SavedKey> {
    let text = std::fs::read_to_string(dir.join(KEY_FILE)).ok()?;
    let saved: Value = serde_json::from_str(&text).ok()?;
    let key = saved["key"].as_str().filter(|key| !key.is_empty())?;
    Some(SavedKey {
        key: key.into(),
        server: saved["server"].as_str().map(String::from),
    })
}

/// Keeps the key, and its server unless it is the default one, in `dir`, readable by this
/// user only.
pub fn save_key(dir: &Path, key: &str, server: Option<&str>) -> Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let mut saved = json!({ "key": key });
    if let Some(server) = server {
        saved["server"] = json!(server);
    }
    crate::files::write_whole(&dir.join(KEY_FILE), |file| {
        // before the key is in it, whatever mode the file had before
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.get_ref()
                .set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(saved.to_string().as_bytes())
    })?;
    Ok(())
}

/// Whether the key goes to `server` in clear, over a network: `http://` to a host that is
/// neither this computer nor a local network's.
pub fn in_clear(server: &str) -> bool {
    let Some(rest) = server.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    }
    .to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local") {
        return false;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => {
            !(ip.is_loopback() || ip.is_private() || ip.is_link_local())
        }
        Ok(std::net::IpAddr::V6(ip)) => {
            // fc00::/7 and fe80::/10: a local network's
            let first = ip.segments()[0];
            !(ip.is_loopback() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80)
        }
        Err(_) => true,
    }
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

/// What is said when `base` answers `path` with a redirect to `location`. It isn't followed:
/// the key would go to whatever server it names, and an upload would become a reading.
fn redirected(base: &str, path: &str, location: Option<&str>) -> ApiError {
    let to = location
        .filter(|to| to.starts_with("https://") || to.starts_with("http://"))
        .map(|to| to.strip_suffix(path).unwrap_or(to));
    ApiError::Said(match to {
        Some(to) => format!(
            "The server {base} redirects to {to}: type that address as the server, then the key"
        ),
        None => format!(
            "The server {base} redirects to another address: type that one as the server (it may \
             only need https://), then the key"
        ),
    })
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
    Picture(&'a [u8]),
}

#[derive(Default)]
struct Kept {
    key: Option<String>,
    /// The server the key belongs to, when it isn't the default one.
    server: Option<String>,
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
    /// The server used when the key came without one.
    default_base: String,
    agent: ureq::Agent,
    kept: Mutex<Kept>,
}

impl RollNote {
    /// RollNote at `base`, or at the server kept with the key in `dir`, if any.
    pub fn new(dir: PathBuf, base: String) -> RollNote {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .max_redirects(0) // the answer comes back as it is: see `redirected`
            .user_agent(concat!("rollscan/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let (key, server) =
            load_key(&dir).map_or((None, None), |saved| (Some(saved.key), saved.server));
        RollNote {
            dir,
            default_base: base,
            agent,
            kept: Mutex::new(Kept {
                key,
                server,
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

    /// The shoot's frames as last read, if they were.
    pub fn frames(&self, shoot: &str) -> Option<Vec<Frame>> {
        let kept = self.kept();
        let (of, frames) = kept.frames.as_ref()?;
        (of == shoot).then(|| frames.clone())
    }

    /// The key and the server it goes to, when a key is kept.
    fn access(&self) -> std::result::Result<(String, String), ApiError> {
        let kept = self.kept();
        let key = kept.key.clone().ok_or(ApiError::Refused)?;
        let base = kept
            .server
            .clone()
            .unwrap_or_else(|| self.default_base.clone());
        Ok((key, base))
    }

    /// The server the key goes to, when it goes there in clear: see `in_clear`.
    pub fn server_in_clear(&self) -> Option<String> {
        let kept = self.kept();
        kept.key.as_ref()?;
        let server = kept.server.as_deref().unwrap_or(&self.default_base);
        in_clear(server).then(|| server.to_string())
    }

    /// Checks a key with RollNote at `server` (typed; nothing is the default one) and keeps
    /// both only when RollNote takes the key.
    pub fn set_key(&self, server: &str, key: &str) -> std::result::Result<Vec<Shoot>, ApiError> {
        let key = key.trim();
        let server = server_of(server)?.filter(|s| *s != self.default_base);
        let base = server.clone().unwrap_or_else(|| self.default_base.clone());
        let shoots = self.read_shoots(&base, key)?;
        save_key(&self.dir, key, server.as_deref())
            .map_err(|e| ApiError::Said(format!("Can't keep the key: {e}")))?;
        let mut kept = self.kept();
        kept.key = Some(key.into());
        kept.server = server;
        kept.shoots = shoots.clone();
        kept.error = None;
        Ok(shoots)
    }

    /// Forgets the key and its server, here and on disk.
    pub fn remove_key(&self) -> Result<()> {
        *self.kept() = Kept::default();
        remove_key(&self.dir)
    }

    /// Reads the shoots, and keeps them.
    pub fn shoots(&self) -> std::result::Result<Vec<Shoot>, ApiError> {
        let (key, base) = self.access()?;
        let read = self.read_shoots(&base, &key);
        let mut kept = self.kept();
        match &read {
            Ok(shoots) => (kept.shoots, kept.error) = (shoots.clone(), None),
            Err(e) => kept.error = Some(e.clone()),
        }
        read
    }

    fn read_shoots(&self, base: &str, key: &str) -> std::result::Result<Vec<Shoot>, ApiError> {
        let shoots = self.call(base, key, "/shoot?all=true", Body::Nothing)?;
        serde_json::from_value(shoots)
            .map_err(|e| ApiError::Said(format!("RollNote's shoots: {e}")))
    }

    /// Reads a shoot's frames, and keeps them.
    pub fn read_frames(&self, shoot: &str) -> std::result::Result<Vec<Frame>, ApiError> {
        let (key, base) = self.access()?;
        let read = self
            .call(
                &base,
                &key,
                &format!("/shoot/{shoot}/frames"),
                Body::Nothing,
            )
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

    /// Puts a picture on the shoot's first frame without one, as last read (read now when
    /// it never was). That frame's number, or None when every frame has a picture: no
    /// frame is ever added, and no picture replaced.
    pub fn send(&self, shoot: &str, jpeg: Vec<u8>) -> std::result::Result<Option<u32>, ApiError> {
        let (key, base) = self.access()?;
        let frames = match self.frames(shoot) {
            Some(frames) => frames,
            None => self.read_frames(shoot)?,
        };
        let Some(frame) = frames
            .into_iter()
            .filter(|f| !f.has_picture)
            .min_by_key(|f| f.number)
        else {
            return Ok(None);
        };
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"image\"; \
             filename=\"frame.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(&jpeg);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        self.call(
            &base,
            &key,
            &format!("/frame/{}/image", frame.id),
            Body::Picture(&body),
        )?;
        if let Some((_, frames)) = self.kept().frames.as_mut().filter(|(of, _)| of == shoot) {
            frames
                .iter_mut()
                .filter(|f| f.id == frame.id)
                .for_each(|f| f.has_picture = true);
        }
        Ok(Some(frame.number))
    }

    /// One request to `base`, tried again while RollNote is busy. The answer's JSON.
    fn call(
        &self,
        base: &str,
        key: &str,
        path: &str,
        body: Body,
    ) -> std::result::Result<Value, ApiError> {
        let url = format!("{base}{path}");
        let mut attempt = 0;
        loop {
            let sent = match &body {
                Body::Nothing => self.agent.get(url.as_str()).header(KEY_HEADER, key).call(),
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
            if answer.status().is_redirection() {
                let location = answer.headers().get("location");
                let location = location.and_then(|v| v.to_str().ok());
                return Err(redirected(base, path, location));
            }
            let json: Value = answer.body_mut().read_json().unwrap_or(Value::Null);
            return match status {
                200..=299 => Ok(json),
                // a deleted key gets 401, one RollNote never made (a paste cut short) 403;
                // every route Rollscan calls is open to a key, so 403 is about the key
                401 | 403 => Err(ApiError::Refused),
                // still busy after every try: as good as out of reach for now
                429 | 503 => Err(ApiError::Unreachable(message(&json, status))),
                _ => Err(ApiError::Said(message(&json, status))),
            };
        }
    }

    /// What the window shows of RollNote: never the key itself.
    pub fn shown(&self) -> Value {
        let kept = self.kept();
        json!({
            "key": kept.key.as_deref().map(key_shown),
            "server": kept.server.as_deref().unwrap_or(&self.default_base),
            "shoots": kept.shoots,
            "frames": kept.frames.as_ref().map(|(shoot, list)| json!({ "shoot": shoot, "list": list })),
            "error": kept.error.as_ref().map(ApiError::to_string),
            "cause": kept.error.as_ref().map(ApiError::cause),
        })
    }
}

/// The long edge of a picture sent to RollNote: what it keeps of one anyway.
pub const LONG_EDGE: u32 = 1600;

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

/// A negative converted in Convert, shrunk for RollNote.
pub fn small_jpeg_of_positive(positive: &Positive) -> Result<Vec<u8>> {
    // 16 bits to 8, rounded, as an 8-bit copy of the saved TIFF would be
    let px = positive
        .px
        .iter()
        .map(|&v| ((u32::from(v) + 128) / 257) as u8)
        .collect();
    let rgb = image::RgbImage::from_raw(positive.w as u32, positive.h as u32, px)
        .ok_or_else(|| Error::Invalid("the positive is not RGB".into()))?;
    small_jpeg(rgb)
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

    #[test]
    fn frame_number_of_stems() {
        assert_eq!(frame_number("paris_07", "paris"), Some(7));
        assert_eq!(frame_number("paris_100", "paris"), Some(100));
        assert_eq!(frame_number("paris_7b", "paris"), None);
        assert_eq!(frame_number("paris_+7", "paris"), None); // a number Rust would read
        assert_eq!(frame_number("rome_07", "paris"), None);
        assert_eq!(frame_number("paris_00", "paris"), None);
        assert_eq!(frame_number("paris", "paris"), None);
        assert_eq!(frame_number("my_roll_03", "my_roll"), Some(3));
    }

    #[test]
    fn negatives_go_in_file_order() {
        let mut raws = vec![
            (1, "paris_14".to_string()),
            (2, "paris_07".into()),
            (3, "DSCF0012".into()),
            (4, "paris_100".into()),
            (5, "lyon_01".into()),
        ];
        in_file_order(&mut raws, "paris");
        let ids: Vec<u64> = raws.iter().map(|&(id, _)| id).collect();
        assert_eq!(ids, [2, 1, 4, 3, 5]);
    }

    #[test]
    fn pictures_go_to_frames_without_one() {
        assert_eq!(free_frames(&frames(5, &[1, 3])), [2, 4, 5]);
        assert!(free_frames(&frames(3, &[1, 2, 3])).is_empty());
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
        save_key(&dir, "rn_abcdef123", Some("https://api.example.org")).unwrap();
        assert_eq!(
            load_key(&dir),
            Some(SavedKey {
                key: "rn_abcdef123".into(),
                server: Some("https://api.example.org".into()),
            })
        );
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
    fn a_key_file_that_cannot_be_removed_is_an_error() {
        let dir = tmp_dir();
        assert!(remove_key(&dir).is_ok(), "no key: nothing to remove");
        std::fs::create_dir(dir.join(KEY_FILE)).unwrap(); // a folder where the file goes
        assert!(remove_key(&dir).is_err());
    }

    #[test]
    fn errors_say_what_went_wrong() {
        assert!(
            ApiError::Refused
                .to_string()
                .contains("make a new one in RollNote")
        );
        let unreachable = ApiError::Unreachable("timed out".into()).to_string();
        assert!(
            unreachable.starts_with("Can't reach RollNote") && unreachable.ends_with("timed out")
        );
        assert_eq!(
            ApiError::Said("No such shoot.".into()).to_string(),
            "No such shoot."
        );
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

    /// A shoot's frames as the API lists them, those in `pictured` with a picture.
    fn frames_json(count: u32, pictured: &[u32]) -> Value {
        Value::Array(
            (1..=count)
                .map(|n| {
                    let image = pictured.contains(&n).then_some("i");
                    json!({ "id": format!("f{n}"), "number": n, "imageId": image })
                })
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
        save_key(&dir, "rn_abc123", None).unwrap();
        RollNote::new(dir, base)
    }

    #[test]
    fn the_key_kept_is_shown_by_its_start() {
        let (base, _) = fake_api(vec![]);
        assert_eq!(with_key(base).key_shown().as_deref(), Some("rn_abc…"));
    }

    #[test]
    fn key_is_trimmed() {
        let (base, seen) = fake_api(vec![(200, "", json!([]))]);
        let dir = tmp_dir();
        let rollnote = RollNote::new(dir.clone(), base);
        rollnote.set_key("", "  rn_abc123\n").unwrap();
        assert_eq!(load_key(&dir).map(|s| s.key).as_deref(), Some("rn_abc123"));
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].line, "GET /shoot?all=true");
        assert_eq!(seen[0].key.as_deref(), Some("rn_abc123"));
    }

    #[test]
    fn a_server_typed_is_a_web_address() {
        assert_eq!(server_of("  ").unwrap(), None);
        assert_eq!(
            server_of(" api.example.org/ ").unwrap().as_deref(),
            Some("https://api.example.org")
        );
        assert_eq!(
            server_of("http://192.168.1.20:3000").unwrap().as_deref(),
            Some("http://192.168.1.20:3000")
        );
        assert!(server_of("ftp://example.org").is_err());
        assert!(server_of("https://").is_err());
        assert!(server_of("my server").is_err());
    }

    #[test]
    fn the_api_is_roll_note_s_unless_another_is_given_to_develop() {
        assert_eq!(base_url_from(None), "https://api.roll-note.com");
        assert_eq!(base_url_from(Some(" ".into())), "https://api.roll-note.com");
        assert_eq!(
            base_url_from(Some(" http://localhost:3000/ ".into())),
            "http://localhost:3000"
        );
    }

    #[test]
    fn a_self_hosted_server_is_kept_with_its_key_and_used_from_then_on() {
        let (server, seen) = fake_api(vec![(200, "", json!([])), (200, "", json!([]))]);
        let dir = tmp_dir();
        // the default server can't be reached: every request must go to the one typed
        let unreachable = "http://127.0.0.1:9".to_string();
        let rollnote = RollNote::new(dir.clone(), unreachable.clone());
        rollnote
            .set_key(&format!("{server}/"), "rn_abc123")
            .unwrap();
        assert_eq!(
            load_key(&dir).unwrap().server.as_deref(),
            Some(server.as_str())
        );
        let again = RollNote::new(dir.clone(), unreachable.clone());
        assert_eq!(again.shown()["server"], json!(server));
        again.shoots().unwrap();
        assert_eq!(lines(&seen), ["GET /shoot?all=true", "GET /shoot?all=true"]);
        // forgotten with the key: the default server again
        again.remove_key().unwrap();
        assert_eq!(again.shown()["server"], json!(unreachable));
    }

    #[test]
    fn refused_key_is_not_kept() {
        // 401: a deleted key; 403: one RollNote never made
        for status in [401, 403] {
            let (base, _) = fake_api(vec![(status, "", json!({ "message": "Invalid API key." }))]);
            let dir = tmp_dir();
            let rollnote = RollNote::new(dir.clone(), base);
            assert!(matches!(
                rollnote.set_key("", "rn_bad"),
                Err(ApiError::Refused)
            ));
            assert_eq!(load_key(&dir), None);
            assert_eq!(rollnote.key_shown(), None);
        }
    }

    #[test]
    fn a_redirect_is_said_and_the_key_goes_nowhere_else() {
        let (other, seen_there) = fake_api(vec![(200, "", json!([]))]);
        let location: &'static str = format!("Location: {other}/shoot?all=true").leak();
        let (base, seen) = fake_api(vec![(301, location, Value::Null)]);
        let dir = tmp_dir();
        let rollnote = RollNote::new(dir.clone(), base.clone());
        match rollnote.set_key("", "rn_abc123") {
            Err(ApiError::Said(said)) => assert!(
                said.contains(&format!("{base} redirects to {other}: type")),
                "{said}"
            ),
            answer => panic!("{answer:?}"),
        }
        assert_eq!(lines(&seen), ["GET /shoot?all=true"]);
        assert!(lines(&seen_there).is_empty());
        assert_eq!(load_key(&dir), None);
    }

    #[test]
    fn a_picture_not_sent_and_the_ones_after_it_sent_again_go_to_their_frames() {
        let (base, seen) = fake_api(vec![
            (200, "", frames_json(3, &[])),
            (200, "", json!({})),
            (400, "", json!({ "message": "No." })),
            (200, "", frames_json(3, &[1])),
            (200, "", json!({})),
            (200, "", json!({})),
        ]);
        let rollnote = with_key(base);
        rollnote.read_frames("s").unwrap();
        assert_eq!(rollnote.send("s", b"1".to_vec()).unwrap(), Some(1));
        assert!(rollnote.send("s", b"2".to_vec()).is_err());
        // Send pressed again
        rollnote.read_frames("s").unwrap();
        assert_eq!(rollnote.send("s", b"2".to_vec()).unwrap(), Some(2));
        assert_eq!(rollnote.send("s", b"3".to_vec()).unwrap(), Some(3));
        assert_eq!(lines(&seen).len(), 6);
    }

    #[test]
    fn send_goes_to_the_first_frames_without_a_picture() {
        let (base, seen) = fake_api(vec![
            (200, "", frames_json(4, &[1, 3])),
            (200, "", json!({ "id": "f2", "number": 2, "imageId": "i" })),
            (200, "", json!({ "id": "f4", "number": 4, "imageId": "i" })),
        ]);
        let rollnote = with_key(base);
        rollnote.read_frames("s").unwrap();
        let sent: Vec<_> = (0..3)
            .map(|_| rollnote.send("s", b"jpeg".to_vec()).unwrap())
            .collect();
        assert_eq!(sent, [Some(2), Some(4), None]);
        assert_eq!(
            lines(&seen),
            [
                "GET /shoot/s/frames",
                "PUT /frame/f2/image",
                "PUT /frame/f4/image"
            ]
        );
        let upload = String::from_utf8_lossy(&seen.lock().unwrap()[1].body).into_owned();
        assert!(upload.contains("name=\"image\""));
        assert!(upload.contains("Content-Type: image/jpeg\r\n\r\njpeg\r\n"));
    }

    #[test]
    fn send_reads_the_frames_it_never_read() {
        let (base, seen) = fake_api(vec![
            (200, "", frames_json(2, &[1])),
            (200, "", json!({ "id": "f2", "number": 2, "imageId": "i" })),
        ]);
        let rollnote = with_key(base);
        assert_eq!(rollnote.send("s", b"jpeg".to_vec()).unwrap(), Some(2));
        assert_eq!(lines(&seen), ["GET /shoot/s/frames", "PUT /frame/f2/image"]);
    }

    #[test]
    fn send_retries_when_busy() {
        let (base, seen) = fake_api(vec![
            (200, "", frames_json(1, &[])),
            (503, "Retry-After: 0", json!({ "message": "Busy" })),
            (200, "", json!({ "id": "f1", "number": 1, "imageId": "i" })),
        ]);
        let rollnote = with_key(base);
        rollnote.send("s", b"jpeg".to_vec()).unwrap();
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
    fn send_gives_up_when_rollnote_stays_busy() {
        let busy = || {
            (
                429,
                "Retry-After: 0",
                json!({ "message": "Too many requests" }),
            )
        };
        let (base, seen) = fake_api(vec![
            (200, "", frames_json(1, &[])),
            busy(),
            busy(),
            busy(),
            busy(),
            (200, "", json!({ "id": "f1", "number": 1, "imageId": "i" })),
        ]);
        let rollnote = with_key(base);
        let sent = rollnote.send("s", b"jpeg".to_vec());
        assert!(matches!(sent, Err(ApiError::Unreachable(_))), "{sent:?}");
        // the frames, then the picture once and three times again
        assert_eq!(lines(&seen).len(), 5);
    }

    #[test]
    fn error_message_is_read() {
        let text = "The file is not a JPEG, PNG, WebP or AVIF image.";
        let (base, _) = fake_api(vec![
            (200, "", frames_json(1, &[])),
            (400, "", json!({ "statusCode": 400, "message": text })),
        ]);
        let rollnote = with_key(base);
        match rollnote.send("s", b"jpeg".to_vec()) {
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
    fn small_jpeg_of_a_positive() {
        let positive = Positive {
            w: 2000,
            h: 3000,
            px: vec![0x8000; 2000 * 3000 * 3],
            grey: false,
        };
        let (w, h) = size(&small_jpeg_of_positive(&positive).unwrap());
        assert_eq!(h, 1600);
        assert!(w.abs_diff(1067) <= 1, "{w}");
    }

    #[test]
    fn a_positive_s_16_bits_become_8() {
        for (sixteen, eight) in [(0, 0), (0x8080, 128), (0xffff, 255)] {
            let positive = Positive {
                w: 16,
                h: 16,
                px: vec![sixteen; 16 * 16 * 3],
                grey: false,
            };
            let jpeg = small_jpeg_of_positive(&positive).unwrap();
            let luma = crate::image::jpeg_luma(&jpeg, None).unwrap();
            assert!(
                luma.px.iter().all(|&v| v.abs_diff(eight) <= 1),
                "{sixteen:#x}: {:?}",
                &luma.px[..4]
            );
        }
    }
}

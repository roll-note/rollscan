//! How the window was left, kept from one run of the app to the next: Scan or Convert,
//! which groups were folded, the presets made in Convert. Next to the settings, in
//! `window.json`. Read once and kept in memory: the window asks at each of its drawings.
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use serde_json::{Map, Value};

use crate::files::write_whole;
use crate::settings::config_dir;

static PREFS: LazyLock<Mutex<Prefs>> =
    LazyLock::new(|| Mutex::new(Prefs::open(config_dir().join("window.json"))));

struct Prefs {
    path: PathBuf,
    all: Map<String, Value>,
    /// The file was there and couldn't be read: what it holds isn't known, so nothing is
    /// written over it, and this run's changes last as long as the run.
    unread: bool,
}

/// What the file at `path` holds: nothing when there is none. One that makes no sense is
/// moved aside, to `window.json.broken`: a person may still find their presets in it.
fn read(path: &Path) -> io::Result<Map<String, Value>> {
    let bytes = match std::fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        read => read?,
    };
    match serde_json::from_slice(&bytes) {
        Ok(all) => Ok(all),
        Err(_) => {
            std::fs::rename(path, path.with_extension("json.broken"))?;
            Ok(Map::new())
        }
    }
}

impl Prefs {
    fn open(path: PathBuf) -> Prefs {
        let found = read(&path);
        Prefs {
            path,
            unread: found.is_err(),
            all: found.unwrap_or_default(),
        }
    }

    fn set(&mut self, key: &str, value: Value) -> io::Result<()> {
        if self.all.get(key) == Some(&value) {
            return Ok(());
        }
        self.all.insert(key.into(), value.clone());
        if self.unread {
            return Ok(());
        }
        // read again: what another open Rollscan wrote there since stays
        let mut all = self.all.clone();
        all.extend(read(&self.path)?);
        all.insert(key.into(), value);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        write_whole(&self.path, |file| {
            file.write_all(Value::Object(all).to_string().as_bytes())
        })
    }
}

pub fn get(key: &str) -> Option<Value> {
    let prefs = PREFS.lock().unwrap_or_else(PoisonError::into_inner);
    prefs.all.get(key).cloned()
}

/// Kept for the next run; silently not when the file can't be written.
pub fn set(key: &str, value: Value) {
    let mut prefs = PREFS.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = prefs.set(key, value);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::tmp_dir;

    #[test]
    fn what_is_set_is_found_by_the_next_run_and_the_rest_of_the_file_stays() {
        let path = tmp_dir().join("sub").join("window.json");
        let mut prefs = Prefs::open(path.clone());
        prefs.set("mode", json!("scan")).unwrap();
        // another Rollscan, open at the same time
        Prefs::open(path.clone())
            .set("presets", json!(["warm"]))
            .unwrap();
        prefs.set("mode", json!("convert")).unwrap();
        let next = Prefs::open(path);
        assert_eq!(
            Value::Object(next.all),
            json!({ "mode": "convert", "presets": ["warm"] })
        );
    }

    #[test]
    fn a_file_that_makes_no_sense_is_moved_aside() {
        let dir = tmp_dir();
        let path = dir.join("window.json");
        let cut_short = r#"{"presets": ["warm""#;
        std::fs::write(&path, cut_short).unwrap();
        Prefs::open(path.clone())
            .set("mode", json!("scan"))
            .unwrap();
        let aside = std::fs::read_to_string(dir.join("window.json.broken")).unwrap();
        assert_eq!(aside, cut_short);
        assert_eq!(std::fs::read_to_string(path).unwrap(), r#"{"mode":"scan"}"#);
    }

    #[test]
    fn a_file_that_could_not_be_read_is_not_written_over() {
        let path = tmp_dir().join("window.json");
        std::fs::create_dir(&path).unwrap(); // there, and no file to read
        let mut prefs = Prefs::open(path.clone());
        std::fs::remove_dir(&path).unwrap();
        let presets = r#"{"presets": ["warm"]}"#;
        std::fs::write(&path, presets).unwrap();
        prefs.set("presets", json!([])).unwrap();
        assert_eq!(prefs.all["presets"], json!([]), "kept for this run");
        assert_eq!(std::fs::read_to_string(path).unwrap(), presets);
    }
}

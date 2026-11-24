//! How the window was left, kept from one run of the app to the next: Scan or Convert,
//! which groups were folded. Next to the settings, in `window.json`; anything unreadable
//! is as if never set.
use serde_json::{Map, Value};

use crate::settings::config_dir;

fn path() -> std::path::PathBuf {
    config_dir().join("window.json")
}

fn all() -> Map<String, Value> {
    std::fs::read(path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn get(key: &str) -> Option<Value> {
    all().remove(key)
}

/// Kept for the next run; silently not when the file can't be written.
pub fn set(key: &str, value: Value) {
    let mut all = all();
    all.insert(key.into(), value);
    let _ = std::fs::create_dir_all(config_dir());
    let _ = std::fs::write(path(), Value::Object(all).to_string());
}

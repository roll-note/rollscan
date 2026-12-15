//! The side panels of Scan and Convert, as a photo editor has them: dragged wider or
//! narrower by their edge, hidden and shown again with Tab, their widths kept between
//! runs in `window.json`.
use gpui_kit::*;
use serde_json::{Map, Value, json};

use super::prefs;

/// The narrowest and the widest a side panel is dragged to.
pub const MIN: f32 = 240.;
pub const MAX: f32 = 520.;

/// The width the panel `key` was left at, else `default`.
pub fn width(key: &str, default: f32) -> f32 {
    prefs::get("panels")
        .and_then(|panels| panels.get(key)?.as_f64())
        .map_or(default, |w| (w as f32).clamp(MIN, MAX))
}

/// The width the panel `key` was dragged to, kept for the next run.
pub fn keep(key: &str, width: Pixels) {
    let mut panels = match prefs::get("panels") {
        Some(Value::Object(panels)) => panels,
        _ => Map::new(),
    };
    panels.insert(key.into(), json!(f32::from(width).round()));
    prefs::set("panels", Value::Object(panels));
}

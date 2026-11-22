//! The negatives given to the app to convert: kept while the app runs, shown as positives
//! while their conversion is adjusted, and saved as TIFF files when it is right.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::negative::{self, Area, Linear, Options, Report};
use crate::operations::Rgb;
use crate::{Error, Result};

const PREVIEW_QUALITY: u8 = 88;

/// How a negative is to be converted, as the page asks. Areas are `[x0, x1, y0, y1]` in
/// the pixels of the RAW file.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Recipe {
    /// The film's base as the sensor reads it, when it was measured in another negative.
    pub base: Option<[f32; 3]>,
    /// Where the bare base is in this negative.
    pub base_area: Option<[usize; 4]>,
    /// Each layer's contrast as a share of green's, `[red, 1, blue]`, when set for every
    /// negative; measured on each frame when not given.
    pub layers: Option<[f32; 3]>,
    /// The frame: where the levels are measured.
    pub frame: Option<[usize; 4]>,
    /// Percent of the frame left to clip to black, and to white; 0.5 and 0.001 when not
    /// given.
    pub clip_shadows: Option<f32>,
    pub clip_highlights: Option<f32>,
    /// Keep only the frame in the saved file.
    #[serde(default)]
    pub crop: bool,
    /// Quarter turns clockwise of the saved file, after the crop. The page turns what it
    /// shows itself, so the preview is never turned.
    #[serde(default)]
    pub rotate: u8,
    /// What is changed on this negative's positive.
    #[serde(default)]
    pub adjust: negative::Adjust,
}

impl Recipe {
    /// The conversion asked for, of a picture `scale` times smaller than the RAW file,
    /// its levels measured on it shrunk `shrink` times more. Areas are rounded inward:
    /// a pixel of the small picture that is half film holder stays out of the frame.
    fn options(&self, scale: usize, shrink: usize, within: &Linear) -> Options {
        let defaults = Options::default();
        Options {
            base: self.base,
            base_area: self.base_area.map(|area| shrink_area(area, scale, within)),
            layers: self.layers,
            frame: self.frame.map(|area| shrink_area(area, scale, within)),
            clip_shadows: self.clip_shadows.unwrap_or(defaults.clip_shadows),
            clip_highlights: self.clip_highlights.unwrap_or(defaults.clip_highlights),
            shrink,
            adjust: self.adjust.clone(),
            ..defaults
        }
    }
}

/// An area of the RAW file in the pixels of a copy `scale` times smaller, rounded inward,
/// and at least one pixel.
fn shrink_area(area: [usize; 4], scale: usize, within: &Linear) -> Area {
    let x0 = area[0].div_ceil(scale).min(within.w.saturating_sub(1));
    let y0 = area[2].div_ceil(scale).min(within.h.saturating_sub(1));
    let x1 = (area[1] / scale).clamp(x0 + 1, within.w.max(x0 + 1));
    let y1 = (area[3] / scale).clamp(y0 + 1, within.h.max(y0 + 1));
    (x0, x1, y0, y1)
}

struct Negative {
    name: String,
    raw: PathBuf,
    /// The app's own copy of the file, to delete when the negative is forgotten: a file
    /// read where it lies is never touched.
    copied: bool,
    /// The size of the picture in the RAW file.
    w: usize,
    h: usize,
    /// How many times smaller the copy looked at is.
    scale: usize,
    small: Arc<Linear>,
}

impl Negative {
    fn describe(&self, id: u64) -> Value {
        json!({ "id": id, "name": self.name, "w": self.w, "h": self.h })
    }
}

pub struct Darkroom {
    dir: PathBuf,
    load: fn(&Path) -> Result<Linear>,
    negatives: Mutex<(u64, BTreeMap<u64, Negative>)>,
}

fn report_json(report: &Report) -> Value {
    json!({
        "base": report.base,
        "wb": report.wb,
        "layers": report.layers,
        "layers_measured": report.layers_measured,
        "black": report.levels.lo,
        "white": report.levels.hi,
        "warnings": report.warnings,
    })
}

fn missing(id: u64) -> Error {
    Error::Invalid(format!(
        "Negative {id} is not in the app any more: add its file again."
    ))
}

impl Darkroom {
    /// A darkroom that keeps the files it is given in `dir`, and reads them with `load`.
    pub fn new(dir: PathBuf, load: fn(&Path) -> Result<Linear>) -> Darkroom {
        Darkroom {
            dir,
            load,
            negatives: Mutex::new((0, BTreeMap::new())),
        }
    }

    /// Takes in a RAW file: `name` as it was called where it came from, and its content.
    pub fn add(&self, name: &str, content: &[u8]) -> Result<Value> {
        // only the last part of the name, whatever the page sent
        let name = Path::new(name)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .ok_or_else(|| Error::Invalid("The file needs a name.".into()))?
            .to_string();
        let id = self.next_id();
        let folder = self.dir.join(id.to_string());
        std::fs::create_dir_all(&folder)?;
        let raw = folder.join(&name);
        std::fs::write(&raw, content)?;
        let taken = self.take_in(id, name, raw, true);
        if taken.is_err() {
            let _ = std::fs::remove_dir_all(&folder);
        }
        taken
    }

    /// Takes in a RAW file where it lies on this computer: read there, never changed.
    pub fn add_path(&self, path: &Path) -> Result<Value> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| Error::Invalid(format!("{} is not a file.", path.display())))?
            .to_string();
        if !path.is_file() {
            return Err(Error::Invalid(format!(
                "{name} is not a file: drop RAW files, not folders."
            )));
        }
        self.take_in(self.next_id(), name, path.to_path_buf(), false)
    }

    fn next_id(&self) -> u64 {
        let mut negatives = self.negatives.lock().unwrap();
        negatives.0 += 1;
        negatives.0
    }

    fn take_in(&self, id: u64, name: String, raw: PathBuf, copied: bool) -> Result<Value> {
        let picture = (self.load)(&raw)?;
        let scale = negative::levels_shrink(picture.w, picture.h);
        let negative = Negative {
            name,
            raw,
            copied,
            w: picture.w,
            h: picture.h,
            scale,
            small: Arc::new(picture.shrunk(scale)),
        };
        let described = negative.describe(id);
        self.negatives.lock().unwrap().1.insert(id, negative);
        Ok(described)
    }

    pub fn list(&self) -> Value {
        let negatives = self.negatives.lock().unwrap();
        json!(
            negatives
                .1
                .iter()
                .map(|(id, n)| n.describe(*id))
                .collect::<Vec<_>>()
        )
    }

    pub fn remove(&self, id: u64) -> Result<Value> {
        let gone = self.negatives.lock().unwrap().1.remove(&id);
        let negative = gone.ok_or_else(|| missing(id))?;
        if negative.copied
            && let Some(folder) = negative.raw.parent()
        {
            let _ = std::fs::remove_dir_all(folder);
        }
        Ok(self.list())
    }

    /// The negative as it was shot, small, as a JPEG to look at and to draw on: the
    /// sensor's values, brightened so that the clearest film is nearly white.
    pub fn negative_jpeg(&self, id: u64) -> Result<Vec<u8>> {
        let small = {
            let negatives = self.negatives.lock().unwrap();
            negatives
                .1
                .get(&id)
                .ok_or_else(|| missing(id))?
                .small
                .clone()
        };
        let clearest = negative::guess_base(&small)?
            .into_iter()
            .fold(f32::MIN_POSITIVE, f32::max);
        let px = small
            .px
            .iter()
            .flatten()
            .map(|v| (negative::srgb((v / clearest).clamp(0.0, 1.0)) * 255.0).round() as u8)
            .collect();
        Rgb {
            w: small.w,
            h: small.h,
            px,
        }
        .to_jpeg(PREVIEW_QUALITY)
    }

    /// The small copy looked at, and how many times smaller than the RAW file it is.
    fn small(&self, id: u64) -> Result<(Arc<Linear>, usize)> {
        let negatives = self.negatives.lock().unwrap();
        let negative = negatives.1.get(&id).ok_or_else(|| missing(id))?;
        Ok((negative.small.clone(), negative.scale))
    }

    /// The positive of a negative as the recipe makes it, small, as a JPEG to look at, and
    /// what the conversion found.
    pub fn preview(&self, id: u64, recipe: &Recipe) -> Result<(Vec<u8>, Value)> {
        let (small, scale) = self.small(id)?;
        let (positive, report) = negative::convert(&small, &recipe.options(scale, 1, &small))?;
        let picture = Rgb {
            w: positive.w,
            h: positive.h,
            px: positive.px.iter().map(|v| (v >> 8) as u8).collect(),
        };
        Ok((picture.to_jpeg(PREVIEW_QUALITY)?, report_json(&report)))
    }

    /// Each layer's contrast as a share of green's, solved from areas of this negative
    /// that were grey in the scene, the film's base as the recipe gives it.
    pub fn layers_from(&self, id: u64, recipe: &Recipe, greys: &[[usize; 4]]) -> Result<Value> {
        let (small, scale) = self.small(id)?;
        let base = negative::film(&small, &recipe.options(scale, 1, &small))?.base;
        let greys: Vec<Area> = greys
            .iter()
            .map(|&a| shrink_area(a, scale, &small))
            .collect();
        let layers = negative::layers_from_greys(&small, base, &greys)?;
        Ok(json!({ "layers": layers }))
    }

    /// The warmth and the tint, from -1 to 1, that make an area of this negative come out
    /// grey with the rest of the recipe.
    pub fn neutral(&self, id: u64, recipe: &Recipe, area: [usize; 4]) -> Result<Value> {
        let (small, scale) = self.small(id)?;
        let options = recipe.options(scale, 1, &small);
        let (warmth, tint) = negative::neutral(&small, &options, shrink_area(area, scale, &small))?;
        Ok(json!({ "warmth": warmth, "tint": tint }))
    }

    /// Converts the whole RAW file and saves the positive in `folder`, named after the
    /// file. A positive saved before under that name is replaced.
    pub fn save(&self, id: u64, recipe: &Recipe, folder: &Path) -> Result<Value> {
        let (raw, name, scale) = {
            let negatives = self.negatives.lock().unwrap();
            let negative = negatives.1.get(&id).ok_or_else(|| missing(id))?;
            (negative.raw.clone(), negative.name.clone(), negative.scale)
        };
        let picture = (self.load)(&raw)?;
        // the levels are measured on the picture as small as the one looked at, so that
        // what is saved is what was shown
        let options = recipe.options(1, scale, &picture);
        let (mut positive, report) = negative::convert(&picture, &options)?;
        let crop = if recipe.crop { options.frame } else { None };
        if crop.is_some() || !recipe.rotate.is_multiple_of(4) {
            positive = positive.oriented(crop, recipe.rotate);
        }
        std::fs::create_dir_all(folder)?;
        let stem = Path::new(&name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("negative");
        let out = folder.join(format!("{stem}_positive.tif"));
        positive.save(&out)?;
        Ok(json!({
            "saved": out,
            "w": positive.w,
            "h": positive.h,
            "report": report_json(&report),
        }))
    }
}

impl Drop for Darkroom {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: [f32; 3] = [0.6, 0.3, 0.15];

    /// A "RAW file" for the tests: whatever it holds, a negative of 400 x 200 with bare
    /// base on the left and a ramp of greys beside it. A file starting with "bad" is not one.
    fn load(path: &Path) -> Result<Linear> {
        if std::fs::read(path)?.starts_with(b"bad") {
            return Err(Error::Invalid("Can't read this as a RAW file".into()));
        }
        let (w, h) = (4000, 2000);
        let px = (0..w * h)
            .map(|i| {
                let x = i % w;
                let log_h = if x < 400 {
                    0.0
                } else {
                    0.2 + 1.4 * (x - 400) as f32 / 3600.0
                };
                [0.55, 0.65, 0.75].map(|gamma| 10f32.powf(-gamma * log_h))
            })
            .map(|t| [BASE[0] * t[0], BASE[1] * t[1], BASE[2] * t[2]])
            .collect();
        Ok(Linear { w, h, px })
    }

    fn darkroom(name: &str) -> (Darkroom, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("rollscan-darkroom-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (Darkroom::new(dir.join("in"), load), dir)
    }

    fn recipe() -> Recipe {
        Recipe {
            base_area: Some([40, 360, 100, 1900]),
            frame: Some([400, 4000, 0, 2000]),
            ..Recipe::default()
        }
    }

    #[test]
    fn a_file_is_taken_in_shown_and_forgotten() {
        let (room, dir) = darkroom("add");
        let added = room.add("../../DSCF0001.RAF", b"raw").unwrap();
        assert_eq!(
            added,
            json!({ "id": 1, "name": "DSCF0001.RAF", "w": 4000, "h": 2000 })
        );
        assert!(dir.join("in/1/DSCF0001.RAF").exists());
        assert_eq!(room.list(), json!([added]));

        let untouched = room.negative_jpeg(1).unwrap();
        assert_eq!(&untouched[..2], &[0xFF, 0xD8]);
        assert!(room.negative_jpeg(2).is_err());
        let (jpeg, report) = room.preview(1, &recipe()).unwrap();
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        let base = report["base"].as_array().unwrap();
        assert!((base[0].as_f64().unwrap() - 0.6).abs() < 1e-3, "{report}");
        let wb = report["wb"].as_array().unwrap();
        assert!((wb[2].as_f64().unwrap() - 2.0).abs() < 1e-2, "{report}");
        assert_eq!(report["warnings"], json!([]));

        assert_eq!(room.remove(1).unwrap(), json!([]));
        assert!(!dir.join("in/1").exists());
        assert!(room.preview(1, &recipe()).is_err());
        assert!(room.remove(1).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_looked_at_and_what_is_saved_get_the_same_levels() {
        let (room, dir) = darkroom("same");
        room.add("a.RAF", b"raw").unwrap();
        let (_, shown) = room.preview(1, &recipe()).unwrap();
        let saved = room.save(1, &recipe(), &dir.join("out")).unwrap();
        for point in ["black", "white"] {
            for c in 0..3 {
                let (a, b) = (
                    shown[point][c].as_f64().unwrap(),
                    saved["report"][point][c].as_f64().unwrap(),
                );
                assert!((a - b).abs() < 0.01, "{point} {c}: {a} shown, {b} saved");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_recipe_carries_its_adjustments_to_the_picture() {
        let (room, dir) = darkroom("adjust");
        room.add("a.RAF", b"raw").unwrap();
        let plain: Recipe = serde_json::from_value(json!({
            "base_area": [40, 360, 100, 1900], "frame": [400, 4000, 0, 2000],
        }))
        .unwrap();
        assert_eq!(plain.adjust, negative::Adjust::default());
        let brighter: Recipe = serde_json::from_value(json!({
            "base_area": [40, 360, 100, 1900], "frame": [400, 4000, 0, 2000],
            "adjust": { "brightness": 0.5 },
        }))
        .unwrap();
        let weight = |recipe: &Recipe| {
            let saved = room.save(1, recipe, &dir.join("out")).unwrap();
            let tiff = std::fs::read(saved["saved"].as_str().unwrap()).unwrap();
            tiff.iter().map(|&b| b as u64).sum::<u64>()
        };
        assert!(weight(&brighter) > weight(&plain));
        // what was measured does not move with what is adjusted
        let (_, a) = room.preview(1, &plain).unwrap();
        let (_, b) = room.preview(1, &brighter).unwrap();
        assert_eq!(a["black"], b["black"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn greys_picked_on_a_negative_set_the_layers_and_the_mid_tones() {
        let (room, dir) = darkroom("greys");
        room.add("a.RAF", b"raw").unwrap();
        // the ramp's layers have contrasts 0.55, 0.65 and 0.75: as a share of green's
        let solved = room
            .layers_from(
                1,
                &recipe(),
                &[[1000, 1200, 500, 1500], [3000, 3200, 500, 1500]],
            )
            .unwrap();
        let layers: [f32; 3] = serde_json::from_value(solved["layers"].clone()).unwrap();
        assert!((layers[0] - 0.55 / 0.65).abs() < 0.01, "{solved}");
        assert!((layers[2] - 0.75 / 0.65).abs() < 0.01, "{solved}");
        assert!(
            room.layers_from(1, &recipe(), &[[40, 360, 100, 1900]])
                .is_err()
        );
        // the page sends them back with the recipe, with its curves: they are used as given
        let given: Recipe = serde_json::from_value(json!({
            "base_area": [40, 360, 100, 1900], "frame": [400, 4000, 0, 2000],
            "layers": layers,
            "adjust": { "contrast": 0.3, "curves": { "master": [[0, 0], [0.5, 0.6], [1, 1]] } },
        }))
        .unwrap();
        let (_, report) = room.preview(1, &given).unwrap();
        assert_eq!(report["layers_measured"], json!(false));
        assert_eq!(report["layers"], solved["layers"]);
        // a grey picked for the mid-tones gives a warmth and a tint, from -1 to 1
        let picked = room.neutral(1, &recipe(), [2000, 2100, 500, 1500]).unwrap();
        for key in ["warmth", "tint"] {
            let v = picked[key].as_f64().unwrap();
            assert!((-1.0..=1.0).contains(&v), "{picked}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_black_and_white_recipe_saves_a_grey_tiff_a_third_the_size() {
        let (room, dir) = darkroom("grey");
        room.add("a.RAF", b"raw").unwrap();
        let recipe = |adjust: Value| -> Recipe {
            serde_json::from_value(json!({
                "base_area": [40, 360, 100, 1900], "frame": [400, 4000, 0, 2000],
                "crop": true, "adjust": adjust,
            }))
            .unwrap()
        };
        let size = |recipe: &Recipe| {
            let saved = room.save(1, recipe, &dir.join("out")).unwrap();
            std::fs::metadata(saved["saved"].as_str().unwrap())
                .unwrap()
                .len()
        };
        let colour = size(&recipe(json!({})));
        let grey = size(&recipe(json!({ "black_and_white": true, "warmth": 0.3 })));
        assert!(
            grey * 3 < colour + 1000,
            "{grey} bytes in grey, {colour} in colour"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_dropped_on_the_app_is_read_where_it_lies_and_never_deleted() {
        let (room, dir) = darkroom("path");
        let pictures = dir.join("pictures");
        std::fs::create_dir_all(&pictures).unwrap();
        let raw = pictures.join("DSCF0003.RAF");
        std::fs::write(&raw, b"raw").unwrap();
        std::fs::write(pictures.join("another.RAF"), b"raw").unwrap();

        let added = room.add_path(&raw).unwrap();
        assert_eq!(added["name"], "DSCF0003.RAF");
        assert!(!dir.join("in").exists(), "no copy is made");
        assert!(room.preview(1, &recipe()).is_ok());
        let saved = room.save(1, &recipe(), &dir.join("out")).unwrap();
        assert_eq!(saved["saved"], json!(dir.join("out/DSCF0003_positive.tif")));

        assert!(room.add_path(&pictures).is_err(), "a folder is no RAW file");
        assert!(room.add_path(&pictures.join("missing.RAF")).is_err());
        room.remove(1).unwrap();
        assert!(raw.exists() && pictures.join("another.RAF").exists());
        drop(room);
        assert!(raw.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_a_raw_file_is_refused_and_not_kept() {
        let (room, dir) = darkroom("bad");
        assert!(room.add("notes.txt", b"bad").is_err());
        assert!(room.add("", b"raw").is_err());
        assert_eq!(room.list(), json!([]));
        assert!(!dir.join("in/1").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_positive_is_saved_whole_or_cropped_to_the_frame() {
        let (room, dir) = darkroom("save");
        room.add("DSCF0002.RAF", b"raw").unwrap();
        let out = dir.join("out");
        let saved = room.save(1, &recipe(), &out).unwrap();
        assert_eq!(saved["saved"], json!(out.join("DSCF0002_positive.tif")));
        assert_eq!(
            (saved["w"].as_u64(), saved["h"].as_u64()),
            (Some(4000), Some(2000))
        );
        let whole = std::fs::metadata(out.join("DSCF0002_positive.tif"))
            .unwrap()
            .len();
        assert!(whole > 4000 * 2000 * 6);

        let cropped = Recipe {
            crop: true,
            ..recipe()
        };
        let saved = room.save(1, &cropped, &out).unwrap();
        assert_eq!(
            (saved["w"].as_u64(), saved["h"].as_u64()),
            (Some(3600), Some(2000))
        );
        // the same levels as in the small copy looked at, to about a bin
        let (_, seen) = room.preview(1, &recipe()).unwrap();
        for c in 0..3 {
            let (a, b) = (
                saved["report"]["white"][c].as_f64().unwrap(),
                seen["white"][c].as_f64().unwrap(),
            );
            assert!((a - b).abs() < 0.01, "{a} saved, {b} seen");
        }
        // turned a quarter, after the crop: the frame stands up
        let turned: Recipe = serde_json::from_value(json!({
            "base_area": [40, 360, 100, 1900], "frame": [400, 4000, 0, 2000],
            "crop": true, "rotate": 1,
        }))
        .unwrap();
        let saved = room.save(1, &turned, &out).unwrap();
        assert_eq!(
            (saved["w"].as_u64(), saved["h"].as_u64()),
            (Some(2000), Some(3600))
        );
        drop(room);
        assert!(!dir.join("in").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

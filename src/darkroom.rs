//! The negatives given to the app to convert: kept while the app runs, shown as positives
//! while their conversion is adjusted, and saved as TIFF files when it is right.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::negative::{self, Area, FileType, Linear, Options, Point, Positive, Report};
use crate::operations::Rgb;
use crate::{Error, Result};

/// How a negative is to be converted. Areas are `[x0, x1, y0, y1]` in the pixels of the
/// RAW file once straightened by `angle`.
#[derive(Clone, Debug, Default, PartialEq)]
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
    pub crop: bool,
    /// Degrees the negative is turned clockwise to straighten it, before anything else:
    /// from -45 to 45, to a tenth.
    pub angle: f32,
    /// Quarter turns clockwise of the saved file, after the crop. The window turns what
    /// it shows itself, so the preview is never turned.
    pub rotate: u8,
    /// Colours of the negative, as the sensor read them, picked as its black and its
    /// white point: each channel's own. Measured when not given.
    pub black: Option<[f32; 3]>,
    pub white: Option<[f32; 3]>,
    /// What is changed on this negative's positive.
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
            black: self.black.map(Point::OnNegative),
            white: self.white.map(Point::OnNegative),
            adjust: self.adjust.clone(),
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

/// A negative taken in: what the window calls it by, and the size of its picture in the
/// RAW file.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub id: u64,
    pub name: String,
    pub w: usize,
    pub h: usize,
}

/// A positive saved: where, its size, and what its conversion found.
#[derive(Clone, Debug)]
pub struct Saved {
    pub path: PathBuf,
    pub w: usize,
    pub h: usize,
    pub report: Report,
}

struct Negative {
    name: String,
    raw: PathBuf,
    /// How many times smaller the copy looked at is.
    scale: usize,
    small: Arc<Linear>,
    /// The copy straightened last, and by how many degrees.
    straight: Option<(f32, Arc<Linear>)>,
}

pub struct Darkroom {
    load: fn(&Path) -> Result<Linear>,
    negatives: Mutex<(u64, BTreeMap<u64, Negative>)>,
}

fn missing(id: u64) -> Error {
    Error::Invalid(format!(
        "Negative {id} is not in the app any more: add its file again."
    ))
}

impl Darkroom {
    /// A darkroom that reads the RAW files it is given with `load`.
    pub fn new(load: fn(&Path) -> Result<Linear>) -> Darkroom {
        Darkroom {
            load,
            negatives: Mutex::new((0, BTreeMap::new())),
        }
    }

    /// Takes in a RAW file where it lies on this computer: read there, never changed.
    pub fn add_path(&self, path: &Path) -> Result<Added> {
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
        let picture = (self.load)(path)?;
        let scale = negative::levels_shrink(picture.w, picture.h);
        let negative = Negative {
            name: name.clone(),
            raw: path.to_path_buf(),
            scale,
            small: Arc::new(picture.shrunk(scale)),
            straight: None,
        };
        let mut negatives = self.negatives.lock().unwrap();
        negatives.0 += 1;
        let id = negatives.0;
        negatives.1.insert(id, negative);
        Ok(Added {
            id,
            name,
            w: picture.w,
            h: picture.h,
        })
    }

    /// Forgets a negative. Its file is left where it is.
    pub fn remove(&self, id: u64) -> Result<()> {
        let gone = self.negatives.lock().unwrap().1.remove(&id);
        gone.map(|_| ()).ok_or_else(|| missing(id))
    }

    /// The negative as it was shot, straightened by `angle`, small, to look at and to
    /// draw on: the sensor's values, brightened so that the clearest film is nearly white.
    pub fn negative(&self, id: u64, angle: f32) -> Result<Rgb> {
        let (small, _) = self.small(id, angle)?;
        let clearest = negative::guess_base(&small)?
            .into_iter()
            .fold(f32::MIN_POSITIVE, f32::max);
        let px = small
            .px
            .iter()
            .flatten()
            .map(|v| (negative::srgb((v / clearest).clamp(0.0, 1.0)) * 255.0).round() as u8)
            .collect();
        Ok(Rgb {
            w: small.w,
            h: small.h,
            px,
        })
    }

    /// The small copy looked at, straightened by `angle`, and how many times smaller
    /// than the RAW file it is.
    fn small(&self, id: u64, angle: f32) -> Result<(Arc<Linear>, usize)> {
        let mut negatives = self.negatives.lock().unwrap();
        let negative = negatives.1.get_mut(&id).ok_or_else(|| missing(id))?;
        if angle == 0.0 {
            return Ok((negative.small.clone(), negative.scale));
        }
        let straight = match &negative.straight {
            Some((at, straight)) if *at == angle => straight.clone(),
            _ => {
                let straight = Arc::new(negative.small.straightened(angle));
                negative.straight = Some((angle, straight.clone()));
                straight
            }
        };
        Ok((straight, negative.scale))
    }

    /// The positive of a negative as the recipe makes it, small, to look at, and what the
    /// conversion found.
    pub fn preview(&self, id: u64, recipe: &Recipe) -> Result<(Rgb, Report)> {
        let (small, scale) = self.small(id, recipe.angle)?;
        let (positive, report) = negative::convert(&small, &recipe.options(scale, 1, &small))?;
        let picture = Rgb {
            w: positive.w,
            h: positive.h,
            px: positive.px.iter().map(|v| (v >> 8) as u8).collect(),
        };
        Ok((picture, report))
    }

    /// Each layer's contrast as a share of green's, solved from areas of this negative
    /// that were grey in the scene, the film's base as the recipe gives it.
    pub fn layers_from(&self, id: u64, recipe: &Recipe, greys: &[[usize; 4]]) -> Result<[f32; 3]> {
        let (small, scale) = self.small(id, recipe.angle)?;
        let base = negative::film(&small, &recipe.options(scale, 1, &small))?.base;
        let greys: Vec<Area> = greys
            .iter()
            .map(|&a| shrink_area(a, scale, &small))
            .collect();
        negative::layers_from_greys(&small, base, &greys)
    }

    /// The warmth and the tint, from -1 to 1, that make an area of this negative come out
    /// grey with the rest of the recipe.
    pub fn neutral(&self, id: u64, recipe: &Recipe, area: [usize; 4]) -> Result<(f32, f32)> {
        let (small, scale) = self.small(id, recipe.angle)?;
        let options = recipe.options(scale, 1, &small);
        negative::neutral(&small, &options, shrink_area(area, scale, &small))
    }

    /// The colour of an area of this negative, as the sensor read it, to be its black
    /// point (`white` false) or its white point with the rest of the recipe. Refused when
    /// it would not leave black below white in every channel.
    pub fn point_at(
        &self,
        id: u64,
        recipe: &Recipe,
        area: [usize; 4],
        white: bool,
    ) -> Result<[f32; 3]> {
        let (small, scale) = self.small(id, recipe.angle)?;
        let options = recipe.options(scale, 1, &small);
        negative::picked_point(&small, &options, shrink_area(area, scale, &small), white)
    }

    /// The whole RAW file straightened and converted with `recipe`, cropped and turned as
    /// it is saved.
    pub fn positive(&self, id: u64, recipe: &Recipe) -> Result<(Positive, Report)> {
        let (raw, scale) = {
            let negatives = self.negatives.lock().unwrap();
            let negative = negatives.1.get(&id).ok_or_else(|| missing(id))?;
            (negative.raw.clone(), negative.scale)
        };
        let mut picture = (self.load)(&raw)?;
        if recipe.angle != 0.0 {
            picture = picture.straightened(recipe.angle);
        }
        // the levels are measured on the picture as small as the one looked at, so that
        // what is saved is what was shown
        let options = recipe.options(1, scale, &picture);
        let (mut positive, report) = negative::convert(&picture, &options)?;
        let crop = if recipe.crop { options.frame } else { None };
        if crop.is_some() || !recipe.rotate.is_multiple_of(4) {
            positive = positive.oriented(crop, recipe.rotate);
        }
        Ok((positive, report))
    }

    /// Converts the whole RAW file and saves the positive in `folder` as `kind`, named
    /// after the file. A positive saved before under that name is replaced.
    pub fn save(&self, id: u64, recipe: &Recipe, folder: &Path, kind: FileType) -> Result<Saved> {
        let name = {
            let negatives = self.negatives.lock().unwrap();
            negatives
                .1
                .get(&id)
                .ok_or_else(|| missing(id))?
                .name
                .clone()
        };
        let (positive, report) = self.positive(id, recipe)?;
        std::fs::create_dir_all(folder)?;
        let path = positive_path(folder, &name, kind);
        positive.save(&path, kind)?;
        Ok(Saved {
            path,
            w: positive.w,
            h: positive.h,
            report,
        })
    }
}

/// Where the positive of the RAW file `name` is saved in `folder` as `kind`: named after
/// the file.
pub fn positive_path(folder: &Path, name: &str, kind: FileType) -> PathBuf {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("negative");
    folder.join(format!("{stem}_positive.{}", kind.extension()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::negative::{Adjust, Curves};

    const BASE: [f32; 3] = [0.6, 0.3, 0.15];

    /// A "RAW file" for the tests: whatever it holds, a negative of 4000 x 2000 with bare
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

    /// A darkroom, and a folder of its own for the tests' files.
    fn darkroom(name: &str) -> (Darkroom, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("rollscan-darkroom-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("in")).unwrap();
        (Darkroom::new(load), dir)
    }

    /// A file in the tests' folder, taken in.
    fn add(room: &Darkroom, dir: &Path, name: &str) -> Added {
        let path = dir.join("in").join(name);
        std::fs::write(&path, b"raw").unwrap();
        room.add_path(&path).unwrap()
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
        let added = add(&room, &dir, "DSCF0001.RAF");
        assert_eq!(
            added,
            Added {
                id: 1,
                name: "DSCF0001.RAF".into(),
                w: 4000,
                h: 2000
            }
        );

        let shot = room.negative(1, 0.0).unwrap();
        assert_eq!((shot.w, shot.h), (2000, 1000));
        assert_eq!(shot.px.len(), 2000 * 1000 * 3);
        // the bare film is nearly white, the densest film dark
        assert!(shot.pixel(10, 500)[0] > 240 && shot.pixel(1990, 500)[2] < 100);
        assert!(room.negative(2, 0.0).is_err());
        let (picture, report) = room.preview(1, &recipe()).unwrap();
        assert_eq!((picture.w, picture.h), (2000, 1000));
        // in the positive the bare film is black, the densest film nearly white
        assert!(picture.pixel(10, 500) == [0, 0, 0] && picture.pixel(1990, 500)[0] > 240);
        assert!((report.base[0] - 0.6).abs() < 1e-3, "{report:?}");
        assert!((report.wb[2] - 2.0).abs() < 1e-2, "{report:?}");
        assert!(report.warnings.is_empty());

        room.remove(1).unwrap();
        assert!(room.preview(1, &recipe()).is_err());
        assert!(room.remove(1).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_straightened_negative_is_shown_and_saved_turned_alike() {
        let (room, dir) = darkroom("straight");
        add(&room, &dir, "a.RAF");
        // the top left corner is bare film; turned, it falls outside the negative
        assert!(room.negative(1, 0.0).unwrap().pixel(0, 0)[0] > 240);
        assert_eq!(room.negative(1, 5.0).unwrap().pixel(0, 0), [0, 0, 0]);
        let straight = Recipe {
            angle: 5.0,
            base: Some(BASE),
            base_area: None,
            frame: Some([800, 3600, 300, 1700]),
            crop: true,
            ..recipe()
        };
        let (_, shown) = room.preview(1, &straight).unwrap();
        let saved = room
            .save(1, &straight, &dir.join("out"), FileType::Tiff16)
            .unwrap();
        assert_eq!((saved.w, saved.h), (2800, 1400));
        for (a, b) in [
            (shown.levels.lo, saved.report.levels.lo),
            (shown.levels.hi, saved.report.levels.hi),
        ] {
            for c in 0..3 {
                assert!((a[c] - b[c]).abs() < 0.01, "{c}: {a:?} shown, {b:?} saved");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_looked_at_and_what_is_saved_get_the_same_levels() {
        let (room, dir) = darkroom("same");
        add(&room, &dir, "a.RAF");
        let (_, shown) = room.preview(1, &recipe()).unwrap();
        let saved = room
            .save(1, &recipe(), &dir.join("out"), FileType::Tiff16)
            .unwrap();
        for (a, b) in [
            (shown.levels.lo, saved.report.levels.lo),
            (shown.levels.hi, saved.report.levels.hi),
        ] {
            for c in 0..3 {
                assert!((a[c] - b[c]).abs() < 0.01, "{c}: {a:?} shown, {b:?} saved");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_jpeg_is_saved_as_jpg_beside_the_tiff_of_the_same_negative() {
        let (room, dir) = darkroom("jpeg");
        add(&room, &dir, "a.RAF");
        let out = dir.join("out");
        let tiff = room.save(1, &recipe(), &out, FileType::Tiff8).unwrap();
        let jpeg = room.save(1, &recipe(), &out, FileType::Jpeg(80)).unwrap();
        assert_eq!(tiff.path, out.join("a_positive.tif"));
        assert_eq!(jpeg.path, out.join("a_positive.jpg"));
        let luma = crate::image::jpeg_luma(&std::fs::read(&jpeg.path).unwrap(), None).unwrap();
        assert_eq!((luma.w, luma.h), (jpeg.w, jpeg.h));
        assert!(tiff.path.exists(), "saving a JPEG leaves the TIFF");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_recipe_carries_its_adjustments_to_the_picture() {
        let (room, dir) = darkroom("adjust");
        add(&room, &dir, "a.RAF");
        let plain = recipe();
        let brighter = Recipe {
            adjust: Adjust {
                brightness: 0.5,
                ..Adjust::default()
            },
            ..recipe()
        };
        let weight = |recipe: &Recipe| {
            let saved = room
                .save(1, recipe, &dir.join("out"), FileType::Tiff16)
                .unwrap();
            let tiff = std::fs::read(saved.path).unwrap();
            tiff.iter().map(|&b| b as u64).sum::<u64>()
        };
        assert!(weight(&brighter) > weight(&plain));
        // what was measured does not move with what is adjusted
        let (_, a) = room.preview(1, &plain).unwrap();
        let (_, b) = room.preview(1, &brighter).unwrap();
        assert_eq!(a.levels.lo, b.levels.lo);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn greys_picked_on_a_negative_set_the_layers_and_the_mid_tones() {
        let (room, dir) = darkroom("greys");
        add(&room, &dir, "a.RAF");
        // the ramp's layers have contrasts 0.55, 0.65 and 0.75: as a share of green's
        let layers = room
            .layers_from(
                1,
                &recipe(),
                &[[1000, 1200, 500, 1500], [3000, 3200, 500, 1500]],
            )
            .unwrap();
        assert!((layers[0] - 0.55 / 0.65).abs() < 0.01, "{layers:?}");
        assert!((layers[2] - 0.75 / 0.65).abs() < 0.01, "{layers:?}");
        assert!(
            room.layers_from(1, &recipe(), &[[40, 360, 100, 1900]])
                .is_err()
        );
        // the window sends them back with the recipe, with its curves: used as given
        let given = Recipe {
            layers: Some(layers),
            adjust: Adjust {
                contrast: 0.3,
                curves: Curves {
                    master: vec![[0.0, 0.0], [0.5, 0.6], [1.0, 1.0]],
                    ..Curves::default()
                },
                ..Adjust::default()
            },
            ..recipe()
        };
        let (_, report) = room.preview(1, &given).unwrap();
        assert!(!report.layers_measured);
        assert_eq!(report.layers, layers);
        // a grey picked for the mid-tones gives a warmth and a tint, from -1 to 1
        let (warmth, tint) = room.neutral(1, &recipe(), [2000, 2100, 500, 1500]).unwrap();
        for v in [warmth, tint] {
            assert!((-1.0..=1.0).contains(&v), "{warmth} {tint}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_black_and_white_recipe_saves_a_grey_tiff_a_third_the_size() {
        let (room, dir) = darkroom("grey");
        add(&room, &dir, "a.RAF");
        let recipe = |adjust: Adjust| Recipe {
            crop: true,
            adjust,
            ..recipe()
        };
        let size = |recipe: &Recipe| {
            let saved = room
                .save(1, recipe, &dir.join("out"), FileType::Tiff16)
                .unwrap();
            std::fs::metadata(saved.path).unwrap().len()
        };
        let colour = size(&recipe(Adjust::default()));
        let grey = size(&recipe(Adjust {
            black_and_white: true,
            warmth: 0.3,
            ..Adjust::default()
        }));
        assert!(
            grey * 3 < colour + 1000,
            "{grey} bytes in grey, {colour} in colour"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_is_read_where_it_lies_and_never_deleted() {
        let (room, dir) = darkroom("path");
        let pictures = dir.join("pictures");
        std::fs::create_dir_all(&pictures).unwrap();
        let raw = pictures.join("DSCF0003.RAF");
        std::fs::write(&raw, b"raw").unwrap();
        std::fs::write(pictures.join("another.RAF"), b"raw").unwrap();

        let added = room.add_path(&raw).unwrap();
        assert_eq!(added.name, "DSCF0003.RAF");
        assert!(room.preview(1, &recipe()).is_ok());
        let saved = room
            .save(1, &recipe(), &dir.join("out"), FileType::Tiff16)
            .unwrap();
        assert_eq!(saved.path, dir.join("out/DSCF0003_positive.tif"));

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
        let notes = dir.join("in/notes.txt");
        std::fs::write(&notes, b"bad").unwrap();
        assert!(room.add_path(&notes).is_err());
        // the next one taken in is the first one
        assert_eq!(add(&room, &dir, "a.RAF").id, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_positive_is_saved_whole_or_cropped_to_the_frame() {
        let (room, dir) = darkroom("save");
        add(&room, &dir, "DSCF0002.RAF");
        let out = dir.join("out");
        let saved = room.save(1, &recipe(), &out, FileType::Tiff16).unwrap();
        assert_eq!(saved.path, out.join("DSCF0002_positive.tif"));
        assert_eq!((saved.w, saved.h), (4000, 2000));
        let whole = std::fs::metadata(out.join("DSCF0002_positive.tif"))
            .unwrap()
            .len();
        assert!(whole > 4000 * 2000 * 6);

        let cropped = Recipe {
            crop: true,
            ..recipe()
        };
        let saved = room.save(1, &cropped, &out, FileType::Tiff16).unwrap();
        assert_eq!((saved.w, saved.h), (3600, 2000));
        // the same levels as in the small copy looked at, to about a bin
        let (_, seen) = room.preview(1, &recipe()).unwrap();
        for c in 0..3 {
            let (a, b) = (saved.report.levels.hi[c], seen.levels.hi[c]);
            assert!((a - b).abs() < 0.01, "{a} saved, {b} seen");
        }
        // turned a quarter, after the crop: the frame stands up
        let turned = Recipe {
            crop: true,
            rotate: 1,
            ..recipe()
        };
        let saved = room.save(1, &turned, &out, FileType::Tiff16).unwrap();
        assert_eq!((saved.w, saved.h), (2000, 3600));
        // and turned without a crop: the whole picture stands up
        let turned = Recipe {
            rotate: 1,
            ..recipe()
        };
        let saved = room.save(1, &turned, &out, FileType::Tiff16).unwrap();
        assert_eq!((saved.w, saved.h), (2000, 4000));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_grey_picked_comes_out_grey() {
        let (room, dir) = darkroom("neutral");
        add(&room, &dir, "a.RAF");
        // the layers given equal: the ramp, grey in the scene, comes out with a cast
        let cast = Recipe {
            layers: Some([1.0, 1.0, 1.0]),
            ..recipe()
        };
        let spread = |recipe: &Recipe| {
            let (picture, _) = room.preview(1, recipe).unwrap();
            let [r, g, b] = picture.pixel(1025, 500);
            r.max(g).max(b) - r.min(g).min(b)
        };
        assert!(spread(&cast) > 5);
        let (warmth, tint) = room.neutral(1, &cast, [2000, 2100, 500, 1500]).unwrap();
        let picked = Recipe {
            adjust: Adjust {
                warmth,
                tint,
                ..Adjust::default()
            },
            ..cast.clone()
        };
        assert!(spread(&picked) <= 1, "{warmth} {tint}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_black_point_picked_on_the_bare_film_is_the_film_s_colour() {
        let (room, dir) = darkroom("points");
        add(&room, &dir, "a.RAF");
        let black = room
            .point_at(1, &recipe(), [40, 360, 100, 1900], false)
            .unwrap();
        for c in 0..3 {
            assert!((black[c] - BASE[c]).abs() < 1e-3, "{black:?}");
        }
        // the bare film is no white point
        assert!(
            room.point_at(1, &recipe(), [40, 360, 100, 1900], true)
                .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_area_of_the_raw_file_is_rounded_inward_and_never_empty() {
        let within = |w, h| Linear { w, h, px: vec![] };
        // a pixel of the small copy only partly inside the area stays out
        assert_eq!(
            shrink_area([401, 3999, 1, 1999], 2, &within(2000, 1000)),
            (201, 1999, 1, 999)
        );
        // smaller than a pixel of the small copy: still one pixel
        assert_eq!(
            shrink_area([10, 11, 10, 11], 4, &within(1000, 500)),
            (3, 4, 3, 4)
        );
        assert_eq!(
            shrink_area([0, 1, 0, 1], 4, &within(1000, 500)),
            (0, 1, 0, 1)
        );
        // past the picture's edge: its last pixel
        assert_eq!(
            shrink_area([5000, 6000, 3000, 4000], 4, &within(1000, 500)),
            (999, 1000, 499, 500)
        );
        // even of a picture with nothing in it, rather than a panic
        assert_eq!(shrink_area([0, 8, 0, 8], 4, &within(0, 0)), (0, 1, 0, 1));
    }
}

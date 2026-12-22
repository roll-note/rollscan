//! The negatives given to the app to convert: kept while the app runs, shown as positives
//! while their conversion is adjusted, and saved as TIFF files when it is right.
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rayon::prelude::*;

use crate::negative::{
    self, Adjust, Area, FileType, Linear, Measured, Options, Point, Positive, Report,
};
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
    pub adjust: Adjust,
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

/// A small copy on 16 bits a channel, half of what it weighs to work on: every negative
/// taken in keeps one. The square root of each value is kept, as a share of the
/// picture's largest: rounded so, even the densest film moves by less than a tenth of a
/// percent. Values below 0, noise under the black level, are kept as 0: a conversion
/// reads both as no light.
struct Packed {
    w: usize,
    h: usize,
    /// The square root of the picture's largest value.
    top: f32,
    px: Vec<[u16; 3]>,
}

impl Packed {
    fn new(picture: &Linear) -> Packed {
        let largest = picture.px.iter().flatten().copied().fold(0.0, f32::max);
        let top = largest.sqrt();
        let pack = |v: f32| (v.max(0.0).sqrt() / top * 65535.0).round() as u16;
        Packed {
            w: picture.w,
            h: picture.h,
            top,
            px: picture.px.par_iter().map(|p| p.map(pack)).collect(),
        }
    }

    fn unpacked(&self) -> Linear {
        let unpack = |q: u16| (q as f32 / 65535.0 * self.top).powi(2);
        Linear {
            w: self.w,
            h: self.h,
            px: self.px.par_iter().map(|p| p.map(unpack)).collect(),
        }
    }
}

struct Negative {
    raw: PathBuf,
    /// How many times smaller the copy looked at is.
    scale: usize,
    small: Arc<Packed>,
}

/// The small copy of the negative looked at, straightened and ready to convert.
struct Looked {
    id: u64,
    angle: f32,
    /// How many times smaller than the RAW file it is.
    scale: usize,
    picture: Linear,
    /// What was measured on it last, and the options it was measured with.
    measured: Mutex<Option<(Options, Measured)>>,
}

impl Looked {
    fn options(&self, recipe: &Recipe) -> Options {
        recipe.options(self.scale, 1, &self.picture)
    }

    /// What a conversion measures, kept from one to the next: moving a slider asks for the
    /// same again and again.
    fn measured(&self, options: &Options) -> Result<Measured> {
        // all but what is only used after measuring
        let asked = Options {
            black: None,
            white: None,
            adjust: Adjust::default(),
            ..options.clone()
        };
        if let Some((with, measured)) = &*self.measured.lock().unwrap()
            && *with == asked
        {
            return Ok(*measured);
        }
        let measured = negative::measure(&self.picture, &asked)?;
        *self.measured.lock().unwrap() = Some((asked, measured));
        Ok(measured)
    }

    fn converted(&self, options: &Options) -> Result<(Positive, Report)> {
        negative::convert_measured(&self.picture, &self.measured(options)?, options)
    }
}

/// What the darkroom holds. Locked only to look something up or put it back, never
/// while a picture is worked on.
#[derive(Default)]
struct Kept {
    last_id: u64,
    negatives: BTreeMap<u64, Negative>,
    /// One for all the negatives: it weighs twice what each of them keeps.
    looked: Option<Arc<Looked>>,
}

pub struct Darkroom {
    load: fn(&Path) -> Result<Linear>,
    kept: Mutex<Kept>,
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
            kept: Mutex::default(),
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
            raw: path.to_path_buf(),
            scale,
            small: Arc::new(Packed::new(&picture.shrunk(scale))),
        };
        let mut kept = self.kept.lock().unwrap();
        kept.last_id += 1;
        let id = kept.last_id;
        kept.negatives.insert(id, negative);
        Ok(Added {
            id,
            name,
            w: picture.w,
            h: picture.h,
        })
    }

    /// Forgets a negative. Its file is left where it is.
    pub fn remove(&self, id: u64) -> Result<()> {
        let mut kept = self.kept.lock().unwrap();
        if kept.looked.as_ref().is_some_and(|looked| looked.id == id) {
            kept.looked = None;
        }
        let gone = kept.negatives.remove(&id);
        gone.map(|_| ()).ok_or_else(|| missing(id))
    }

    /// The negative as it was shot, straightened by `angle`, small, to look at and to
    /// draw on: the sensor's values, brightened so that the clearest film is nearly white.
    pub fn negative(&self, id: u64, angle: f32) -> Result<Rgb> {
        let looked = self.looked(id, angle)?;
        let small = &looked.picture;
        let clearest = negative::guess_base(small)?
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

    /// The small copy of a negative straightened by `angle`, made again only when another
    /// one was looked at since.
    fn looked(&self, id: u64, angle: f32) -> Result<Arc<Looked>> {
        let (scale, small) = {
            let kept = self.kept.lock().unwrap();
            let negative = kept.negatives.get(&id).ok_or_else(|| missing(id))?;
            if let Some(looked) = &kept.looked
                && looked.id == id
                && looked.angle == angle
            {
                return Ok(looked.clone());
            }
            (negative.scale, negative.small.clone())
        };
        let mut picture = small.unpacked();
        if angle != 0.0 {
            picture = picture.straightened(angle);
        }
        let looked = Arc::new(Looked {
            id,
            angle,
            scale,
            picture,
            measured: Mutex::default(),
        });
        let mut kept = self.kept.lock().unwrap();
        // not when it was removed meanwhile
        if kept.negatives.contains_key(&id) {
            kept.looked = Some(looked.clone());
        }
        Ok(looked)
    }

    /// The positive of a negative as the recipe makes it, small, to look at, and what the
    /// conversion found.
    pub fn preview(&self, id: u64, recipe: &Recipe) -> Result<(Rgb, Report)> {
        let looked = self.looked(id, recipe.angle)?;
        let (positive, report) = looked.converted(&looked.options(recipe))?;
        let picture = Rgb {
            w: positive.w,
            h: positive.h,
            px: positive.px.iter().map(|v| (v >> 8) as u8).collect(),
        };
        Ok((picture, report))
    }

    /// The film's base a conversion with this recipe uses, without converting.
    pub fn base(&self, id: u64, recipe: &Recipe) -> Result<[f32; 3]> {
        let looked = self.looked(id, recipe.angle)?;
        negative::film_base(&looked.picture, &looked.options(recipe))
    }

    /// Each layer's contrast as a share of green's, solved from areas of this negative
    /// that were grey in the scene, the film's base as the recipe gives it.
    pub fn layers_from(&self, id: u64, recipe: &Recipe, greys: &[[usize; 4]]) -> Result<[f32; 3]> {
        let looked = self.looked(id, recipe.angle)?;
        let small = &looked.picture;
        let base = negative::film_base(small, &looked.options(recipe))?;
        let greys: Vec<Area> = greys
            .iter()
            .map(|&a| shrink_area(a, looked.scale, small))
            .collect();
        negative::layers_from_greys(small, base, &greys)
    }

    /// The warmth and the tint, from -1 to 1, that make an area of this negative come out
    /// grey with the rest of the recipe.
    pub fn neutral(&self, id: u64, recipe: &Recipe, area: [usize; 4]) -> Result<(f32, f32)> {
        let looked = self.looked(id, recipe.angle)?;
        let (small, options) = (&looked.picture, looked.options(recipe));
        let area = shrink_area(area, looked.scale, small);
        negative::neutral(small, &looked.measured(&options)?, &options, area)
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
        let looked = self.looked(id, recipe.angle)?;
        let (small, options) = (&looked.picture, looked.options(recipe));
        let area = shrink_area(area, looked.scale, small);
        negative::picked_point(small, &looked.measured(&options)?, &options, area, white)
    }

    /// The whole RAW file straightened and converted with `recipe`, cropped and turned as
    /// it is saved.
    pub fn positive(&self, id: u64, recipe: &Recipe) -> Result<(Positive, Report)> {
        let (raw, scale) = {
            let kept = self.kept.lock().unwrap();
            let negative = kept.negatives.get(&id).ok_or_else(|| missing(id))?;
            (negative.raw.clone(), negative.scale)
        };
        let mut picture = (self.load)(&raw)?;
        if recipe.angle != 0.0 {
            picture = picture.straightened(recipe.angle);
        }
        // the levels are measured on the picture as small as the one looked at, so that
        // what is saved is what was shown
        let options = recipe.options(1, scale, &picture);
        let (positive, report) = negative::convert(&picture, &options)?;
        drop(picture); // hundreds of megabytes, not kept while the positive is turned
        Ok((finished(positive, recipe, options.frame), report))
    }

    /// `positive`, for a use that needs no more than `long_edge` pixels on its long edge:
    /// made from the small copy when that leaves as many, without reading the RAW file.
    pub fn positive_for(
        &self,
        id: u64,
        recipe: &Recipe,
        long_edge: usize,
    ) -> Result<(Positive, Report)> {
        let looked = self.looked(id, recipe.angle)?;
        let options = looked.options(recipe);
        let (w, h) = match options.frame {
            Some((x0, x1, y0, y1)) if recipe.crop => (x1 - x0, y1 - y0),
            _ => (looked.picture.w, looked.picture.h),
        };
        if w.max(h) < long_edge {
            return self.positive(id, recipe);
        }
        let (positive, report) = looked.converted(&options)?;
        Ok((finished(positive, recipe, options.frame), report))
    }

    /// Converts the whole RAW file and saves the positive at `path` as `kind`. What was
    /// there before is replaced.
    pub fn save(&self, id: u64, recipe: &Recipe, path: &Path, kind: FileType) -> Result<Saved> {
        let (positive, report) = self.positive(id, recipe)?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        positive.save(path, kind)?;
        Ok(Saved {
            path: path.to_path_buf(),
            w: positive.w,
            h: positive.h,
            report,
        })
    }
}

/// A positive as it is saved: cropped to the frame if the recipe asks, then turned.
fn finished(positive: Positive, recipe: &Recipe, frame: Option<Area>) -> Positive {
    let crop = if recipe.crop { frame } else { None };
    if crop.is_some() || !recipe.rotate.is_multiple_of(4) {
        positive.oriented(crop, recipe.rotate)
    } else {
        positive
    }
}

/// Where the positives of the RAW files `names` are saved in `folder` as `kind`, in
/// order: each named after its file, and numbered when an earlier one has that name, as
/// two files of the same name from two folders would. Capitals make no difference: they
/// don't on Windows and macOS.
pub fn positive_paths(folder: &Path, names: &[&str], kind: FileType) -> Vec<PathBuf> {
    let extension = kind.extension();
    let mut given = HashSet::new();
    names
        .iter()
        .map(|name| {
            let stem = Path::new(name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("negative");
            let mut file = format!("{stem}_positive.{extension}");
            let mut n = 1;
            while !given.insert(file.to_lowercase()) {
                n += 1;
                file = format!("{stem}_positive_{n}.{extension}");
            }
            folder.join(file)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::negative::Curves;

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
            .save(1, &straight, &dir.join("out/a.tif"), FileType::Tiff16)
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
            .save(1, &recipe(), &dir.join("out/a.tif"), FileType::Tiff16)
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
        let save = |kind| {
            let paths = positive_paths(&dir.join("out"), &["a.RAF"], kind);
            room.save(1, &recipe(), &paths[0], kind).unwrap()
        };
        let (tiff, jpeg) = (save(FileType::Tiff8), save(FileType::Jpeg(80)));
        assert_eq!(tiff.path, dir.join("out/a_positive.tif"));
        assert_eq!(jpeg.path, dir.join("out/a_positive.jpg"));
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
                .save(1, recipe, &dir.join("out/a.tif"), FileType::Tiff16)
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
                .save(1, recipe, &dir.join("out/a.tif"), FileType::Tiff16)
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
        // in a folder that is not there yet
        let out = dir.join("out/DSCF0002_positive.tif");
        let saved = room.save(1, &recipe(), &out, FileType::Tiff16).unwrap();
        assert_eq!(saved.path, out);
        assert_eq!((saved.w, saved.h), (4000, 2000));
        let whole = std::fs::metadata(&out).unwrap().len();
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
    fn positives_of_files_with_the_same_name_do_not_replace_each_other() {
        let names = ["a.RAF", "b.RAF", "A.raf", "a.dng", "a_positive_2.RAF"];
        let paths = positive_paths(Path::new("out"), &names, FileType::Tiff16);
        let want = [
            "a_positive.tif",
            "b_positive.tif",
            "A_positive_2.tif",
            "a_positive_3.tif",
            "a_positive_2_positive.tif",
        ];
        assert_eq!(paths, want.map(|name| Path::new("out").join(name)));
    }

    #[test]
    fn a_small_copy_packed_keeps_the_densest_film_to_a_tenth_of_a_percent() {
        let picture = Linear {
            w: 2,
            h: 2,
            // over the sensor's ceiling, clear, as dense as film gets, noise under black
            px: vec![[1.3; 3], [0.6, 0.3, 0.15], [0.0005; 3], [0.0, -0.001, 0.0]],
        };
        let back = Packed::new(&picture).unpacked();
        assert_eq!((back.w, back.h), (2, 2));
        for (a, b) in picture.px.iter().flatten().zip(back.px.iter().flatten()) {
            let a = a.max(0.0);
            assert!((a - b).abs() <= a * 0.001, "{a} packed, {b} back");
        }
        let nothing = Linear {
            w: 1,
            h: 1,
            px: vec![[0.0; 3]],
        };
        assert_eq!(Packed::new(&nothing).unpacked(), nothing);
    }

    #[test]
    fn what_was_measured_serves_again_until_what_it_depends_on_changes() {
        // a ramp of film, its base at the left
        let (w, h) = (100, 20);
        let px = (0..w * h)
            .map(|i| {
                let log_h = (i % w) as f32 / 50.0;
                std::array::from_fn(|c| BASE[c] * 10f32.powf(-[0.55, 0.65, 0.75][c] * log_h))
            })
            .collect();
        let looked = Looked {
            id: 1,
            angle: 0.0,
            scale: 1,
            picture: Linear { w, h, px },
            measured: Mutex::default(),
        };
        let plain = Options {
            base_area: Some((0, 5, 0, h)),
            frame: Some((5, 95, 0, h)),
            shrink: 1,
            ..Options::default()
        };
        let fresh = |options: &Options| negative::measure(&looked.picture, options).unwrap();
        let first = looked.measured(&plain).unwrap();
        assert_eq!(first, fresh(&plain));
        for changed in [
            Options {
                base: Some([0.5, 0.3, 0.2]),
                ..plain.clone()
            },
            Options {
                base_area: Some((10, 20, 0, h)),
                ..plain.clone()
            },
            Options {
                frame: Some((5, 60, 0, h)),
                ..plain.clone()
            },
            Options {
                layers: Some([1.0; 3]),
                ..plain.clone()
            },
            Options {
                clip_shadows: 10.0,
                ..plain.clone()
            },
            Options {
                clip_highlights: 10.0,
                ..plain.clone()
            },
        ] {
            let measured = looked.measured(&changed).unwrap();
            assert_eq!(measured, fresh(&changed), "{changed:?}");
            assert_ne!(measured, first, "{changed:?}");
        }
        // Sliders and points given by hand measure nothing again: what is kept comes back,
        // here something else than what this picture gives, to tell.
        let kept = fresh(&Options {
            clip_shadows: 10.0,
            ..plain.clone()
        });
        *looked.measured.lock().unwrap() = Some((plain.clone(), kept));
        let moved = Options {
            black: Some(Point::Encoded([0.1; 3])),
            white: Some(Point::Encoded([0.9; 3])),
            adjust: Adjust {
                brightness: 0.5,
                ..Adjust::default()
            },
            ..plain
        };
        assert_eq!(looked.measured(&moved).unwrap(), kept);
    }

    #[test]
    fn one_copy_is_worked_on_at_a_time_and_goes_with_its_negative() {
        let (room, dir) = darkroom("looked");
        add(&room, &dir, "a.RAF");
        add(&room, &dir, "b.RAF");
        let shown = |id| room.preview(id, &recipe()).unwrap().0.px;
        let first = shown(1);
        let straight = room.looked(1, 5.0).unwrap();
        assert!(Arc::ptr_eq(&straight, &room.looked(1, 5.0).unwrap()));
        assert_eq!(room.looked(2, 0.0).unwrap().id, 2);
        assert_eq!(Arc::strong_count(&straight), 1, "the one before is let go");
        assert!(shown(1) == first, "the same once looked at again");
        room.remove(2).unwrap();
        assert!(room.kept.lock().unwrap().looked.is_some());
        room.remove(1).unwrap();
        assert!(room.kept.lock().unwrap().looked.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_base_is_told_without_converting() {
        let (room, dir) = darkroom("base");
        add(&room, &dir, "a.RAF");
        let measured = room.base(1, &recipe()).unwrap();
        for c in 0..3 {
            assert!((measured[c] - BASE[c]).abs() < 1e-3, "{measured:?}");
        }
        let given = Recipe {
            base: Some([0.5, 0.4, 0.3]),
            ..recipe()
        };
        assert_eq!(room.base(1, &given).unwrap(), [0.5, 0.4, 0.3]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_small_positive_is_made_without_the_raw_file_when_the_small_copy_will_do() {
        let (room, dir) = darkroom("small");
        add(&room, &dir, "a.RAF");
        // the small copy is 2000 x 1000, and 1800 x 1000 once cropped
        std::fs::remove_file(dir.join("in/a.RAF")).unwrap();
        let turned = Recipe {
            crop: true,
            rotate: 1,
            ..recipe()
        };
        let (positive, report) = room.positive_for(1, &turned, 1800).unwrap();
        assert_eq!((positive.w, positive.h), (1000, 1800));
        assert_eq!(report, room.preview(1, &recipe()).unwrap().1);
        assert!(
            room.positive_for(1, &turned, 1801).is_err(),
            "larger, it takes the RAW file, gone here"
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

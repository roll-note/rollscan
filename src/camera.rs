//! Fujifilm X-T5 (or any gphoto2 camera) driven through the gphoto2 command line.
//!
//! Camera setup: USB tether shooting mode, manual focus, manual exposure.
use std::path::{Path, PathBuf};

use crate::image::{load_gray, load_shot};
use crate::process::{self, Runner};
use crate::{Error, Gray, Result};

/// The camera, as the rest of the app sees it. Dropping it lets go of the camera.
pub trait Camera: Send {
    fn setup(&mut self) -> Result<()> {
        Ok(())
    }
    /// A picture of the film as it sits now, to find the frame in.
    fn preview(&mut self) -> Result<Gray>;
    /// Save the frame as `<stem>.<extension>`, one file per format the camera writes.
    fn capture(&mut self, stem: &Path) -> Result<Vec<PathBuf>>;
}

pub const LIVEVIEW_SIZE: &str = "XGA";
pub const ANALYSIS_WIDTH: usize = 1024; // shots are scaled to this width to find the frame in

/// A new private folder for the pictures on their way from the camera.
fn make_tmp_dir() -> std::io::Result<PathBuf> {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let dir = std::env::temp_dir().join(format!("film-scanner-{}-{unique}", std::process::id()));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&dir)?;
    Ok(dir)
}

/// The files `<stem>.<anything>`, sorted.
pub(crate) fn files_of(stem: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(name)) = (stem.parent(), stem.file_name()) else {
        return Vec::new();
    };
    let prefix = format!("{}.", name.to_string_lossy());
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .strip_prefix(&prefix)
                .is_some_and(|ext| !ext.is_empty())
        })
        .map(|entry| entry.path())
        .collect();
    files.sort();
    files
}

pub struct Gphoto2Camera {
    run: Box<Runner>,
    tmp: PathBuf,
}

impl Gphoto2Camera {
    pub fn new() -> Result<Self> {
        let tmp = make_tmp_dir()?;
        // gphoto2 downloads each file into the folder it was started in, then moves it to
        // its name. Started in a folder it can't write to (an app opened from a menu, or an
        // AppImage, often is), it says "Saving file as...", saves nothing, and exits 0.
        let folder = tmp.clone();
        let run = move |argv: &[&str], timeout| process::run_in(Some(&folder), argv, timeout);
        Ok(Self::with(Box::new(run), tmp))
    }

    /// With another way of running gphoto2 (tests have no camera) and a folder to work in.
    pub fn with(run: Box<Runner>, tmp: PathBuf) -> Self {
        Gphoto2Camera { run, tmp }
    }

    fn run(&self, argv: &[&str]) -> Result<process::Output> {
        (self.run)(argv, None).map_err(|e| Error::Camera(format!("couldn't run gphoto2: {e}")))
    }

    fn gphoto2(&self, args: &[&str]) -> Result<String> {
        let argv = [&["gphoto2"], args].concat();
        let out = self.run(&argv)?;
        if !out.ok() {
            let said = if out.stderr.is_empty() {
                &out.stdout
            } else {
                &out.stderr
            };
            return Err(Error::Camera(format!(
                "{} failed: {}",
                argv.join(" "),
                said.trim()
            )));
        }
        Ok(out.stdout)
    }

    /// Shoot, download (RAW + JPEG on the X-T5) and delete the shot from the camera.
    ///
    /// In USB tether mode the X-T5 holds every shot in its own memory until the computer
    /// deletes it, and refuses to shoot (0xa002) once about 12 RAW+JPEG pairs pile up.
    /// Unplugging it empties that memory.
    fn shoot(&self, stem: &Path) -> Result<Vec<PathBuf>> {
        let filename = format!("{}.%C", stem.display());
        let argv = [
            "gphoto2",
            "--capture-image-and-download",
            "--filename",
            &filename,
            "--force-overwrite",
        ];
        let out = self.run(&argv)?;
        let files = files_of(stem);
        if !files.is_empty() {
            return Ok(files); // downloaded: a failed delete afterwards doesn't matter
        }
        let output = format!("{}\n{}", out.stderr, out.stdout);
        let output = output.trim();
        if output.contains("Could not capture") {
            // gphoto2 still exits 0 when the camera refuses
            return Err(Error::Camera(
                "The camera refused to take the picture. Unplug its USB cable for a few seconds \
                 (that empties its memory), then press Refresh."
                    .into(),
            ));
        }
        if !out.ok() {
            return Err(Error::Camera(format!(
                "{} failed: {output}",
                argv.join(" ")
            )));
        }
        let name = stem.file_name().unwrap_or_default().to_string_lossy();
        Err(Error::Camera(format!(
            "gphoto2 reported success but no file was saved for {name}"
        )))
    }
}

/// Centers from the camera's live view.
impl Camera for Gphoto2Camera {
    /// Largest live-view size (XGA 1024x768 on the X-T5): more pixels to find gaps with.
    /// Only set when different: the X-T5 refuses the set (0xa002) even to the current value.
    fn setup(&mut self) -> Result<()> {
        let out = self.gphoto2(&["--get-config", "liveviewsize"])?;
        let current = out
            .lines()
            .find_map(|line| line.strip_prefix("Current:"))
            .map(str::trim);
        if current != Some(LIVEVIEW_SIZE) {
            self.gphoto2(&[
                "--set-config-value",
                &format!("liveviewsize={LIVEVIEW_SIZE}"),
            ])?;
        }
        Ok(())
    }

    fn preview(&mut self) -> Result<Gray> {
        let path = self.tmp.join("preview.jpg");
        let written = self.tmp.join("thumb_preview.jpg"); // gphoto2 adds this prefix to previews
        for p in [&path, &written] {
            let _ = std::fs::remove_file(p); // never re-read an old preview
        }
        self.gphoto2(&[
            "--capture-preview",
            "--filename",
            &path.to_string_lossy(),
            "--force-overwrite",
        ])?;
        match [written, path].iter().find(|p| p.exists()) {
            Some(saved) => load_gray(saved),
            None => Err(Error::Camera(
                "gphoto2 reported success but saved no preview image".into(),
            )),
        }
    }

    fn capture(&mut self, stem: &Path) -> Result<Vec<PathBuf>> {
        self.shoot(stem)
    }
}

/// Centers from real photos instead of live view.
///
/// On the X-T5, live view over USB stops working after the first capture until the
/// camera is unplugged, but captures keep working. So `preview()` takes a real shot and
/// returns its JPEG (scaled to `ANALYSIS_WIDTH`), and `capture()` keeps that last shot,
/// with no second exposure. A shot that isn't kept is deleted when the next one is taken.
/// Needs RAW+JPEG or JPEG; use the electronic shutter to spare the mechanical one.
pub struct Gphoto2ShotCamera {
    gphoto2: Gphoto2Camera,
    shot: Vec<PathBuf>, // files of the last shot, not kept yet
    count: u32,
}

impl Gphoto2ShotCamera {
    pub fn new() -> Result<Self> {
        Ok(Self::over(Gphoto2Camera::new()?))
    }

    pub fn over(gphoto2: Gphoto2Camera) -> Self {
        Gphoto2ShotCamera {
            gphoto2,
            shot: Vec::new(),
            count: 0,
        }
    }

    fn discard(&mut self) {
        for file in self.shot.drain(..) {
            let _ = std::fs::remove_file(file);
        }
    }
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .is_some_and(|ext| extensions.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

/// Rename, or copy and delete when the two are on different disks (the temporary folder
/// usually is).
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)?;
    std::fs::remove_file(from)
}

// Live-view size is irrelevant here (shots are analysed), so `setup` does nothing.
impl Camera for Gphoto2ShotCamera {
    fn preview(&mut self) -> Result<Gray> {
        self.discard();
        self.count += 1;
        std::fs::create_dir_all(&self.gphoto2.tmp)?;
        self.shot = self
            .gphoto2
            .shoot(&self.gphoto2.tmp.join(format!("shot_{:04}", self.count)))?;
        let Some(jpeg) = self
            .shot
            .iter()
            .find(|f| has_extension(f, &["jpg", "jpeg"]))
        else {
            return Err(Error::Camera(
                "the camera saved no JPEG: set image quality to RAW+JPEG (or JPEG)".into(),
            ));
        };
        load_shot(jpeg, ANALYSIS_WIDTH)
    }

    fn capture(&mut self, stem: &Path) -> Result<Vec<PathBuf>> {
        if self.shot.is_empty() {
            self.preview()?;
        }
        let mut kept = Vec::new();
        for file in std::mem::take(&mut self.shot) {
            let mut dest = stem.as_os_str().to_owned();
            if let Some(extension) = file.extension() {
                dest.push(".");
                dest.push(extension);
            }
            let dest = PathBuf::from(dest);
            move_file(&file, &dest)?;
            kept.push(dest);
        }
        kept.sort();
        Ok(kept)
    }
}

impl Drop for Gphoto2ShotCamera {
    fn drop(&mut self) {
        self.discard();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::process::Output;
    use crate::testing::tmp_dir;

    /// Stands in for gphoto2: records argv, writes what gphoto2 would write.
    #[derive(Clone)]
    struct Fake {
        code: i32,
        stderr: &'static str,
        stdout: String,
        outputs: &'static [&'static str],
        size: (u16, u16),
        write_on_error: bool,
        calls: Arc<Mutex<Vec<Vec<String>>>>,
    }

    impl Default for Fake {
        fn default() -> Self {
            Fake {
                code: 0,
                stderr: "",
                stdout: String::new(),
                outputs: &[".jpg"],
                size: (1024, 768),
                write_on_error: false,
                calls: Default::default(),
            }
        }
    }

    impl Fake {
        fn runner(&self) -> Box<Runner> {
            let fake = self.clone();
            Box::new(move |argv, _| {
                fake.calls
                    .lock()
                    .unwrap()
                    .push(argv.iter().map(|a| a.to_string()).collect());
                let filename = argv
                    .iter()
                    .position(|&a| a == "--filename")
                    .map(|i| Path::new(argv[i + 1]));
                if let (true, Some(name)) = (fake.code == 0 || fake.write_on_error, filename) {
                    let mut name = name.to_path_buf();
                    if argv.contains(&"--capture-preview") {
                        // real gphoto2 adds a thumb_ prefix to previews
                        name.set_file_name(format!(
                            "thumb_{}",
                            name.file_name().unwrap().to_string_lossy()
                        ));
                    }
                    let (w, h) = fake.size;
                    for ext in fake.outputs {
                        let path = name.to_string_lossy().replace(".%C", ext);
                        let flat = vec![200u8; w as usize * h as usize];
                        let encoder = jpeg_encoder::Encoder::new_file(path, 90).unwrap();
                        encoder
                            .encode(&flat, w, h, jpeg_encoder::ColorType::Luma)
                            .unwrap();
                    }
                }
                Ok(Output {
                    code: Some(fake.code),
                    stdout: fake.stdout.clone(),
                    stderr: fake.stderr.into(),
                })
            })
        }

        fn camera(&self, tmp: &Path) -> Gphoto2Camera {
            Gphoto2Camera::with(self.runner(), tmp.to_path_buf())
        }

        fn last_call(&self) -> Vec<String> {
            self.calls.lock().unwrap().last().unwrap().clone()
        }
    }

    fn names(files: &[PathBuf]) -> Vec<String> {
        files
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    fn files_in(dir: &Path) -> usize {
        std::fs::read_dir(dir).unwrap().count()
    }

    #[test]
    fn preview_command_and_image() {
        let (fake, tmp) = (Fake::default(), tmp_dir());
        let img = fake.camera(&tmp).preview().unwrap();
        let argv = fake.last_call();
        assert_eq!(argv[..2], ["gphoto2", "--capture-preview"]);
        assert!(argv.contains(&"--force-overwrite".to_string()));
        assert_eq!((img.w, img.h), (1024, 768));
        let mean = img.px.iter().sum::<f32>() / img.px.len() as f32;
        assert!((mean - 200.0 / 255.0).abs() < 0.01);
    }

    #[test]
    fn capture_returns_written_files() {
        let (fake, tmp) = (
            Fake {
                outputs: &[".RAF", ".JPG"],
                ..Default::default()
            },
            tmp_dir(),
        );
        let files = fake.camera(&tmp).capture(&tmp.join("roll_01")).unwrap();
        let argv = fake.last_call();
        assert_eq!(argv[..2], ["gphoto2", "--capture-image-and-download"]);
        let filename = &argv[argv.iter().position(|a| a == "--filename").unwrap() + 1];
        assert_eq!(*filename, tmp.join("roll_01.%C").to_string_lossy());
        assert_eq!(names(&files), ["roll_01.JPG", "roll_01.RAF"]);
    }

    #[test]
    fn capture_finds_files_whose_name_has_brackets() {
        let (fake, tmp) = (Fake::default(), tmp_dir());
        let files = fake
            .camera(&tmp)
            .capture(&tmp.join("Paris [2024]_01"))
            .unwrap();
        assert_eq!(names(&files), ["Paris [2024]_01.jpg"]);
    }

    #[test]
    fn gphoto2_failure_is_reported_with_what_it_said() {
        let fake = Fake {
            code: 1,
            stderr: "*** Error: No camera found. ***\n",
            ..Default::default()
        };
        let err = fake.camera(&tmp_dir()).preview().unwrap_err().to_string();
        assert!(
            err.starts_with("gphoto2 --capture-preview --filename"),
            "{err}"
        );
        assert!(
            err.ends_with("failed: *** Error: No camera found. ***"),
            "{err}"
        );
    }

    #[test]
    fn gphoto2_missing_is_reported() {
        let missing: Box<Runner> = Box::new(|_, _| Err(std::io::ErrorKind::NotFound.into()));
        let err = Gphoto2Camera::with(missing, tmp_dir())
            .preview()
            .unwrap_err();
        assert!(err.to_string().starts_with("couldn't run gphoto2: "));
    }

    #[test]
    fn preview_never_reads_a_stale_image() {
        let mut cam = Fake::default().camera(&tmp_dir());
        cam.preview().unwrap();
        cam.run = Fake {
            outputs: &[],
            ..Default::default()
        }
        .runner(); // gphoto2 succeeds but writes nothing
        assert!(
            cam.preview()
                .unwrap_err()
                .to_string()
                .contains("no preview")
        );
    }

    #[test]
    fn capture_deletes_the_shot_from_the_camera() {
        // In USB tether mode the X-T5 holds every shot in its own memory until it is deleted,
        // and refuses to shoot (0xa002) once about 12 RAW+JPEG pairs have piled up there.
        let (fake, tmp) = (
            Fake {
                outputs: &[".raf", ".jpg"],
                ..Default::default()
            },
            tmp_dir(),
        );
        fake.camera(&tmp).capture(&tmp.join("roll_01")).unwrap();
        assert!(!fake.last_call().contains(&"--keep".to_string()));
    }

    #[test]
    fn capture_keeps_the_download_when_deleting_from_the_camera_fails() {
        let fake = Fake {
            code: 1,
            outputs: &[".raf", ".jpg"],
            write_on_error: true,
            stderr: "*** Error (-1: 'Unspecified error') ***",
            ..Default::default()
        };
        let tmp = tmp_dir();
        let files = fake.camera(&tmp).capture(&tmp.join("roll_01")).unwrap();
        assert_eq!(names(&files), ["roll_01.jpg", "roll_01.raf"]);
    }

    #[test]
    fn capture_refused_by_the_camera_says_so() {
        // gphoto2 exits 0 when the camera refuses to shoot: only its output tells
        let refused =
            "*** Error ***\n(null)\nERROR: Could not capture image.\nERROR: Could not capture.\n";
        let (fake, tmp) = (
            Fake {
                outputs: &[],
                stderr: refused,
                ..Default::default()
            },
            tmp_dir(),
        );
        let err = fake.camera(&tmp).capture(&tmp.join("roll_01")).unwrap_err();
        assert!(err.to_string().contains("refused to take the picture"));
    }

    #[test]
    fn capture_without_files_is_an_error() {
        let (fake, tmp) = (
            Fake {
                outputs: &[],
                ..Default::default()
            },
            tmp_dir(),
        );
        let err = fake.camera(&tmp).capture(&tmp.join("roll_01")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "gphoto2 reported success but no file was saved for roll_01"
        );
    }

    fn get_config(current: &str) -> String {
        format!(
            "Label: Live View Size\nReadonly: 0\nType: RADIO\nCurrent: {current}\n\
             Choice: 0 XGA\nChoice: 1 VGA\nChoice: 2 QVGA\nEND\n"
        )
    }

    #[test]
    fn setup_leaves_live_view_size_alone_when_already_set() {
        // The X-T5 refuses to set liveviewsize (0xa002) even to its current value.
        let fake = Fake {
            stdout: get_config("XGA"),
            ..Default::default()
        };
        fake.camera(&tmp_dir()).setup().unwrap();
        assert_eq!(
            *fake.calls.lock().unwrap(),
            [["gphoto2", "--get-config", "liveviewsize"]]
        );
    }

    #[test]
    fn setup_changes_live_view_size_when_different() {
        let fake = Fake {
            stdout: get_config("VGA"),
            ..Default::default()
        };
        fake.camera(&tmp_dir()).setup().unwrap();
        assert_eq!(
            fake.last_call(),
            ["gphoto2", "--set-config-value", "liveviewsize=XGA"]
        );
    }

    // --- shot camera: centers from real photos (X-T5 live view dies after a capture) ---

    fn shot_camera(tmp: &Path) -> (Gphoto2ShotCamera, Fake) {
        let fake = Fake {
            outputs: &[".raf", ".jpg"],
            size: (2048, 1365),
            ..Default::default()
        };
        (
            Gphoto2ShotCamera::over(fake.camera(&tmp.join("shots"))),
            fake,
        )
    }

    #[test]
    fn shot_preview_returns_downscaled_jpeg() {
        let (mut cam, fake) = shot_camera(&tmp_dir());
        let img = cam.preview().unwrap();
        assert_eq!(
            fake.last_call()[..2],
            ["gphoto2", "--capture-image-and-download"]
        );
        assert_eq!((img.w, img.h), (1024, 682)); // what Pillow makes of 2048x1365
    }

    #[test]
    fn capture_keeps_the_last_shot() {
        let tmp = tmp_dir();
        let (mut cam, fake) = shot_camera(&tmp);
        cam.preview().unwrap();
        let files = cam.capture(&tmp.join("roll_01")).unwrap();
        assert_eq!(fake.calls.lock().unwrap().len(), 1); // no second exposure
        assert_eq!(names(&files), ["roll_01.jpg", "roll_01.raf"]);
        assert!(files.iter().all(|f| f.exists()));
        assert_eq!(files_in(&tmp.join("shots")), 0);
    }

    #[test]
    fn new_shot_discards_the_unkept_one() {
        let tmp = tmp_dir();
        let (mut cam, _) = shot_camera(&tmp);
        cam.preview().unwrap();
        cam.preview().unwrap();
        assert_eq!(files_in(&tmp.join("shots")), 2); // one shot: .raf + .jpg
    }

    #[test]
    fn capture_without_shot_takes_one() {
        let tmp = tmp_dir();
        let (mut cam, fake) = shot_camera(&tmp);
        let files = cam.capture(&tmp.join("roll_01")).unwrap();
        assert_eq!(fake.calls.lock().unwrap().len(), 1);
        assert_eq!(names(&files), ["roll_01.jpg", "roll_01.raf"]);
    }

    #[test]
    fn shot_without_jpeg_is_an_error() {
        let fake = Fake {
            outputs: &[".raf"],
            ..Default::default()
        };
        let mut cam = Gphoto2ShotCamera::over(fake.camera(&tmp_dir().join("shots")));
        assert!(cam.preview().unwrap_err().to_string().contains("JPEG"));
    }

    #[test]
    fn letting_go_of_the_camera_removes_the_unkept_shot() {
        let tmp = tmp_dir();
        let (mut cam, _) = shot_camera(&tmp);
        cam.preview().unwrap();
        drop(cam);
        assert_eq!(files_in(&tmp.join("shots")), 0);
    }
}

//! Fujifilm X-T5 (or any gphoto2 camera) driven through the gphoto2 command line.
//!
//! Camera setup: USB tether shooting mode, manual focus, manual exposure.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::detect::profile_change;
use crate::files::write_whole;
use crate::image::{jpeg_luma, load_shot};
use crate::process::{self, Runner, Starter, Talk};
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
    /// What the camera sees, all the time, when it can show that.
    fn live(&self) -> Option<Live> {
        None
    }
    /// Switches the live view on or off, for a camera that has one. What `live` gave stays
    /// good. Switching off waits for gphoto2 to let go of the camera.
    fn watch(&mut self, _on: bool) {}
    /// Something the user should be told about how the camera is being used. Given once.
    fn notice(&mut self) -> Option<String> {
        None
    }
}

/// One picture of the live view.
#[derive(Clone)]
pub struct Frame {
    pub seq: u64,           // 1 for the first frame, one more for each
    pub jpeg: Arc<Vec<u8>>, // as the camera sent it
    pub gray: Arc<Gray>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LiveState {
    Running,
    /// Stopped for a moment: the camera is taking a picture (or starting).
    Paused,
    /// Switched off, or switched on again and its first frame not here yet.
    Off,
    /// Stopped for good, and why.
    Down(String),
}

struct Feed {
    state: LiveState,
    frame: Option<Frame>,
    seq: u64,
}

/// The live view as the rest of the app reads it: the newest frame, and whether more are
/// coming. Any number of readers; one that is slow misses frames, and holds no one up.
#[derive(Clone)]
pub struct Live(Arc<(Mutex<Feed>, Condvar)>);

impl Default for Live {
    fn default() -> Self {
        let feed = Feed {
            state: LiveState::Paused,
            frame: None,
            seq: 0,
        };
        Live(Arc::new((Mutex::new(feed), Condvar::new())))
    }
}

impl Live {
    fn feed(&self) -> std::sync::MutexGuard<'_, Feed> {
        self.0.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A new frame: the live view is running. Its number.
    pub fn publish(&self, jpeg: Vec<u8>, gray: Gray) -> u64 {
        let mut feed = self.feed();
        feed.seq += 1;
        feed.state = LiveState::Running;
        feed.frame = Some(Frame {
            seq: feed.seq,
            jpeg: Arc::new(jpeg),
            gray: Arc::new(gray),
        });
        self.0.1.notify_all();
        feed.seq
    }

    pub fn set_state(&self, state: LiveState) {
        let mut feed = self.feed();
        if state == LiveState::Off {
            feed.frame = None; // nobody looks at it: its memory is given back
        }
        feed.state = state;
        self.0.1.notify_all();
    }

    pub fn state(&self) -> LiveState {
        self.feed().state.clone()
    }

    pub fn latest(&self) -> Option<Frame> {
        self.feed().frame.clone()
    }

    /// The newest frame after number `seq`, waiting up to `timeout` for one while the live
    /// view is running.
    pub fn next_after(&self, seq: u64, timeout: Duration) -> Option<Frame> {
        let deadline = Instant::now() + timeout;
        let mut feed = self.feed();
        loop {
            if let Some(frame) = feed.frame.as_ref().filter(|f| f.seq > seq) {
                return Some(frame.clone());
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            if matches!(feed.state, LiveState::Down(_)) {
                return None;
            }
            feed = self
                .0
                .1
                .wait_timeout(feed, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

const QUICK: Duration = Duration::from_secs(15); // longest wait for a command that takes none
const SHOT: Duration = Duration::from_secs(120); // ...and for a shot and its download, a few seconds
pub const ANALYSIS_WIDTH: usize = 1024; // shots are scaled to this width to find the frame in

/// A new private folder for the pictures on their way from the camera.
fn make_tmp_dir() -> std::io::Result<PathBuf> {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let dir = std::env::temp_dir().join(format!("rollscan-{}-{unique}", std::process::id()));
    let builder = &mut std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(builder, 0o700);
    builder.create(&dir)?;
    Ok(dir)
}

/// The files `<stem>.<anything>`, sorted.
fn files_of(stem: &Path) -> Vec<PathBuf> {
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
    made_tmp: bool, // the folder is this camera's own, and goes with it
}

impl Gphoto2Camera {
    pub fn new() -> Result<Self> {
        let tmp = make_tmp_dir()?;
        // gphoto2 downloads each file into the folder it was started in, then moves it to
        // its name. Started in a folder it can't write to (an app opened from a menu, or an
        // AppImage, often is), it says "Saving file as...", saves nothing, and exits 0.
        let folder = tmp.clone();
        let run = move |argv: &[&str], timeout| process::run_in(Some(&folder), argv, timeout);
        let mut camera = Self::with(Box::new(run), tmp);
        camera.made_tmp = true;
        Ok(camera)
    }

    /// With another way of running gphoto2 (tests have no camera) and a folder to work in.
    pub fn with(run: Box<Runner>, tmp: PathBuf) -> Self {
        Gphoto2Camera {
            run,
            tmp,
            made_tmp: false,
        }
    }

    /// Runs gphoto2, stopped if it hangs, so that nothing waits on it for ever.
    fn run(&self, argv: &[&str], limit: Duration) -> Result<process::Output> {
        (self.run)(argv, Some(limit)).map_err(|e| {
            Error::Camera(match e.kind() {
                std::io::ErrorKind::TimedOut => format!(
                    "the camera stopped answering ({e}): unplug its USB cable for a few \
                     seconds, then press Refresh"
                ),
                _ => format!("couldn't run gphoto2: {e}"),
            })
        })
    }

    /// A gphoto2 command that asks the camera something quick. What it printed, whether it
    /// worked or not.
    fn quick(&self, args: &[&str]) -> Result<String> {
        let argv = [&["gphoto2"], args].concat();
        Ok(self.run(&argv, QUICK)?.stdout)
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
        let out = self.run(&argv, SHOT)?;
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

impl Drop for Gphoto2Camera {
    fn drop(&mut self) {
        if self.made_tmp {
            let _ = std::fs::remove_dir_all(&self.tmp);
        }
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
    whole: usize,  // files a whole shot has: the most one has come with
    fetched: bool, // the last shot asked for came off the camera, all of it
    // the frames kept, and the extensions they were kept with: the first shot sets what a
    // whole one is, so one that came without its RAW is only noticed at the next
    kept: Vec<(PathBuf, Vec<String>)>,
    notice: Option<String>,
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
            whole: 0,
            fetched: false,
            kept: Vec::new(),
            notice: None,
        }
    }

    /// Takes a shot, in place of the last one. One that comes with fewer files than those
    /// before it was cut short on its way: it is taken again, once, the film being still
    /// there, and nothing is deleted from the camera for half a shot.
    fn take(&mut self) -> Result<()> {
        self.fetched = false;
        std::fs::create_dir_all(&self.gphoto2.tmp)?;
        for _ in 0..2 {
            self.discard();
            self.count += 1;
            let stem = self.gphoto2.tmp.join(format!("shot_{:04}", self.count));
            self.shot = self.gphoto2.shoot(&stem)?;
            if self.shot.len() >= self.whole {
                if self.shot.len() > self.whole {
                    self.note_short_frames();
                }
                self.whole = self.shot.len();
                self.fetched = true;
                return Ok(());
            }
        }
        let arrived = extensions(&self.shot);
        self.discard();
        Err(Error::Camera(format!(
            "Some files of the shot did not arrive: twice, only {} came from the camera, where \
             the shots before had {} files. If you changed the image quality, press Refresh.",
            arrived.join(" and "),
            self.whole
        )))
    }

    fn discard(&mut self) {
        for file in self.shot.drain(..) {
            let _ = std::fs::remove_file(file);
        }
    }

    /// The last shot came with more files than the frames kept before it: says which of
    /// those lack one, to be scanned again.
    fn note_short_frames(&mut self) {
        let has = extensions(&self.shot);
        let short: Vec<String> = self
            .kept
            .iter()
            .filter_map(|(stem, kept)| {
                let missing: Vec<&str> = has
                    .iter()
                    .filter(|ext| !kept.contains(ext))
                    .map(String::as_str)
                    .collect();
                let name = stem.file_name()?.to_string_lossy();
                (!missing.is_empty()).then(|| format!("{name} (no {})", missing.join(" and ")))
            })
            .collect();
        if !short.is_empty() {
            self.notice = Some(format!(
                "Shots now come with {}, but some frames were saved without all their files: \
                 {}. Scan those frames again to have the missing files.",
                has.join(" and "),
                short.join(", ")
            ));
        }
    }
}

/// The extensions of `files`, in capitals.
fn extensions(files: &[PathBuf]) -> Vec<String> {
    files
        .iter()
        .filter_map(|file| file.extension())
        .map(|ext| ext.to_string_lossy().to_uppercase())
        .collect()
}

pub(crate) fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .is_some_and(|ext| extensions.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

/// Rename, or copy and delete when the two are on different disks (the temporary folder
/// usually is).
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_whole(&mut std::fs::File::open(from)?, to)?;
    std::fs::remove_file(from)
}

/// Copies into a file beside `to` that takes its name once complete: cut short (a full
/// disk, a drive unplugged, a crash), nothing is left under `to`'s name.
fn copy_whole(from: &mut impl std::io::Read, to: &Path) -> std::io::Result<()> {
    write_whole(to, |out| std::io::copy(from, out).map(drop))
}

impl Camera for Gphoto2ShotCamera {
    fn preview(&mut self) -> Result<Gray> {
        self.take()?;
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
            self.take()?;
        }
        let mut kept = Vec::new();
        let mut failed = None;
        for file in &self.shot {
            let mut dest = stem.as_os_str().to_owned();
            if let Some(extension) = file.extension() {
                dest.push(".");
                dest.push(extension);
            }
            let dest = PathBuf::from(dest);
            if let Err(e) = move_file(file, &dest) {
                failed = Some(e);
                break;
            }
            kept.push(dest);
        }
        if let Some(e) = failed {
            // half a shot under the frame's name would pass for the whole of it: the frame
            // is to be shot again instead, the film being still there
            for moved in &kept {
                let _ = std::fs::remove_file(moved);
            }
            self.discard();
            return Err(e.into());
        }
        let extensions = extensions(&std::mem::take(&mut self.shot));
        self.kept.retain(|(kept, _)| kept != stem); // a frame taken again
        self.kept.push((stem.to_path_buf(), extensions));
        kept.sort();
        Ok(kept)
    }

    fn notice(&mut self) -> Option<String> {
        self.notice.take()
    }
}

impl Drop for Gphoto2ShotCamera {
    fn drop(&mut self) {
        self.discard();
    }
}

/// The folders of the camera's own temporary memory where shots wait to be fetched, from
/// what `gphoto2 --storage-info` says. Never a memory card ("Removable RAM"), and not the
/// store the live view comes through.
pub fn ram_stores(storage_info: &str) -> Vec<String> {
    let mut stores = Vec::new();
    for block in storage_info.split("[Storage").skip(1) {
        let field = |name: &str| {
            block
                .lines()
                .find_map(|line| line.trim().strip_prefix(name)?.strip_prefix('='))
                .map(str::trim)
        };
        // memory the computer can't write to, only fetch from and delete in: that is what
        // tells a camera's holding area from storage someone keeps pictures on
        let fixed_ram = field("type").is_some_and(|t| t.ends_with("Fixed RAM"))
            && field("access").is_some_and(|a| a.ends_with("Read-only with delete"));
        let live = field("description").is_some_and(|d| d.eq_ignore_ascii_case("Live"));
        if let (true, false, Some(folder)) = (fixed_ram, live, field("basedir")) {
            stores.push(folder.to_string());
        }
    }
    stores
}

/// How long the live view waits for things.
#[derive(Clone, Copy)]
struct Patience {
    answer: Duration,      // for the camera to answer one request for a frame
    no_frame: Duration,    // without a frame before the session is started again
    first_frame: Duration, // for the first frame when the camera is set up
    exit: Duration,        // for gphoto2 to end when asked to
}

impl Patience {
    const REAL: Patience = Patience {
        answer: Duration::from_secs(1),
        no_frame: Duration::from_secs(3),
        first_frame: Duration::from_secs(5),
        exit: Duration::from_secs(3),
    };
}

const LIVE_RESTARTS: u32 = 3; // sessions started in a row without a frame before giving up
const LIVE_NAMES: [&str; 2] = ["capture_preview.jpg", "thumb_capture_preview.jpg"];

/// The frame gphoto2 has just saved in `folder`, once all of it is there.
fn saved_frame(folder: &Path) -> Option<(Vec<u8>, Gray)> {
    LIVE_NAMES.iter().find_map(|name| {
        let jpeg = std::fs::read(folder.join(name)).ok()?;
        if !(jpeg.starts_with(&[0xFF, 0xD8]) && jpeg.ends_with(&[0xFF, 0xD9])) {
            return None; // still being written
        }
        let gray = jpeg_luma(&jpeg, None).ok()?.to_gray();
        Some((jpeg, gray))
    })
}

/// Asks the shell for one frame. `None` when the camera had none to give (it often
/// hasn't: about one request in three on the X-T5); an error when the shell has ended.
fn one_frame(
    shell: &mut dyn Talk,
    folder: &Path,
    patience: Patience,
) -> std::io::Result<Option<(Vec<u8>, Gray)>> {
    for name in LIVE_NAMES {
        let _ = std::fs::remove_file(folder.join(name)); // never read an old frame
    }
    shell.say("capture-preview")?;
    let deadline = Instant::now() + patience.answer;
    // gphoto2 says "Saving file as" first and writes the file after
    let mut saving = false;
    while Instant::now() < deadline {
        if saving && let Some(frame) = saved_frame(folder) {
            return Ok(Some(frame));
        }
        let wait = Duration::from_millis(if saving { 2 } else { 50 });
        match shell.hear(wait)? {
            Some(line) if line.contains("Saving file as") => saving = true,
            Some(line) if line.to_ascii_lowercase().contains("error") => {
                // the rest of what it says about this failure isn't about the next request
                while shell.hear(Duration::from_millis(5))?.is_some() {}
                return Ok(None);
            }
            _ => {}
        }
    }
    Ok(None)
}

/// Keeps a gphoto2 shell asking the camera for frames until `stop` is set, starting it
/// again when it ends or goes quiet.
///
/// Each gphoto2 session starts by giving the computer priority over the camera's own
/// controls, and on the X-T5 that locks its dials and menus until the session ends: the
/// live view's lasts until the next shot. So the shell gives them back to the camera first;
/// the live view and the shots work the same, and the live view shows what the dials change.
/// A camera without that setting answers with an error, which the first request clears.
fn read_frames(start: &Starter, folder: &Path, live: &Live, stop: &AtomicBool, patience: Patience) {
    let mut fruitless = 0;
    loop {
        let mut shell = match start(&["gphoto2", "--shell", "--force-overwrite"]) {
            Ok(shell) => shell,
            Err(e) => {
                live.set_state(LiveState::Down(format!("couldn't run gphoto2: {e}")));
                return;
            }
        };
        let _ = shell.say("set-config prioritymode=Camera");
        let mut last_frame = Instant::now();
        loop {
            if stop.load(Ordering::SeqCst) {
                let _ = shell.say("exit");
                shell.stop(patience.exit);
                return;
            }
            match one_frame(shell.as_mut(), folder, patience) {
                Ok(Some((jpeg, gray))) => {
                    live.publish(jpeg, gray);
                    fruitless = 0;
                    last_frame = Instant::now();
                }
                Ok(None) => {}
                Err(_) => break, // the shell has ended
            }
            if last_frame.elapsed() > patience.no_frame {
                break;
            }
        }
        shell.stop(Duration::ZERO);
        fruitless += 1;
        if fruitless > LIVE_RESTARTS {
            live.set_state(LiveState::Down("the camera sends no live view".into()));
            return;
        }
    }
}

struct Reader {
    stop: Arc<AtomicBool>,
    thread: thread::JoinHandle<()>,
}

// Two live frames differ by less than this: the film is at rest. Film that is still moving
// changes a column at a frame's edge by far more; a room that shakes the camera by a tenth
// of a pixel changes one at the window's edge by 0.02 to 0.05, and is not the film moving.
pub const REST_CHANGE: f32 = 0.1;
pub const REST_FRAMES: usize = 3; // frames in a row that must show it at rest
pub const AVERAGE_FRAMES: usize = 5; // frames at rest averaged into the picture that is analysed

/// How long a look at the film through the live view waits for things.
#[derive(Clone, Copy)]
pub struct Rest {
    /// Frames that come this soon after the look was asked for are let go by: the camera
    /// shows what it saw a moment ago, and the film has only just stopped.
    pub settle: Duration,
    /// For the film to be seen at rest.
    pub limit: Duration,
}

impl Rest {
    pub const REAL: Rest = Rest {
        settle: Duration::from_millis(250),
        limit: Duration::from_secs(10),
    };
}

/// The film as the live view shows it once it has stopped moving: the mean of
/// `AVERAGE_FRAMES` frames, after `REST_FRAMES` in which nothing moved. The mean has less
/// noise than any one frame, so the frame's place is read more finely.
pub fn frame_at_rest(live: &Live, rest: Rest) -> Result<Gray> {
    let asked = Instant::now();
    let mut seq = live.latest().map_or(0, |frame| frame.seq);
    let mut still: Vec<Arc<Gray>> = Vec::new(); // the frames in a row since anything moved
    loop {
        if asked.elapsed() > rest.limit {
            return Err(Error::Camera(
                "the picture in the live view never came to rest".into(),
            ));
        }
        let Some(frame) = live.next_after(seq, Duration::from_millis(200)) else {
            if let LiveState::Down(why) = live.state() {
                return Err(Error::Camera(format!("the live view stopped ({why})")));
            }
            continue;
        };
        seq = frame.seq;
        if asked.elapsed() < rest.settle {
            continue;
        }
        if still
            .last()
            .is_some_and(|last| profile_change(last, &frame.gray) >= REST_CHANGE)
        {
            still.clear();
        }
        still.push(frame.gray);
        if still.len() == REST_FRAMES + AVERAGE_FRAMES {
            let kept = &still[REST_FRAMES..];
            let mut mean = (*kept[0]).clone();
            for frame in &kept[1..] {
                for (sum, v) in mean.px.iter_mut().zip(&frame.px) {
                    *sum += v;
                }
            }
            mean.px.iter_mut().for_each(|v| *v /= kept.len() as f32);
            return Ok(mean);
        }
    }
}

/// Shows what the camera sees, all the time, and looks at the film through that: only the
/// pictures that are kept are real shots.
///
/// The live view comes through one `gphoto2 --shell` that stays running and is asked for
/// frame after frame (about 20 a second on the X-T5). A picture can't be taken in that
/// session, so it is closed for each shot and started again after.
///
/// What made the X-T5's live view "stop after the first capture": the shot stays in the
/// camera's temporary memory, gphoto2's own delete of the RAW fails, and the camera
/// refuses the live view while anything is left there. So that memory is emptied after
/// every shot.
pub struct LiveCamera {
    shot: Gphoto2ShotCamera,
    start: Arc<Starter>,
    live: Live,
    on: bool, // the live view is wanted: it comes back after a shot
    reader: Option<Reader>,
    stores: Vec<String>,
    patience: Patience,
    rest: Rest,
}

impl LiveCamera {
    pub fn new() -> Result<Self> {
        let shot = Gphoto2ShotCamera::new()?;
        let folder = shot.gphoto2.tmp.clone();
        let start = move |argv: &[&str]| process::talk_in(Some(&folder), argv);
        Ok(Self::with(shot, Box::new(start)))
    }

    /// With another way of starting gphoto2's shell (tests have no camera).
    pub fn with(shot: Gphoto2ShotCamera, start: Box<Starter>) -> Self {
        LiveCamera {
            shot,
            start: Arc::from(start),
            live: Live::default(),
            on: false,
            reader: None,
            stores: Vec::new(),
            patience: Patience::REAL,
            rest: Rest::REAL,
        }
    }

    /// Stops the live view, which is `state` (paused, off) from then on.
    fn stop(&mut self, state: LiveState) {
        self.live.set_state(state.clone());
        if let Some(reader) = self.reader.take() {
            reader.stop.store(true, Ordering::SeqCst);
            let _ = reader.thread.join();
            // a frame that was on its way when it was told to stop said "running" again
            self.live.set_state(state);
        }
    }

    /// Starts the live view once stopped. It says it is running at its first frame.
    fn resume(&mut self) {
        let stop = Arc::new(AtomicBool::new(false));
        let (start, live, patience) = (self.start.clone(), self.live.clone(), self.patience);
        let (folder, stopped) = (self.shot.gphoto2.tmp.clone(), stop.clone());
        let thread = thread::spawn(move || {
            let reading = std::panic::AssertUnwindSafe(|| {
                read_frames(&*start, &folder, &live, &stopped, patience)
            });
            if std::panic::catch_unwind(reading).is_err() {
                live.set_state(LiveState::Down("the live view crashed".into()));
            }
        });
        self.reader = Some(Reader { stop, thread });
    }

    /// Empties the camera's temporary memory. What is in there has been fetched already.
    fn clean(&self) {
        for store in &self.stores {
            let _ = self
                .shot
                .gphoto2
                .quick(&["--delete-all-files", "--folder", store]);
        }
    }

    /// Takes a picture, with the live view out of the way, and back after if it was on.
    fn shooting<T>(
        &mut self,
        shoot: impl FnOnce(&mut Gphoto2ShotCamera) -> Result<T>,
    ) -> Result<T> {
        if self.on {
            self.stop(LiveState::Paused);
        }
        self.shot.fetched = false;
        let shot = shoot(&mut self.shot);
        if self.shot.fetched {
            // Only what has arrived is deleted from the camera. A shot that arrived and
            // then went wrong here (a disk that is full) is deleted too: left there, it
            // would block the live view.
            self.clean();
        }
        if self.on {
            self.resume();
        }
        shot
    }
}

impl Camera for LiveCamera {
    /// Fails when the camera gives no live view, for a camera that can do without to be
    /// used instead.
    fn setup(&mut self) -> Result<()> {
        let stores = self.shot.gphoto2.quick(&["--storage-info"])?;
        self.stores = ram_stores(&stores);
        self.clean(); // shots left by a run that was cut short would block the live view
        self.resume();
        if self.live.next_after(0, self.patience.first_frame).is_some() {
            self.on = true;
            return Ok(());
        }
        let why = match self.live.state() {
            LiveState::Down(why) => why,
            _ => "the camera sends no live view".into(),
        };
        self.stop(LiveState::Paused);
        Err(Error::Camera(why))
    }

    /// No shot: the film as the live view shows it, once it has stopped moving.
    fn preview(&mut self) -> Result<Gray> {
        frame_at_rest(&self.live, self.rest)
    }

    fn capture(&mut self, stem: &Path) -> Result<Vec<PathBuf>> {
        self.shooting(|shot| shot.capture(stem))
    }

    fn live(&self) -> Option<Live> {
        Some(self.live.clone())
    }

    fn notice(&mut self) -> Option<String> {
        self.shot.notice()
    }

    fn watch(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        if on {
            self.resume();
        } else {
            self.stop(LiveState::Off);
        }
    }
}

impl Drop for LiveCamera {
    fn drop(&mut self) {
        self.stop(LiveState::Paused);
    }
}

/// The camera the app uses: with its live view when that works, and without when not.
pub struct TetheredCamera {
    camera: Box<dyn Camera>,
    #[allow(clippy::type_complexity)]
    plain: Option<Box<dyn FnOnce() -> Result<Box<dyn Camera>> + Send>>,
    notice: Option<String>,
}

impl TetheredCamera {
    pub fn new() -> Result<Self> {
        Ok(Self::with(
            Box::new(LiveCamera::new()?),
            Box::new(|| Ok(Box::new(Gphoto2ShotCamera::new()?))),
        ))
    }

    /// `live` is tried first; `plain` makes the camera used when its setup fails.
    #[allow(clippy::type_complexity)]
    pub fn with(
        live: Box<dyn Camera>,
        plain: Box<dyn FnOnce() -> Result<Box<dyn Camera>> + Send>,
    ) -> Self {
        TetheredCamera {
            camera: live,
            plain: Some(plain),
            notice: None,
        }
    }
}

impl Camera for TetheredCamera {
    fn setup(&mut self) -> Result<()> {
        let Err(why) = self.camera.setup() else {
            return Ok(());
        };
        let Some(plain) = self.plain.take() else {
            return Err(why);
        };
        self.camera = plain()?;
        self.camera.setup()?;
        self.notice = Some(format!(
            "Live view not available ({why}): framing is checked with real shots."
        ));
        Ok(())
    }

    fn preview(&mut self) -> Result<Gray> {
        self.camera.preview()
    }

    fn capture(&mut self, stem: &Path) -> Result<Vec<PathBuf>> {
        self.camera.capture(stem)
    }

    fn live(&self) -> Option<Live> {
        self.camera.live()
    }

    fn watch(&mut self, on: bool) {
        self.camera.watch(on);
    }

    fn notice(&mut self) -> Option<String> {
        self.notice.take().or_else(|| self.camera.notice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::Output;
    use crate::testing::tmp_dir;

    #[test]
    fn pictures_from_the_camera_wait_in_a_folder_of_their_own() {
        let dir = make_tmp_dir().unwrap();
        assert!(dir.is_dir() && dir.starts_with(std::env::temp_dir()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "readable by this user only");
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn the_folder_a_camera_made_goes_with_it() {
        let camera = Gphoto2ShotCamera::new().unwrap();
        let folder = camera.gphoto2.tmp.clone();
        std::fs::write(folder.join("capture_preview.jpg"), b"x").unwrap();
        drop(camera);
        assert!(!folder.exists());
        // a folder it was given is not its own
        let given = tmp_dir();
        drop(Fake::default().camera(&given));
        assert!(given.exists());
    }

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
    fn capture_returns_written_files() {
        let (fake, tmp) = (
            Fake {
                outputs: &[".RAF", ".JPG"],
                ..Default::default()
            },
            tmp_dir(),
        );
        let files = fake.camera(&tmp).shoot(&tmp.join("roll_01")).unwrap();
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
            .shoot(&tmp.join("Paris [2024]_01"))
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
        let tmp = tmp_dir();
        let err = fake.camera(&tmp).shoot(&tmp.join("roll_01")).unwrap_err();
        let err = err.to_string();
        assert!(
            err.starts_with("gphoto2 --capture-image-and-download --filename"),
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
            .shoot(Path::new("roll_01"))
            .unwrap_err();
        assert!(err.to_string().starts_with("couldn't run gphoto2: "));
    }

    #[test]
    fn a_shot_that_never_ends_is_given_up_on() {
        let stalled: Box<Runner> = Box::new(|argv, limit| {
            let limit = limit.expect("a shot has a time limit").as_secs();
            let message = format!("{} took more than {limit} s", argv[0]);
            Err(std::io::Error::new(std::io::ErrorKind::TimedOut, message))
        });
        let err = Gphoto2Camera::with(stalled, tmp_dir())
            .shoot(Path::new("roll_01"))
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "the camera stopped answering (gphoto2 took more than 120 s): unplug its USB cable \
             for a few seconds, then press Refresh"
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
        fake.camera(&tmp).shoot(&tmp.join("roll_01")).unwrap();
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
        let files = fake.camera(&tmp).shoot(&tmp.join("roll_01")).unwrap();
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
        let err = fake.camera(&tmp).shoot(&tmp.join("roll_01")).unwrap_err();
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
        let err = fake.camera(&tmp).shoot(&tmp.join("roll_01")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "gphoto2 reported success but no file was saved for roll_01"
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
    fn a_shot_half_arrived_is_taken_again() {
        let tmp = tmp_dir();
        let (mut cam, fake) = shot_camera(&tmp);
        cam.capture(&tmp.join("roll_01")).unwrap();
        // the next one comes without its RAW, the one after whole again
        let half = Fake {
            outputs: &[".jpg"],
            ..fake.clone()
        };
        let (half, whole) = (half.runner(), fake.runner());
        let cut_short = AtomicBool::new(true);
        cam.gphoto2.run = Box::new(move |argv, limit| {
            let run = if cut_short.swap(false, Ordering::SeqCst) {
                &half
            } else {
                &whole
            };
            run(argv, limit)
        });
        let files = cam.capture(&tmp.join("roll_02")).unwrap();
        assert_eq!(names(&files), ["roll_02.jpg", "roll_02.raf"]);
        assert_eq!(fake.calls.lock().unwrap().len(), 3);
        assert_eq!(files_in(&tmp.join("shots")), 0); // the half is thrown away
    }

    #[test]
    fn a_copy_cut_short_leaves_nothing_under_the_frame_s_name() {
        // the temporary folder and the scans' are often on different disks: the shot is
        // copied, and the disk may fill or be unplugged on the way
        struct CutShort(usize);
        impl std::io::Read for CutShort {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.0 == 0 {
                    return Err(std::io::Error::other("the drive was unplugged"));
                }
                let n = buf.len().min(self.0);
                buf[..n].fill(7);
                self.0 -= n;
                Ok(n)
            }
        }
        let dir = tmp_dir();
        let raw = dir.join("roll_17.RAF");
        assert!(copy_whole(&mut CutShort(512_000), &raw).is_err());
        assert_eq!(files_in(&dir), 0, "nothing cut short, under any name");
        copy_whole(&mut &b"whole"[..], &raw).unwrap();
        assert_eq!(std::fs::read(&raw).unwrap(), b"whole");
    }

    #[test]
    fn a_shot_that_cannot_all_be_saved_leaves_none_of_it() {
        let tmp = tmp_dir();
        let (mut cam, _) = shot_camera(&tmp);
        cam.preview().unwrap();
        std::fs::create_dir(tmp.join("roll_01.raf")).unwrap(); // the RAW can't take its name
        assert!(cam.capture(&tmp.join("roll_01")).is_err());
        assert!(!tmp.join("roll_01.jpg").exists(), "no JPEG without its RAW");
        assert_eq!(files_in(&tmp), 2); // the camera's folder and the one in the way
        assert_eq!(files_in(&tmp.join("shots")), 0);
    }

    #[test]
    fn a_first_frame_saved_without_its_raw_is_named_at_the_first_whole_shot() {
        let tmp = tmp_dir();
        let (mut cam, fake) = shot_camera(&tmp);
        let half = Fake {
            outputs: &[".jpg"],
            ..fake.clone()
        };
        cam.gphoto2.run = half.runner();
        cam.capture(&tmp.join("roll_01")).unwrap(); // nothing yet to tell it is half a shot
        assert!(cam.notice().is_none());
        cam.gphoto2.run = fake.runner();
        cam.capture(&tmp.join("roll_02")).unwrap();
        assert_eq!(
            cam.notice().unwrap(),
            "Shots now come with JPG and RAF, but some frames were saved without all their \
             files: roll_01 (no RAF). Scan those frames again to have the missing files."
        );
        assert!(cam.notice().is_none()); // said once
    }

    #[test]
    fn letting_go_of_the_camera_removes_the_unkept_shot() {
        let tmp = tmp_dir();
        let (mut cam, _) = shot_camera(&tmp);
        cam.preview().unwrap();
        drop(cam);
        assert_eq!(files_in(&tmp.join("shots")), 0);
    }

    // --- the live feed ---

    fn flat() -> Gray {
        Gray {
            w: 2,
            h: 1,
            px: vec![0.5; 2],
        }
    }

    const SOON: Duration = Duration::from_millis(30);

    #[test]
    fn the_feed_gives_the_newest_frame_and_nothing_twice() {
        let live = Live::default();
        assert_eq!(live.state(), LiveState::Paused);
        assert!(live.next_after(0, SOON).is_none());
        for _ in 0..3 {
            live.publish(vec![1], flat());
        }
        assert_eq!(live.state(), LiveState::Running);
        assert_eq!(live.next_after(0, SOON).unwrap().seq, 3);
        assert_eq!(live.latest().unwrap().seq, 3);
        assert!(live.next_after(3, SOON).is_none());
    }

    #[test]
    fn a_reader_waiting_for_a_frame_is_woken_by_it() {
        let live = Live::default();
        let reader = {
            let live = live.clone();
            thread::spawn(move || live.next_after(0, Duration::from_secs(10)))
        };
        thread::sleep(SOON);
        live.publish(vec![7], flat());
        assert_eq!(*reader.join().unwrap().unwrap().jpeg, [7]);
    }

    #[test]
    fn nobody_waits_for_a_live_view_that_is_down() {
        let live = Live::default();
        live.set_state(LiveState::Down("unplugged".into()));
        let asked = Instant::now();
        assert!(live.next_after(0, Duration::from_secs(10)).is_none());
        assert!(asked.elapsed() < Duration::from_secs(1));
    }

    // --- the live camera ---

    const XT5_STORES: &str = "[Storage 0]\nlabel=15935363838312312120BC310115C10\n\
        description=Still\nbasedir=/store_10000001\naccess=2 Read-only with delete\n\
        type=3 Fixed RAM\nfstype=3 Generic Hierarchical\n\
        [Storage 1]\nlabel=25935363838312312120BC310115C10\ndescription=Live\n\
        basedir=/store_10000002\naccess=2 Read-only with delete\ntype=3 Fixed RAM\n";

    #[test]
    fn only_the_camera_s_own_memory_is_ever_emptied() {
        assert_eq!(ram_stores(XT5_STORES), ["/store_10000001"]);
        let card = "[Storage 0]\ndescription=SD\nbasedir=/store_00010001\n\
                    access=0 Read-Write\ntype=4 Removable RAM\n";
        assert!(ram_stores(card).is_empty());
        // storage built into a camera, that pictures are kept on
        let built_in = "[Storage 0]\ndescription=Internal\nbasedir=/store_00010001\n\
                        access=0 Read-Write\ntype=3 Fixed RAM\n";
        assert!(ram_stores(built_in).is_empty());
        assert!(ram_stores("").is_empty());
    }

    /// What a fake gphoto2 shell answers to a request for a frame.
    #[derive(Clone, Copy, PartialEq)]
    enum Answer {
        Frame,
        Failed,    // the camera had no frame: an error line
        Truncated, // "Saving file as", and half a file
        Silence,
    }

    /// Stands in for `gphoto2 --shell`: answers request `n` with `answers[n % len]`.
    struct FakeShell {
        folder: PathBuf,
        answers: Vec<Answer>,
        asked: usize,
        lines: std::collections::VecDeque<String>,
        calls: Arc<Mutex<Vec<Vec<String>>>>,
    }

    fn frame_jpeg() -> Vec<u8> {
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 90)
            .encode(&[200u8; 64 * 48], 64, 48, jpeg_encoder::ColorType::Luma)
            .unwrap();
        jpeg
    }

    impl Talk for FakeShell {
        fn say(&mut self, line: &str) -> std::io::Result<()> {
            if line != "capture-preview" {
                self.calls
                    .lock()
                    .unwrap()
                    .push(vec!["shell".into(), line.into()]);
                return Ok(());
            }
            let answer = self.answers[self.asked % self.answers.len()];
            self.asked += 1;
            let file = self.folder.join("capture_preview.jpg");
            let jpeg = frame_jpeg();
            match answer {
                Answer::Frame => std::fs::write(file, jpeg)?,
                Answer::Truncated => std::fs::write(file, &jpeg[..jpeg.len() / 2])?,
                Answer::Failed => self
                    .lines
                    .push_back("*** Error (-1: 'Unspecified error') ***".into()),
                Answer::Silence => {}
            }
            if matches!(answer, Answer::Frame | Answer::Truncated) {
                self.lines
                    .push_back("Saving file as capture_preview.jpg".into());
            }
            Ok(())
        }

        fn hear(&mut self, timeout: Duration) -> std::io::Result<Option<String>> {
            let line = self.lines.pop_front();
            if line.is_none() {
                thread::sleep(timeout.min(Duration::from_millis(1)));
            }
            Ok(line)
        }

        fn stop(&mut self, _grace: Duration) {
            self.calls
                .lock()
                .unwrap()
                .push(vec!["shell".into(), "stopped".into()]);
        }
    }

    const IMPATIENT: Patience = Patience {
        answer: Duration::from_millis(20),
        no_frame: Duration::from_millis(60),
        first_frame: Duration::from_millis(600),
        exit: Duration::from_millis(20),
    };

    /// A live camera over a fake gphoto2 (`fake`) and fake shells answering with `answers`.
    /// Everything either is asked lands in `fake.calls`, in order.
    fn live_camera(fake: &Fake, answers: &[Answer]) -> (LiveCamera, PathBuf) {
        let tmp = tmp_dir();
        let shots = tmp.join("shots");
        std::fs::create_dir_all(&shots).unwrap();
        let (folder, answers, calls) = (shots.clone(), answers.to_vec(), fake.calls.clone());
        let start = move |argv: &[&str]| -> std::io::Result<Box<dyn Talk>> {
            calls
                .lock()
                .unwrap()
                .push(argv.iter().map(|a| a.to_string()).collect());
            Ok(Box::new(FakeShell {
                folder: folder.clone(),
                answers: answers.clone(),
                asked: 0,
                lines: Default::default(),
                calls: calls.clone(),
            }))
        };
        let shot = Gphoto2ShotCamera::over(fake.camera(&shots));
        let mut camera = LiveCamera::with(shot, Box::new(start));
        camera.patience = IMPATIENT;
        (camera, tmp)
    }

    fn xt5() -> Fake {
        Fake {
            outputs: &[".raf", ".jpg"],
            stdout: XT5_STORES.into(),
            ..Default::default()
        }
    }

    /// Waits for the live view to give a frame newer than the ones it has given.
    fn fresh_frame(camera: &LiveCamera) {
        let seq = camera.live.latest().map_or(0, |frame| frame.seq);
        assert!(
            camera
                .live
                .next_after(seq, Duration::from_secs(5))
                .is_some()
        );
    }

    /// What was asked of gphoto2, each call cut down to the word that tells it apart.
    fn asked(fake: &Fake) -> Vec<String> {
        let telling = |call: &Vec<String>| {
            let word = if call[0] == "shell" {
                1
            } else {
                call.len().min(2) - 1
            };
            call[word].trim_start_matches("--").to_string()
        };
        fake.calls.lock().unwrap().iter().map(telling).collect()
    }

    /// A gphoto2 shell that answers a request for a frame with `lines`, and saves the
    /// frame in `folder` when `saves`.
    struct Script {
        folder: PathBuf,
        lines: Vec<&'static str>,
        saves: bool,
        heard: std::collections::VecDeque<String>,
    }

    impl Talk for Script {
        fn say(&mut self, _line: &str) -> std::io::Result<()> {
            self.heard = self.lines.iter().map(|l| l.to_string()).collect();
            if self.saves {
                std::fs::write(self.folder.join("capture_preview.jpg"), frame_jpeg())?;
            }
            Ok(())
        }
        fn hear(&mut self, _timeout: Duration) -> std::io::Result<Option<String>> {
            Ok(self.heard.pop_front())
        }
        fn stop(&mut self, _grace: Duration) {}
    }

    fn ask_one_frame(lines: Vec<&'static str>, saves: bool, answer: Duration) -> Option<Gray> {
        let folder = tmp_dir();
        let mut shell = Script {
            folder: folder.clone(),
            lines,
            saves,
            heard: Default::default(),
        };
        let patience = Patience {
            answer,
            ..IMPATIENT
        };
        one_frame(&mut shell, &folder, patience)
            .unwrap()
            .map(|(_, gray)| gray)
    }

    #[test]
    fn what_the_shell_says_besides_a_file_or_an_error_is_passed_over() {
        let frame = ask_one_frame(
            vec!["capture-preview", "Saving file as capture_preview.jpg"],
            true,
            Duration::from_secs(5),
        );
        assert_eq!(frame.map(|gray| (gray.w, gray.h)), Some((64, 48)));
    }

    #[test]
    fn an_error_ends_the_wait_for_a_frame_at_once() {
        // the X-T5 has no frame to give one time in three: each would otherwise cost the
        // whole wait for an answer
        let asked = Instant::now();
        let lines = vec!["*** Error (-1: 'Unspecified error') ***", "*** more ***"];
        assert!(ask_one_frame(lines, false, Duration::from_secs(10)).is_none());
        assert!(
            asked.elapsed() < Duration::from_secs(2),
            "{:?}",
            asked.elapsed()
        );
    }

    #[test]
    fn a_frame_without_its_last_bytes_is_still_being_written() {
        let folder = tmp_dir();
        let jpeg = frame_jpeg();
        std::fs::write(folder.join("capture_preview.jpg"), &jpeg[..jpeg.len() - 2]).unwrap();
        assert!(saved_frame(&folder).is_none());
        std::fs::write(folder.join("capture_preview.jpg"), &jpeg).unwrap();
        assert!(saved_frame(&folder).is_some());
    }

    #[test]
    fn frames_keep_coming_though_the_camera_often_has_none() {
        let fake = xt5();
        let (mut camera, _tmp) =
            live_camera(&fake, &[Answer::Frame, Answer::Failed, Answer::Frame]);
        camera.setup().unwrap();
        let live = camera.live().unwrap();
        let first = live.next_after(0, Duration::from_secs(5)).unwrap();
        let later = live
            .next_after(first.seq + 3, Duration::from_secs(5))
            .unwrap();
        assert_eq!((later.gray.w, later.gray.h), (64, 48));
        assert_eq!(*later.jpeg, frame_jpeg()); // the camera's own bytes, for the page
        assert_eq!(live.state(), LiveState::Running);
    }

    #[test]
    fn a_frame_that_is_not_all_there_is_never_shown() {
        let fake = xt5();
        let (mut camera, _tmp) = live_camera(&fake, &[Answer::Truncated, Answer::Frame]);
        camera.setup().unwrap();
        let live = camera.live().unwrap();
        let mut seq = 0;
        for _ in 0..3 {
            let frame = live.next_after(seq, Duration::from_secs(5)).unwrap();
            assert_eq!(*frame.jpeg, frame_jpeg());
            seq = frame.seq;
        }
    }

    #[test]
    fn a_shot_closes_the_live_view_empties_the_camera_and_reopens_it() {
        let fake = xt5();
        let (mut camera, tmp) = live_camera(&fake, &[Answer::Frame]);
        camera.setup().unwrap();
        // the live view's session hands the dials and menus back to the camera (#36)
        assert_eq!(
            asked(&fake),
            [
                "storage-info",
                "delete-all-files",
                "shell",
                "set-config prioritymode=Camera"
            ]
        );
        let delete = fake.calls.lock().unwrap()[1].clone();
        assert_eq!(
            delete[1..],
            ["--delete-all-files", "--folder", "/store_10000001"]
        );

        fake.calls.lock().unwrap().clear();
        let files = camera.capture(&tmp.join("roll_01")).unwrap();
        assert_eq!(names(&files), ["roll_01.jpg", "roll_01.raf"]);
        fresh_frame(&camera); // the live view is back
        assert_eq!(
            asked(&fake),
            [
                "exit",
                "stopped",
                "capture-image-and-download",
                "delete-all-files",
                "shell",
                "set-config prioritymode=Camera"
            ]
        );
    }

    #[test]
    fn a_look_at_the_film_takes_no_picture() {
        let fake = xt5();
        let (mut camera, _tmp) = live_camera(&fake, &[Answer::Frame]);
        camera.setup().unwrap();
        fake.calls.lock().unwrap().clear();
        let seen = camera.preview().unwrap();
        assert_eq!((seen.w, seen.h), (64, 48));
        assert!((seen.px[0] - 200.0 / 255.0).abs() < 0.01);
        assert_eq!(asked(&fake), [] as [&str; 0]);
    }

    // --- the film at rest ---

    /// A live view showing a strip that moves a pixel a frame for `moving` frames, then
    /// stays where it is, a frame every few milliseconds, until the test ends.
    fn strip_coming_to_rest(moving: i64) -> Live {
        let live = Live::default();
        let feed = live.clone();
        thread::spawn(move || {
            let strip = crate::testing::synth::strip_1024(&[(100, 140), (880, 920)]);
            for i in 0..400 {
                let moved = crate::testing::synth::roll(&strip, i.min(moving));
                feed.publish(Vec::new(), moved);
                thread::sleep(Duration::from_millis(3));
            }
        });
        live
    }

    const QUICK_REST: Rest = Rest {
        settle: Duration::ZERO,
        limit: Duration::from_secs(5),
    };

    #[test]
    fn the_film_is_looked_at_once_it_has_stopped() {
        let live = strip_coming_to_rest(30);
        let seen = frame_at_rest(&live, QUICK_REST).unwrap();
        let stopped = crate::testing::synth::roll(
            &crate::testing::synth::strip_1024(&[(100, 140), (880, 920)]),
            30,
        );
        assert!(profile_change(&seen, &stopped) < 0.001);
    }

    #[test]
    fn a_picture_that_trembles_is_at_rest() {
        // Seen on a real rig: the room shakes the camera by a tenth of a pixel from one
        // frame to the next, for as long as one looks. The film isn't moving.
        let live = Live::default();
        let feed = live.clone();
        thread::spawn(move || {
            let strip = crate::testing::synth::strip_1024(&[(100, 140), (880, 920)]);
            let next = crate::testing::synth::roll(&strip, 1);
            let mut shaken = strip.clone(); // a tenth of the way to a pixel further
            for (v, n) in shaken.px.iter_mut().zip(&next.px) {
                *v = 0.9 * *v + 0.1 * n;
            }
            for i in 0..400 {
                let frame = if i % 2 == 0 { &strip } else { &shaken };
                feed.publish(Vec::new(), frame.clone());
                thread::sleep(Duration::from_millis(3));
            }
        });
        // Were the trembling taken for motion, the frames would stop coming without a
        // rest found, and the time would run out. The usual limit, not a shorter one: on a
        // busy computer, making the pictures alone can take more than half a second.
        assert!(frame_at_rest(&live, QUICK_REST).is_ok());
    }

    #[test]
    fn what_the_camera_shows_just_after_a_move_is_let_go_by() {
        // For 150 ms the live view still shows the film where it was, at rest; then
        // where it is now. Looked at with 300 ms to settle: where it is now.
        let strip = crate::testing::synth::strip_sized(128, 32, &[(10, 20), (100, 110)]);
        let (before, after) = (strip.clone(), crate::testing::synth::roll(&strip, 8));
        let live = Live::default();
        let feed = live.clone();
        let start = Instant::now();
        let now = after.clone();
        thread::spawn(move || {
            for _ in 0..400 {
                let shown = if start.elapsed() < Duration::from_millis(150) {
                    &before
                } else {
                    &now
                };
                feed.publish(Vec::new(), shown.clone());
                thread::sleep(Duration::from_millis(3));
            }
        });
        let rest = Rest {
            settle: Duration::from_millis(300),
            ..QUICK_REST
        };
        let seen = frame_at_rest(&live, rest).unwrap();
        assert!(profile_change(&seen, &after) < 0.001);
    }

    #[test]
    fn a_look_at_the_film_takes_eight_frames_at_rest() {
        // three to see it at rest, five to average: twelve are plenty
        let still = crate::testing::synth::strip_sized(128, 32, &[(10, 20), (100, 110)]);
        let live = Live::default();
        live.publish(Vec::new(), still.clone()); // one before the look: not counted
        let feed = live.clone();
        thread::spawn(move || {
            for _ in 0..12 {
                thread::sleep(Duration::from_millis(40));
                feed.publish(Vec::new(), still.clone());
            }
        });
        assert!(frame_at_rest(&live, QUICK_REST).is_ok());
    }

    #[test]
    fn film_that_never_stops_is_an_error_not_a_wait_for_ever() {
        let live = strip_coming_to_rest(i64::MAX);
        let rest = Rest {
            limit: Duration::from_millis(200),
            ..QUICK_REST
        };
        let err = frame_at_rest(&live, rest).unwrap_err().to_string();
        assert_eq!(err, "the picture in the live view never came to rest");
    }

    #[test]
    fn a_live_view_that_stops_ends_the_look_at_the_film() {
        let live = Live::default();
        live.set_state(LiveState::Down("unplugged".into()));
        let err = frame_at_rest(&live, QUICK_REST).unwrap_err().to_string();
        assert_eq!(err, "the live view stopped (unplugged)");
    }

    #[test]
    fn a_shot_that_did_not_arrive_is_not_deleted_from_the_camera() {
        let fake = Fake {
            outputs: &[],
            stdout: XT5_STORES.into(),
            ..Default::default()
        };
        let (mut camera, tmp) = live_camera(&fake, &[Answer::Frame]);
        camera.setup().unwrap();
        fake.calls.lock().unwrap().clear();
        assert!(camera.capture(&tmp.join("roll_01")).is_err());
        fresh_frame(&camera); // the live view is started again all the same
        assert_eq!(
            asked(&fake),
            [
                "exit",
                "stopped",
                "capture-image-and-download",
                "shell",
                "set-config prioritymode=Camera"
            ]
        );
    }

    #[test]
    fn half_a_shot_twice_is_an_error_and_stays_in_the_camera() {
        let fake = xt5();
        let (mut camera, tmp) = live_camera(&fake, &[Answer::Frame]);
        camera.setup().unwrap();
        camera.capture(&tmp.join("roll_01")).unwrap();
        fresh_frame(&camera);
        fake.calls.lock().unwrap().clear();
        let half = Fake {
            outputs: &[".jpg"],
            ..fake.clone()
        };
        camera.shot.gphoto2.run = half.runner();
        let err = camera.capture(&tmp.join("roll_02")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Some files of the shot did not arrive: twice, only JPG came from the camera, where \
             the shots before had 2 files. If you changed the image quality, press Refresh."
        );
        let asked = asked(&fake);
        let shots = asked.iter().filter(|c| *c == "capture-image-and-download");
        assert_eq!(shots.count(), 2);
        assert!(!asked.contains(&"delete-all-files".to_string()));
        assert!(files_of(&tmp.join("roll_02")).is_empty());
    }

    #[test]
    fn a_shot_that_arrived_and_then_went_wrong_is_still_deleted_from_the_camera() {
        let fake = xt5();
        let (mut camera, tmp) = live_camera(&fake, &[Answer::Frame]);
        camera.setup().unwrap();
        fake.calls.lock().unwrap().clear();
        let nowhere = tmp.join("no such folder").join("roll_01");
        assert!(camera.capture(&nowhere).is_err());
        fresh_frame(&camera);
        assert!(asked(&fake).contains(&"delete-all-files".to_string()));
    }

    #[test]
    fn with_a_live_view_a_camera_set_to_raw_alone_will_do() {
        let fake = Fake {
            outputs: &[".raf"],
            ..xt5()
        };
        let (mut camera, tmp) = live_camera(&fake, &[Answer::Frame]);
        camera.setup().unwrap();
        let files = camera.capture(&tmp.join("roll_01")).unwrap();
        assert_eq!(names(&files), ["roll_01.raf"]);
    }

    #[test]
    fn the_live_view_is_switched_off_and_on_again() {
        let fake = xt5();
        let (mut camera, tmp) = live_camera(&fake, &[Answer::Frame]);
        camera.setup().unwrap();
        let live = camera.live().unwrap();
        fake.calls.lock().unwrap().clear();
        camera.watch(true); // it is on already
        assert_eq!(asked(&fake), [] as [&str; 0]);

        camera.watch(false);
        camera.watch(false);
        assert_eq!(asked(&fake), ["exit", "stopped"]);
        assert_eq!(live.state(), LiveState::Off);
        assert!(live.latest().is_none());
        // a shot meanwhile doesn't bring it back
        camera.capture(&tmp.join("roll_01")).unwrap();
        assert_eq!(live.state(), LiveState::Off);
        assert!(!asked(&fake).contains(&"shell".to_string()));

        let seen = live.feed().seq;
        camera.watch(true);
        camera.preview().unwrap(); // waits for the frames to come
        assert_eq!(live.state(), LiveState::Running);
        assert!(live.latest().unwrap().seq > seen, "numbers go on");
    }

    #[test]
    fn a_live_view_switched_on_is_off_until_its_first_frame() {
        let fake = xt5();
        let (mut camera, _tmp) = live_camera(&fake, &[Answer::Silence]);
        camera.patience.no_frame = Duration::from_secs(60); // it never gives up here
        camera.live.set_state(LiveState::Off);
        camera.watch(true);
        assert!(camera.live.next_after(0, SOON).is_none());
        assert_eq!(camera.live.state(), LiveState::Off);
    }

    #[test]
    fn the_live_view_says_it_is_paused_for_the_whole_of_a_shot() {
        let fake = xt5();
        let (mut camera, _tmp) = live_camera(&fake, &[Answer::Frame]);
        camera.setup().unwrap();
        for _ in 0..20 {
            fresh_frame(&camera);
            camera.stop(LiveState::Paused);
            assert_eq!(camera.live.state(), LiveState::Paused);
            camera.resume();
        }
    }

    #[test]
    fn a_camera_that_sends_no_live_view_fails_its_setup() {
        let fake = xt5();
        let (mut camera, _tmp) = live_camera(&fake, &[Answer::Silence]);
        let err = camera.setup().unwrap_err().to_string();
        assert_eq!(err, "the camera sends no live view");
        assert!(camera.reader.is_none());
        // it was started again a few times before giving up
        let shells = asked(&fake).iter().filter(|c| *c == "shell").count();
        assert_eq!(shells, LIVE_RESTARTS as usize + 1);
        assert_eq!(camera.live().unwrap().state(), LiveState::Paused);
    }

    #[test]
    fn a_live_view_that_cannot_start_says_why() {
        let fake = xt5();
        let tmp = tmp_dir();
        let shot = Gphoto2ShotCamera::over(fake.camera(&tmp));
        let missing = |_: &[&str]| -> std::io::Result<Box<dyn Talk>> {
            Err(std::io::ErrorKind::NotFound.into())
        };
        let mut camera = LiveCamera::with(shot, Box::new(missing));
        camera.patience = IMPATIENT;
        let err = camera.setup().unwrap_err().to_string();
        assert!(err.starts_with("couldn't run gphoto2: "), "{err}");
    }

    #[test]
    fn letting_go_of_the_live_camera_ends_gphoto2() {
        let fake = xt5();
        let (mut camera, _tmp) = live_camera(&fake, &[Answer::Frame]);
        camera.setup().unwrap();
        drop(camera);
        assert_eq!(asked(&fake).last().unwrap(), "stopped");
    }

    // --- with or without live view ---

    struct NoLiveView;

    impl Camera for NoLiveView {
        fn setup(&mut self) -> Result<()> {
            Err(Error::Camera("the camera sends no live view".into()))
        }
        fn preview(&mut self) -> Result<Gray> {
            unreachable!()
        }
        fn capture(&mut self, _stem: &Path) -> Result<Vec<PathBuf>> {
            unreachable!()
        }
    }

    #[test]
    fn a_camera_without_live_view_is_used_the_old_way_and_says_so() {
        let tmp = tmp_dir();
        let (shot, fake) = shot_camera(&tmp);
        let mut camera =
            TetheredCamera::with(Box::new(NoLiveView), Box::new(|| Ok(Box::new(shot))));
        camera.setup().unwrap();
        assert!(camera.live().is_none());
        assert_eq!(
            camera.notice().unwrap(),
            "Live view not available (the camera sends no live view): \
             framing is checked with real shots."
        );
        assert!(camera.notice().is_none()); // said once
        camera.preview().unwrap();
        assert_eq!(fake.last_call()[1], "--capture-image-and-download");
        // and the shot looked at is the one kept
        let files = camera.capture(&tmp.join("roll_01")).unwrap();
        assert_eq!(files, [tmp.join("roll_01.jpg"), tmp.join("roll_01.raf")]);
    }

    #[test]
    fn a_camera_with_live_view_is_used_with_it() {
        let fake = xt5();
        let (live, _tmp) = live_camera(&fake, &[Answer::Frame]);
        let mut camera = TetheredCamera::with(Box::new(live), Box::new(|| unreachable!()));
        camera.setup().unwrap();
        assert!(camera.live().is_some());
        assert!(camera.notice().is_none());
    }
}

//! A simulated scanner: film strip + motor with gear backlash + camera preview.
use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::synth::{Rng, strip_sized};
use crate::arduino::Arduino;
use crate::camera::{Camera, Live, LiveState};
use crate::devices::Port;
use crate::session::Devices;
use crate::{Gray, Result};

pub struct RigSpec {
    pub px_per_step: f64,
    pub pitch_steps: i64,
    pub frame_px: f64,
    pub n_frames: usize,
    pub start_offset_px: f64,
    pub slop: i64,
    pub dead: i64, // steps lost at the start of a move in the same direction as the last
    pub width: usize,
    pub height: usize,
    pub undetectable: &'static [usize],
    pub blank: &'static [usize], // unexposed frames: bare base, like a gap
    pub live: bool,              // the camera has a live view
    /// The camera saves a real JPEG for each shot, with the film this many pixels from
    /// where its previews show it.
    pub shot_shift_px: Option<f64>,
    /// The rows the pressure frame's window shows, the rest being black. `None`: the film
    /// fills the picture from top to bottom.
    pub window_rows: Option<(usize, usize)>,
}

impl Default for RigSpec {
    fn default() -> Self {
        RigSpec {
            px_per_step: 0.5,
            pitch_steps: 1630,
            frame_px: 772.0,
            n_frames: 3,
            start_offset_px: 0.0,
            slop: 6,
            dead: 0,
            width: 1024,
            height: 768,
            undetectable: &[],
            blank: &[],
            live: false,
            shot_shift_px: None,
            window_rows: None,
        }
    }
}

fn to_jpeg(gray: &Gray) -> Vec<u8> {
    let levels: Vec<u8> = gray
        .px
        .iter()
        .map(|&v| (v.clamp(0.0, 1.0) * 255.0) as u8)
        .collect();
    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, 85)
        .encode(
            &levels,
            gray.w as u16,
            gray.h as u16,
            jpeg_encoder::ColorType::Luma,
        )
        .expect("a picture this size is a JPEG");
    jpeg
}

type OnCapture = Box<dyn FnMut(usize, &mut RigState) + Send>;

/// The film and what was done to it. The fake camera and the fake serial port share it.
pub struct RigState {
    pub px_per_step: f64,
    pub pitch: i64,
    pub frame_px: f64,
    pub n_frames: usize,
    pub slop: i64,
    pub dead: i64,
    pub w: usize,
    pub h: usize,
    pub undetectable: HashSet<usize>,
    pub blank: HashSet<usize>,
    pub film_pos: f64,
    pub moves: Vec<i64>,
    pub button_presses: u32, // FRAME presses the Arduino hasn't reported yet
    pub captured: Vec<(PathBuf, f64)>, // (stem, offset of the frame nearest center at capture)
    /// "preview", "capture", "live on", "live off", and whatever a test adds.
    pub events: Vec<&'static str>,
    pub on_capture: Option<OnCapture>,
    pub unplugged: bool,                  // the Arduino stops answering
    pub move_takes: Duration,             // how long the motor takes over each move
    pub last_move_at: Option<Instant>,    // when the last move finished
    pub camera_bug: Option<&'static str>, // the camera code panics with this
    last_dir: i64,
    pub live: Option<Live>,         // the camera's live view, when it has one
    pub live_on: bool,              // it is not switched off
    pub shot_shift_px: Option<f64>, // shots are real JPEGs, this far from what previews show
    pub window_rows: Option<(usize, usize)>, // the rows the pressure frame's window shows
}

impl RigState {
    /// A new frame of the live view (when the rig's camera has one, switched on): the film
    /// as it is.
    pub fn show_live(&self) {
        let Some(live) = self.live.as_ref().filter(|_| self.live_on) else {
            return;
        };
        let gray = self.render();
        live.publish(to_jpeg(&gray), gray);
    }

    /// Image x of frame k's center.
    fn frame_x(&self, k: usize) -> f64 {
        self.w as f64 / 2.0 + (self.film_pos - (k as i64 * self.pitch) as f64) * self.px_per_step
    }

    fn off_center(&self, k: usize) -> f64 {
        self.frame_x(k) - self.w as f64 / 2.0
    }

    pub fn nearest(&self) -> usize {
        (0..self.n_frames)
            .min_by(|&a, &b| {
                self.off_center(a)
                    .abs()
                    .total_cmp(&self.off_center(b).abs())
            })
            .unwrap()
    }

    pub fn nearest_offset(&self) -> f64 {
        self.off_center(self.nearest())
    }

    /// The film as the camera sees it, through the pressure frame's window.
    pub fn render(&self) -> Gray {
        let mut img = self.film();
        if let Some((top, bottom)) = self.window_rows {
            img.fill(0..top, 0..self.w, |_| 0.01);
            img.fill(bottom..self.h, 0..self.w, |_| 0.01);
        }
        img
    }

    fn film(&self) -> Gray {
        let w = self.w as f64;
        let mut visible: Vec<(usize, f64, f64)> = (0..self.n_frames)
            .filter(|k| !self.blank.contains(k))
            .map(|k| {
                (
                    k,
                    self.frame_x(k) - self.frame_px / 2.0,
                    self.frame_x(k) + self.frame_px / 2.0,
                )
            })
            .filter(|f| f.2 > 0.0 && f.1 < w)
            .collect();
        if visible.is_empty() {
            return strip_sized(self.w, self.h, &[(0, self.w as i64)]); // past the end of the strip
        }
        if self.undetectable.contains(&self.nearest())
            && self.nearest_offset().abs() < self.frame_px / 2.0
        {
            return strip_sized(self.w, self.h, &[]); // no gap to be seen
        }
        visible.sort_by(|a, b| a.1.total_cmp(&b.1));
        let round = |x: f64| x.round_ties_even() as i64;
        let (mut gaps, mut x) = (Vec::new(), 0.0);
        for &(_, x0, x1) in &visible {
            if x0 > x {
                gaps.push((round(x), round(x0)));
            }
            x = x1.max(x);
        }
        if x < w {
            gaps.push((round(x), self.w as i64));
        }
        let mut img = strip_sized(self.w, self.h, &gaps);
        // Each frame has a picture of its own, which moves with the film (the strip's own
        // texture stays put in the image).
        let (r0, r1) = (
            (0.15 * self.h as f64) as usize,
            (0.85 * self.h as f64) as usize,
        );
        for &(k, x0, x1) in &visible {
            let mut rng = Rng::new(1000 + k as u64);
            let across = self.frame_px as usize / 32 + 2;
            let blocks: Vec<f32> = (0..across * (self.h / 32 + 2))
                .map(|_| (0.2 + 0.5 * rng.uniform()) as f32)
                .collect();
            let (left, cols) = (
                round(x0),
                round(x0).max(0) as usize..(round(x1).max(0) as usize).min(self.w),
            );
            let mut grain = Rng::new(k as u64);
            img.fill(r0..r1, cols.clone(), |_| 0.0);
            for y in r0..r1 {
                for x in cols.clone() {
                    let block = blocks[(y / 32) * across + (x as i64 - left) as usize / 32];
                    img.px[y * self.w + x] = (block + grain.normal(0.0, 0.008)).clamp(0.0, 1.0);
                }
            }
        }
        img
    }

    /// A motor that loses `slop` steps whenever it reverses, like the 28BYJ-48 gearbox, and
    /// `dead` steps at the start of any other move, as the real scanner does.
    fn turn(&mut self, steps: i64) {
        let dir = steps.signum();
        let reversed = self.last_dir != 0 && dir != self.last_dir;
        self.last_dir = dir;
        let lost = (if reversed { self.slop } else { self.dead }).min(steps.abs());
        self.film_pos += (steps - dir * lost) as f64;
        self.moves.push(steps);
    }
}

pub struct Rig {
    pub state: Arc<Mutex<RigState>>,
    pub camera: FakeCamera,
    pub arduino: Arduino,
}

impl Rig {
    pub fn new(spec: RigSpec) -> Rig {
        let state = Arc::new(Mutex::new(RigState {
            px_per_step: spec.px_per_step,
            pitch: spec.pitch_steps,
            frame_px: spec.frame_px,
            n_frames: spec.n_frames,
            slop: spec.slop,
            dead: spec.dead,
            w: spec.width,
            h: spec.height,
            undetectable: spec.undetectable.iter().copied().collect(),
            blank: spec.blank.iter().copied().collect(),
            // frame 0 starts start_offset_px right of center (px_per_step=0: a motor that does nothing)
            film_pos: if spec.px_per_step != 0.0 {
                spec.start_offset_px / spec.px_per_step
            } else {
                0.0
            },
            moves: Vec::new(),
            button_presses: 0,
            captured: Vec::new(),
            events: Vec::new(),
            on_capture: None,
            unplugged: false,
            move_takes: Duration::ZERO,
            last_move_at: None,
            camera_bug: None,
            last_dir: 0,
            live: spec.live.then(Live::default),
            live_on: true,
            shot_shift_px: spec.shot_shift_px,
            window_rows: spec.window_rows,
        }));
        state.lock().unwrap().show_live();
        Rig {
            camera: FakeCamera(state.clone()),
            arduino: fake_arduino(&state),
            state,
        }
    }

    /// A new hold on the rig's camera and Arduino.
    pub fn connect(&self) -> (Box<dyn Camera>, Arduino) {
        (
            Box::new(FakeCamera(self.state.clone())),
            fake_arduino(&self.state),
        )
    }

    /// What a session needs to find and connect to this rig.
    pub fn devices(&self, camera: bool, ports: Vec<Port>) -> Devices {
        let (for_camera, for_arduino) = (self.state.clone(), self.state.clone());
        Devices {
            make_camera: Box::new(move || Ok(Box::new(FakeCamera(for_camera.clone())))),
            make_arduino: Box::new(move |_port| Ok(fake_arduino(&for_arduino))),
            list_ports: Box::new(move || ports.clone()),
            detect_camera: Box::new(move || camera.then(|| "Fake camera".to_string())),
            cameras_to_set_up: Box::new(Vec::new),
            set_up_camera: Box::new(|_| Ok(())),
        }
    }

    pub fn state(&self) -> MutexGuard<'_, RigState> {
        self.state.lock().unwrap()
    }

    pub fn on_capture(&self, f: impl FnMut(usize, &mut RigState) + Send + 'static) {
        self.state().on_capture = Some(Box::new(f));
    }
}

fn fake_arduino(state: &Arc<Mutex<RigState>>) -> Arduino {
    Arduino::over(Box::new(FakeSerial {
        state: state.clone(),
        command: Vec::new(),
        answer: Vec::new(),
    }))
}

pub struct FakeCamera(Arc<Mutex<RigState>>);

impl Camera for FakeCamera {
    /// A camera just connected sends its live view, as a real one does.
    fn setup(&mut self) -> Result<()> {
        let mut rig = self.0.lock().unwrap();
        rig.live_on = true;
        rig.show_live();
        Ok(())
    }

    fn watch(&mut self, on: bool) {
        let mut rig = self.0.lock().unwrap();
        let Some(live) = rig.live.clone().filter(|_| rig.live_on != on) else {
            return;
        };
        rig.live_on = on;
        rig.events.push(if on { "live on" } else { "live off" });
        if on {
            rig.show_live();
        } else {
            live.set_state(LiveState::Off);
        }
    }

    fn preview(&mut self) -> Result<Gray> {
        let mut rig = self.0.lock().unwrap();
        if let Some(bug) = rig.camera_bug {
            drop(rig);
            panic!("{bug}");
        }
        rig.events.push("preview");
        rig.show_live();
        Ok(rig.render())
    }

    fn live(&self) -> Option<Live> {
        self.0.lock().unwrap().live.clone()
    }

    fn capture(&mut self, stem: &Path) -> Result<Vec<PathBuf>> {
        let mut rig = self.0.lock().unwrap();
        rig.events.push("capture");
        let offset = rig.nearest_offset();
        rig.captured.push((stem.to_path_buf(), offset));
        if let Some(mut on_capture) = rig.on_capture.take() {
            on_capture(rig.captured.len(), &mut rig);
            rig.on_capture = Some(on_capture);
        }
        let Some(shift) = rig.shot_shift_px else {
            return Ok(vec![PathBuf::from(format!("{}.RAF", stem.display()))]);
        };
        // the photo: the film as it is, seen `shift` pixels further along
        let seen_from = rig.film_pos;
        rig.film_pos += shift / rig.px_per_step;
        let photo = rig.render();
        rig.film_pos = seen_from;
        let file = PathBuf::from(format!("{}.jpg", stem.display()));
        std::fs::write(&file, to_jpeg(&photo))?;
        Ok(vec![file])
    }
}

/// The Arduino's end of the serial line: turns the simulated motor on `M<steps>` and
/// answers OK, after a CLICK for each FRAME button press since the last command.
struct FakeSerial {
    state: Arc<Mutex<RigState>>,
    command: Vec<u8>,
    answer: Vec<u8>,
}

impl Write for FakeSerial {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        for &byte in buf {
            if byte != b'\n' {
                self.command.push(byte);
                continue;
            }
            let command = String::from_utf8(std::mem::take(&mut self.command)).unwrap();
            let steps = command
                .strip_prefix('M')
                .and_then(|s| s.parse().ok())
                .expect("an M<steps> command");
            let rig = self.state.lock().unwrap();
            if rig.unplugged {
                continue;
            }
            let takes = rig.move_takes;
            drop(rig);
            std::thread::sleep(takes);
            let mut rig = self.state.lock().unwrap();
            rig.turn(steps);
            rig.show_live();
            rig.last_move_at = Some(Instant::now());
            for _ in 0..std::mem::take(&mut rig.button_presses) {
                self.answer.extend(b"CLICK\n");
            }
            self.answer.extend(b"OK\n");
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for FakeSerial {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(self.answer.len());
        buf[..n].copy_from_slice(&self.answer[..n]);
        self.answer.drain(..n);
        Ok(n)
    }
}

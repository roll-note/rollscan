//! rollscan calibrate | preview | scan | convert | app
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

use crate::arduino::{Arduino, Play};
use crate::camera::{Camera, TetheredCamera};
use crate::centering::{Calibration, PitchTracker, ScanEvents, ScanJob, scan_strip};
use crate::detect::Polarity;
use crate::devices::{self, Port};
use crate::operations::{self, CAL_STEPS};
use crate::settings::config_dir;
use crate::{Error, Result, app, formats, negative, raw};

#[derive(Parser)]
#[command(
    name = "rollscan",
    about = "Scan film: an Arduino advances it, the camera centers and shoots every frame"
)]
struct Args {
    /// Arduino serial port [default: the first that looks like an Arduino]
    #[arg(long, global = true)]
    port: Option<String>,
    /// negative film or slides
    #[arg(long, global = true, default_value = "negative", value_parser = ["negative", "positive"])]
    polarity: String,
    /// gear backlash take-up, steps [default: from the calibration, or 30]
    #[arg(long, global = true, value_parser = backlash)]
    backlash: Option<i64>,
    /// turn the motor the other way, for film fed in from the sprocket's side
    #[arg(long, global = true)]
    reverse_motor: bool,
    /// local port the app listens on, so that opening it again shows the one open
    #[arg(long, global = true, default_value_t = app::DEFAULT_PORT)]
    listen_port: u16,
    /// the app against the tests' simulated scanner, to try it without the hardware
    #[cfg(feature = "simulated")]
    #[arg(long, global = true)]
    simulated: bool,
    /// what to do; nothing opens the app
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)] // parsed once
enum Command {
    /// measure how far the picture moves per motor step
    Calibrate {
        #[arg(long, default_value_t = CAL_STEPS, value_parser = cal_steps)]
        steps: i64,
        /// the format this calibration is for (recorded in the file)
        #[arg(long, value_parser = format_name)]
        format: Option<String>,
    },
    /// take a test shot and save it with the detected frame drawn on it
    Preview {
        #[arg(long, default_value = "preview.png")]
        out: PathBuf,
    },
    /// center, shoot and advance, frame after frame
    Scan {
        #[arg(value_parser = format_name)]
        format: String,
        frames: u32,
        #[arg(long, default_value = "roll")]
        name: String,
        #[arg(long, default_value = ".")]
        out: PathBuf,
        /// number of the first file, to continue a roll scanned in several strips
        #[arg(long, default_value_t = 1)]
        start: u32,
    },
    /// turn the RAW file of a colour negative into a positive, saved as a 16-bit TIFF
    Convert {
        /// the RAW file of one frame, shot on the scanner
        raw: PathBuf,
        /// where to save the positive [default: next to the RAW file, as .tif]
        #[arg(long)]
        out: Option<PathBuf>,
        /// an area of bare film base (a gap between frames), in pixels: x0,x1,y0,y1
        #[arg(long, value_parser = area, conflicts_with = "base_rgb")]
        base: Option<negative::Area>,
        /// the base as the sensor reads it, 0..1, when it was measured before: r,g,b
        #[arg(long, value_parser = triple)]
        base_rgb: Option<[f32; 3]>,
        /// each colour layer's contrast as a share of green's, red then blue: r,b
        /// [default: measured on the frame]
        #[arg(long, value_parser = pair, conflicts_with = "layers_from")]
        layers: Option<[f32; 2]>,
        /// an area of the negative that was grey in the scene, to solve the layers'
        /// contrasts from: x0,x1,y0,y1; give it again for more greys
        #[arg(long, value_parser = area)]
        layers_from: Vec<negative::Area>,
        /// the frame without rebate, gaps or holes, where the levels are measured:
        /// x0,x1,y0,y1 [default: the middle of the picture]
        #[arg(long, value_parser = area)]
        frame: Option<negative::Area>,
        /// percent of the frame left to clip to black in every channel
        #[arg(long, default_value_t = 0.5)]
        clip_shadows: f32,
        /// percent of the frame left to clip to white in every channel
        #[arg(long, default_value_t = 0.001)]
        clip_highlights: f32,
        /// levels to show as black, 0 to 1, instead of the measured ones: r,g,b
        #[arg(long, value_parser = triple, conflicts_with = "black_at")]
        black: Option<[f32; 3]>,
        /// levels to show as white, 0 to 1: r,g,b
        #[arg(long, value_parser = triple, conflicts_with = "white_at")]
        white: Option<[f32; 3]>,
        /// a deeper black above 0, a lighter one below: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        black_point: f32,
        /// a brighter white above 0, a duller one below: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        white_point: f32,
        /// warmer shadows above 0, cooler below: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        shadow_warmth: f32,
        /// more magenta in the shadows above 0, more green below: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        shadow_tint: f32,
        /// warmer highlights above 0, cooler below: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        highlight_warmth: f32,
        /// more magenta in the highlights above 0, more green below: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        highlight_tint: f32,
        /// warmer mid-tones above 0, cooler below: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        warmth: f32,
        /// more magenta in the mid-tones above 0, more green below: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        tint: f32,
        /// an area of the negative to come out grey: sets the warmth and the tint
        #[arg(long, value_parser = area, conflicts_with_all = ["warmth", "tint"])]
        grey_at: Option<negative::Area>,
        /// more colour above 0, none at -1: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        saturation: f32,
        /// more contrast around mid-grey above 0, less below: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        contrast: f32,
        /// brighter mid-tones above 0, darker below: from -1 to 1
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        brightness: f32,
        /// more light on the whole picture above 0, less below: 1 is two stops
        #[arg(long, default_value_t = 0.0, value_parser = adjustment, allow_hyphen_values = true)]
        exposure: f32,
        /// a curve through points x:y, 0 to 1, on the three channels, flat before its first
        /// point and after its last: 0:0,0.5:0.6,1:1
        #[arg(long, value_parser = curve)]
        curve: Option<Curve>,
        /// a curve on the red channel alone, as --curve
        #[arg(long, value_parser = curve)]
        curve_red: Option<Curve>,
        /// a curve on the green channel alone, as --curve
        #[arg(long, value_parser = curve)]
        curve_green: Option<Curve>,
        /// a curve on the blue channel alone, as --curve
        #[arg(long, value_parser = curve)]
        curve_blue: Option<Curve>,
        /// no colour left at all, saved as a grey TIFF; warmth and tint then work as a
        /// filter on the lens would
        #[arg(long)]
        black_and_white: bool,
        /// turn the saved positive clockwise, in degrees: 90, 180 or 270
        #[arg(long, value_parser = quarter_turns, default_value = "0")]
        rotate: u8,
        /// straighten the negative first, turned clockwise this many degrees: from -45 to
        /// 45, to a tenth
        #[arg(long, default_value_t = 0.0, value_parser = straighten, allow_hyphen_values = true)]
        angle: f32,
        /// an area of the negative to show as black, each channel its own: x0,x1,y0,y1
        #[arg(long, value_parser = area)]
        black_at: Option<negative::Area>,
        /// an area of the negative to show as white, each channel its own: x0,x1,y0,y1
        #[arg(long, value_parser = area)]
        white_at: Option<negative::Area>,
    },
    /// open the scanner app (what the program does when run without a command)
    App,
}

fn format_name(name: &str) -> std::result::Result<String, String> {
    let known: Vec<&str> = formats::FORMATS.iter().map(|f| f.name).collect();
    if known.contains(&name) {
        Ok(name.to_string())
    } else {
        Err(format!("choose from {}", known.join(", ")))
    }
}

fn numbers<T: std::str::FromStr, const N: usize>(
    text: &str,
    what: &str,
) -> std::result::Result<[T; N], String> {
    let parts: Vec<T> = text
        .split(',')
        .map(|part| part.trim().parse().map_err(|_| what.to_string()))
        .collect::<std::result::Result<_, _>>()?;
    parts.try_into().map_err(|_| what.to_string())
}

/// A whole number from `min` to `max`.
fn whole_number(text: &str, min: i64, max: i64) -> std::result::Result<i64, String> {
    match text.trim().parse::<i64>() {
        Ok(v) if (min..=max).contains(&v) => Ok(v),
        _ => Err(format!("give a whole number from {min} to {max}")),
    }
}

// The Arduino moves at most 32767 steps at a time, and a move of 9900 outlasts the app's
// wait for it: calibration and the backlash stay well under both.
fn cal_steps(text: &str) -> std::result::Result<i64, String> {
    whole_number(text, 1, 3000)
}

fn backlash(text: &str) -> std::result::Result<i64, String> {
    whole_number(text, 0, 1000)
}

fn area(text: &str) -> std::result::Result<negative::Area, String> {
    let [x0, x1, y0, y1] = numbers(text, "give four whole numbers: x0,x1,y0,y1")?;
    Ok((x0, x1, y0, y1))
}

fn adjustment(text: &str) -> std::result::Result<f32, String> {
    match text.parse::<f32>() {
        Ok(v) if (-1.0..=1.0).contains(&v) => Ok(v),
        _ => Err("give a number from -1 to 1".into()),
    }
}

fn triple(text: &str) -> std::result::Result<[f32; 3], String> {
    numbers(text, "give three numbers: r,g,b")
}

fn pair(text: &str) -> std::result::Result<[f32; 2], String> {
    let what = "give two numbers above 0: red,blue";
    let pair: [f32; 2] = numbers(text, what)?;
    if pair.iter().all(|v| v.is_finite() && *v > 0.0) {
        Ok(pair)
    } else {
        Err(what.into())
    }
}

/// The points of a curve: `x:y` pairs, 0 to 1.
type Curve = Vec<[f32; 2]>;

fn curve(text: &str) -> std::result::Result<Curve, String> {
    let what = "give at least two points x:y from 0 to 1, separated by commas: 0:0,0.5:0.6,1:1";
    let points: Curve = text
        .split(',')
        .map(|point| {
            let (x, y) = point.split_once(':').ok_or(what)?;
            match (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                (Ok(x), Ok(y)) if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) => {
                    Ok([x, y])
                }
                _ => Err(what.to_string()),
            }
        })
        .collect::<std::result::Result<_, String>>()?;
    if points.len() < 2 {
        return Err(what.into());
    }
    Ok(points)
}

/// Degrees clockwise, as quarter turns.
fn quarter_turns(text: &str) -> std::result::Result<u8, String> {
    match text.trim() {
        "0" => Ok(0),
        "90" => Ok(1),
        "180" => Ok(2),
        "270" => Ok(3),
        _ => Err("give 90, 180 or 270".into()),
    }
}

fn straighten(text: &str) -> std::result::Result<f32, String> {
    let max = negative::MAX_ANGLE;
    match text.trim().parse::<f32>() {
        Ok(v) if (-max..=max).contains(&v) => Ok(negative::angle(v)),
        _ => Err(format!(
            "give degrees from -{max} to {max}, to a tenth: 1.5"
        )),
    }
}

/// What the commands reach the outside world through, so tests can stand in for it.
#[allow(clippy::type_complexity)]
pub struct Cli<'a> {
    /// Connects to the camera and to the Arduino, on this port or the one it finds.
    pub make_rig: &'a dyn Fn(Option<&str>) -> Result<(Box<dyn Camera>, Arduino)>,
    pub cal_path: PathBuf,
    pub out: &'a mut dyn Write,
    pub input: &'a mut dyn BufRead,
    /// Opens the app, listening on a port; against the simulated scanner when asked
    /// (`--simulated`). Its exit code.
    pub run_app: &'a dyn Fn(u16, bool) -> i32,
    /// Reads a RAW file, for `convert`.
    pub load_raw: &'a dyn Fn(&Path) -> Result<negative::Linear>,
}

pub fn default_make_rig(port: Option<&str>) -> Result<(Box<dyn Camera>, Arduino)> {
    let port = arduino_port(port, devices::list_ports())?;
    // Through its live view when the camera has one, as in the app: a calibration made
    // in either works in both.
    Ok((Box::new(TetheredCamera::new()?), Arduino::open(&port)?))
}

/// The port given, or else the first that looks like an Arduino (COM3 on Windows,
/// /dev/ttyACM0 on Linux...).
fn arduino_port(given: Option<&str>, ports: Vec<Port>) -> Result<String> {
    if let Some(port) = given {
        return Ok(port.to_string());
    }
    ports
        .into_iter()
        .find(|p| p.is_arduino)
        .map(|p| p.device)
        .ok_or_else(|| {
            Error::Arduino("no Arduino found: plug it in, or give its port with --port".into())
        })
}

/// The command line as typed by the user; the exit code.
pub fn run_from_env() -> i32 {
    crate::settings::adopt_old_config();
    let run_app = |port, simulated: bool| {
        let log = crate::log::default_log_path();
        #[cfg(feature = "simulated")]
        if simulated {
            return app::run(port, None, app::simulated_session);
        }
        let _ = simulated;
        app::run(port, Some(&log), app::default_session)
    };
    let mut cli = Cli {
        make_rig: &default_make_rig,
        cal_path: config_dir().join("calibration.json"),
        out: &mut std::io::stdout(),
        input: &mut std::io::stdin().lock(),
        run_app: &run_app,
        load_raw: &raw::load,
    };
    main(std::env::args(), &mut cli)
}

struct Console<'a, 'b>(&'a mut Cli<'b>);

impl ScanEvents for Console<'_, '_> {
    fn ask_manual(&mut self, n: u32, _arduino: &mut Arduino) -> bool {
        let _ = write!(
            self.0.out,
            "Frame {n} not found: line it up with the buttons, then press Enter (q to stop) "
        );
        let _ = self.0.out.flush();
        let mut answer = String::new();
        self.0
            .input
            .read_line(&mut answer)
            .is_ok_and(|read| read > 0)
            && answer.trim().to_lowercase() != "q"
    }

    fn log(&mut self, text: &str) {
        let _ = writeln!(self.0.out, "{text}");
    }
}

pub fn main(argv: impl IntoIterator<Item = String>, cli: &mut Cli) -> i32 {
    let args = match Args::try_parse_from(argv) {
        Ok(args) => args,
        Err(e) => {
            let _ = e.print(); // usage errors to stderr, --help to stdout
            return e.exit_code();
        }
    };
    #[cfg(feature = "simulated")]
    let simulated = args.simulated;
    #[cfg(not(feature = "simulated"))]
    let simulated = false;
    let command = match &args.command {
        None | Some(Command::App) => return (cli.run_app)(args.listen_port, simulated),
        Some(convert @ Command::Convert { .. }) => {
            // no camera, no Arduino: only a file
            return match convert_file(convert, cli) {
                Ok(()) => 0,
                Err(e) => {
                    let _ = writeln!(cli.out, "Stopped: {e}");
                    1
                }
            };
        }
        Some(command) => command,
    };

    let mut cal = None;
    if let Command::Scan {
        frames,
        name,
        out,
        start,
        ..
    } = command
    {
        if !cli.cal_path.exists() {
            let _ = writeln!(
                cli.out,
                "No calibration at {}: run rollscan calibrate first.",
                cli.cal_path.display()
            );
            return 1;
        }
        cal = match Calibration::load(&cli.cal_path) {
            Ok(cal) => Some(cal.facing(args.reverse_motor)),
            Err(e) => {
                let _ = writeln!(
                    cli.out,
                    "Can't read the calibration at {}: {e}",
                    cli.cal_path.display()
                );
                return 1;
            }
        };
        if let Some(clash) = operations::existing_files(out, name, *start, *frames).first() {
            let _ = writeln!(
                cli.out,
                "{} already exists: pick another --name, or --start after the last frame you scanned.",
                clash.display()
            );
            return 1;
        }
    }

    match run_command(&args, command, cal, cli) {
        Ok(code) => code,
        Err(e) => {
            let _ = writeln!(cli.out, "Stopped: {e}");
            1
        }
    }
}

fn run_command(
    args: &Args,
    command: &Command,
    cal: Option<Calibration>,
    cli: &mut Cli,
) -> Result<i32> {
    let polarity = if args.polarity == "positive" {
        Polarity::Positive
    } else {
        Polarity::Negative
    };
    let (mut camera, mut arduino) = (cli.make_rig)(args.port.as_deref())?;
    arduino.reversed = args.reverse_motor;
    let camera = camera.as_mut();
    camera.setup()?;
    match command {
        Command::Calibrate { steps, format } => {
            let (cal, warning) = match operations::calibrate(
                camera,
                &mut arduino,
                polarity,
                format.as_deref(),
                *steps,
            ) {
                Ok(cal) => cal,
                Err(crate::Error::Calibration(why)) => {
                    writeln!(cli.out, "{why}")?;
                    return Ok(1);
                }
                Err(e) => return Err(e),
            };
            cal.save(&cli.cal_path)?;
            let width = cal
                .frame_width_px
                .map_or("unknown".to_string(), |w| format!("{w:?}"));
            let saved = cli.cal_path.display();
            writeln!(
                cli.out,
                "Saved {saved}: {:.4} px/step, frame width {width} px, \
                 {} steps lost at the start of a move, {} on turning round",
                cal.px_per_step,
                cal.dead_steps.unwrap_or(0),
                cal.play_steps.unwrap_or(0)
            )?;
            if let Some(warning) = warning {
                writeln!(cli.out, "{warning}")?;
            }
        }
        Command::Preview { out } => {
            let cal = Calibration::load(&cli.cal_path).ok();
            let (img, d) = operations::test_shot(camera, polarity, cal.as_ref())?;
            save_picture(&operations::annotate(&img, &d), out)?;
            let offset = d
                .offset_px
                .map_or("-".to_string(), |off| format!("{off:+.1} px"));
            let status = d.status.as_str();
            writeln!(
                cli.out,
                "{status}: frame offset {offset}, gaps {:?} -> {}",
                d.gaps,
                out.display()
            )?;
        }
        Command::Scan {
            format,
            frames,
            name,
            out,
            start,
        } => {
            let cal = cal.expect("loaded before the hardware was touched");
            let live = camera.live().is_some();
            if !cal.fits(live) {
                writeln!(
                    cli.out,
                    "{}: run rollscan calibrate.",
                    Calibration::misfit(live)
                )?;
                return Ok(1);
            }
            let format = formats::by_name(format).expect("checked when the command line was read");
            let job = ScanJob {
                cal: &cal,
                format,
                frames: *frames,
                out_dir: out,
                name,
                polarity,
                play: Play {
                    backlash: args.backlash.unwrap_or(cal.play().backlash),
                    ..cal.play()
                },
                start: *start,
            };
            let mut tracker = PitchTracker::new(format.pitch_steps());
            let files = scan_strip(camera, &mut arduino, &job, &mut tracker, &mut Console(cli))?;
            writeln!(
                cli.out,
                "{} file(s) saved in {}",
                files.len(),
                out.display()
            )?;
        }
        Command::App | Command::Convert { .. } => {
            unreachable!("handled before the hardware was touched")
        }
    }
    Ok(0)
}

fn convert_file(command: &Command, cli: &mut Cli) -> Result<()> {
    let Command::Convert {
        raw: path,
        out,
        base,
        base_rgb,
        layers,
        layers_from,
        frame,
        clip_shadows,
        clip_highlights,
        black,
        white,
        black_at,
        white_at,
        black_point,
        white_point,
        shadow_warmth,
        shadow_tint,
        highlight_warmth,
        highlight_tint,
        warmth,
        tint,
        grey_at,
        saturation,
        contrast,
        brightness,
        exposure,
        curve,
        curve_red,
        curve_green,
        curve_blue,
        black_and_white,
        rotate,
        angle,
    } = command
    else {
        unreachable!("only called for convert")
    };
    let mut img = (cli.load_raw)(path)?;
    // straightened first: the areas given are in the straightened picture
    if *angle != 0.0 {
        img = img.straightened(*angle);
    }
    let mut options = negative::Options {
        base: *base_rgb,
        base_area: *base,
        layers: layers.map(|[red, blue]| [red, 1.0, blue]),
        frame: *frame,
        clip_shadows: *clip_shadows,
        clip_highlights: *clip_highlights,
        black: black.map(negative::Point::Encoded),
        white: white.map(negative::Point::Encoded),
        shrink: negative::levels_shrink(img.w, img.h),
        adjust: negative::Adjust {
            black: *black_point,
            white: *white_point,
            shadow_warmth: *shadow_warmth,
            shadow_tint: *shadow_tint,
            highlight_warmth: *highlight_warmth,
            highlight_tint: *highlight_tint,
            warmth: *warmth,
            tint: *tint,
            saturation: *saturation,
            contrast: *contrast,
            brightness: *brightness,
            exposure: *exposure,
            black_and_white: *black_and_white,
            curves: negative::Curves {
                master: curve.clone().unwrap_or_default(),
                red: curve_red.clone().unwrap_or_default(),
                green: curve_green.clone().unwrap_or_default(),
                blue: curve_blue.clone().unwrap_or_default(),
            },
        },
    };
    let layers_given = layers.is_some() || !layers_from.is_empty();
    if !layers_from.is_empty() {
        let film_base = negative::film_base(&img, &options)?;
        options.layers = Some(negative::layers_from_greys(&img, film_base, layers_from)?);
    }
    let measured = negative::measure(&img, &options)?;
    // a point picked on the negative is checked against the other one, and encoded with
    // the film the conversion uses
    if let Some(area) = black_at {
        let colour = negative::picked_point(&img, &measured, &options, *area, false)?;
        options.black = Some(negative::Point::OnNegative(colour));
    }
    if let Some(area) = white_at {
        let colour = negative::picked_point(&img, &measured, &options, *area, true)?;
        options.white = Some(negative::Point::OnNegative(colour));
    }
    if let Some(area) = grey_at {
        let (warmth, tint) = negative::neutral(&img, &measured, &options, *area)?;
        options.adjust.warmth = warmth;
        options.adjust.tint = tint;
        writeln!(cli.out, "Grey picked: warmth {warmth:.3}, tint {tint:.3}")?;
    }
    let (mut positive, report) = negative::convert_measured(&img, &measured, &options)?;
    drop(img); // hundreds of megabytes, not kept while the positive is turned
    if *rotate != 0 {
        positive = positive.oriented(None, *rotate);
    }
    let out = out.clone().unwrap_or_else(|| path.with_extension("tif"));
    positive.save(&out, negative::FileType::Tiff16)?;
    let [r, g, b] = report.base;
    writeln!(cli.out, "Film base: {r:.4} {g:.4} {b:.4}")?;
    let [r, g, b] = report.wb;
    writeln!(cli.out, "White balance: {r:.3} {g:.3} {b:.3}")?;
    let [red, _, blue] = report.layers;
    writeln!(
        cli.out,
        "Layers: red {red:.3}, blue {blue:.3} of green's contrast ({})",
        if layers_given { "given" } else { "measured" }
    )?;
    let (lo, hi) = (report.levels.lo, report.levels.hi);
    writeln!(
        cli.out,
        "Black at {:.3} {:.3} {:.3}, white at {:.3} {:.3} {:.3}",
        lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]
    )?;
    for warning in &report.warnings {
        writeln!(cli.out, "Warning: {warning}")?;
    }
    writeln!(
        cli.out,
        "Saved {} ({} x {})",
        out.display(),
        positive.w,
        positive.h
    )?;
    Ok(())
}

/// A JPEG if the name says so, a PNG otherwise.
fn save_picture(picture: &operations::Rgb, path: &Path) -> Result<()> {
    let jpeg = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg"));
    Ok(std::fs::write(
        path,
        if jpeg {
            picture.to_jpeg(90)?
        } else {
            picture.to_png()
        },
    )?)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::testing::rig::{Rig, RigSpec};
    use crate::testing::tmp_dir;

    /// Runs the command line against a simulated rig; the exit code and what was printed.
    fn run(rig: &Rig, cal_path: &Path, args: &[&str], typed: &str) -> (i32, String) {
        let mut out = Vec::new();
        let mut cli = Cli {
            make_rig: &|_port| Ok(rig.connect()),
            cal_path: cal_path.to_path_buf(),
            out: &mut out,
            input: &mut typed.as_bytes(),
            run_app: &|_, _| panic!("the app is not wanted here"),
            load_raw: &raw::load,
        };
        let argv = ["rollscan"].iter().chain(args).map(|a| a.to_string());
        let code = main(argv, &mut cli);
        (code, String::from_utf8(out).unwrap())
    }

    fn calibrated() -> (PathBuf, PathBuf) {
        let dir = tmp_dir();
        let cal = dir.join("c.json");
        Calibration {
            px_per_step: 0.5,
            frame_width_px: Some(772.0),
            format: None,
            gap_px: None,
            play_steps: None,
            dead_steps: None,
            source: None,
            film_base: None,
            film: None,
            reversed: false,
        }
        .save(&cal)
        .unwrap();
        (dir, cal)
    }

    #[test]
    fn a_calibration_made_through_a_live_view_is_not_used_without_one() {
        let dir = tmp_dir();
        let cal = dir.join("live.json");
        Calibration {
            px_per_step: 0.5,
            frame_width_px: Some(772.0),
            format: None,
            gap_px: None,
            play_steps: None,
            dead_steps: None,
            source: Some("live".into()),
            film_base: None,
            film: None,
            reversed: false,
        }
        .save(&cal)
        .unwrap();
        let rig = Rig::new(RigSpec::default());
        let args = ["scan", "35mm", "3", "--out", dir.to_str().unwrap()];
        let (code, out) = run(&rig, &cal, &args, "");
        assert_eq!(code, 1);
        assert_eq!(
            out.trim(),
            "Calibrate again: the camera is now used without its live view: run rollscan calibrate."
        );
        assert!(rig.state().moves.is_empty());
    }

    #[test]
    fn scan_without_calibration_exits_1() {
        let dir = tmp_dir();
        let rig = Rig::new(RigSpec::default());
        let (code, out) = run(
            &rig,
            &dir.join("missing.json"),
            &["scan", "35mm", "3", "--out", dir.to_str().unwrap()],
            "",
        );
        assert_eq!(code, 1);
        assert!(out.contains("rollscan calibrate"), "{out}");
        assert!(rig.state().events.is_empty());
    }

    /// A "RAW file" of 400 x 200: bare film base on the left, a ramp of greys beside it.
    fn negative_of_a_ramp(_: &Path) -> Result<negative::Linear> {
        let (w, h) = (400, 200);
        let base = [0.6f32, 0.3, 0.15];
        let px = (0..w * h)
            .map(|i| {
                let x = i % w;
                let log_h = if x < 40 {
                    0.0
                } else {
                    0.2 + 1.4 * (x - 40) as f32 / 360.0
                };
                let t = [0.55, 0.65, 0.75].map(|gamma| 10f32.powf(-gamma * log_h));
                [base[0] * t[0], base[1] * t[1], base[2] * t[2]]
            })
            .collect();
        Ok(negative::Linear { w, h, px })
    }

    /// Converts a made-up negative with `args`; the exit code and what was printed.
    fn convert(args: &[&str]) -> (i32, String) {
        let dir = tmp_dir();
        let mut out = Vec::new();
        let mut cli = Cli {
            make_rig: &|_| panic!("convert needs no scanner"),
            cal_path: dir.join("c.json"),
            out: &mut out,
            input: &mut "".as_bytes(),
            run_app: &|_, _| panic!("the app is not wanted here"),
            load_raw: &negative_of_a_ramp,
        };
        let raw = dir.join("a.RAF").to_string_lossy().into_owned();
        let command = ["rollscan", "convert", raw.as_str()];
        let argv = command.iter().chain(args).map(|a| a.to_string());
        let code = main(argv, &mut cli);
        (code, String::from_utf8(out).unwrap())
    }

    #[test]
    fn convert_says_what_was_given_and_what_was_measured() {
        let (code, out) = convert(&["--base=5,35,10,190"]);
        assert_eq!(code, 0, "{out}");
        assert!(
            out.starts_with("Film base: 0.6000 0.3000 0.1500\n"),
            "{out}"
        );
        assert!(out.contains("of green's contrast (measured)\n"), "{out}");
        let saved = out.split("Saved ").nth(1).unwrap();
        let (path, size) = saved.trim_end().split_once(" (").unwrap();
        assert!(path.ends_with("a.tif") && Path::new(path).exists(), "{out}");
        assert_eq!(size, "400 x 200)");
        // what is given is used, and said to be
        let (_, out) = convert(&["--base-rgb=0.5,0.25,0.125", "--layers=0.8,1.3"]);
        assert!(
            out.starts_with("Film base: 0.5000 0.2500 0.1250\n"),
            "{out}"
        );
        assert!(out.contains("Layers: red 0.800, blue 1.300 of green's contrast (given)\n"));
        let greys = [
            "--layers-from=100,120,10,190",
            "--layers-from=300,320,10,190",
        ];
        let (_, out) = convert(&greys);
        assert!(out.contains("of green's contrast (given)\n"), "{out}");
    }

    #[test]
    fn convert_straightens_the_negative_before_the_rotation() {
        // the same size, whichever way it is straightened
        for degrees in ["-45", "-2.5", "0.1", "45"] {
            let (code, out) = convert(&["--base-rgb=0.6,0.3,0.15", "--angle", degrees]);
            assert_eq!(code, 0, "{degrees}: {out}");
            assert!(out.ends_with("(400 x 200)\n"), "{degrees}: {out}");
        }
        let (code, out) = convert(&["--angle=1.5", "--rotate=90", "--base-rgb=0.6,0.3,0.15"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.ends_with("(200 x 400)\n"), "{out}");
    }

    #[test]
    fn convert_turns_the_positive_as_asked() {
        for (degrees, size) in [
            ("0", "400 x 200"),
            ("90", "200 x 400"),
            ("180", "400 x 200"),
            ("270", "200 x 400"),
        ] {
            let (code, out) = convert(&["--base=5,35,10,190", "--rotate", degrees]);
            assert_eq!(code, 0, "{degrees}: {out}");
            assert!(out.ends_with(&format!("({size})\n")), "{degrees}: {out}");
        }
    }

    #[test]
    fn the_backlash_given_is_the_one_a_scan_takes_up() {
        // the frame starts past the middle: centering it moves the film back, past it by
        // the backlash, then forwards by as much
        let rig = Rig::new(RigSpec {
            start_offset_px: 60.0,
            ..Default::default()
        });
        let (dir, cal) = calibrated();
        let out = dir.to_str().unwrap();
        let args = ["--backlash", "50", "scan", "35mm", "1", "--out", out];
        assert_eq!(run(&rig, &cal, &args, "").0, 0);
        let moves = rig.state().moves.clone();
        assert!(moves.contains(&50) && !moves.contains(&30), "{moves:?}");
    }

    #[test]
    fn convert_needs_no_scanner_and_says_what_it_cannot_read() {
        let rig = Rig::new(RigSpec::default());
        let dir = tmp_dir();
        let not_raw = dir.join("frame.RAF");
        std::fs::write(&not_raw, b"not a picture").unwrap();
        let (code, out) = run(
            &rig,
            &dir.join("c.json"),
            &["convert", not_raw.to_str().unwrap()],
            "",
        );
        assert_eq!(code, 1);
        assert!(
            out.contains("Can't read") && out.contains("frame.RAF"),
            "{out}"
        );
        assert!(!dir.join("frame.tif").exists());
        assert!(rig.state().events.is_empty());
        // the two clippings are taken: the file is what stops it, not the arguments
        let clipped = [
            "convert",
            not_raw.to_str().unwrap(),
            "--clip-shadows",
            "0.2",
            "--clip-highlights",
            "0.01",
        ];
        assert_eq!(run(&rig, &dir.join("c.json"), &clipped, "").0, 1);
        let adjusted = [
            "convert",
            not_raw.to_str().unwrap(),
            "--black-point=0.1",
            "--white-point=-0.1",
            "--shadow-warmth=0.3",
            "--shadow-tint=-0.3",
            "--highlight-warmth=-0.2",
            "--highlight-tint=0.2",
            "--warmth=0.2",
            "--tint=-0.2",
            "--saturation=-1",
            "--contrast=0.4",
            "--brightness=1",
            "--exposure=-0.5",
            "--curve=0:0,0.25:0.2,0.75:0.8,1:1",
            "--curve-red=0:0,0.5:0.55,1:1",
            "--curve-green=0.1:0,0.9:1",
            "--curve-blue=0:0.05,0.5:0.45,1:1",
            "--layers=0.8,1.3",
            "--black-and-white",
            "--rotate=90",
        ];
        assert_eq!(run(&rig, &dir.join("c.json"), &adjusted, "").0, 1);
        let greys = [
            "convert",
            not_raw.to_str().unwrap(),
            "--layers-from=10,20,10,20",
            "--layers-from=30,40,10,20",
            "--grey-at=50,60,10,20",
        ];
        assert_eq!(run(&rig, &dir.join("c.json"), &greys, "").0, 1);
        for args in [
            &["convert"][..],
            &["convert", "a.raf", "--base", "1,2,3"],
            &["convert", "a.raf", "--look", "print"],
            &["convert", "a.raf", "--clip", "0.1"],
            &["convert", "a.raf", "--brightness", "3"],
            &["convert", "a.raf", "--warmth", "warm"],
            &["convert", "a.raf", "--curve", "0.5,0.6"],
            &["convert", "a.raf", "--curve", "0:0,0.5:1.6"],
            &["convert", "a.raf", "--curve", "0.5:0.6"],
            &["convert", "a.raf", "--layers", "0.8"],
            &["convert", "a.raf", "--layers", "0,1.2"],
            &[
                "convert",
                "a.raf",
                "--layers=0.8,1.2",
                "--layers-from=1,2,3,4",
            ],
            &["convert", "a.raf", "--warmth=0.2", "--grey-at=1,2,3,4"],
            &["convert", "a.raf", "--rotate", "45"],
            &["convert", "a.raf", "--angle", "45.1"],
            &["convert", "a.raf", "--angle", "-46"],
            &["convert", "a.raf", "--angle", "level"],
            &[
                "convert",
                "a.raf",
                "--base",
                "1,2,3,4",
                "--base-rgb",
                "0.2,0.3,0.1",
            ],
        ] {
            assert_eq!(run(&rig, &dir.join("c.json"), args, "").0, 2, "{args:?}");
        }
    }

    #[test]
    fn bad_arguments_exit_2() {
        let rig = Rig::new(RigSpec::default());
        let cal = tmp_dir().join("c.json");
        for args in [
            &["scan", "110", "3"][..],
            &["--polarity", "sepia", "preview"],
            &["scan", "35mm"],
            &["defrost"],
            &["calibrate", "--steps", "0"],
            &["calibrate", "--steps=-200"],
            &["calibrate", "--steps", "3001"],
            &["calibrate", "--steps", "1.5"],
            &["--backlash=-1", "calibrate"],
            &["calibrate", "--backlash", "1001"],
        ] {
            assert_eq!(run(&rig, &cal, args, "").0, 2, "{args:?}");
        }
        for (args, says) in [
            (
                &["calibrate", "--steps=-200"][..],
                "give a whole number from 1 to 3000",
            ),
            (
                &["calibrate", "--backlash", "5000"],
                "give a whole number from 0 to 1000",
            ),
        ] {
            let argv = std::iter::once("rollscan").chain(args.iter().copied());
            let err = Args::try_parse_from(argv).err().unwrap().to_string();
            assert!(err.contains(says), "{err}");
        }
        assert_eq!(run(&rig, &cal, &["--help"], "").0, 0);
        assert!(rig.state().events.is_empty());
    }

    #[test]
    fn calibrate_refuses_tiny_shift() {
        let cal = tmp_dir().join("c.json");
        let rig = Rig::new(RigSpec {
            px_per_step: 0.0,
            ..Default::default()
        });
        let (code, out) = run(&rig, &cal, &["calibrate"], "");
        assert_eq!(code, 1);
        assert!(
            out.starts_with("The picture only moved 0.0 px for 200 motor steps."),
            "{out}"
        );
        assert!(!cal.exists());
    }

    #[test]
    fn calibrate_saves_px_per_step_and_frame_width() {
        let cal = tmp_dir().join("c.json");
        let (code, out) = run(&Rig::new(RigSpec::default()), &cal, &["calibrate"], "");
        assert_eq!(code, 0);
        let saved = Calibration::load(&cal).unwrap();
        assert!((saved.px_per_step - 0.5).abs() <= 0.02);
        assert!((saved.frame_width_px.unwrap() - 772.0).abs() <= 4.0);
        assert_eq!(saved.format, None);
        assert!(
            out.starts_with(&format!("Saved {}: 0.5", cal.display())),
            "{out}"
        );
        assert!(
            out.trim_end()
                .ends_with(" px, 0 steps lost at the start of a move, 6 on turning round"),
            "{out}"
        );
    }

    #[test]
    fn calibrate_format_and_steps_flags() {
        let cal = tmp_dir().join("c.json");
        let rig = Rig::new(RigSpec::default());
        assert_eq!(
            run(
                &rig,
                &cal,
                &["calibrate", "--format", "6x6", "--steps", "100"],
                ""
            )
            .0,
            0
        );
        assert_eq!(
            Calibration::load(&cal).unwrap().format.as_deref(),
            Some("6x6")
        );
        assert_eq!(rig.state().moves, [100, 100, 300, -100, -436, 30]); // take up, near, far, back, and home again
    }

    #[test]
    fn scan_runs_with_calibration() {
        let (dir, cal) = calibrated();
        let rig = Rig::new(RigSpec::default());
        let args = [
            "scan",
            "35mm",
            "3",
            "--out",
            dir.to_str().unwrap(),
            "--name",
            "t",
            "--start",
            "4",
        ];
        let (code, out) = run(&rig, &cal, &args, "");
        assert_eq!(code, 0);
        let stems: Vec<_> = rig
            .state()
            .captured
            .iter()
            .map(|(stem, _)| stem.clone())
            .collect();
        assert_eq!(
            stems,
            [dir.join("t_04"), dir.join("t_05"), dir.join("t_06")]
        );
        assert!(out.contains("frame 4: saved t_04.RAF\n"), "{out}");
        assert!(
            out.ends_with(&format!("3 file(s) saved in {}\n", dir.display())),
            "{out}"
        );
    }

    #[test]
    fn scan_asks_when_a_frame_is_not_found() {
        let (dir, cal) = calibrated();
        let args = ["scan", "35mm", "3", "--out", dir.to_str().unwrap()];
        let rig = Rig::new(RigSpec {
            undetectable: &[1],
            ..Default::default()
        });
        let (code, out) = run(&rig, &cal, &args, "\n");
        assert_eq!((code, rig.state().captured.len()), (0, 3));
        assert!(out.contains(
            "Frame 2 not found: line it up with the buttons, then press Enter (q to stop) "
        ));
        for typed in [" Q\n", ""] {
            let dir = tmp_dir();
            let rig = Rig::new(RigSpec {
                undetectable: &[1],
                ..Default::default()
            });
            let (code, out) = run(
                &rig,
                &cal,
                &["scan", "35mm", "3", "--out", dir.to_str().unwrap()],
                typed,
            );
            assert_eq!((code, rig.state().captured.len()), (0, 1), "{typed:?}");
            assert!(
                out.ends_with(&format!("stopped\n1 file(s) saved in {}\n", dir.display())),
                "{out}"
            );
        }
    }

    #[test]
    fn options_can_come_before_or_after_the_command() {
        let (dir, cal) = calibrated();
        let out = dir.to_str().unwrap();
        for args in [
            [
                "--backlash",
                "10",
                "--polarity",
                "negative",
                "scan",
                "35mm",
                "1",
                "--out",
                out,
                "--name",
                "a",
            ],
            [
                "scan",
                "35mm",
                "1",
                "--out",
                out,
                "--name",
                "b",
                "--backlash",
                "10",
                "--polarity",
                "negative",
            ],
        ] {
            assert_eq!(run(&Rig::new(RigSpec::default()), &cal, &args, "").0, 0);
        }
    }

    #[test]
    fn preview_writes_annotated_picture() {
        let dir = tmp_dir();
        let rig = Rig::new(RigSpec::default());
        let png = dir.join("p.png");
        let (code, out) = run(
            &rig,
            &dir.join("missing.json"),
            &["preview", "--out", png.to_str().unwrap()],
            "",
        );
        assert_eq!(code, 0);
        assert_eq!(
            out,
            format!(
                "ok: frame offset +0.0 px, gaps [(83, 126), (898, 1024)] -> {}\n",
                png.display()
            )
        );
        let written = std::fs::read(&png).unwrap();
        assert_eq!(written[..8], *b"\x89PNG\r\n\x1a\n");
        assert_eq!(written[16..24], [0, 0, 4, 0, 0, 0, 3, 0]); // 1024 x 768
        let jpeg = dir.join("p.JPG");
        run(
            &rig,
            &dir.join("missing.json"),
            &["preview", "--out", jpeg.to_str().unwrap()],
            "",
        );
        assert_eq!(std::fs::read(&jpeg).unwrap()[..2], [0xff, 0xd8]);
    }

    #[test]
    fn scan_refuses_to_overwrite() {
        let (dir, cal) = calibrated();
        std::fs::write(dir.join("roll_02.RAF"), b"earlier scan").unwrap();
        let rig = Rig::new(RigSpec::default());
        let (code, out) = run(
            &rig,
            &cal,
            &["scan", "35mm", "3", "--out", dir.to_str().unwrap()],
            "",
        );
        assert_eq!(code, 1);
        assert!(
            out.contains("roll_02.RAF already exists") && out.contains("--start"),
            "{out}"
        );
        assert!(rig.state().captured.is_empty());
        assert_eq!(
            std::fs::read(dir.join("roll_02.RAF")).unwrap(),
            b"earlier scan"
        );
    }

    #[test]
    fn hardware_error_is_reported_not_raised() {
        let (dir, cal) = calibrated();
        let rig = Rig::new(RigSpec::default());
        rig.state().unplugged = true;
        let (code, out) = run(
            &rig,
            &cal,
            &["scan", "35mm", "3", "--out", dir.to_str().unwrap()],
            "",
        );
        assert_eq!(code, 1);
        assert!(
            out.ends_with("Stopped: no answer from the Arduino after M1630\n"),
            "{out}"
        );
    }

    #[test]
    fn a_rig_that_will_not_connect_is_reported() {
        let mut out = Vec::new();
        let mut cli = Cli {
            make_rig: &|port| {
                Err(crate::Error::Arduino(format!(
                    "could not open port {}: no such device",
                    port.unwrap()
                )))
            },
            cal_path: tmp_dir().join("c.json"),
            out: &mut out,
            input: &mut "".as_bytes(),
            run_app: &|_, _| 0,
            load_raw: &raw::load,
        };
        let argv = ["rollscan", "--port", "/dev/ttyUSB7", "preview"].map(String::from);
        assert_eq!(main(argv, &mut cli), 1);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "Stopped: could not open port /dev/ttyUSB7: no such device\n"
        );
    }

    #[test]
    fn the_arduino_is_found_when_no_port_is_given() {
        let port = |device: &str, is_arduino| Port {
            device: device.into(),
            description: String::new(),
            is_arduino,
        };
        let ports = || vec![port("COM1", false), port("COM4", true)];
        assert_eq!(arduino_port(None, ports()).unwrap(), "COM4");
        assert_eq!(arduino_port(Some("COM7"), ports()).unwrap(), "COM7");
        assert!(arduino_port(None, vec![port("COM1", false)]).is_err());
    }

    #[test]
    fn the_app_opens_with_no_command_or_app_and_the_old_browser_flags_are_refused() {
        let calls = RefCell::new(Vec::new());
        let run_app = |port, simulated| {
            calls.borrow_mut().push((port, simulated));
            0
        };
        let mut cli = Cli {
            make_rig: &|_| panic!("the app connects by itself"),
            cal_path: PathBuf::new(),
            out: &mut Vec::new(),
            input: &mut "".as_bytes(),
            run_app: &run_app,
            load_raw: &raw::load,
        };
        let run = |cli: &mut Cli, args: &[&str]| {
            let argv = ["rollscan"].iter().chain(args).map(|a| a.to_string());
            main(argv, cli)
        };
        assert_eq!(run(&mut cli, &[]), 0);
        assert_eq!(run(&mut cli, &["app", "--listen-port", "9999"]), 0);
        assert_eq!(run(&mut cli, &["--no-window"]), 2);
        assert_eq!(run(&mut cli, &["app", "--no-browser"]), 2);
        assert_eq!(*calls.borrow(), [(8765, false), (9999, false)]);
    }
}

//! The film scanner app: an Arduino advances the film, a tethered camera photographs each
//! frame, and every frame is centered by finding the gaps between frames in the picture.
pub mod app;
pub mod arduino;
pub mod camera;
pub mod centering;
pub mod cli;
pub mod darkroom;
pub mod detect;
pub mod devices;
pub mod files;
pub mod formats;
pub mod image;
pub mod log;
pub mod negative;
pub mod operations;
pub mod process;
pub mod raw;
pub mod rollnote;
pub mod session;
pub mod settings;
pub mod updates;
pub mod winusb;

// The tests' simulated scanner, which `--simulated` runs the app against.
#[cfg(any(test, feature = "simulated"))]
pub mod testing;

use std::fmt;

/// A grayscale picture, values 0..1, rows top to bottom. The film runs along x.
#[derive(Clone, Debug, PartialEq)]
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub px: Vec<f32>,
}

impl Gray {
    pub fn row(&self, y: usize) -> &[f32] {
        &self.px[y * self.w..(y + 1) * self.w]
    }
}

#[derive(Debug)]
pub enum Error {
    Arduino(String),
    Camera(String),
    Calibration(String),
    /// A setting or a request that makes no sense; the message says what to change.
    Invalid(String),
    Io(std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Arduino(m) | Error::Camera(m) | Error::Calibration(m) | Error::Invalid(m) => {
                f.write_str(m)
            }
            Error::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

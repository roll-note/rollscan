//! The camera, as the rest of the app sees it.
use std::path::{Path, PathBuf};

use crate::{Gray, Result};

pub trait Camera {
    /// A picture of the film as it sits now, to find the frame in.
    fn preview(&mut self) -> Result<Gray>;
    /// Save the frame as `<stem>.<extension>`, one file per format the camera writes.
    fn capture(&mut self, stem: &Path) -> Result<Vec<PathBuf>>;
}

//! The app's log file: a line when it starts, and what went wrong when something does.
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use crate::session::iso_utc;
use crate::settings::{config_dir, home};

pub struct Log(Option<Mutex<File>>);

impl Log {
    /// Appends to `path`, or goes nowhere without one (or if the file can't be opened).
    pub fn to(path: Option<&Path>) -> Log {
        let open = |path: &Path| {
            std::fs::create_dir_all(path.parent()?).ok()?;
            File::options().create(true).append(true).open(path).ok()
        };
        Log(path.and_then(open).map(Mutex::new))
    }

    /// From here on, a bug that stops a thread is written down before it does.
    pub fn catch_panics(self: &Arc<Self>) {
        let (log, usual) = (self.clone(), std::panic::take_hook());
        std::panic::set_hook(Box::new(move |panic| {
            log.write("ERROR", &panic.to_string().replace('\n', " "));
            usual(panic);
        }));
    }

    pub fn write(&self, level: &str, message: &str) {
        if let Some(file) = &self.0 {
            let mut file = file
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = writeln!(
                file,
                "{} {level} rollscan: {message}",
                iso_utc(SystemTime::now())
            );
        }
    }
}

/// `~/.local/state/rollscan/app.log`, `~/Library/Logs/rollscan.log` on macOS, or
/// `%APPDATA%\rollscan\app.log` on Windows, next to the settings: `%LOCALAPPDATA%\Rollscan`
/// is where the app itself is installed.
pub fn default_log_path() -> PathBuf {
    if cfg!(windows) {
        config_dir().join("app.log")
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Logs").join("rollscan.log")
    } else {
        home()
            .join(".local")
            .join("state")
            .join("rollscan")
            .join("app.log")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::tmp_dir;

    #[test]
    fn lines_are_appended_with_their_level_and_nothing_is_written_without_a_file() {
        let path = tmp_dir().join("logs").join("app.log");
        let log = Log::to(Some(&path));
        log.write("INFO", "started");
        log.write("ERROR", "the camera went away");
        let written = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<_> = written.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with(" INFO rollscan: started"), "{written}");
        assert!(lines[1].ends_with(" ERROR rollscan: the camera went away"));
        Log::to(None).write("INFO", "nowhere");
    }
}

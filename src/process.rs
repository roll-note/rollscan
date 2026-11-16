//! Running the command-line tools the app leans on (gphoto2, and wslpath under WSL2).
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub struct Output {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

/// Runs a command, or stands in for one in tests. With a time limit, a command still
/// running when it is up is an error.
pub type Runner = dyn Fn(&[&str], Option<Duration>) -> io::Result<Output> + Send + Sync;

/// Where commands are looked for. An app opened from the Finder on macOS doesn't get the
/// PATH a terminal has, so Homebrew's folders (where gphoto2 is) are put in front.
fn search_path(path: Option<OsString>, macos: bool) -> Option<OsString> {
    if !macos {
        return path;
    }
    let mut folders = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    folders.extend(path.iter().flat_map(std::env::split_paths));
    std::env::join_paths(folders).ok()
}

/// A list of folders (PATH, LD_LIBRARY_PATH) without the ones inside `appdir`.
fn outside(folders: OsString, appdir: &Path) -> OsString {
    let kept = std::env::split_paths(&folders).filter(|folder| !folder.starts_with(appdir));
    std::env::join_paths(kept).unwrap_or(folders)
}

/// A command as the app starts every one of them: found where the user's own would be,
/// and using the system's libraries.
///
/// An AppImage runs with its own folders of programs and libraries in front of the
/// system's. That is for the app alone: gphoto2 or the file manager must not load them.
pub fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    let appdir = std::env::var_os("APPDIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from);
    let system = |name: &str| {
        let folders = std::env::var_os(name)?;
        Some(
            appdir
                .as_deref()
                .map_or(folders.clone(), |appdir| outside(folders, appdir)),
        )
    };
    if let Some(path) = search_path(system("PATH"), cfg!(target_os = "macos")) {
        command.env("PATH", path);
    }
    match system("LD_LIBRARY_PATH") {
        Some(folders) if !folders.is_empty() => command.env("LD_LIBRARY_PATH", folders),
        _ => command.env_remove("LD_LIBRARY_PATH"),
    };
    command
}

pub fn run(argv: &[&str], timeout: Option<Duration>) -> io::Result<Output> {
    run_in(None, argv, timeout)
}

/// Runs a command started in `folder` (or where the app itself was started).
pub fn run_in(
    folder: Option<&Path>,
    argv: &[&str],
    timeout: Option<Duration>,
) -> io::Result<Output> {
    let mut command = command(argv[0]);
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    let mut child = command
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // Read both pipes while it runs: a full pipe would stall the command.
    fn collect(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).into_owned()
        })
    }
    let (stdout, stderr) = (collect(child.stdout.take()), collect(child.stderr.take()));
    let status = match timeout {
        None => child.wait()?,
        Some(limit) => {
            let deadline = Instant::now() + limit;
            loop {
                if let Some(status) = child.try_wait()? {
                    break status;
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let message = format!("{} took more than {} s", argv[0], limit.as_secs());
                    return Err(io::Error::new(io::ErrorKind::TimedOut, message));
                }
                thread::sleep(Duration::from_millis(20));
            }
        }
    };
    Ok(Output {
        code: status.code(),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn captures_output_and_exit_code() {
        let out = run(&["sh", "-c", "echo out; echo err >&2; exit 3"], None).unwrap();
        assert_eq!(
            (out.code, out.stdout.as_str(), out.stderr.as_str()),
            (Some(3), "out\n", "err\n")
        );
        assert!(!out.ok());
    }

    #[test]
    fn a_command_that_takes_too_long_is_stopped() {
        let started = Instant::now();
        let err = run(&["sleep", "5"], Some(Duration::from_millis(100)))
            .err()
            .unwrap();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_command_can_be_started_in_a_folder() {
        let folder = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let out = run_in(Some(&folder), &["pwd"], None).unwrap();
        assert_eq!(Path::new(out.stdout.trim()), folder);
    }

    #[test]
    fn an_appimage_keeps_its_folders_to_itself() {
        let appdir = Path::new("/tmp/.mount_Film");
        let folders =
            OsString::from("/tmp/.mount_Film/usr/lib/:/tmp/.mount_Film/lib/:/opt/lib:/usr/lib");
        assert_eq!(outside(folders, appdir), "/opt/lib:/usr/lib");
        assert_eq!(outside("/tmp/.mount_Film/usr/lib/".into(), appdir), "");
        assert_eq!(outside("/usr/bin:/bin".into(), appdir), "/usr/bin:/bin");
    }

    #[test]
    fn homebrew_is_searched_first_on_macos() {
        let path = Some(OsString::from("/usr/bin:/bin"));
        assert_eq!(search_path(path.clone(), false), path);
        assert_eq!(
            search_path(path, true).unwrap(),
            "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"
        );
        assert_eq!(
            search_path(None, true).unwrap(),
            "/opt/homebrew/bin:/usr/local/bin"
        );
    }

    #[test]
    fn a_missing_command_is_an_error() {
        assert!(run(&["film-scanner-no-such-command"], None).is_err());
    }
}

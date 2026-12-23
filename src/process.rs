//! Running the command-line tools the app leans on (gphoto2, and PowerShell on Windows).
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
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

/// Where commands are looked for: `first`, then the PATH.
fn search_path(path: Option<OsString>, first: &[PathBuf]) -> Option<OsString> {
    if first.is_empty() {
        return path;
    }
    let mut folders = first.to_vec();
    folders.extend(path.iter().flat_map(std::env::split_paths));
    std::env::join_paths(folders).ok()
}

/// The folders looked in before the PATH. An app opened from the Finder on macOS doesn't
/// get the PATH a terminal has, so Homebrew's folders (where gphoto2 is) go first. On
/// Windows, the tools that come with the app do.
fn searched_first(tools: Option<&Path>) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        return vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ];
    }
    tools.into_iter().map(Path::to_path_buf).collect()
}

/// On Windows, the `tools` folder next to the app: gphoto2 with its libraries and its
/// drivers for cameras (`camlibs`) and ports (`iolibs`), and wdi-simple. None elsewhere,
/// or when the app wasn't installed (`cargo run`).
pub fn bundled_tools() -> Option<&'static Path> {
    static TOOLS: std::sync::LazyLock<Option<PathBuf>> = std::sync::LazyLock::new(|| {
        if !cfg!(windows) {
            return None;
        }
        let tools = std::env::current_exe().ok()?.parent()?.join("tools");
        tools.join("gphoto2.exe").is_file().then_some(tools)
    });
    TOOLS.as_deref()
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
///
/// gphoto2 is asked to speak English whatever the user's language: the app reads what it
/// says.
///
/// On Windows the commands are console programs: without CREATE_NO_WINDOW, each one
/// would flash a console window over the app.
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
    let tools = bundled_tools();
    if let Some(path) = search_path(system("PATH"), &searched_first(tools)) {
        command.env("PATH", path);
    }
    if let Some(tools) = tools {
        // libgphoto2 looks for these where it was built (MSYS2's folders), not next to it
        command
            .env("CAMLIBS", tools.join("camlibs"))
            .env("IOLIBS", tools.join("iolibs"));
    }
    if program == "gphoto2" {
        command.env("LC_ALL", "C").env_remove("LANGUAGE");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    match library_path(system("LD_LIBRARY_PATH")) {
        Some(folders) => command.env("LD_LIBRARY_PATH", folders),
        None => command.env_remove("LD_LIBRARY_PATH"),
    };
    command
}

/// The libraries a command is given: the system's folders, or none at all when there are
/// none, rather than an empty list.
fn library_path(folders: Option<OsString>) -> Option<OsString> {
    folders.filter(|folders| !folders.is_empty())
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

/// A command that stays running and is talked to line by line (gphoto2's shell).
pub trait Talk: Send {
    /// Sends one line.
    fn say(&mut self, line: &str) -> io::Result<()>;
    /// The next line it wrote, on either of its outputs. `None` when none came in time;
    /// an `UnexpectedEof` error once it has ended and everything it wrote has been read.
    fn hear(&mut self, timeout: Duration) -> io::Result<Option<String>>;
    /// Gives it `grace` to end by itself, then ends it. Harmless to call twice.
    fn stop(&mut self, grace: Duration);
}

/// Starts a command to talk to, or stands in for one in tests.
pub type Starter = dyn Fn(&[&str]) -> io::Result<Box<dyn Talk>> + Send + Sync;

struct Talking {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
}

/// Starts a command in `folder` (or where the app itself was started) to talk to.
pub fn talk_in(folder: Option<&Path>, argv: &[&str]) -> io::Result<Box<dyn Talk>> {
    let mut command = command(argv[0]);
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    let mut child = command
        .args(&argv[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (send, lines) = mpsc::channel();
    fn forward(pipe: Option<impl Read + Send + 'static>, to: mpsc::Sender<String>) {
        let Some(pipe) = pipe else { return };
        thread::spawn(move || {
            let mut pipe = BufReader::new(pipe);
            let mut line = Vec::new();
            while matches!(pipe.read_until(b'\n', &mut line), Ok(n) if n > 0) {
                let text = String::from_utf8_lossy(&line);
                if to.send(text.trim_end().to_string()).is_err() {
                    break;
                }
                line.clear();
            }
        });
    }
    forward(child.stdout.take(), send.clone());
    forward(child.stderr.take(), send);
    Ok(Box::new(Talking {
        stdin: child.stdin.take(),
        child,
        lines,
    }))
}

impl Talk for Talking {
    fn say(&mut self, line: &str) -> io::Result<()> {
        let stdin = self.stdin.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        stdin.write_all(format!("{line}\n").as_bytes())?;
        stdin.flush()
    }

    fn hear(&mut self, timeout: Duration) -> io::Result<Option<String>> {
        match self.lines.recv_timeout(timeout) {
            Ok(line) => Ok(Some(line)),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(io::ErrorKind::UnexpectedEof.into()),
        }
    }

    fn stop(&mut self, grace: Duration) {
        self.stdin = None; // end of input: a shell ends by itself on that
        let deadline = Instant::now() + grace;
        while matches!(self.child.try_wait(), Ok(None)) {
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.wait();
    }
}

impl Drop for Talking {
    fn drop(&mut self) {
        self.stop(Duration::ZERO);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_running_command_is_talked_to_line_by_line() {
        let mut sh = talk_in(None, &["sh", "-c", "read a; echo got $a; echo err >&2"]).unwrap();
        assert_eq!(sh.hear(Duration::from_millis(50)).unwrap(), None); // waiting for us
        sh.say("x").unwrap();
        let mut heard = vec![
            sh.hear(Duration::from_secs(5)).unwrap().unwrap(),
            sh.hear(Duration::from_secs(5)).unwrap().unwrap(),
        ];
        heard.sort();
        assert_eq!(heard, ["err", "got x"]);
        let ended = sh.hear(Duration::from_secs(5)).unwrap_err();
        assert_eq!(ended.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn a_command_that_will_not_end_is_stopped() {
        let mut sleep = talk_in(None, &["sleep", "30"]).unwrap();
        let started = Instant::now();
        sleep.stop(Duration::from_millis(100));
        sleep.stop(Duration::from_millis(100)); // twice is harmless
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(sleep.say("anything").is_err());
    }

    #[test]
    fn a_command_that_ends_within_its_time_is_left_to_end() {
        let out = run(
            &["sh", "-c", "sleep 0.2; echo done"],
            Some(Duration::from_secs(10)),
        );
        assert_eq!(out.unwrap().stdout, "done\n");
    }

    #[test]
    fn a_command_stopped_is_given_its_grace_to_end_by_itself() {
        // it ends on its own once its input ends, a little after: given 10 s, it does
        let done = crate::testing::tmp_dir().join("ended");
        let script = format!("cat >/dev/null; sleep 0.2; touch {}", done.display());
        let mut sh = talk_in(None, &["sh", "-c", &script]).unwrap();
        sh.stop(Duration::from_secs(10));
        assert!(done.exists(), "killed before it could end");
    }

    #[test]
    fn a_command_let_go_of_is_stopped() {
        let pid_file = crate::testing::tmp_dir().join("pid");
        let script = format!("echo $$ > {}; exec sleep 30", pid_file.display());
        let sh = talk_in(None, &["sh", "-c", &script]).unwrap();
        let started = Instant::now();
        let pid = loop {
            if let Some(pid) = std::fs::read_to_string(&pid_file)
                .ok()
                .filter(|pid| pid.ends_with('\n'))
            {
                break pid.trim().to_string();
            }
            assert!(started.elapsed() < Duration::from_secs(5), "never started");
            thread::sleep(Duration::from_millis(10));
        };
        drop(sh);
        let alive = |pid: &str| run(&["kill", "-0", pid], None).unwrap().ok();
        let still_running = alive(&pid);
        if still_running {
            let _ = run(&["kill", &pid], None);
        }
        assert!(!still_running, "still running after it was let go of");
    }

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
    fn folders_searched_first_go_in_front_of_the_path() {
        let path = Some(OsString::from("/usr/bin:/bin"));
        assert_eq!(search_path(path.clone(), &[]), path);
        let homebrew = ["/opt/homebrew/bin".into(), "/usr/local/bin".into()];
        assert_eq!(
            search_path(path, &homebrew).unwrap(),
            "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"
        );
        assert_eq!(
            search_path(None, &homebrew).unwrap(),
            "/opt/homebrew/bin:/usr/local/bin"
        );
    }

    #[test]
    fn the_tools_folder_is_searched_first_and_an_empty_library_path_is_none() {
        if !cfg!(target_os = "macos") {
            let tools = Path::new("/opt/rollscan/tools");
            assert_eq!(searched_first(Some(tools)), [tools.to_path_buf()]);
            assert!(searched_first(None).is_empty());
        }
        assert_eq!(library_path(None), None);
        assert_eq!(library_path(Some("".into())), None);
        assert_eq!(
            library_path(Some("/usr/lib".into())),
            Some("/usr/lib".into())
        );
    }

    #[test]
    fn gphoto2_alone_is_asked_to_speak_english() {
        let set = |program: &str, name: &str| {
            command(program)
                .get_envs()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.map(|v| v.to_os_string()))
        };
        assert_eq!(set("gphoto2", "LC_ALL"), Some(Some("C".into())));
        assert_eq!(set("gphoto2", "LANGUAGE"), Some(None)); // removed
        assert_eq!(set("xdg-open", "LC_ALL"), None); // left as it is
        assert_eq!(set("xdg-open", "LANGUAGE"), None);
    }

    #[test]
    fn a_missing_command_is_an_error() {
        assert!(run(&["rollscan-no-such-command"], None).is_err());
    }
}

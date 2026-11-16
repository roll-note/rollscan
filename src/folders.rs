//! Choosing the scans folder from a web page, which can't use the system's folder picker.
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::process::Runner;
use crate::settings::expand_user;
use crate::{Error, Result};

/// The folders in a folder, hidden ones left out: `{path, parent, folders}`.
pub fn list_folders(path: &Path) -> Result<Value> {
    let path = std::fs::canonicalize(path)?;
    let mut folders: Vec<String> = std::fs::read_dir(&path)?
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    folders.sort();
    Ok(json!({ "path": path, "parent": path.parent(), "folders": folders }))
}

pub fn create_folder(parent: &Path, name: &str) -> Result<PathBuf> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(Error::Invalid(
            "a folder name can't be empty or contain / or \\".into(),
        ));
    }
    let new = parent.join(name);
    if !new.is_dir() {
        std::fs::create_dir(&new)?;
    }
    Ok(new)
}

/// C:\... or \\server\share\...
fn is_windows_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.starts_with("\\\\")
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

/// A path typed by the user. Under WSL2, a Windows path (C:\...) is translated.
pub fn to_local_path(text: &str, wsl: bool, runner: &Runner) -> Result<PathBuf> {
    let text = text.trim();
    if wsl && is_windows_path(text) {
        let out = runner(&["wslpath", "-u", text], Some(Duration::from_secs(10)))?;
        return Ok(PathBuf::from(out.stdout.trim()));
    }
    Ok(expand_user(text))
}

/// The command that shows a folder in the system's file manager.
pub fn open_folder_command(
    path: &Path,
    macos: bool,
    wsl: bool,
    runner: &Runner,
) -> Result<Vec<String>> {
    let path = path.to_string_lossy().into_owned();
    Ok(if wsl {
        let out = runner(&["wslpath", "-w", &path], Some(Duration::from_secs(10)))?;
        vec!["explorer.exe".into(), out.stdout.trim().into()]
    } else if macos {
        vec!["open".into(), path]
    } else {
        vec!["xdg-open".into(), path]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::Output;
    use crate::settings::home;
    use crate::testing::tmp_dir;

    fn prints(
        stdout: &'static str,
    ) -> impl Fn(&[&str], Option<Duration>) -> std::io::Result<Output> {
        move |argv, _| {
            assert_eq!(argv[0], "wslpath");
            Ok(Output {
                code: Some(0),
                stdout: stdout.into(),
                stderr: String::new(),
            })
        }
    }

    fn no_command(_: &[&str], _: Option<Duration>) -> std::io::Result<Output> {
        panic!("no command should be run")
    }

    #[test]
    fn list_folders_hides_dotfiles_and_files() {
        let dir = std::fs::canonicalize(tmp_dir()).unwrap();
        for name in ["b", "a", ".hidden"] {
            std::fs::create_dir(dir.join(name)).unwrap();
        }
        std::fs::write(dir.join("file.txt"), "x").unwrap();
        let listing = list_folders(&dir.join("a").join("..")).unwrap();
        assert_eq!(
            listing,
            json!({ "path": dir, "parent": dir.parent(), "folders": ["a", "b"] })
        );
        assert_eq!(list_folders(Path::new("/")).unwrap()["parent"], Value::Null);
        assert!(list_folders(&dir.join("missing")).is_err());
    }

    #[test]
    fn create_folder_makes_it_once() {
        let dir = tmp_dir();
        assert_eq!(
            create_folder(&dir, " Roll 42 ").unwrap(),
            dir.join("Roll 42")
        );
        assert!(dir.join("Roll 42").is_dir());
        assert_eq!(create_folder(&dir, "Roll 42").unwrap(), dir.join("Roll 42"));
        assert!(create_folder(&dir.join("missing"), "x").is_err());
    }

    #[test]
    fn create_folder_rejects_bad_names() {
        for name in ["", "..", "a/b", ".", "a\\b", "  "] {
            let err = create_folder(&tmp_dir(), name).unwrap_err();
            assert!(matches!(err, Error::Invalid(_)), "{name:?}");
        }
    }

    #[test]
    fn home_is_expanded() {
        assert_eq!(
            to_local_path(" ~/scans ", false, &no_command).unwrap(),
            home().join("scans")
        );
        assert_eq!(
            to_local_path("C:\\Users\\e", false, &no_command).unwrap(),
            Path::new("C:\\Users\\e")
        );
        assert_eq!(
            to_local_path("/mnt/c/x", true, &no_command).unwrap(),
            Path::new("/mnt/c/x")
        );
    }

    #[test]
    fn windows_path_translated_under_wsl() {
        let translated = to_local_path(
            "C:\\Users\\e\\Pictures",
            true,
            &prints("/mnt/c/Users/e/Pictures\n"),
        );
        assert_eq!(translated.unwrap(), Path::new("/mnt/c/Users/e/Pictures"));
        let share = to_local_path("\\\\nas\\scans", true, &prints("/mnt/nas\n"));
        assert_eq!(share.unwrap(), Path::new("/mnt/nas"));
    }

    #[test]
    fn open_folder_command_per_platform() {
        let path = Path::new("/home/e/scans");
        assert_eq!(
            open_folder_command(path, false, false, &no_command).unwrap(),
            ["xdg-open", "/home/e/scans"]
        );
        assert_eq!(
            open_folder_command(path, true, false, &no_command).unwrap(),
            ["open", "/home/e/scans"]
        );
        assert_eq!(
            open_folder_command(path, false, true, &prints("C:\\x\n")).unwrap(),
            ["explorer.exe", "C:\\x"]
        );
    }
}

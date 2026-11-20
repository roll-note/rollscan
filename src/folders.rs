//! Choosing the scans folder from a web page, which can't use the system's folder picker.
use std::fs::DirEntry;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::{Error, Result};

/// The folders in a folder, hidden ones left out: `{path, parent, folders, roots}`. At
/// the top of a Windows drive, `roots` are the other drives to go to.
pub fn list_folders(path: &Path) -> Result<Value> {
    // dunce: plain C:\... on Windows, not the \\?\C:\... the page would show
    let path = dunce::canonicalize(path)?;
    let mut folders: Vec<String> = std::fs::read_dir(&path)?
        .flatten()
        .filter(|entry| entry.path().is_dir() && !is_hidden(entry))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    folders.sort();
    let roots: Vec<PathBuf> = match path.parent() {
        None => drives().into_iter().filter(|d| *d != path).collect(),
        Some(_) => Vec::new(),
    };
    Ok(json!({ "path": path, "parent": path.parent(), "folders": folders, "roots": roots }))
}

/// Hidden by Windows (AppData, System Volume Information...). Elsewhere, only a leading
/// dot hides a folder.
fn is_hidden(entry: &DirEntry) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        entry
            .metadata()
            .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
    }
    #[cfg(not(windows))]
    {
        let _ = entry;
        false
    }
}

/// The drives Windows has (C:\, D:\...), floppy letters left out. None elsewhere.
fn drives() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    ('C'..='Z')
        .map(|letter| PathBuf::from(format!("{letter}:\\")))
        .filter(|drive| drive.is_dir())
        .collect()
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

/// The command that shows a folder in the file manager of `os` (`std::env::consts::OS`).
pub fn open_folder_command(path: &Path, os: &str) -> Vec<String> {
    let program = match os {
        "windows" => "explorer.exe",
        "macos" => "open",
        _ => "xdg-open",
    };
    vec![program.into(), path.to_string_lossy().into_owned()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::tmp_dir;

    #[test]
    fn list_folders_hides_dotfiles_and_files() {
        let dir = dunce::canonicalize(tmp_dir()).unwrap();
        for name in ["b", "a", ".hidden"] {
            std::fs::create_dir(dir.join(name)).unwrap();
        }
        std::fs::write(dir.join("file.txt"), "x").unwrap();
        let listing = list_folders(&dir.join("a").join("..")).unwrap();
        assert_eq!(
            listing,
            json!({ "path": dir, "parent": dir.parent(), "folders": ["a", "b"], "roots": [] })
        );
        assert_eq!(list_folders(Path::new("/")).unwrap()["parent"], Value::Null);
        assert!(list_folders(&dir.join("missing")).is_err());
    }

    #[test]
    #[cfg(windows)]
    fn windows_paths_are_shown_plainly_and_other_drives_reached_from_the_top() {
        let listing = list_folders(&std::env::temp_dir()).unwrap();
        assert!(!listing["path"].as_str().unwrap().starts_with(r"\\?\"));
        let top = list_folders(Path::new("C:\\")).unwrap();
        assert_eq!(top["path"], "C:\\");
        let roots = top["roots"].as_array().unwrap();
        assert!(roots.iter().all(|root| *root != "C:\\"));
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
    fn open_folder_command_per_platform() {
        let path = Path::new("/home/e/scans");
        assert_eq!(
            open_folder_command(path, "linux"),
            ["xdg-open", "/home/e/scans"]
        );
        assert_eq!(open_folder_command(path, "macos"), ["open", "/home/e/scans"]);
        assert_eq!(
            open_folder_command(Path::new("C:\\x"), "windows"),
            ["explorer.exe", "C:\\x"]
        );
    }
}

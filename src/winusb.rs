//! Windows: gphoto2 can only open a camera that uses the WinUSB driver, and Windows gives
//! cameras its own (the one Photos and Explorer use). Finds the cameras still on Windows'
//! driver, and switches one over with wdi-simple, the command-line half of libwdi (the
//! library behind Zadig), which comes with the app.
use std::path::Path;
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::process::{self, Runner};
use crate::{Error, Result};

/// Fujifilm (the only one tried), Canon, Nikon, Sony, Panasonic, OM System/Olympus,
/// Ricoh/Pentax, Leica: a phone or a scanner also shows as a picture device, and is left
/// alone.
const CAMERA_MAKERS: [u16; 8] = [
    0x04CB, 0x04A9, 0x04B0, 0x054C, 0x04DA, 0x07B4, 0x25FB, 0x1A98,
];

/// A plugged-in camera gphoto2 can't open until its driver is switched to WinUSB.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct UsbCamera {
    pub name: String,
    pub vid: u16,
    pub pid: u16,
    /// Its interface, when the camera is one function of a composite device.
    pub interface: Option<u8>,
}

/// Lists the picture devices (USB class 06, what PTP cameras are) plugged in, as JSON:
/// `[{id, name, service}]`, `service` being the driver they use.
const LIST_PICTURE_DEVICES: &str = "$ErrorActionPreference = 'Stop'
$found = @(Get-PnpDevice -PresentOnly | Where-Object {
    $_.InstanceId -like 'USB\\VID_*' -and ($_.CompatibleID -match '^USB\\\\Class_06')
} | ForEach-Object { [pscustomobject]@{ id = $_.InstanceId; name = $_.FriendlyName; service = $_.Service } })
ConvertTo-Json -Compress -InputObject $found";

#[derive(Deserialize)]
struct PictureDevice {
    id: String,
    name: Option<String>,
    service: Option<String>,
}

/// The cameras plugged in that still use Windows' driver. None when Windows can't be
/// asked (and never anywhere but Windows: the caller doesn't ask).
pub fn cameras_needing_driver(runner: &Runner) -> Vec<UsbCamera> {
    let argv = powershell(LIST_PICTURE_DEVICES);
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    match runner(&argv, Some(Duration::from_secs(30))) {
        Ok(out) if out.ok() => needing_driver(&out.stdout),
        _ => Vec::new(),
    }
}

/// The cameras in what LIST_PICTURE_DEVICES printed that aren't on WinUSB yet.
fn needing_driver(listed: &str) -> Vec<UsbCamera> {
    let devices: Vec<PictureDevice> = serde_json::from_str(listed.trim()).unwrap_or_default();
    devices
        .into_iter()
        .filter(|d| {
            !d.service
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case("WinUSB"))
        })
        .filter_map(|d| {
            let (vid, pid, interface) = usb_ids(&d.id)?;
            CAMERA_MAKERS.contains(&vid).then(|| UsbCamera {
                name: d.name.unwrap_or_else(|| "Camera".into()),
                vid,
                pid,
                interface,
            })
        })
        .collect()
}

/// VID, PID and interface of a device instance id: `USB\VID_04CB&PID_02FC[&MI_00]\...`.
fn usb_ids(id: &str) -> Option<(u16, u16, Option<u8>)> {
    let ids = id.get(4..)?.split('\\').next()?; // past "USB\"
    let mut parts = ids.split('&');
    let hex16 =
        |part: Option<&str>, key: &str| u16::from_str_radix(part?.strip_prefix(key)?, 16).ok();
    let vid = hex16(parts.next(), "VID_")?;
    let pid = hex16(parts.next(), "PID_")?;
    let interface = match parts.next() {
        Some(part) => Some(u8::from_str_radix(part.strip_prefix("MI_")?, 16).ok()?),
        None => None,
    };
    Some((vid, pid, interface))
}

/// The arguments for wdi-simple to put WinUSB on `camera`, its files written in `dest`.
fn wdi_arguments(camera: &UsbCamera, dest: &Path) -> Vec<String> {
    // Windows shows the name in the Device Manager; quotes would end the argument early
    let name: String = camera.name.chars().filter(|c| *c != '"').collect();
    let mut args = vec![
        "--name".into(),
        name,
        "--vid".into(),
        format!("0x{:04X}", camera.vid),
        "--pid".into(),
        format!("0x{:04X}", camera.pid),
        "--type".into(),
        "0".into(), // WinUSB
        "--inf".into(),
        "rollscan_camera.inf".into(),
        "--dest".into(),
        dest.to_string_lossy().into_owned(),
    ];
    if let Some(interface) = camera.interface {
        args.extend(["--iid".into(), interface.to_string()]);
    }
    args
}

/// One command line out of arguments, the way Windows programs split it back up.
fn command_line(args: &[String]) -> String {
    let quoted: Vec<String> = args
        .iter()
        .map(|arg| {
            if arg.is_empty() || arg.contains([' ', '\t']) {
                format!("\"{arg}\"")
            } else {
                arg.clone()
            }
        })
        .collect();
    quoted.join(" ")
}

/// Text inside single quotes in PowerShell.
fn ps_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The PowerShell that starts `exe` with administrator rights (Windows asks the user)
/// and exits with its exit code. Refused or failed to start: it says why and exits 1.
fn elevated_script(exe: &Path, args: &[String]) -> String {
    format!(
        "try {{
    $p = Start-Process -FilePath {} -ArgumentList {} -Verb RunAs -Wait -PassThru -WindowStyle Hidden
    exit $p.ExitCode
}} catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}",
        ps_quoted(&exe.to_string_lossy()),
        ps_quoted(&command_line(args)),
    )
}

/// PowerShell running `script`, given encoded so that no quoting can get in the way.
fn powershell(script: &str) -> Vec<String> {
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(utf16);
    [
        "powershell.exe",
        "-NoProfile",
        "-NonInteractive",
        "-EncodedCommand",
    ]
    .map(String::from)
    .into_iter()
    .chain([encoded])
    .collect()
}

/// Switches `camera` to WinUSB. Windows asks the user for administrator rights first.
pub fn install(camera: &UsbCamera, runner: &Runner) -> Result<()> {
    let Some(wdi) = process::bundled_tools().map(|tools| tools.join("wdi-simple.exe")) else {
        return Err(Error::Camera(
            "the tool that sets cameras up isn't installed with the app: switch the \
             camera's driver to WinUSB with Zadig instead"
                .into(),
        ));
    };
    let dest = std::env::temp_dir().join("rollscan-camera-driver");
    let argv = powershell(&elevated_script(&wdi, &wdi_arguments(camera, &dest)));
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    // Windows waits for the user to answer, then installs: minutes, at worst
    let out = runner(&argv, Some(Duration::from_secs(600)))
        .map_err(|e| Error::Camera(format!("couldn't set the camera up: {e}")))?;
    match out.code {
        Some(0) => Ok(()),
        _ if !out.stderr.trim().is_empty() => Err(Error::Camera(format!(
            "the camera wasn't set up: {}",
            out.stderr.trim()
        ))),
        code => Err(Error::Camera(wdi_failure(code))),
    }
}

/// What wdi-simple's exit code (a libwdi error) means for the person setting up.
fn wdi_failure(code: Option<i32>) -> String {
    match code {
        Some(-9) => "Windows is busy installing another driver: try again in a minute".into(),
        Some(-14) => "the camera wasn't set up: it was cancelled".into(),
        Some(-4) => "the camera was unplugged before it was set up".into(),
        Some(code) => format!("the camera wasn't set up (libwdi error {code})"),
        None => "the camera wasn't set up: the installer was stopped".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cameras_on_windows_driver_are_found_and_others_left_alone() {
        let listed = r#"[
            {"id":"USB\\VID_04CB&PID_02FC\\5&1A2B","name":"X-T5","service":"WUDFWpdMtp"},
            {"id":"USB\\VID_04A9&PID_32D4&MI_00\\6&3C4D","name":"Canon EOS R6","service":null},
            {"id":"USB\\VID_04CB&PID_02FD\\5&9F","name":"X-H2","service":"WinUsb"},
            {"id":"USB\\VID_18D1&PID_4EE1\\0123","name":"Pixel 8","service":"WUDFWpdMtp"}
        ]"#;
        assert_eq!(
            needing_driver(listed),
            [
                UsbCamera {
                    name: "X-T5".into(),
                    vid: 0x04CB,
                    pid: 0x02FC,
                    interface: None
                },
                UsbCamera {
                    name: "Canon EOS R6".into(),
                    vid: 0x04A9,
                    pid: 0x32D4,
                    interface: Some(0)
                },
            ]
        );
    }

    #[test]
    fn nothing_found_when_windows_lists_nothing_readable() {
        assert!(needing_driver("[]").is_empty());
        assert!(needing_driver("").is_empty());
        assert!(
            needing_driver(r#"[{"id":"USB\\ROOT_HUB30\\4&1","name":"Hub","service":"USBHUB3"}]"#)
                .is_empty()
        );
    }

    #[test]
    fn wdi_simple_is_told_which_camera_and_where_its_files_go() {
        let camera = UsbCamera {
            name: "FUJIFILM \"X-T5\"".into(),
            vid: 0x04CB,
            pid: 0x2FC,
            interface: Some(1),
        };
        let args = wdi_arguments(
            &camera,
            Path::new("C:\\Users\\Jo Doe\\AppData\\Local\\Temp\\rollscan-camera-driver"),
        );
        assert_eq!(
            command_line(&args),
            "--name \"FUJIFILM X-T5\" --vid 0x04CB --pid 0x02FC --type 0 --inf rollscan_camera.inf \
             --dest \"C:\\Users\\Jo Doe\\AppData\\Local\\Temp\\rollscan-camera-driver\" --iid 1"
        );
    }

    #[test]
    fn single_quotes_in_paths_dont_end_the_powershell_string() {
        let script = elevated_script(
            Path::new("C:\\Users\\O'Neil\\wdi-simple.exe"),
            &["--type".into(), "0".into()],
        );
        assert!(script.contains("-FilePath 'C:\\Users\\O''Neil\\wdi-simple.exe'"));
        assert!(script.contains("-ArgumentList '--type 0'"));
    }

    #[test]
    fn powershell_is_given_the_script_as_utf16_base64() {
        let argv = powershell("exit 3");
        assert_eq!(
            argv[..4],
            [
                "powershell.exe",
                "-NoProfile",
                "-NonInteractive",
                "-EncodedCommand"
            ]
        );
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&argv[4])
            .unwrap();
        let utf16: Vec<u16> = bytes
            .chunks(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(String::from_utf16(&utf16).unwrap(), "exit 3");
    }
}

//! Finding the scanner's Arduino and the camera.
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serialport::SerialPortType;

use crate::process::Runner;

pub const ARDUINO_VIDS: [u16; 3] = [0x2341, 0x2A03, 0x1A86]; // Arduino, Arduino.org, CH340 clones

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Port {
    pub device: String,
    pub description: String,
    pub is_arduino: bool,
}

/// A serial port as the system lists it. No USB vendor id and no description: not a USB device.
pub struct SerialDevice {
    pub device: String,
    pub description: Option<String>,
    pub vid: Option<u16>,
}

fn system_ports() -> Vec<SerialDevice> {
    let found = serialport::available_ports().unwrap_or_default();
    found
        .into_iter()
        .map(|p| match p.port_type {
            SerialPortType::UsbPort(usb) => SerialDevice {
                device: p.port_name,
                description: usb.product.or(usb.manufacturer),
                vid: Some(usb.vid),
            },
            _ => SerialDevice {
                device: p.port_name,
                description: None,
                vid: None,
            },
        })
        .collect()
}

/// Serial ports, Arduino-looking ones first.
pub fn list_ports() -> Vec<Port> {
    sort_ports(system_ports())
}

pub fn sort_ports(found: Vec<SerialDevice>) -> Vec<Port> {
    let mut ports: Vec<Port> = found
        .into_iter()
        .filter_map(|p| {
            let named_like_one = p.device.contains("ttyACM") || p.device.contains("usbmodem");
            if p.vid.is_none() && p.description.is_none() && !named_like_one {
                return None; // built-in serial ports Linux always lists (/dev/ttyS0...)
            }
            if p.device.starts_with("/dev/tty.") {
                return None; // macOS lists every port twice: the cu. one is the one to open
            }
            let is_arduino = p.vid.is_some_and(|vid| ARDUINO_VIDS.contains(&vid)) || named_like_one;
            Some(Port {
                device: p.device,
                description: p.description.unwrap_or_default(),
                is_arduino,
            })
        })
        .collect();
    ports.sort_by(|a, b| (!a.is_arduino, &a.device).cmp(&(!b.is_arduino, &b.device)));
    ports
}

/// The first camera gphoto2 sees, as its model name, or None.
pub fn detect_camera(runner: &Runner) -> Option<String> {
    let out = runner(&["gphoto2", "--auto-detect"], Some(Duration::from_secs(15)))
        .ok()?
        .stdout;
    let row = out
        .lines()
        .skip_while(|line| !line.starts_with("---"))
        .skip(1)
        .find(|row| !row.trim().is_empty())?;
    // columns are two or more spaces apart: the model is the first
    let row = row.trim();
    let end = row
        .find("  ")
        .or_else(|| row.find('\t'))
        .unwrap_or(row.len());
    Some(row[..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::Output;

    const AUTO_DETECT: &str = "Model                          Port            \n\
        ----------------------------------------------------------\n\
        Fuji Fujifilm X-T5             usb:008,018     \n";

    fn device(device: &str, description: Option<&str>, vid: Option<u16>) -> SerialDevice {
        SerialDevice {
            device: device.into(),
            description: description.map(String::from),
            vid,
        }
    }

    fn gphoto2_prints(
        stdout: &'static str,
    ) -> impl Fn(&[&str], Option<Duration>) -> std::io::Result<Output> {
        move |_, _| {
            Ok(Output {
                code: Some(0),
                stdout: stdout.into(),
                stderr: String::new(),
            })
        }
    }

    #[test]
    fn arduino_ports_listed_first() {
        let ports = sort_ports(vec![
            device("/dev/ttyUSB1", Some("FTDI USB serial"), Some(0x0403)),
            device("/dev/ttyUSB0", Some("USB Serial"), Some(0x1A86)),
            device("/dev/ttyACM0", Some("Arduino Uno"), Some(0x2341)),
        ]);
        let devices: Vec<_> = ports.iter().map(|p| p.device.as_str()).collect();
        assert_eq!(devices, ["/dev/ttyACM0", "/dev/ttyUSB0", "/dev/ttyUSB1"]);
        assert_eq!(
            ports.iter().map(|p| p.is_arduino).collect::<Vec<_>>(),
            [true, true, false]
        );
    }

    #[test]
    fn an_arduino_comes_first_whatever_its_name() {
        let ports = sort_ports(vec![
            device("/dev/ttyUSB0", Some("FTDI USB serial"), Some(0x0403)),
            device("/dev/ttyUSB1", Some("USB Serial"), Some(0x1A86)),
        ]);
        assert_eq!(
            ports.iter().map(|p| p.device.as_str()).collect::<Vec<_>>(),
            ["/dev/ttyUSB1", "/dev/ttyUSB0"]
        );
    }

    #[test]
    fn legacy_serial_ports_hidden() {
        let mut found: Vec<_> = (0..32)
            .map(|i| device(&format!("/dev/ttyS{i}"), None, None))
            .collect();
        found.push(device("/dev/ttyACM0", None, None));
        let ports = sort_ports(found);
        assert_eq!(ports.len(), 1);
        assert_eq!(
            (ports[0].device.as_str(), ports[0].is_arduino),
            ("/dev/ttyACM0", true)
        );
    }

    #[test]
    fn macos_ports_listed_once() {
        let ports = sort_ports(vec![
            device("/dev/tty.usbmodem1101", Some("Arduino Uno"), Some(0x2341)),
            device("/dev/cu.usbmodem1101", Some("Arduino Uno"), Some(0x2341)),
            device("/dev/cu.Bluetooth-Incoming-Port", None, None),
        ]);
        assert_eq!(
            ports.iter().map(|p| p.device.as_str()).collect::<Vec<_>>(),
            ["/dev/cu.usbmodem1101"]
        );
    }

    #[test]
    fn detect_camera_parses_model() {
        assert_eq!(
            detect_camera(&gphoto2_prints(AUTO_DETECT)).as_deref(),
            Some("Fuji Fujifilm X-T5")
        );
    }

    #[test]
    fn detect_camera_none_when_nothing_connected() {
        let header = "Model                          Port            \n\
            ----------------------------------------------------------\n";
        assert_eq!(detect_camera(&gphoto2_prints(header)), None);
        assert_eq!(detect_camera(&gphoto2_prints("")), None);
    }

    #[test]
    fn detect_camera_none_when_gphoto2_missing() {
        let missing = |_: &[&str], _: Option<Duration>| Err(std::io::ErrorKind::NotFound.into());
        assert_eq!(detect_camera(&missing), None);
    }
}

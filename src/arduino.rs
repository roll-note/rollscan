//! Serial link to the Arduino that moves the film (firmware/film_scanner).
use std::io::{self, Read, Write};

use crate::{Error, Result};

/// The serial port, or a stand-in for it in tests. A read that times out means the
/// Arduino didn't answer.
pub trait Serial: Read + Write + Send {}
impl<T: Read + Write + Send> Serial for T {}

pub struct Arduino {
    serial: Box<dyn Serial>,
    pub position: i64, // total steps moved since connecting
    pub clicks: u32,   // FRAME button presses seen (each advances a frame by itself)
}

impl Arduino {
    pub fn over(serial: Box<dyn Serial>) -> Self {
        Arduino {
            serial,
            position: 0,
            clicks: 0,
        }
    }

    /// Lift the plate, move `steps` (negative = backwards), lower it; wait for OK.
    pub fn move_steps(&mut self, steps: i64) -> Result<()> {
        if steps == 0 {
            return Ok(());
        }
        self.serial.write_all(format!("M{steps}\n").as_bytes())?;
        self.serial.flush()?;
        loop {
            let line = self.read_line()?;
            if line.is_empty() {
                return Err(Error::Arduino(format!(
                    "no answer from the Arduino after M{steps}"
                )));
            }
            match line.trim_ascii() {
                b"OK" => break,
                b"CLICK" => self.clicks += 1,
                _ => {} // anything else is noise: skip it
            }
        }
        self.position += steps;
        Ok(())
    }

    /// Move so the last motion is always forwards, taking up gear backlash the same
    /// way every time. Net movement is still `steps`.
    pub fn move_settled(&mut self, steps: i64, backlash: i64) -> Result<()> {
        if steps < 0 {
            self.move_steps(steps - backlash)?;
            self.move_steps(backlash)
        } else {
            self.move_steps(steps)
        }
    }

    /// One line, newline included. Whatever arrived before a timeout; empty if nothing did.
    fn read_line(&mut self) -> Result<Vec<u8>> {
        let mut line = Vec::new();
        let mut byte = [0u8];
        loop {
            match self.serial.read(&mut byte) {
                Ok(0) => break,
                Ok(_) => {
                    line.push(byte[0]);
                    if byte[0] == b'\n' {
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) =>
                {
                    break;
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(line)
    }
}

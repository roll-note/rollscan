//! Serial link to the Arduino that moves the film (firmware/film_scanner).
use std::io::{self, Read, Write};
use std::time::Duration;

use crate::{Error, Result};

/// The serial port, or a stand-in for it in tests. A read that times out means the
/// Arduino didn't answer.
pub trait Serial: Read + Write + Send {}
impl<T: Read + Write + Send> Serial for T {}

pub const BAUD_RATE: u32 = 9600;
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(30); // longest wait for OK after a move
pub const BOOT_WAIT: Duration = Duration::from_secs(2);
pub const BACKLASH: i64 = 30; // gear backlash take-up, steps, when the play hasn't been measured
pub const TAKE_UP_STEPS: i64 = 100; // a move forwards longer than any play, to start from a known state

/// What a rig loses between the motor and the film, as calibration measured it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Play {
    /// How far a move backwards overshoots before coming forwards again.
    pub backlash: i64,
    /// Steps at the start of a move forwards that don't move the film.
    pub dead_start: i64,
}

impl Play {
    /// For a rig that hasn't been measured.
    pub const UNMEASURED: Play = Play {
        backlash: BACKLASH,
        dead_start: 0,
    };
}

pub struct Arduino {
    serial: Box<dyn Serial>,
    pub position: i64, // total steps moved since connecting
    pub clicks: u32,   // FRAME button presses seen (each advances a frame by itself)
    /// The motor turns the other way for every move: forwards is then what the motor
    /// calls backwards, for film fed in from the sprocket's side. Steps, `position` and
    /// the play stay the film's own; only what is sent is turned round.
    pub reversed: bool,
}

impl Arduino {
    pub fn open(port: &str) -> Result<Self> {
        let serial = serialport::new(port, BAUD_RATE)
            .timeout(ANSWER_TIMEOUT)
            .dtr_on_open(true) // the Uno restarts on DTR, which is what BOOT_WAIT waits out
            .open()
            .map_err(|e| Error::Arduino(format!("could not open port {port}: {e}")))?;
        std::thread::sleep(BOOT_WAIT); // opening the port restarts the Uno
        Ok(Self::over(Box::new(serial)))
    }

    /// The link over a port that is already open (or a stand-in for one).
    pub fn over(serial: Box<dyn Serial>) -> Self {
        Arduino {
            serial,
            position: 0,
            clicks: 0,
            reversed: false,
        }
    }

    /// Lift the plate, move `steps` (negative = backwards), lower it; wait for OK.
    pub fn move_steps(&mut self, steps: i64) -> Result<()> {
        if steps == 0 {
            return Ok(());
        }
        let turn = if self.reversed { -steps } else { steps };
        self.serial.write_all(format!("M{turn}\n").as_bytes())?;
        self.serial.flush()?;
        loop {
            let line = self.read_line()?;
            if line.is_empty() {
                return Err(Error::Arduino(format!(
                    "no answer from the Arduino after M{turn}"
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

    /// Move the film by `steps`, so that the last motion is always forwards and what the
    /// rig loses on the way is made up for:
    ///
    /// - backwards: go back further by `play.backlash` (more than the play in the gears and
    ///   the sprocket), then come forwards by as much. What is lost turning round is lost
    ///   twice, once each way, and cancels out;
    /// - forwards: the first `play.dead_start` steps of a move don't move the film, so that
    ///   many are added.
    ///
    /// `position` counts what the film was asked to move, not what the motor turned.
    pub fn move_settled(&mut self, steps: i64, play: Play) -> Result<()> {
        let target = self.position + steps;
        if steps < 0 {
            self.move_steps(steps - play.backlash)?;
            self.move_steps(play.backlash)?;
        } else if steps > 0 {
            self.move_steps(steps + play.dead_start)?;
        }
        self.position = target;
        Ok(())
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

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A serial line that answers with the lines it was given, and records what was sent.
    /// Its first reads fail with `errors`, one each, before any answer comes.
    struct FakeSerial {
        errors: Vec<io::ErrorKind>,
        answers: Vec<u8>,
        written: Arc<Mutex<Vec<String>>>,
    }

    impl Write for FakeSerial {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.written
                .lock()
                .unwrap()
                .push(String::from_utf8(buf.to_vec()).unwrap());
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for FakeSerial {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if !self.errors.is_empty() {
                return Err(self.errors.remove(0).into());
            }
            if self.answers.is_empty() {
                return Err(io::ErrorKind::TimedOut.into()); // what the real port does when nothing comes
            }
            buf[0] = self.answers.remove(0);
            Ok(1)
        }
    }

    fn link(answers: &str) -> (Arduino, Arc<Mutex<Vec<String>>>) {
        link_failing(&[], answers)
    }

    fn link_failing(errors: &[io::ErrorKind], answers: &str) -> (Arduino, Arc<Mutex<Vec<String>>>) {
        let written = Arc::new(Mutex::new(Vec::new()));
        let serial = FakeSerial {
            errors: errors.to_vec(),
            answers: answers.as_bytes().to_vec(),
            written: written.clone(),
        };
        (Arduino::over(Box::new(serial)), written)
    }

    #[test]
    fn move_sends_command_and_waits_ok() {
        let (mut a, written) = link("OK\r\n");
        a.move_steps(1630).unwrap();
        assert_eq!(*written.lock().unwrap(), ["M1630\n"]);
        assert_eq!(a.position, 1630);
    }

    #[test]
    fn move_counts_click_lines_and_skips_noise() {
        let (mut a, _) = link("CLICK\r\nready\r\nCLICK\r\nOK\r\n");
        a.move_steps(20).unwrap();
        assert_eq!((a.position, a.clicks), (20, 2));
    }

    #[test]
    fn move_timeout_is_an_error() {
        let (mut a, _) = link("");
        let err = a.move_steps(20).unwrap_err();
        assert_eq!(err.to_string(), "no answer from the Arduino after M20");
        assert_eq!(a.position, 0);
    }

    #[test]
    fn an_interrupted_read_is_tried_again() {
        let (mut a, _) = link_failing(&[io::ErrorKind::Interrupted], "OK\r\n");
        a.move_steps(20).unwrap();
        assert_eq!(a.position, 20);
    }

    #[test]
    fn a_port_that_fails_is_not_taken_for_a_silent_arduino() {
        let (mut a, _) = link_failing(&[io::ErrorKind::BrokenPipe], "OK\r\n");
        let err = a.move_steps(20).unwrap_err();
        assert!(matches!(&err, Error::Io(e) if e.kind() == io::ErrorKind::BrokenPipe));
        assert_eq!(a.position, 0);
    }

    #[test]
    fn backward_correction_finishes_forward() {
        let (mut a, written) = link("OK\r\nOK\r\n");
        a.move_settled(-25, Play::UNMEASURED).unwrap();
        assert_eq!(*written.lock().unwrap(), ["M-55\n", "M30\n"]);
        assert_eq!(a.position, -25);
    }

    #[test]
    fn forward_correction_single_move() {
        let (mut a, written) = link("OK\r\n");
        a.move_settled(12, Play::UNMEASURED).unwrap();
        assert_eq!(*written.lock().unwrap(), ["M12\n"]);
    }

    #[test]
    fn a_measured_rig_gets_its_lost_steps_back() {
        let (mut a, written) = link("OK\r\nOK\r\nOK\r\n");
        let play = Play {
            backlash: 67,
            dead_start: 14,
        };
        a.move_settled(12, play).unwrap();
        a.move_settled(-25, play).unwrap();
        assert_eq!(*written.lock().unwrap(), ["M26\n", "M-92\n", "M67\n"]);
        assert_eq!(a.position, -13); // what the film was asked to move
    }

    #[test]
    fn a_reversed_motor_turns_every_move_the_other_way_and_still_ends_forwards() {
        let (mut a, written) = link("OK\r\nOK\r\nOK\r\n");
        a.reversed = true;
        a.move_settled(12, Play::UNMEASURED).unwrap();
        a.move_settled(-25, Play::UNMEASURED).unwrap();
        assert_eq!(*written.lock().unwrap(), ["M-12\n", "M55\n", "M-30\n"]);
        assert_eq!(a.position, -13); // the film's steps, not the motor's
    }

    #[test]
    fn zero_move_sends_nothing() {
        let (mut a, written) = link("");
        a.move_steps(0).unwrap();
        a.move_settled(0, Play::UNMEASURED).unwrap();
        assert!(written.lock().unwrap().is_empty());
        assert_eq!(a.position, 0);
    }

    #[test]
    fn zero_move_on_a_measured_rig_sends_nothing() {
        let (mut a, written) = link("");
        let play = Play {
            backlash: 67,
            dead_start: 14,
        };
        a.move_settled(0, play).unwrap();
        assert!(written.lock().unwrap().is_empty());
    }
}

//! One app at a time: the first one opened listens on a port of this machine, and an app
//! opened again (a second double-click) asks it to come to the front instead of starting.
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use crate::log::Log;

pub const DEFAULT_PORT: u16 = 8765;
const HOST: Ipv4Addr = Ipv4Addr::LOCALHOST;
const ASK: &str = "rollscan show";
const ANSWER: &str = "rollscan";
const WAIT: Duration = Duration::from_millis(500);

/// Asks the app listening on `port` to come to the front. Whether one did.
pub fn show_running(port: u16) -> bool {
    let asked = || -> std::io::Result<bool> {
        let mut stream = TcpStream::connect_timeout(&SocketAddr::from((HOST, port)), WAIT)?;
        stream.set_read_timeout(Some(WAIT))?;
        stream.set_write_timeout(Some(WAIT))?;
        writeln!(stream, "{ASK}")?;
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer)?;
        Ok(answer.trim_end() == ANSWER)
    };
    asked().unwrap_or(false)
}

/// The app's port, open on this machine only. None (after saying so in the log) if another
/// program has it: the app works without, but opened again it opens a second window.
pub fn listen(port: u16, log: &Log) -> Option<TcpListener> {
    TcpListener::bind((HOST, port))
        .inspect_err(|e| {
            log.write(
                "WARNING",
                &format!("can't listen on port {port}, opening the app again won't find it: {e}"),
            );
        })
        .ok()
}

/// Waits for an app opened after this one to ask for this one, and answers it. False when
/// the port can't be listened on any more.
pub fn wait_for_ask(listener: &TcpListener) -> bool {
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let _ = stream.set_read_timeout(Some(WAIT));
        let mut asked = String::new();
        let read = BufReader::new(&stream).read_line(&mut asked);
        if read.is_err() || asked.trim_end() != ASK {
            continue; // something else knocking: not one of ours
        }
        let _ = writeln!(stream, "{ANSWER}");
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_second_app_finds_the_first_and_brings_it_to_the_front() {
        let log = Log::to(None);
        let listener = listen(0, &log).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(listener.local_addr().unwrap().ip().is_loopback());
        let (shown, show) = mpsc::channel();
        std::thread::spawn(
            move || {
                while wait_for_ask(&listener) && shown.send(()).is_ok() {}
            },
        );
        assert!(show_running(port));
        assert!(show.recv_timeout(Duration::from_secs(5)).is_ok());
        assert!(show_running(port));
        assert!(show.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn nothing_listening_or_something_else_listening_is_no_app() {
        let free = TcpListener::bind((HOST, 0)).unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        assert!(!show_running(port));

        let other = TcpListener::bind((HOST, 0)).unwrap();
        let port = other.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in other.incoming() {
                let _ = writeln!(stream.unwrap(), "HTTP/1.1 400 Bad Request");
            }
        });
        assert!(!show_running(port));
    }
}

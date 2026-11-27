//! Stand-ins for the hardware, shared by the tests.
pub mod rig;
pub mod synth;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

/// A fresh, empty folder for one test.
pub fn tmp_dir() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("rollscan-test-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A request the fake API was sent: `"PUT /frame/f4/image"`, its key, its body.
#[derive(Clone, Debug)]
pub struct Seen {
    pub line: String,
    pub key: Option<String>,
    pub body: Vec<u8>,
}

/// One answer of the fake API: a status, headers (`"Retry-After: 0"`), a JSON body.
pub type Answer = (u16, &'static str, serde_json::Value);

/// A stand-in for RollNote's API on this computer, answering one request per connection
/// with `answers`, in order, then closing. Its address, and what it was sent.
pub fn fake_api(answers: Vec<Answer>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<Seen>>>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let record = seen.clone();
    std::thread::spawn(move || {
        for (status, headers, body) in answers {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let line = line.split(' ').take(2).collect::<Vec<_>>().join(" ");
            let (mut length, mut key) = (0, None);
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                let header = header.trim_end();
                if header.is_empty() {
                    break;
                }
                let (name, value) = header.split_once(':').unwrap();
                match name.to_ascii_lowercase().as_str() {
                    "content-length" => length = value.trim().parse().unwrap(),
                    "x-api-key" => key = Some(value.trim().to_string()),
                    _ => {}
                }
            }
            let mut sent = vec![0; length];
            reader.read_exact(&mut sent).unwrap();
            record.lock().unwrap().push(Seen {
                line,
                key,
                body: sent,
            });
            let body = body.to_string();
            let extra = if headers.is_empty() {
                String::new()
            } else {
                format!("{headers}\r\n")
            };
            let answer = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n{extra}\r\n{body}",
                body.len()
            );
            reader.get_mut().write_all(answer.as_bytes()).unwrap();
        }
    });
    (address, seen)
}

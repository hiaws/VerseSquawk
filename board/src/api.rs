//! Reads VerseSquawk's API on this computer. This is all that a program of your own needs:
//!
//!   1. The file api.json in VerseSquawk's folder has the address and a password. It is there only
//!      while VerseSquawk runs, and the password is new every time.
//!   2. GET /v1/contacts or /v1/telemetry with "Authorization: Bearer <password>".
use serde::Deserialize;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(2);
const MAX_ANSWER: u64 = 32 << 20;

#[derive(Debug, PartialEq)]
pub enum Off {
    /// There is no api.json, or nobody answers there.
    NotRunning,
    /// It answered something else than expected.
    Strange,
}

impl Off {
    pub fn text(&self) -> &'static str {
        match self {
            Off::NotRunning => "not running",
            Off::Strange => "strange",
        }
    }
}

#[derive(Deserialize)]
pub struct Way {
    url: String,
    /// Not in control.json: that passphrase is never in a file of VerseSquawk.
    #[serde(default)]
    token: String,
}

impl Way {
    /// The port. The password is for this computer only, so no other address counts.
    pub fn port(&self) -> Option<u16> {
        self.url.strip_prefix("http://127.0.0.1:")?.split('/').next()?.parse().ok()
    }
}

pub struct Api {
    file: PathBuf,
}

impl Api {
    pub fn new(file: PathBuf) -> Api {
        Api { file }
    }

    /// The address, and what is there. The file is read every time, since each start makes a new one.
    pub fn get(&self, what: &str) -> Result<(String, Value), Off> {
        let file = std::fs::read(&self.file).map_err(|_| Off::NotRunning)?;
        let way: Way = serde_json::from_slice(&file).map_err(|_| Off::Strange)?;
        let port = way.port().ok_or(Off::Strange)?;
        // Anything else in the password would become a part of the request.
        if !way.token.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) {
            return Err(Off::Strange);
        }
        match call(port, "GET", what, &way.token, None)? {
            (200, answer) => Ok((format!("127.0.0.1:{port}"), answer)),
            _ => Err(Off::Strange),
        }
    }
}

/// One request to this computer: the status, and what the answer says.
pub fn call(port: u16, method: &str, what: &str, token: &str, body: Option<&Value>) -> Result<(u16, Value), Off> {
    let mut stream = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), PATIENCE).map_err(|_| Off::NotRunning)?;
    let body = body.map(|body| body.to_string());
    let more = body.as_ref().map_or(String::new(), |body| format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len()));
    let request = format!("{method} /v1/{what} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\n{more}Connection: close\r\n\r\n{}", body.unwrap_or_default());
    let mut answer = Vec::new();
    let done = stream.set_read_timeout(Some(PATIENCE)).and_then(|()| stream.write_all(request.as_bytes())).and_then(|()| stream.take(MAX_ANSWER).read_to_end(&mut answer));
    done.map_err(|_| Off::NotRunning)?;
    read(&answer).ok_or(Off::Strange)
}

/// VerseSquawk always gives the length and never sends an answer in pieces.
fn read(answer: &[u8]) -> Option<(u16, Value)> {
    let end = answer.windows(4).position(|part| part == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&answer[..end]).ok()?;
    let status = head.strip_prefix("HTTP/1.1 ")?.get(..3)?.parse().ok()?;
    Some((status, serde_json::from_slice(&answer[end + 4..]).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn write(name: &str, text: &str) -> Api {
        let file = std::env::temp_dir().join(format!("versesquawk-board-{}-{name}.json", std::process::id()));
        std::fs::write(&file, text).unwrap();
        Api::new(file)
    }

    #[test]
    fn asks_with_the_password_and_reads_the_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") { let mut b = [0]; stream.read_exact(&mut b).unwrap(); request.push(b[0]) }
            stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 13\r\n\r\n{\"version\":4}").unwrap();
            String::from_utf8(request).unwrap()
        });
        let api = write("good", &format!(r#"{{"url":"http://127.0.0.1:{port}/v1/contacts","token":"ab-_9"}}"#));
        assert_eq!(api.get("contacts").unwrap().1["version"], 4);
        let asked = asked.join().unwrap();
        assert!(asked.starts_with("GET /v1/contacts HTTP/1.1\r\n") && asked.contains("\r\nAuthorization: Bearer ab-_9\r\n"));
        std::fs::remove_file(api.file).unwrap();
    }

    #[test]
    fn the_password_goes_to_this_computer_only() {
        for (name, url, token) in [("far", "http://example.org:80/v1/contacts", "a"), ("trick", "http://127.0.0.1:80@example.org/", "a"), ("lines", "http://127.0.0.1:80/", "a\\r\\nX: y")] {
            let api = write(name, &format!(r#"{{"url":"{url}","token":"{token}"}}"#));
            assert_eq!(api.get("contacts").err(), Some(Off::Strange), "{name}");
            std::fs::remove_file(api.file).unwrap();
        }
        assert_eq!(Api::new("not/there".into()).get("contacts").err(), Some(Off::NotRunning));
        assert_eq!(read(b"HTTP/1.1 401 Unauthorized\r\n\r\n{}").map(|(status, _)| status), Some(401));
        assert_eq!(read(b"HTTP/1.1 200 OK\r\n\r\nnot json"), None);
    }
}

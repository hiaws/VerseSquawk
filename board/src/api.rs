//! Reads VerseSquawk's API on this computer. This is all that a program of your own needs:
//!
//!   1. The file api.json in VerseSquawk's folder has the address. It is there only while the API is open.
//!   2. GET /v1/contacts or /v1/telemetry with "Authorization: Bearer <VerseSquawk's own passphrase>".
//!
//! The passphrase comes from the player. Send it only while the file is there, and only to 127.0.0.1: at any other
//! time, somebody else may listen at that address.
use crate::key::Key;
use serde::Deserialize;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(2);
const MAX_ANSWER: u64 = 32 << 20;

#[derive(Debug, PartialEq)]
pub enum Off {
    /// There is no api.json, or nobody answers there.
    NotRunning,
    /// It answered something else than expected.
    Strange,
    /// There is no passphrase here yet.
    Locked,
    /// VerseSquawk does not take it, so it has a new one.
    Old,
}

impl Off {
    pub fn text(&self) -> &'static str {
        match self {
            Off::NotRunning => "not running",
            Off::Strange => "strange",
            Off::Locked => "locked",
            Off::Old => "old",
        }
    }
}

#[derive(Deserialize)]
struct Way {
    url: String,
}

/// The port in such a file. The passphrase is for this computer only, so no other address counts.
pub fn port(file: &Path) -> Result<u16, Off> {
    let file = std::fs::read(file).map_err(|_| Off::NotRunning)?;
    let way: Way = serde_json::from_slice(&file).map_err(|_| Off::Strange)?;
    way.url.strip_prefix("http://127.0.0.1:").and_then(|rest| rest.split('/').next()?.parse().ok()).ok_or(Off::Strange)
}

pub struct Api {
    file: PathBuf,
    key: Arc<Key>,
}

impl Api {
    pub fn new(home: &Path, key: Arc<Key>) -> Api {
        Api { file: home.join("api.json"), key }
    }

    /// The address, and what is there. The file is read every time, because the address can change.
    pub fn get(&self, what: &str) -> Result<(String, Value), Off> {
        let port = port(&self.file)?;
        let key = self.key.get().ok_or(Off::Locked)?;
        match call(port, "GET", what, &key, None)? {
            (200, answer) => Ok((format!("127.0.0.1:{port}"), answer)),
            (401, _) => Err(Off::Old),
            _ => Err(Off::Strange),
        }
    }

    /// The status with a passphrase that is not kept yet.
    pub fn try_with(&self, new: &str) -> Result<u16, Off> {
        call(port(&self.file)?, "GET", "contacts", new, None).map(|(status, _)| status)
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
    let body = &answer[end + 4..];
    Some((status, if body.is_empty() { Value::Null } else { serde_json::from_slice(body).ok()? }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A folder with this api.json, beside which the Board has its own.
    fn folder(name: &str, url: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("versesquawk-board-{}-{name}", std::process::id())).join("VerseSquawk");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("api.json"), format!(r#"{{"url":"{url}"}}"#)).unwrap();
        home
    }

    #[test]
    fn asks_with_the_passphrase_and_reads_the_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = std::thread::spawn(move || [&b"200 OK\r\ncontent-length: 13\r\n\r\n{\"version\":4}"[..], b"401 Unauthorized\r\ncontent-length: 0\r\n\r\n"].map(|answer| {
            let mut stream = listener.accept().unwrap().0;
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") { let mut b = [0]; stream.read_exact(&mut b).unwrap(); request.push(b[0]) }
            stream.write_all(&[b"HTTP/1.1 ", answer].concat()).unwrap();
            String::from_utf8(request).unwrap()
        }));
        let home = folder("good", &format!("http://127.0.0.1:{port}/v1/contacts"));
        let key = Arc::new(Key::new(&home));
        let api = Api::new(&home, key.clone());
        assert_eq!(api.get("contacts").err(), Some(Off::Locked), "nothing is asked without it");
        let text = "aB3-_".repeat(9)[..43].to_string();
        key.set(text.clone());
        assert_eq!(api.get("contacts").unwrap().1["version"], 4);
        assert_eq!(api.get("contacts").err(), Some(Off::Old));
        for asked in asked.join().unwrap() { assert!(asked.starts_with("GET /v1/contacts HTTP/1.1\r\n") && asked.contains(&format!("\r\nAuthorization: Bearer {text}\r\n"))) }
        #[cfg(windows)]
        assert_eq!(Key::new(&home).get(), Some(text), "it is still there at the next start");
        key.forget().unwrap();
        assert_eq!((key.get(), Key::new(&home).get()), (None, None));
        std::fs::remove_dir_all(home.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_passphrase_goes_to_this_computer_only() {
        for (name, url) in [("far", "http://example.org:80/v1/contacts"), ("trick", "http://127.0.0.1:80@example.org/")] {
            let home = folder(name, url);
            let key = Arc::new(Key::new(&home));
            key.set("a".repeat(43));
            assert_eq!(Api::new(&home, key).get("contacts").err(), Some(Off::Strange), "{name}");
            std::fs::remove_dir_all(home.parent().unwrap()).unwrap();
        }
        let nowhere = std::env::temp_dir().join(format!("versesquawk-board-{}-none", std::process::id())).join("VerseSquawk");
        assert_eq!(Api::new(&nowhere, Arc::new(Key::new(&nowhere))).get("contacts").err(), Some(Off::NotRunning));
        assert_eq!(read(b"HTTP/1.1 401 Unauthorized\r\n\r\n{}").map(|(status, _)| status), Some(401));
        assert_eq!(read(b"HTTP/1.1 200 OK\r\n\r\nnot json"), None);
    }
}

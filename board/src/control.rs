//! Switches VerseSquawk's nets, if the player has turned on "Control from other programs" there. Without that there
//! is no control.json, nothing here does anything, and the page shows no buttons.
//!
//! What is allowed is decided by VerseSquawk alone: nothing connects or transmits here that the player has not
//! allowed in its window since it was started. The passphrase is kept only after VerseSquawk has accepted it,
//! encrypted for this Windows user, and the page never gets it back.
use crate::api::{call, Off, Way};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

const EVERY: Duration = Duration::from_millis(1000);

/// What the player does with the buttons.
#[derive(Deserialize)]
#[serde(tag = "act", rename_all = "lowercase", deny_unknown_fields)]
pub enum Act {
    /// The passphrase from VerseSquawk's window.
    Unlock { passphrase: String },
    Forget,
    /// None is all nets.
    Cut { net: Option<String> },
    /// The player presses the button, and lets go of it. VerseSquawk decides whether it was long enough.
    Begin { net: String, what: String },
    Finish,
}

pub struct Control {
    way: PathBuf,
    /// Where the passphrase is kept.
    kept: PathBuf,
    passphrase: Option<String>,
    hold: Option<String>,
}

impl Control {
    pub fn new(home: &std::path::Path) -> Control {
        let kept = home.with_file_name("VerseSquawk Board").join("control.key");
        let passphrase = std::fs::read(&kept).ok().and_then(|bytes| secret::unprotect(&bytes)).and_then(|plain| String::from_utf8(plain).ok()).filter(|text| is_passphrase(text));
        Control { way: home.join("control.json"), kept, passphrase, hold: None }
    }

    /// Does what the player wants, and says again and again how the nets are.
    pub fn run(mut self, acts: &Receiver<Act>, tell: impl Fn(Value) -> bool) {
        loop {
            if !tell(self.state()) { return }
            let message = match acts.recv_timeout(EVERY) {
                Ok(act) => self.act(act),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if message.is_some_and(|message| !tell(message)) { return }
        }
    }

    /// The file is there only while the control is on.
    fn port(&self) -> Option<u16> {
        serde_json::from_slice::<Way>(&std::fs::read(&self.way).ok()?).ok()?.port()
    }

    fn ask(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), Off> {
        let port = self.port().ok_or(Off::NotRunning)?;
        call(port, method, &format!("control{path}"), self.passphrase.as_deref().unwrap_or_default(), body)
    }

    fn state(&self) -> Value {
        if self.port().is_none() { return json!({ "is": "control", "on": false }) }
        if self.passphrase.is_none() { return json!({ "is": "control", "on": true, "locked": true }) }
        match self.ask("GET", "", None) {
            Ok((200, state)) => json!({ "is": "control", "on": true, "state": state }),
            Ok((401, _)) => json!({ "is": "control", "on": true, "locked": true, "old": true }),
            Ok((429, _)) => Value::Null,
            _ => json!({ "is": "control", "on": false }),
        }
    }

    fn act(&mut self, act: Act) -> Option<Value> {
        let said = |text: &str| Some(json!({ "is": "said", "text": text }));
        match act {
            Act::Unlock { passphrase } => {
                let (new, before) = (passphrase.trim().to_string(), self.passphrase.take());
                if !is_passphrase(&new) { self.passphrase = before; return said("This is not a passphrase of VerseSquawk. Copy it from there as a whole.") }
                self.passphrase = Some(new);
                match self.ask("GET", "", None) {
                    Ok((200, _)) if self.keep() => said("The buttons are ready."),
                    Ok((200, _)) => said("The buttons are ready. The passphrase could not be saved, so it is asked for again at the next start."),
                    Ok((401, _)) => { self.passphrase = before; said("VerseSquawk does not accept this passphrase.") }
                    _ => { self.passphrase = before; said("VerseSquawk did not answer. Try again.") }
                }
            }
            Act::Forget => {
                self.passphrase = None;
                match std::fs::remove_file(&self.kept) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => said(&format!("The saved passphrase cannot be deleted: {e}")),
                    _ => said("The passphrase is forgotten here."),
                }
            }
            Act::Cut { net } => {
                let answer = self.ask("POST", "/cut", Some(&net.map_or(json!({}), |net| json!({ "net": net }))));
                if matches!(answer, Ok((200, _))) { None } else { said(&format!("NOT CUT. {} Cut in the window of VerseSquawk.", why(answer))) }
            }
            Act::Begin { net, what } => match self.ask("POST", "/hold", Some(&json!({ "net": net, "do": what }))) {
                Ok((200, answer)) => {
                    self.hold = answer["hold"].as_str().filter(|id| id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))).map(Into::into);
                    Some(json!({ "is": "hold", "ready_ms": answer["ready_ms"] }))
                }
                answer => Some(json!({ "is": "hold", "text": why(answer) })),
            },
            Act::Finish => {
                let id = self.hold.take()?;
                match self.ask("POST", &format!("/hold/{id}/finish"), Some(&json!({}))) {
                    Ok((200, _)) => None,
                    Ok((_, answer)) if answer["error"] == "too_early" => None, // the player let go
                    answer => said(&why(answer)),
                }
            }
        }
    }

    fn keep(&self) -> bool {
        let plain = self.passphrase.as_deref().unwrap_or_default();
        let folder = self.kept.parent().expect("it has a folder");
        secret::protect(plain.as_bytes()).is_some_and(|bytes| std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&self.kept, bytes)).is_ok())
    }
}

fn why(answer: Result<(u16, Value), Off>) -> String {
    answer.ok().and_then(|(_, body)| Some(body["text"].as_str()?.to_string())).unwrap_or("VerseSquawk did not answer.".into())
}

/// 32 random bytes in letters. Anything else must not get into a request.
fn is_passphrase(text: &str) -> bool {
    text.len() == 43 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

#[cfg(not(windows))]
mod secret {
    /// Not kept where nothing encrypts it.
    pub fn protect(_: &[u8]) -> Option<Vec<u8>> { None }
    pub fn unprotect(_: &[u8]) -> Option<Vec<u8>> { None }
}

/// Windows encrypts it for this Windows user, as VerseSquawk does with its settings.
#[cfg(windows)]
mod secret {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    #[repr(C)]
    struct Blob {
        length: u32,
        data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(data: *const Blob, name: *const u16, extra: *const Blob, r: *const c_void, p: *const c_void, flags: u32, out: *mut Blob) -> i32;
        fn CryptUnprotectData(data: *const Blob, name: *mut *mut u16, extra: *const Blob, r: *const c_void, p: *const c_void, flags: u32, out: *mut Blob) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    const NO_WINDOW: u32 = 1;

    fn run(input: &[u8], call: impl Fn(*const Blob, *mut Blob) -> i32) -> Option<Vec<u8>> {
        let data = Blob { length: input.len().try_into().ok()?, data: input.as_ptr().cast_mut() };
        let mut out = Blob { length: 0, data: null_mut() };
        if call(&data, &mut out) == 0 || out.data.is_null() { return None }
        // SAFETY: after a success, `out` points to `length` bytes that are ours until LocalFree.
        unsafe {
            let copy = std::slice::from_raw_parts(out.data, out.length as usize).to_vec();
            LocalFree(out.data.cast());
            Some(copy)
        }
    }

    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        // SAFETY: both blobs live until the call returns, and Windows only reads the first. The others may be null.
        run(plain, |data, out| unsafe { CryptProtectData(data, null(), null(), null(), null(), NO_WINDOW, out) })
    }

    pub fn unprotect(bytes: &[u8]) -> Option<Vec<u8>> {
        // SAFETY: as above.
        run(bytes, |data, out| unsafe { CryptUnprotectData(data, null_mut(), null(), null(), null(), NO_WINDOW, out) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_passphrase_gets_into_a_request() {
        let good = "aB3-_".repeat(9)[..43].to_string();
        assert!(is_passphrase(&good));
        for bad in ["", "short", &format!("{}\r\n", &good[..41]), &format!("{good}x")] { assert!(!is_passphrase(bad), "{bad:?}") }
    }

    #[cfg(windows)]
    #[test]
    fn what_is_kept_cannot_be_read_as_it_is() {
        let kept = secret::protect(b"made-up passphrase").unwrap();
        assert!(!kept.windows(7).any(|part| part == b"made-up"));
        assert_eq!(secret::unprotect(&kept).unwrap(), b"made-up passphrase");
        assert_eq!(secret::unprotect(b"something else"), None);
    }
}

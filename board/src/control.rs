//! Switches VerseSquawk's nets, if the player has turned on "Control from other programs" there. Without that there
//! is no control.json, nothing here does anything, and the page shows no buttons.
//!
//! What is allowed is decided by VerseSquawk alone: nothing connects or transmits here that the player has not
//! allowed in its window since it was started.
use crate::api::{call, port, Api, Off};
use crate::key::{is_passphrase, Key};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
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
    file: PathBuf,
    api: Api,
    key: Arc<Key>,
    hold: Option<String>,
}

impl Control {
    pub fn new(home: &std::path::Path, key: Arc<Key>) -> Control {
        Control { file: home.join("control.json"), api: Api::new(home, key.clone()), key, hold: None }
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

    /// The file with the address is there only while the control is on.
    fn ask(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), Off> {
        call(port(&self.file)?, method, &format!("control{path}"), &self.key.get().unwrap_or_default(), body)
    }

    /// The API and the control have the same passphrase, and either of them can be off.
    fn takes(&self, new: &str) -> Result<bool, Off> {
        let status = self.api.try_with(new).or_else(|_| call(port(&self.file)?, "GET", "control", new, None).map(|(status, _)| status))?;
        match status { 200 => Ok(true), 401 => Ok(false), _ => Err(Off::Strange) }
    }

    fn state(&self) -> Value {
        if port(&self.file).is_err() { return json!({ "is": "control", "on": false }) }
        if self.key.get().is_none() { return json!({ "is": "control", "on": true, "locked": true }) }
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
                let new = passphrase.trim().to_string();
                if !is_passphrase(&new) { return said("This is not a passphrase of VerseSquawk. Copy it from there as a whole.") }
                match self.takes(&new) {
                    Ok(true) if self.key.set(new) => said(""),
                    Ok(true) => said("The passphrase could not be saved, so this window asks again at the next start."),
                    Ok(false) => said("VerseSquawk does not accept this passphrase."),
                    Err(_) => said("VerseSquawk did not answer. Try again."),
                }
            }
            Act::Forget => match self.key.forget() {
                Err(e) => said(&format!("The saved passphrase cannot be deleted: {e}")),
                Ok(()) => said("The passphrase is forgotten here."),
            },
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
}

fn why(answer: Result<(u16, Value), Off>) -> String {
    answer.ok().and_then(|(_, body)| Some(body["text"].as_str()?.to_string())).unwrap_or("VerseSquawk did not answer.".into())
}

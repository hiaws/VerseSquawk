//! The permanent id and the friends in a file that opens with a password, on any computer.
use crate::codes::Key;
use crate::crypto::{random, slow};
use crate::friends::Friend;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::XChaCha20Poly1305;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

pub const MIN_PASSWORD: usize = 10;
const HEAD: &[u8; 5] = b"TPB1\n";
const SALT: usize = 16;
const NONCE: usize = 24;
pub const MAX_FILE: usize = 64 * 1024;

#[derive(Serialize, Deserialize)]
pub struct Backup {
    pub secret: Key,
    pub friends: Vec<Friend>,
}

impl Drop for Backup {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

/// What everybody tries first: one letter again and again, or a row of them.
fn is_simple(password: &str) -> bool {
    let letters: Vec<u32> = password.to_lowercase().chars().map(u32::from).collect();
    let kinds: std::collections::HashSet<&u32> = letters.iter().collect();
    let row = letters.windows(2).filter(|pair| pair[0].abs_diff(pair[1]) <= 1).count();
    kinds.len() < 5 || row + 1 >= letters.len()
}

pub fn write(backup: &Backup, password: &str) -> Result<Vec<u8>, String> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(format!("The password needs at least {MIN_PASSWORD} characters."));
    }
    if is_simple(password) {
        return Err("This password is too easy to guess. Take several words, for example.".into());
    }
    let (salt, nonce): ([u8; SALT], [u8; NONCE]) = (random(), random());
    let plain = Zeroizing::new(serde_json::to_vec(backup).map_err(|e| e.to_string())?);
    let sealed = XChaCha20Poly1305::new(&(*slow(password.as_bytes(), &salt)?).into()).encrypt(&nonce.into(), Payload { msg: &plain, aad: HEAD });
    Ok([&HEAD[..], &salt, &nonce, &sealed.map_err(|_| "The backup could not be encrypted.")?].concat())
}

pub fn read(file: &[u8], password: &str) -> Result<Backup, String> {
    const NOT_ONE: &str = "This is not a backup of this program.";
    let rest = file.strip_prefix(&HEAD[..]).filter(|_| file.len() <= MAX_FILE).ok_or(NOT_ONE)?;
    let (salt, rest) = rest.split_first_chunk::<SALT>().ok_or(NOT_ONE)?;
    let (nonce, sealed) = rest.split_first_chunk::<NONCE>().ok_or(NOT_ONE)?;
    let plain = XChaCha20Poly1305::new(&(*slow(password.as_bytes(), salt)?).into()).decrypt(&(*nonce).into(), Payload { msg: sealed, aad: HEAD });
    let plain = Zeroizing::new(plain.map_err(|_| "The password is wrong, or the file is damaged.")?);
    serde_json::from_slice(&plain).map_err(|_| NOT_ONE.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_opens_only_with_its_password() {
        let backup = Backup { secret: random(), friends: vec![Friend { name: "Somebody".into(), id: [5; 32], gives: None, lets: Default::default() }] };
        assert!(write(&backup, "too short").is_err());
        let file = write(&backup, "long enough 1").unwrap();
        assert!(!file.windows(8).any(|part| part == b"Somebody"));
        let back = read(&file, "long enough 1").unwrap();
        assert!(back.secret == backup.secret && back.friends[0].name == "Somebody");
        assert!(read(&file, "long enough 2").is_err() && read(&file[..file.len() - 1], "long enough 1").is_err() && read(b"nonsense", "x").is_err());
    }
}

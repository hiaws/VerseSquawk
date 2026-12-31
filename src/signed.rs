//! Whether a release comes from its authors. GitHub alone cannot say that: whoever gets into the
//! account, or finds a token for it on some computer, could put any program there. So the list of
//! checksums is signed with a key that GitHub does not have. The one for everyday use is in a FIDO
//! security key, so it is on no computer at all. The spare one is still an ordinary key file.
//!
//! The signature is one of OpenSSH's (PROTOCOL.sshsig, PROTOCOL.u2f), because its tools can already
//! ask a security key. The version is in the namespace, so that an old release cannot pass as a new one.
use crate::update::Line;
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256, Sha512};

/// The keys that may sign, one on each line as `ssh-keygen` writes them. Lines with # are notes.
pub const KEYS: &str = include_str!("../release-keys.pub");

const PLAIN: &[u8] = b"ssh-ed25519";
const TOUCHED: &[u8] = b"sk-ssh-ed25519@openssh.com";
/// What a security key says about the person: somebody touched it, and entered its PIN. So a stolen
/// one is not enough.
const PRESENT: u8 = 1 | 4;

/// The client and the server have versions of their own, so a list of the one is none for the other.
pub fn namespace(line: Line, version: &str) -> String {
    match line {
        // The old name stays: versions that people have accept nothing else.
        Line::Client => format!("versesquawk-release-{version}"),
        Line::Server => format!("versesquawk-server-release-{version}"),
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(part)
    }

    fn text(&mut self) -> Option<&'a [u8]> {
        let n = u32::from_be_bytes(self.take(4)?.try_into().ok()?);
        self.take(n as usize)
    }
}

fn put(to: &mut Vec<u8>, text: &[u8]) {
    to.extend((text.len() as u32).to_be_bytes());
    to.extend(text);
}

fn base64(text: &str) -> Option<Vec<u8>> {
    data_encoding::BASE64.decode(text.as_bytes()).ok()
}

/// Whether one of `keys` signed `message` as the list of this version.
pub fn is_from_us(keys: &str, line: Line, version: &str, message: &[u8], signature: &str) -> bool {
    check(keys, &namespace(line, version), message, signature).is_some()
}

fn check(keys: &str, namespace: &str, message: &[u8], signature: &str) -> Option<()> {
    let inner = signature.trim().strip_prefix("-----BEGIN SSH SIGNATURE-----")?.strip_suffix("-----END SSH SIGNATURE-----")?;
    let blob = base64(&inner.split_ascii_whitespace().collect::<String>())?;
    let mut all = Reader(&blob);
    if all.take(6)? != b"SSHSIG" || all.take(4)? != [0, 0, 0, 1] { return None }
    let (key, space, reserved, hash, mut proof) = (all.text()?, all.text()?, all.text()?, all.text()?, Reader(all.text()?));
    if !all.0.is_empty() || space != namespace.as_bytes() { return None }
    let known = keys.lines().filter(|line| !line.trim_start().starts_with('#')).filter_map(|line| base64(line.split_ascii_whitespace().nth(1)?));
    if !known.into_iter().any(|known| known == key) { return None }

    let digest = match hash { b"sha512" => Sha512::digest(message).to_vec(), b"sha256" => Sha256::digest(message).to_vec(), _ => return None };
    let mut said = b"SSHSIG".to_vec();
    for part in [space, reserved, hash, &digest] { put(&mut said, part) }

    let mut key = Reader(key);
    let (kind, public) = (key.text()?, VerifyingKey::from_bytes(key.text()?.try_into().ok()?).ok()?);
    if proof.text()? != kind { return None }
    let signature = Signature::from_bytes(proof.text()?.try_into().ok()?);
    if kind == TOUCHED {
        let (flags, counter) = (proof.take(1)?, proof.take(4)?);
        if flags[0] & PRESENT != PRESENT { return None }
        said = [&Sha256::digest(key.text()?)[..], flags, counter, &Sha256::digest(&said)[..]].concat();
    } else if kind != PLAIN {
        return None;
    }
    if !proof.0.is_empty() || !key.0.is_empty() { return None }
    public.verify_strict(&said, &signature).ok()
}

/// Stands in for `ssh-keygen` and a security key.
#[cfg(test)]
pub mod pretend {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    pub fn key(seed: u8, touched: bool) -> (SigningKey, Vec<u8>, String) {
        let (secret, mut blob) = (SigningKey::from_bytes(&[seed; 32]), Vec::new());
        let kind = if touched { TOUCHED } else { PLAIN };
        put(&mut blob, kind);
        put(&mut blob, secret.verifying_key().as_bytes());
        if touched { put(&mut blob, b"ssh:versesquawk") } // the name in our keys
        let line = format!("{} {} a comment\n", String::from_utf8_lossy(kind), data_encoding::BASE64.encode(&blob));
        (secret, blob, line)
    }

    pub fn sign(seed: u8, flags: Option<u8>, version: &str, message: &[u8]) -> String {
        sign_for(Line::Client, seed, flags, version, message)
    }

    pub fn sign_for(line: Line, seed: u8, flags: Option<u8>, version: &str, message: &[u8]) -> String {
        let space = namespace(line, version);
        let (secret, blob, _) = key(seed, flags.is_some());
        let mut said = b"SSHSIG".to_vec();
        for part in [space.as_bytes(), b"", b"sha512", &Sha512::digest(message)] { put(&mut said, part) }
        let mut proof = Vec::new();
        put(&mut proof, if flags.is_some() { TOUCHED } else { PLAIN });
        match flags {
            Some(flags) => {
                let said = [&Sha256::digest(b"ssh:versesquawk")[..], &[flags, 0, 0, 0, 7], &Sha256::digest(&said)[..]].concat();
                put(&mut proof, &secret.sign(&said).to_bytes());
                proof.extend([flags, 0, 0, 0, 7]);
            }
            None => put(&mut proof, &secret.sign(&said).to_bytes()),
        }
        let mut all = b"SSHSIG\0\0\0\x01".to_vec();
        for part in [&blob[..], space.as_bytes(), b"", b"sha512", &proof] { put(&mut all, part) }
        format!("-----BEGIN SSH SIGNATURE-----\n{}\n-----END SSH SIGNATURE-----\n", data_encoding::BASE64.encode(&all))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made with the real security key, through Windows and its `ssh-keygen`.
    #[test]
    fn the_real_key_is_accepted() {
        let (trial, proof) = (b"VerseSquawk trial\n", include_str!("../tests/data/trial.sig"));
        assert!(is_from_us(KEYS, Line::Client, "0.0.0", trial, proof));
        assert!(!is_from_us(KEYS, Line::Client, "0.5.0", trial, proof));
        assert!(!is_from_us(KEYS, Line::Client, "0.0.0", b"VerseSquawk trial", proof));
    }

    #[test]
    fn the_client_and_the_server_are_signed_apart() {
        let keys = pretend::key(1, true).2;
        for (line, other) in [(Line::Client, Line::Server), (Line::Server, Line::Client)] {
            let good = pretend::sign_for(line, 1, Some(5), "0.6.0", b"list");
            assert!(is_from_us(&keys, line, "0.6.0", b"list", &good));
            assert!(!is_from_us(&keys, other, "0.6.0", b"list", &good));
        }
        // Released versions know these by heart.
        assert_eq!(namespace(Line::Client, "1.2.3"), "versesquawk-release-1.2.3");
        assert_eq!(namespace(Line::Server, "1.2.3"), "versesquawk-server-release-1.2.3");
    }

    #[test]
    fn only_our_keys_count_and_only_for_this_version() {
        let keys = format!("# notes\n{}{}", pretend::key(1, true).2, pretend::key(2, false).2);
        for (seed, flags) in [(1, Some(5)), (2, None)] {
            let good = pretend::sign(seed, flags, "0.5.0", b"list");
            assert!(is_from_us(&keys, Line::Client, "0.5.0", b"list", &good));
            assert!(is_from_us(&keys, Line::Client, "0.5.0", b"list", &good.replace('\n', "\r\n")));
            assert!(!is_from_us(&keys, Line::Client, "0.6.0", b"list", &good), "an old release as a new one");
            assert!(!is_from_us(&keys, Line::Client, "0.5.0", b"lisT", &good));
            assert!(!is_from_us("", Line::Client, "0.5.0", b"list", &good));
            assert!(!is_from_us(&keys.replace("sk-ssh", "# sk-ssh").replace("ssh-ed25519 ", "# "), Line::Client, "0.5.0", b"list", &good));
            // Not one changed or missing byte goes through.
            let inner: String = good.lines().filter(|line| !line.starts_with('-')).collect();
            let blob = base64(&inner).unwrap();
            let armour = |blob: &[u8]| format!("-----BEGIN SSH SIGNATURE-----\n{}\n-----END SSH SIGNATURE-----", data_encoding::BASE64.encode(blob));
            assert!(is_from_us(&keys, Line::Client, "0.5.0", b"list", &armour(&blob)));
            for i in 0..blob.len() {
                let mut other = blob.clone();
                other[i] ^= 1;
                assert!(!is_from_us(&keys, Line::Client, "0.5.0", b"list", &armour(&other)), "byte {i}");
                assert!(!is_from_us(&keys, Line::Client, "0.5.0", b"list", &armour(&blob[..i])), "{i} bytes");
            }
            assert!(!is_from_us(&keys, Line::Client, "0.5.0", b"list", &armour(&[&blob[..], b"x"].concat())));
        }
        assert!(!is_from_us(&keys, Line::Client, "0.5.0", b"list", &pretend::sign(3, Some(5), "0.5.0", b"list")), "a stranger's key");
        for flags in [0, 1, 4] {
            assert!(!is_from_us(&keys, Line::Client, "0.5.0", b"list", &pretend::sign(1, Some(flags), "0.5.0", b"list")), "without a touch or the PIN");
        }
        for bad in ["", "-----BEGIN SSH SIGNATURE-----", "-----BEGIN SSH SIGNATURE----------END SSH SIGNATURE-----"] {
            assert!(!is_from_us(&keys, Line::Client, "0.5.0", b"list", bad));
        }
    }
}

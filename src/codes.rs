//! The codes that people copy to each other. Each has a checksum, so that a cut or mistyped one is noticed.
//!
//!   tps2.…  a server: its address and the fingerprint of its certificate
//!   tps3.…  a private server: the same, and the pass that lets a player in
//!   tpi3.…  an invite: a server, the name of a squad there, and a secret that opens the door. tpi5 also has the
//!           squad of the wing that it leads into
//!   tpi4.…  the same for a private server, with its pass
//!   tpi7.…  the same if the squad requires its members to share something, with a byte for the squad of the wing and one
//!           for that. tpi8 is for a private server
//!   tpf1.…  a friend code: a player's permanent id
//!
//! A squad also has a short code to read out, such as K7M2Q-83TF. The first part is from the server
//! and only finds the squad. The second is a secret of the members, which the server never gets.
use crate::model::{Needs, Team};
use data_encoding::BASE64URL_NOPAD;
use sha2::{Digest, Sha256};

pub type Key = [u8; 32];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    /// Such as https://example.org, see `Address`.
    pub address: String,
    pub fingerprint: Key,
    /// What a private server lets nobody in without.
    pub pass: Option<Pass>,
}

pub type Pass = [u8; 16];

/// What the server calls a squad.
pub type Name = [u8; 5];
pub type Short = [u8; 4];

/// Without the letters that look or sound like others.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Letters for a name or for the secret part of a short code. Each has 5 bits.
pub fn letters<const N: usize>() -> [u8; N] {
    letters_from(crate::crypto::random::<N>())
}

pub fn letters_from<const N: usize>(bytes: [u8; N]) -> [u8; N] {
    bytes.map(|byte| LETTERS[usize::from(byte % 32)])
}

pub fn is_name(name: &[u8]) -> bool {
    name.len() == 5 && name.iter().all(|letter| LETTERS.contains(letter))
}

pub fn short_text(name: &Name, secret: &Short) -> String {
    let text = |part: &[u8]| String::from_utf8_lossy(part).into_owned();
    format!("{}-{}", text(name), text(secret))
}

/// Reads a short code as people type it.
pub fn read_short(text: &str) -> Option<(Name, Short)> {
    let typed = text.to_ascii_uppercase().into_bytes().into_iter().filter(|b| !b" -".contains(b));
    let typed: Vec<u8> = typed.map(|b| match b { b'O' => b'0', b'I' | b'L' => b'1', b => b }).collect();
    let typed: [u8; 9] = typed.try_into().ok().filter(|t: &[u8; 9]| t.iter().all(|b| LETTERS.contains(b)))?;
    Some((*typed.first_chunk()?, *typed.last_chunk()?))
}

#[derive(PartialEq, Eq)]
pub enum Code {
    Server(Server),
    /// The squad of the wing that it leads into, and what the members have to share.
    Invite(Server, Name, Key, Option<Team>, Needs),
    Friend(Key),
}

const BROKEN: &str = "This code is damaged or incomplete. Copy it again.";

fn checksum(kind: &str, body: &[u8]) -> [u8; 4] {
    let hash = Sha256::new().chain_update(kind).chain_update(body).finalize();
    [hash[0], hash[1], hash[2], hash[3]]
}

fn write(kind: &str, parts: &[&[u8]]) -> String {
    let mut body = parts.concat();
    body.extend(checksum(kind, &body));
    format!("{kind}.{}", BASE64URL_NOPAD.encode(&body))
}

impl Code {
    pub fn write(&self) -> String {
        match self {
            Code::Server(s) => write(if s.pass.is_some() { "tps3" } else { "tps2" }, &[&s.fingerprint, s.pass.as_ref().map_or(&[], |pass| &pass[..]), s.address.as_bytes()]),
            Code::Invite(s, name, secret, squad, needs) => {
                // Up to 0.9.0 a program knows only the first two, and up to 0.10.2 not the last two. It says that it needs a
                // newer version then.
                let kind = match (needs.any(), squad.is_some(), s.pass.is_some()) {
                    (true, _, false) => "tpi7", (true, _, true) => "tpi8",
                    (_, false, false) => "tpi3", (_, false, true) => "tpi4", (_, true, false) => "tpi5", (_, true, true) => "tpi6",
                };
                let more = [Team::byte(*squad), needs.byte()];
                let more = &more[..if needs.any() { 2 } else { usize::from(squad.is_some()) }];
                write(kind, &[&s.fingerprint, secret, name, more, s.pass.as_ref().map_or(&[], |pass| &pass[..]), s.address.as_bytes()])
            }
            Code::Friend(id) => write("tpf1", &[id]),
        }
    }

    pub fn read(text: &str) -> Result<Code, String> {
        let text: String = text.split_whitespace().collect();
        let (kind, rest) = text.split_once('.').ok_or("This is not a Verseband code.")?;
        if !["tps2", "tps3", "tpi3", "tpi4", "tpi5", "tpi6", "tpi7", "tpi8", "tpf1"].contains(&kind) {
            return Err("This is not a Verseband code, or it needs a newer version.".into());
        }
        let bytes = BASE64URL_NOPAD.decode(rest.as_bytes()).map_err(|_| BROKEN)?;
        let (body, sum) = bytes.split_last_chunk::<4>().ok_or(BROKEN)?;
        if checksum(kind, body) != *sum {
            return Err(BROKEN.into());
        }
        let (first, rest) = body.split_first_chunk::<32>().ok_or(BROKEN)?;
        let server = |rest: &[u8]| -> Result<Server, String> {
            let (pass, address) = match kind {
                "tps3" | "tpi4" | "tpi6" | "tpi8" => rest.split_first_chunk().map(|(pass, address)| (Some(*pass), address)).ok_or(BROKEN)?,
                _ => (None, rest),
            };
            let address = std::str::from_utf8(address).map_err(|_| BROKEN)?;
            Address::read(address)?;
            Ok(Server { address: address.into(), fingerprint: *first, pass })
        };
        match kind {
            "tps2" | "tps3" => Ok(Code::Server(server(rest)?)),
            "tpi3" | "tpi4" | "tpi5" | "tpi6" | "tpi7" | "tpi8" => {
                let (secret, rest) = rest.split_first_chunk::<32>().ok_or(BROKEN)?;
                let (name, rest) = rest.split_first_chunk::<5>().filter(|(name, _)| is_name(&name[..])).ok_or(BROKEN)?;
                let (squad, needs, rest) = match (kind, rest) {
                    ("tpi5" | "tpi6", [squad, rest @ ..]) => (Team::read(*squad), Needs::default(), rest),
                    ("tpi7" | "tpi8", [squad, needs, rest @ ..]) => (Team::read(*squad), Needs::read(*needs).ok_or("This squad requires something that this version of Verseband does not know. Update it first.")?, rest),
                    ("tpi3" | "tpi4", rest) => (None, Needs::default(), rest),
                    _ => return Err(BROKEN.into()),
                };
                Ok(Code::Invite(server(rest)?, *name, *secret, squad, needs))
            }
            _ if rest.is_empty() => Ok(Code::Friend(*first)),
            _ => Err(BROKEN.into()),
        }
    }
}

/// Where a server is: `https://example.org` or `http://127.0.0.1:8470`. Which of the two makes no
/// difference to who can read what, because the server's own encryption is inside, see `web`.
#[derive(Debug, PartialEq, Eq)]
pub struct Address<'a> {
    pub secure: bool,
    /// A name, or a number. One of the sixth kind is without its brackets.
    pub host: &'a str,
    pub port: u16,
}

impl Address<'_> {
    /// With nothing in it that could trick the person who reads it.
    pub fn read(text: &str) -> Result<Address<'_>, String> {
        let bad = || format!("This is not an address such as https://example.org or http://192.168.0.10:8470: {}", crate::model::tidy(text, 80));
        let (secure, rest) = match (text.strip_prefix("https://"), text.strip_prefix("http://")) {
            (Some(rest), _) => (true, rest),
            (_, Some(rest)) => (false, rest),
            _ => return Err(bad()),
        };
        let numbers = rest.strip_prefix('[').and_then(|rest| rest.split_once(']'));
        let (host, port) = match numbers {
            Some((host, port)) if host.parse::<std::net::Ipv6Addr>().is_ok() => (host, port),
            Some(_) => return Err(bad()),
            None => rest.split_at(rest.find(':').unwrap_or(rest.len())),
        };
        let plain = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c));
        let port = match port.strip_prefix(':') {
            Some(port) if port.bytes().all(|b| b.is_ascii_digit()) => port.parse().ok().filter(|port| *port != 0),
            None if port.is_empty() => Some(if secure { 443 } else { 80 }),
            _ => None,
        };
        match port {
            Some(port) if text.len() <= 200 && (plain || numbers.is_some()) => Ok(Address { secure, host, port }),
            _ => Err(bad()),
        }
    }

    pub fn is_this_computer(&self) -> bool {
        ["127.0.0.1", "::1", "localhost"].contains(&self.host)
    }
}

/// For people to compare: the same on the server's window and here.
pub fn fingerprint_text(fingerprint: &Key) -> String {
    let hex = data_encoding::HEXUPPER.encode(fingerprint);
    hex.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap_or("")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_survive_the_trip_and_damage_is_noticed() {
        let server = Server { address: "https://example.org".into(), fingerprint: [7; 32], pass: None };
        let private = Server { pass: Some([5; 16]), ..server.clone() };
        let plain = server.clone();
        for code in [Code::Server(server.clone()), Code::Invite(server.clone(), *b"K7M2Q", [9; 32], None, Needs::default()), Code::Invite(server, *b"K7M2Q", [9; 32], Some(Team::Juliett), Needs::default()), Code::Server(private.clone()), Code::Invite(private.clone(), *b"K7M2Q", [9; 32], None, Needs::default()), Code::Invite(private.clone(), *b"K7M2Q", [9; 32], Some(Team::Alpha), Needs::default()), Code::Invite(private, *b"K7M2Q", [9; 32], None, Needs::PLACE_ONLY), Code::Invite(plain, *b"K7M2Q", [9; 32], Some(Team::Alpha), Needs::PLACE_ONLY), Code::Friend([3; 32])] {
            let text = code.write();
            assert!(Code::read(&format!("  {}\n {} ", &text[..20], &text[20..])).ok() == Some(Code::read(&text).ok().unwrap()));
            assert!(Code::read(&text).ok() == Some(code));
            for end in 0..text.len() {
                assert!(Code::read(&text[..end]).is_err());
            }
            for at in 0..text.len() {
                let mut other = text.clone().into_bytes();
                other[at] = if other[at] == b'A' { b'B' } else { b'A' };
                assert!(Code::read(std::str::from_utf8(&other).unwrap()).is_err());
            }
        }
    }

    #[test]
    fn short_codes_are_read_as_people_type_them() {
        assert_eq!(short_text(b"K7M2Q", b"83TF"), "K7M2Q-83TF");
        for typed in ["K7M2Q-83TF", " k7m2q 83tf ", "K7M2Q83TF"] {
            assert_eq!(read_short(typed), Some((*b"K7M2Q", *b"83TF")));
        }
        assert_eq!(read_short("OIL00-0000"), Some((*b"01100", *b"0000")));
        for bad in ["", "K7M2Q", "K7M2Q-83T", "K7M2Q-83TFF", "K7M2Q-83T!", "K7M2Q-83T\u{17f}", "tps2.abc"] {
            assert_eq!(read_short(bad), None, "{bad}");
        }
        assert!(is_name(&letters::<5>()) && !is_name(b"UUUUU"));
    }

    #[test]
    fn addresses() {
        for (text, secure, host, port) in [("http://127.0.0.1:8470", false, "127.0.0.1", 8470), ("https://example.org", true, "example.org", 443), ("http://localhost", false, "localhost", 80),
            ("http://[::1]:8470", false, "::1", 8470), ("https://[2001:db8::1]", true, "2001:db8::1", 443), ("https://my-pc.tail.ts.net:65535", true, "my-pc.tail.ts.net", 65535)] {
            assert_eq!(Address::read(text), Ok(Address { secure, host, port }));
        }
        for bad in ["", "example.org", "example.org:8470", "ftp://a:1", "https://", "https://:80", "http://host:", "http://host:0", "http://host:99999", "http://host:+80", "http://a b:1", "http://a/b", "http://a:1/b",
            "https://user@host", "https://ex\u{430}mple.org", "http://[zz]:1", "http://[::1", "http://[::1]8", "http://a\u{1b}[2J:1", "HTTPS://example.org", " https://example.org"] {
            assert!(Address::read(bad).is_err(), "{bad}");
        }
        let here = |text| Address::read(text).unwrap().is_this_computer();
        assert!(here("http://[::1]:5") && !here("http://localhost.example.org:5") && !here("https://127.0.0.1.example.org"));
    }
}

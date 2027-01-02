//! How somebody with a code gets into a squad. The code itself is never sent. Both sides show each
//! other that they know it (SPAKE2, RFC 9382), and get a key that nobody else has, not even the
//! server between them. Each try is good for one guess, and a member counts the wrong ones.
//!
//!   newcomer  "short" or "long", and a point          no guess can be checked with it
//!   member    a point                                  nor with this. If the squad requires its members to share
//!                                                      something, one more byte says what, before they come in
//!   newcomer  proof, and the key package, sealed       here the member sees if the code was right
//!   member    the way in, sealed
use crate::codes::{Key, Name, Short};
use crate::crypto::random;
use crate::model::Needs;
use crate::squad::{room_of, Secrets};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::XChaCha20Poly1305;
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// After so many wrong tries, the short code opens nothing until a member makes a new one.
pub const TRIES: u8 = 5;
const NONCE: usize = 24;

/// What a member answers first.
pub const COME: u8 = 0;
pub const WRONG: u8 = 1;
pub const CLOSED: u8 = 2;
pub const BUSY: u8 = 3;

/// How long a point is.
const POINT: usize = 33;

/// The squad's point, and what it requires. A version up to 0.10.2 cannot read the longer one, so it gets no further: it
/// could not show its player what the squad requires. The server can see that byte. That it is the right one, the
/// newcomer knows from the squad's key, see `Squad::needs`.
pub fn and_needs(mut point: Vec<u8>, needs: Needs) -> Vec<u8> {
    if needs.any() { point.push(needs.byte()) }
    point
}

/// And back. None if it requires something that only a newer version knows.
pub fn needs(answer: &[u8]) -> (&[u8], Option<Needs>) {
    match answer.split_at_checked(POINT) { Some((point, [byte])) => (point, Needs::read(*byte)), _ => (answer, Some(Needs::default())) }
}

#[derive(Clone)]
pub enum Secret {
    Short(Short),
    Long(Key),
}

impl Secret {
    fn kind(&self) -> u8 {
        match self { Secret::Short(_) => 0, Secret::Long(_) => 1 }
    }

    fn password(&self) -> Password {
        let bytes: &[u8] = match self { Secret::Short(s) => s, Secret::Long(s) => s };
        Password::new([&[self.kind()], bytes].concat())
    }
}

/// Where it happens, and between whom. A key from one place is worth nothing at another.
#[derive(Clone)]
pub struct Place {
    pub server: Key,
    pub squad: Name,
}

impl Place {
    fn sides(&self) -> (Identity, Identity) {
        let side = |side: &[u8]| Identity::new(&[side, &self.server, &room_of(&self.squad)].concat());
        (side(b"newcomer"), side(b"member"))
    }
}

/// The keys of one try.
struct Keys {
    proof: Zeroizing<Key>,
    package: Zeroizing<Key>,
    welcome: Zeroizing<Key>,
}

impl Keys {
    fn new(shared: &[u8], place: &Place, newcomer: &Key, member: &Key, points: [&[u8]; 2]) -> Keys {
        let from = Hkdf::<Sha256>::new(Some(b"transponder v4 knock"), shared);
        let about = [&place.server[..], &place.squad, newcomer, member, points[0], points[1]].concat();
        let key = |label: &[u8]| {
            let mut out = Zeroizing::new([0; 32]);
            from.expand(&[label, &about].concat(), &mut *out).expect("32 bytes are not too many");
            out
        };
        Keys { proof: key(b"proof"), package: key(b"package"), welcome: key(b"welcome") }
    }
}

fn seal(key: &Key, plain: &[u8]) -> Vec<u8> {
    let nonce: [u8; NONCE] = random();
    let sealed = XChaCha20Poly1305::new(&(*key).into()).encrypt(&nonce.into(), plain).unwrap_or_default();
    [&nonce[..], &sealed].concat()
}

fn open(key: &Key, sealed: &[u8]) -> Option<Vec<u8>> {
    let (nonce, sealed) = sealed.split_first_chunk::<NONCE>()?;
    XChaCha20Poly1305::new(&(*key).into()).decrypt(&(*nonce).into(), sealed).ok()
}

/// What a newcomer gets.
#[derive(Serialize, Deserialize)]
pub struct Entrance {
    pub welcome: Vec<u8>,
    pub secrets: Secrets,
    pub tried: u8,
    /// The server's number of the next change.
    pub count: u64,
}

pub struct Knocking {
    place: Place,
    me: Key,
    half: Spake2<Ed25519Group>,
    point: Vec<u8>,
}

impl Knocking {
    /// The first message to the squad.
    pub fn start(place: Place, me: Key, secret: &Secret) -> (Knocking, Vec<u8>) {
        let (a, b) = place.sides();
        let (half, point) = Spake2::start_a(&secret.password(), &a, &b);
        let first = [&[secret.kind()], &point[..]].concat();
        (Knocking { place, me, half, point }, first)
    }

    /// The second message, with our key package. None if the answer is none.
    pub fn show(self, member: &Key, point: &[u8], package: &[u8]) -> Option<(Awaiting, Vec<u8>)> {
        let shared = Zeroizing::new(self.half.finish(point).ok()?);
        let keys = Keys::new(&shared, &self.place, &self.me, member, [&self.point, point]);
        let second = [&keys.proof[..], &seal(&keys.package, package)].concat();
        Some((Awaiting(keys), second))
    }
}

pub struct Awaiting(Keys);

impl Awaiting {
    pub fn enter(&self, sealed: &[u8]) -> Option<Entrance> {
        serde_json::from_slice(&Zeroizing::new(open(&self.0.welcome, sealed)?)).ok()
    }
}

/// A member's side of one try.
pub struct Opening {
    keys: Keys,
    pub short: bool,
}

impl Opening {
    /// Whether the first message is about the short code. None if it is nothing at all.
    pub fn is_short(first: &[u8]) -> Option<bool> {
        match first.first()? { 0 => Some(true), 1 => Some(false), _ => None }
    }

    /// The answer to the first message.
    pub fn answer(place: &Place, me: &Key, newcomer: &Key, secrets: &Secrets, first: &[u8]) -> Option<(Opening, Vec<u8>)> {
        let short = Opening::is_short(first)?;
        let secret = if short { Secret::Short(secrets.short) } else { Secret::Long(secrets.long) };
        let (a, b) = place.sides();
        let (half, point) = Spake2::<Ed25519Group>::start_b(&secret.password(), &a, &b);
        let shared = Zeroizing::new(half.finish(&first[1..]).ok()?);
        Some((Opening { keys: Keys::new(&shared, place, newcomer, me, [&first[1..], &point]), short }, point))
    }

    /// The key package, if the newcomer knows the code.
    pub fn check(&self, second: &[u8]) -> Option<Vec<u8>> {
        let (proof, sealed) = second.split_first_chunk::<32>()?;
        bool::from(proof.ct_eq(&*self.keys.proof)).then(|| open(&self.keys.package, sealed))?
    }

    pub fn let_in(&self, entrance: &Entrance) -> Vec<u8> {
        seal(&self.keys.welcome, &Zeroizing::new(serde_json::to_vec(entrance).unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meet(secret: &Secret, there: &Place, here: &Place, secrets: &Secrets) -> bool {
        let (new, member) = (random(), random());
        let (knocking, first) = Knocking::start(there.clone(), new, secret);
        let (opening, point) = Opening::answer(here, &member, &new, secrets, &first).unwrap();
        let (awaiting, second) = knocking.show(&member, &point, b"package").unwrap();
        let right = opening.check(&second) == Some(b"package".to_vec());
        let sealed = opening.let_in(&Entrance { welcome: b"in".to_vec(), secrets: secrets.clone(), tried: 1, count: 1 });
        assert_eq!(awaiting.enter(&sealed).is_some_and(|e| e.welcome == b"in"), right);
        right
    }

    #[test]
    fn only_the_right_code_at_the_right_place_opens() {
        let place = Place { server: random(), squad: *b"K7M2Q" };
        let secrets = Secrets { version: 1, short: *b"83TF", long: random() };
        assert!(meet(&Secret::Short(*b"83TF"), &place, &place, &secrets));
        assert!(meet(&Secret::Long(secrets.long), &place, &place, &secrets));
        assert!(!meet(&Secret::Short(*b"83TG"), &place, &place, &secrets));
        assert!(!meet(&Secret::Long(random()), &place, &place, &secrets));
        assert!(!meet(&Secret::Short(*b"83TF"), &Place { server: random(), ..place.clone() }, &place, &secrets));
        assert!(!meet(&Secret::Short(*b"83TF"), &Place { squad: *b"K7M2R", ..place.clone() }, &place, &secrets));
    }

    #[test]
    fn a_server_in_between_cannot_change_who_talks_to_whom() {
        let place = Place { server: random(), squad: *b"K7M2Q" };
        let secrets = Secrets { version: 1, short: *b"83TF", long: random() };
        let (new, member, eve): (Key, Key, Key) = (random(), random(), random());
        let (knocking, first) = Knocking::start(place.clone(), new, &Secret::Short(*b"83TF"));
        let (opening, point) = Opening::answer(&place, &member, &eve, &secrets, &first).unwrap(); // says it is Eve
        let (_, second) = knocking.show(&member, &point, b"package").unwrap();
        assert!(opening.check(&second).is_none());
        assert!(Opening::answer(&place, &member, &new, &secrets, b"").is_none());
        assert!(Opening::answer(&place, &member, &new, &secrets, &[0; 34]).is_none());
        assert!(Opening::answer(&place, &member, &new, &secrets, &[7; 34]).is_none());
    }
}

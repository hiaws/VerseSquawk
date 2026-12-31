//! How a message is sealed. Four layers, each with its own purpose:
//!
//!   signature   with the sender's temporary key: members cannot pretend to be each other
//!   encryption  on the Tacnet with the squad's changing key, see `squad`; on All stations with the
//!               sender's own, see `stations`; on IFF with the net's, which hides nothing
//!   for friends a second encryption inside, with a key that only friends get, see `friends`. Who has a
//!               choice of their own gets a message that only they can open, see `drawers`
//!   TLS         to the server: others on the network do not even see the temporary ids
//!
//! Every state has the same length, so the server cannot guess the ship from it. The marks for friends
//! are longer, and go out only when somebody needs them. So are the drawers, see docs/MESSAGES.md.
use crate::codes::Key;
use crate::model::{Beacon, Choice, Net, Team};
use crate::wing::{Signs, SIGNS};
use crate::wire::{self, Also};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::XChaCha20Poly1305;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

pub const MAX_FRIENDS: usize = 64;
/// One place for each friend: a tag to find it by, and the key to what is only for friends.
pub const SLOT: usize = 32;
pub const SLOTS: usize = SLOT * MAX_FRIENDS;
const NONCE: usize = 24;
const TAG: usize = 16;
const SIGNATURE: usize = 64;
/// A state, always filled up to this, and what a squad's programs tell each other.
pub const STATE: usize = 576;
/// The marks by which friends recognise the player.
pub const MARKS: usize = 8 + 8 + 32 + SLOTS;
/// The same, sealed for the nets without a squad. One byte says which of both it is.
pub const SEALED_STATE: usize = NONCE + SIGNATURE + STATE + 1 + TAG;
pub const SEALED_MARKS: usize = NONCE + SIGNATURE + MARKS + 1 + TAG;
/// What one friend gets who has a choice of their own, on IFF only. See `drawers`.
pub const DRAWER: usize = 2560 + crate::hands::HEAD;
pub const SEALED_DRAWER: usize = NONCE + SIGNATURE + 8 + 8 + DRAWER + TAG + 1 + TAG;
/// What a listener on All stations says first: the key to seal for them with.
pub const SEALED_HELLO: usize = NONCE + SIGNATURE + 32 + TAG;

const SIGN_MESSAGE: &[u8] = b"transponder message v4";
const SIGN_HELLO: &[u8] = b"transponder hello v5";
const SIGN_ALSO: &[u8] = b"transponder also v5";
const SIGN_JOIN: &[u8] = b"transponder join v4";

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("Windows has no random numbers");
    bytes
}

/// The temporary id: a key pair that exists only while the program runs.
#[derive(Clone)]
pub struct Session(SigningKey);

impl Session {
    pub fn new() -> Session {
        Session(SigningKey::from_bytes(&Zeroizing::new(random())))
    }

    pub fn id(&self) -> Key {
        self.0.verifying_key().to_bytes()
    }

    pub(crate) fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.0.sign(message).to_bytes()
    }

    /// Shows the server that this id is ours. It is good for one connection to one server only.
    pub fn join(&self, certificate: &Key, challenge: &Key, room: &Key) -> [u8; 64] {
        self.0.sign(&[SIGN_JOIN, certificate, challenge, room].concat()).to_bytes()
    }

    /// Says that whoever has this id also has `other` in `room`, which is another net's. A room belongs to
    /// one server or one squad, so nobody can use the sentence anywhere else, or for themselves.
    pub fn vouch(&self, room: &Key, other: &Key) -> Also {
        Also { id: self.id(), proof: self.0.sign(&[SIGN_ALSO, room, other].concat()).to_bytes() }
    }
}

impl Also {
    /// Whether it was said about `from` in `room`, by whom it names.
    pub fn is_true(&self, room: &Key, from: &Key) -> bool {
        is_signed(&self.id, &[SIGN_ALSO, room, from], &self.proof)
    }
}

fn is_signed(by: &Key, what: &[&[u8]], signature: &[u8; SIGNATURE]) -> bool {
    VerifyingKey::from_bytes(by).is_ok_and(|key| key.verify_strict(&what.concat(), &Signature::from_bytes(signature)).is_ok())
}

impl Default for Session {
    fn default() -> Self {
        Session::new()
    }
}

pub fn may_join(id: &Key, certificate: &Key, challenge: &Key, room: &Key, signature: &[u8; 64]) -> bool {
    is_signed(id, &[SIGN_JOIN, certificate, challenge, room], signature)
}

/// The key of a net for everybody, and what follows from it.
pub struct Group {
    cipher: XChaCha20Poly1305,
    room: Key,
}

impl Group {
    pub fn new(key: Key) -> Group {
        let derive = |label: &[u8]| {
            let mut out = Zeroizing::new([0; 32]);
            Hkdf::<Sha256>::new(None, &key).expand(label, &mut *out).expect("32 bytes are not too many");
            out
        };
        let message = derive(b"transponder v4 message key");
        Group { cipher: XChaCha20Poly1305::new(&(*message).into()), room: *derive(b"transponder v4 room") }
    }

    /// The one net on a server where friends find each other. Everybody who knows the server can
    /// join it, and the server itself can. So nothing is in its messages but what is sealed for friends.
    pub fn iff(server: &Key) -> Group {
        let mut key = [0; 32];
        Hkdf::<Sha256>::new(Some(b"transponder v4 iff"), server).expand(b"net", &mut key).expect("32 bytes are not too many");
        Group::new(key)
    }

    /// The net of all strangers on a server. Everybody who knows the server can work out the key. It only
    /// finds the room, and opens nothing that anybody says, see `stations`. Up to 0.7.0 every shard had a room
    /// of its own, so those programs are not heard here.
    pub fn stations(server: &Key) -> Group {
        let mut key = [0; 32];
        // The old name stays: a new one would be another key.
        Hkdf::<Sha256>::new(Some(b"versesquawk strangers"), server).expand(b"net", &mut key).expect("32 bytes are not too many");
        Group::new(key)
    }

    /// What the server knows the net by. The key does not follow from it.
    pub fn room(&self) -> &Key {
        &self.room
    }

    /// The same room with another key for the messages.
    pub(crate) fn with(&self, key: &Key) -> Group {
        Group { cipher: XChaCha20Poly1305::new(&(*key).into()), room: self.room }
    }

    pub fn seal(&self, from: &Session, message: &Message) -> Result<Vec<u8>, String> {
        self.close(SIGN_MESSAGE, from, &message.write()?)
    }

    /// None if anything about it is wrong: another key, another sender, or a changed byte.
    pub fn open(&self, from: &Key, sealed: &[u8]) -> Option<Message> {
        if ![SEALED_STATE, SEALED_MARKS, SEALED_DRAWER].contains(&sealed.len()) {
            return None;
        }
        Message::read(&self.unclose(SIGN_MESSAGE, from, sealed)?)
    }

    /// The key with which others can seal something for `from`. The signature shows that it is
    /// theirs, in this room and under this temporary id.
    pub(crate) fn hello(&self, from: &Session, public: &Key) -> Result<Vec<u8>, String> {
        self.close(SIGN_HELLO, from, public)
    }

    pub(crate) fn read_hello(&self, from: &Key, sealed: &[u8]) -> Option<Key> {
        if sealed.len() != SEALED_HELLO {
            return None;
        }
        self.unclose(SIGN_HELLO, from, sealed)?.as_slice().try_into().ok()
    }

    fn close(&self, label: &[u8], from: &Session, what: &[u8]) -> Result<Vec<u8>, String> {
        let id = from.id();
        let signature = from.0.sign(&[label, &self.room, &id, what].concat());
        let body = Zeroizing::new([&signature.to_bytes()[..], what].concat());
        let nonce: [u8; NONCE] = random();
        let sealed = self.cipher.encrypt(&nonce.into(), Payload { msg: &body, aad: &id }).map_err(|_| "Sealing failed.")?;
        Ok([&nonce[..], &sealed].concat())
    }

    fn unclose(&self, label: &[u8], from: &Key, sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, sealed) = sealed.split_first_chunk::<NONCE>()?;
        let plain = self.cipher.decrypt(&(*nonce).into(), Payload { msg: sealed, aad: from }).ok()?;
        let (signature, body) = plain.split_first_chunk::<SIGNATURE>()?;
        is_signed(from, &[label, &self.room, from, body], signature).then(|| body.to_vec())
    }
}

/// A key from something that can be guessed. Every guess needs this time and 64 MiB of memory.
pub fn slow(password: &[u8], salt: &[u8]) -> Result<Zeroizing<Key>, String> {
    let mut key = Zeroizing::new([0; 32]);
    let params = Params::new(64 * 1024, 3, 1, None).map_err(|e| e.to_string())?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into(password, salt, &mut *key).map_err(|e| e.to_string())?;
    Ok(key)
}

/// Says which marks belong to a state: the beginning of their salt.
pub type Mark = [u8; 8];

/// How the player is now. Always the whole, never only what changed.
pub struct State {
    /// Goes up with every message, so that an old one cannot be played again.
    pub number: u64,
    pub time_ms: u64,
    pub mark: Mark,
    /// Sealed again. Random bytes if there is nothing for friends. On one net it always has the same length.
    pub for_friends: Vec<u8>,
    pub beacon: Beacon,
    /// The sender's temporary id on All stations, with the proof.
    pub also: Option<Also>,
    /// The icons of all squads of the wing. Only on the Tacnet.
    pub signs: Signs,
}

/// What friends recognise. For everybody else these are random bytes, see `friends`.
pub struct Marks {
    pub number: u64,
    pub time_ms: u64,
    /// New for every set of places, so that two of them have nothing in common.
    pub salt: Key,
    pub slots: [u8; SLOTS],
}

/// What the player gives one friend. Only the two of them can open it, and only that friend notices whom it
/// is for.
pub struct Drawer {
    pub number: u64,
    pub time_ms: u64,
    pub sealed: Vec<u8>,
}

pub enum Message {
    State(State),
    Marks(Box<Marks>),
    Drawer(Drawer),
}

impl Marks {
    pub fn mark(&self) -> Mark {
        mark(&self.salt)
    }
}

pub fn mark(salt: &Key) -> Mark {
    std::array::from_fn(|at| salt[at])
}

/// What a state has before the part for friends.
const HEAD: usize = 8 + 8 + 8 + 2;
/// Where the icons of the squads are, and after them the squad of the sender.
const WING: usize = STATE - 1 - SIGNS;
const A_STATE: u8 = 0;
const SOME_MARKS: u8 = 1;
const A_DRAWER: u8 = 2;

impl Message {
    /// Always as long as others of its kind, and one byte that says which.
    pub(crate) fn write(&self) -> Result<Vec<u8>, String> {
        let (mut body, kind) = match self {
            Message::State(s) => {
                let text = wire::write(&s.beacon, s.also.as_ref());
                let mut body = [&s.number.to_be_bytes()[..], &s.time_ms.to_be_bytes(), &s.mark, &(s.for_friends.len() as u16).to_be_bytes(), &s.for_friends, &text].concat();
                if body.len() > STATE {
                    return Err("The message is too long.".into());
                }
                body.resize(STATE, 0);
                // At the very end, where versions up to 0.9.0 do not look and have a zero. On a net where not all are
                // in one squad, it stays a zero.
                if s.beacon.squad.is_some() || s.signs != Signs::default() {
                    if HEAD + s.for_friends.len() + text.len() > WING { return Err("The message is too long.".into()) }
                    body[WING..STATE - 1].copy_from_slice(&s.signs.write());
                    body[STATE - 1] = Team::byte(s.beacon.squad);
                }
                (body, A_STATE)
            }
            Message::Marks(m) => ([&m.number.to_be_bytes()[..], &m.time_ms.to_be_bytes(), &m.salt, &m.slots].concat(), SOME_MARKS),
            Message::Drawer(d) if d.sealed.len() == DRAWER + TAG => ([&d.number.to_be_bytes()[..], &d.time_ms.to_be_bytes(), &d.sealed].concat(), A_DRAWER),
            Message::Drawer(_) => return Err("The message for a friend has the wrong length.".into()),
        };
        body.push(kind);
        Ok(body)
    }

    pub(crate) fn read(body: &[u8]) -> Option<Message> {
        let (kind, body) = body.split_last()?;
        let (number, rest) = body.split_first_chunk::<8>()?;
        let (time_ms, rest) = rest.split_first_chunk::<8>()?;
        let (number, time_ms) = (u64::from_be_bytes(*number), u64::from_be_bytes(*time_ms));
        match *kind {
            A_STATE if body.len() == STATE => {
                let (mark, rest) = rest.split_first_chunk::<8>()?;
                let (length, rest) = rest.split_first_chunk::<2>()?;
                let (for_friends, rest) = rest.split_at_checked(u16::from_be_bytes(*length) as usize)?;
                let (beacon, also) = wire::read(rest)?;
                let beacon = Beacon { squad: Team::read(body[STATE - 1]), ..beacon };
                let signs = body[WING..].first_chunk().map(|signs| Signs::read(*signs)).unwrap_or_default();
                Some(Message::State(State { number, time_ms, mark: *mark, for_friends: for_friends.to_vec(), beacon, also, signs }))
            }
            SOME_MARKS if body.len() == MARKS => {
                let (salt, slots) = rest.split_first_chunk::<32>()?;
                Some(Message::Marks(Box::new(Marks { number, time_ms, salt: *salt, slots: slots.try_into().ok()? })))
            }
            A_DRAWER if rest.len() == DRAWER + TAG => Some(Message::Drawer(Drawer { number, time_ms, sealed: rest.to_vec() })),
            _ => None,
        }
    }
}

/// How long the part for friends is on this net, without its seal. The server can open the outer layer
/// on IFF, so the length must not depend on what is in it.
fn private(net: Net) -> usize {
    match net {
        Net::Tacnet => wire::HANDLE,
        Net::Iff => wire::PLAIN + wire::ALSO + 1, // and what of the standard is on
        Net::Stations => 0,
    }
}

/// The order is the format, see docs/MESSAGES.md.
fn in_bits(choice: Choice) -> u8 {
    let Choice { handle, place, ship, condition, flight, money, intent, .. } = choice;
    [handle, place, ship, condition, flight, money, intent].into_iter().enumerate().map(|(at, on)| u8::from(on) << at).sum()
}

fn from_bits(bits: u8) -> Choice {
    let on = |at: u8| bits & 1 << at != 0;
    Choice { handle: on(0), place: on(1), ship: on(2), condition: on(3), flight: on(4), money: on(5), intent: on(6), ..Choice::default() }
}

/// The key to what a player sends only to friends. It is new with every new set of marks. That to a drawer
/// belongs to two friends and one transmission instead.
pub struct FriendKey(pub(crate) Zeroizing<[u8; 16]>);

impl FriendKey {
    pub fn new() -> FriendKey {
        FriendKey(Zeroizing::new(random()))
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        let mut key = Zeroizing::new([0; 32]);
        Hkdf::<Sha256>::new(None, &*self.0).expand(b"transponder v4 for friends", &mut *key).expect("32 bytes are not too many");
        XChaCha20Poly1305::new(&(*key).into())
    }

    /// The numbers of a sender only go up, and the key belongs to one sender. So none comes twice.
    fn nonce(number: u64) -> [u8; NONCE] {
        let mut nonce = [0; NONCE];
        nonce[..8].copy_from_slice(&number.to_be_bytes());
        nonce
    }

    /// `standard` is what all friends are given on IFF. A ship that nobody flies now is given all the same.
    /// Up to 0.7.0 programs know only the first three.
    pub fn seal(&self, net: Net, from: &Key, number: u64, beacon: &Beacon, also: Option<&Also>, standard: Choice) -> Result<Vec<u8>, String> {
        let mut body = Zeroizing::new(wire::write(beacon, also));
        if body.len() > private(net) {
            return Err("The message for friends is too long.".into());
        }
        body.resize(private(net), 0);
        if net == Net::Iff { body[private(net) - 1] = in_bits(standard) }
        self.cipher().encrypt(&FriendKey::nonce(number).into(), Payload { msg: &body, aad: from }).map_err(|_| "Sealing failed.".into())
    }

    pub fn open(&self, from: &Key, number: u64, sealed: &[u8]) -> Option<(Beacon, Option<Also>, Choice)> {
        let body = self.cipher().decrypt(&FriendKey::nonce(number).into(), Payload { msg: sealed, aad: from }).ok()?;
        let (standard, rest) = body.split_last()?;
        let standard = from_bits(*standard);
        // That byte is no part of the beacon, which can fill all of the rest.
        let (beacon, also) = wire::read(rest)?;
        Some((beacon, also, standard))
    }

    pub(crate) fn seal_drawer(&self, from: &Key, number: u64, body: &[u8]) -> Result<Vec<u8>, String> {
        self.cipher().encrypt(&FriendKey::nonce(number).into(), Payload { msg: body, aad: from }).map_err(|_| "Sealing failed.".into())
    }

    pub(crate) fn open_drawer(&self, from: &Key, number: u64, sealed: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        self.cipher().decrypt(&FriendKey::nonce(number).into(), Payload { msg: sealed, aad: from }).ok().map(Zeroizing::new)
    }
}

/// Looks like the part for friends to everybody who is none.
pub fn nothing_for_friends(net: Net) -> Vec<u8> {
    if private(net) == 0 {
        return Vec::new();
    }
    let mut bytes = vec![0; private(net) + TAG];
    getrandom::fill(&mut bytes).expect("Windows has no random numbers");
    bytes
}

impl Default for FriendKey {
    fn default() -> Self {
        FriendKey::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Status;

    const SHIP: Choice = Choice { callsign: false, handle: true, ship: true, condition: true, place: false, flight: false, money: true, intent: true, friends: false };
    use crate::wire::tests::longest;

    fn message(callsign: &str, ship: Option<String>) -> Message {
        let beacon = Beacon { callsign: callsign.into(), ship, status: Some(Status::Flying), ..Beacon::default() };
        Message::State(State { signs: Default::default(), number: 1, time_ms: 2, mark: random(), for_friends: nothing_for_friends(Net::Tacnet), beacon, also: None })
    }

    fn beacon(message: Option<Message>) -> Option<Beacon> {
        match message? { Message::State(state) => Some(state.beacon), _ => None }
    }

    #[test]
    fn only_the_group_can_open_it_and_no_byte_can_change() {
        let (group, ada) = (Group::new(random()), Session::new());
        let sealed = group.seal(&ada, &message("Ada", Some("Cutlass".into()))).unwrap();
        assert_eq!(beacon(group.open(&ada.id(), &sealed)).unwrap().callsign, "Ada");
        assert!(!sealed.windows(7).any(|part| part == b"Cutlass"));
        assert!(Group::new(random()).open(&ada.id(), &sealed).is_none());
        for at in (0..sealed.len()).step_by(37).chain([sealed.len() - 1]) {
            let mut other = sealed.clone();
            other[at] ^= 1;
            assert!(group.open(&ada.id(), &other).is_none(), "{at}");
        }
        assert!(group.open(&ada.id(), &sealed[..sealed.len() - 1]).is_none());
    }

    #[test]
    fn a_member_cannot_speak_for_another() {
        let (group, ada, eve) = (Group::new(random()), Session::new(), Session::new());
        let sealed = group.seal(&eve, &message("Ada", None)).unwrap();
        assert!(group.open(&ada.id(), &sealed).is_none());
        // Eve has the group's key, so she can also encrypt again under Ada's id. The signature stops her.
        let (nonce, inner) = sealed.split_first_chunk::<NONCE>().unwrap();
        let plain = group.cipher.decrypt(&(*nonce).into(), Payload { msg: inner, aad: &eve.id() }).unwrap();
        let again = group.cipher.encrypt(&(*nonce).into(), Payload { msg: &plain, aad: &ada.id() }).unwrap();
        assert!(group.open(&ada.id(), &[&nonce[..], &again].concat()).is_none());
    }

    #[test]
    fn every_state_has_the_same_length() {
        let (group, ada, key, also) = (Group::new(random()), Session::new(), FriendKey::new(), Session::new().vouch(&random(), &random()));
        for net in Net::ALL {
            // The longest that this net can carry: the condition only on the Tacnet, all else on IFF for friends.
            let plain = Beacon { condition: None, ..longest() };
            let handle = Beacon { handle: longest().handle, ..Beacon::default() };
            let (all, private) = match net { Net::Tacnet => (Beacon { squad: Some(Team::Juliett), ..longest() }, Some(handle)), Net::Iff => (Beacon::default(), Some(plain)), Net::Stations => (Beacon { ship: None, ..plain }, None) };
            let state = |beacon: &Beacon, private: &Option<Beacon>| {
                let for_friends = private.as_ref().map_or_else(|| nothing_for_friends(net), |private| key.seal(net, &ada.id(), 1, private, Some(&also).filter(|_| net == Net::Iff), SHIP).unwrap());
                Message::State(State { signs: Default::default(), number: 1, time_ms: 2, mark: random(), for_friends, beacon: beacon.clone(), also: Some(also.clone()).filter(|_| net == Net::Tacnet) })
            };
            let sealed = group.seal(&ada, &state(&all, &private)).unwrap();
            assert_eq!((sealed.len(), group.seal(&ada, &state(&Beacon::default(), &None)).unwrap().len()), (SEALED_STATE, SEALED_STATE), "{net:?}");
            let Some(Message::State(back)) = group.open(&ada.id(), &sealed) else { panic!() };
            assert_eq!((&back.beacon, back.for_friends.len()), (&all, nothing_for_friends(net).len()));
            assert_eq!(private.is_some().then(|| key.open(&ada.id(), 1, &back.for_friends).unwrap().0), private);
            if net == Net::Iff { assert_eq!(key.open(&ada.id(), 1, &back.for_friends).unwrap().2, SHIP) }
        }
        let marks = Message::Marks(Box::new(Marks { number: 1, time_ms: 2, salt: random(), slots: random() }));
        assert_eq!(group.seal(&ada, &marks).unwrap().len(), SEALED_MARKS);
        let drawer = |body: usize| Message::Drawer(Drawer { number: 9, time_ms: 2, sealed: key.seal_drawer(&ada.id(), 9, &vec![0; body]).unwrap() });
        let sealed = group.seal(&ada, &drawer(DRAWER)).unwrap();
        assert_eq!(sealed.len(), SEALED_DRAWER);
        assert!(matches!(group.open(&ada.id(), &sealed), Some(Message::Drawer(Drawer { number: 9, time_ms: 2, sealed })) if key.open_drawer(&ada.id(), 9, &sealed).is_some() && key.open_drawer(&ada.id(), 8, &sealed).is_none()));
        assert!(group.seal(&ada, &drawer(DRAWER - 1)).is_err());
    }

    #[test]
    fn the_squad_is_where_older_versions_do_not_look() {
        let state = |squad| Message::State(State { signs: Default::default(), number: 1, time_ms: 2, mark: random(), for_friends: vec![], beacon: Beacon { callsign: "Ada".into(), squad, ..Beacon::default() }, also: None });
        for squad in Team::ALL.map(Some).into_iter().chain([None]) {
            let body = state(squad).write().unwrap();
            assert_eq!(body[STATE - 1], Team::byte(squad));
            assert!(matches!(Message::read(&body), Some(Message::State(State { beacon, .. })) if beacon.squad == squad && beacon.callsign == "Ada"));
            // Everything else is as it would be without one.
            assert_eq!(wire::read(&body[HEAD..STATE]).unwrap().0, Beacon { callsign: "Ada".into(), ..Beacon::default() });
        }
        let mut signs = Signs::default();
        Team::ALL.into_iter().for_each(|squad| signs.set(squad, Some(crate::wing::Kind::Command)));
        let Message::State(with) = state(None) else { panic!() };
        let body = Message::State(State { signs, ..with }).write().unwrap();
        assert!(matches!(Message::read(&body), Some(Message::State(State { beacon, signs: back, .. })) if beacon.squad.is_none() && back == signs));
        assert_eq!(wire::read(&body[HEAD..STATE]).unwrap().0, Beacon { callsign: "Ada".into(), ..Beacon::default() });
        let mut newer = state(None).write().unwrap();
        newer[STATE - 1] = 77;
        assert!(matches!(Message::read(&newer), Some(Message::State(State { beacon, .. })) if beacon.squad.is_none()));
    }

    #[test]
    fn what_is_for_friends_opens_only_with_their_key_and_for_its_sender() {
        let (ada, eve, key) = (Session::new(), Session::new(), FriendKey::new());
        let beacon = Beacon { handle: Some("Ada_Lovelace".into()), ..Beacon::default() };
        let sealed = key.seal(Net::Tacnet, &ada.id(), 7, &beacon, None, Choice::default()).unwrap();
        assert_eq!(key.open(&ada.id(), 7, &sealed), Some((beacon, None, Choice::default())));
        assert_eq!(FriendKey::new().open(&ada.id(), 7, &sealed), None);
        assert_eq!(key.open(&ada.id(), 8, &sealed), None, "it belongs to one message");
        assert_eq!(key.open(&eve.id(), 7, &sealed), None, "Eve cannot pass it off as her own");
    }

    #[test]
    fn nobody_can_claim_the_id_of_somebody_else_on_all_stations() {
        let (ada, squad, eve, room) = (Session::new(), Session::new(), Session::new(), random());
        let also = ada.vouch(&room, &squad.id());
        assert!(also.is_true(&room, &squad.id()));
        assert!(!also.is_true(&room, &eve.id()), "Eve has only copied it");
        assert!(!also.is_true(&random(), &squad.id()), "it was said in another room");
        assert!(!Also { id: ada.id(), ..eve.vouch(&room, &eve.id()) }.is_true(&room, &eve.id()), "Eve has signed it herself");
    }

    #[test]
    fn strangers_have_a_net_of_their_own_on_every_server() {
        let server = random();
        let here = *Group::stations(&server).room();
        assert_eq!(here, *Group::stations(&server).room());
        assert!(here != *Group::stations(&random()).room() && here != *Group::iff(&server).room());
    }

    #[test]
    fn the_iff_net_is_another_one_on_every_server() {
        let server = random();
        assert_eq!(Group::iff(&server).room(), Group::iff(&server).room());
        assert_ne!(Group::iff(&server).room(), Group::iff(&random()).room());
        assert_ne!(Group::iff(&server).room(), &server);
    }

    #[test]
    fn joining_works_for_one_connection_to_one_server() {
        let ada = Session::new();
        let (cert, challenge, room) = (random(), random(), random());
        let signature = ada.join(&cert, &challenge, &room);
        assert!(may_join(&ada.id(), &cert, &challenge, &room, &signature));
        assert!(!may_join(&ada.id(), &random(), &challenge, &room, &signature));
        assert!(!may_join(&ada.id(), &cert, &random(), &room, &signature));
        assert!(!may_join(&ada.id(), &cert, &challenge, &random(), &signature));
        assert!(!may_join(&Session::new().id(), &cert, &challenge, &room, &signature));
    }
}

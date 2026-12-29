//! How a message is sealed. Four layers, each with its own purpose:
//!
//!   signature   with the sender's temporary key: members cannot pretend to be each other
//!   encryption  on the Tacnet with the squad's changing key, see `squad`; on All stations with the
//!               sender's own, see `stations`; on IFF with the net's, which hides nothing
//!   for friends a second encryption inside, with a key that only friends get, see `friends`
//!   TLS         to the server: others on the network do not even see the temporary ids
//!
//! Every state has the same length, so the server cannot guess the ship from it. The marks for friends
//! are longer, and go out only when somebody needs them, see docs/MESSAGES.md.
use crate::codes::Key;
use crate::model::{Beacon, Net};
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

    /// The net of everybody on one shard of the game. Who knows the shard's id can work out the key,
    /// and that is every player there. It finds the room and shows that somebody knows the id, but it
    /// opens nothing that anybody says, see `stations`. The server does not get the id. Whoever runs it
    /// could still try one id after the other, so this is slow on purpose, and starts anew on every server.
    pub fn stations(server: &Key, shard: &str) -> Result<Group, String> {
        let mut salt = [0; 16];
        Hkdf::<Sha256>::new(Some(b"transponder v4 stations"), server).expand(b"salt", &mut salt).expect("16 bytes are not too many");
        Ok(Group::new(*slow(shard.as_bytes(), &salt)?))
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
        if sealed.len() != SEALED_STATE && sealed.len() != SEALED_MARKS {
            return None;
        }
        Message::read(&self.unclose(SIGN_MESSAGE, from, sealed)?)
    }

    /// The key with which others can seal something for `from`. The seal shows that they know the shard, and
    /// the signature that it is theirs, in this room and under this temporary id.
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
}

/// What friends recognise. For everybody else these are random bytes, see `friends`.
pub struct Marks {
    pub number: u64,
    pub time_ms: u64,
    /// New for every set of places, so that two of them have nothing in common.
    pub salt: Key,
    pub slots: [u8; SLOTS],
}

pub enum Message {
    State(State),
    Marks(Box<Marks>),
}

impl Marks {
    pub fn mark(&self) -> Mark {
        mark(&self.salt)
    }
}

pub fn mark(salt: &Key) -> Mark {
    std::array::from_fn(|at| salt[at])
}

const A_STATE: u8 = 0;
const SOME_MARKS: u8 = 1;

impl Message {
    /// Always `STATE` or `MARKS` bytes, and one that says which.
    pub(crate) fn write(&self) -> Result<Vec<u8>, String> {
        let (mut body, kind) = match self {
            Message::State(s) => {
                let text = wire::write(&s.beacon, s.also.as_ref());
                let mut body = [&s.number.to_be_bytes()[..], &s.time_ms.to_be_bytes(), &s.mark, &(s.for_friends.len() as u16).to_be_bytes(), &s.for_friends, &text].concat();
                if body.len() > STATE {
                    return Err("The message is too long.".into());
                }
                body.resize(STATE, 0);
                (body, A_STATE)
            }
            Message::Marks(m) => ([&m.number.to_be_bytes()[..], &m.time_ms.to_be_bytes(), &m.salt, &m.slots].concat(), SOME_MARKS),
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
                Some(Message::State(State { number, time_ms, mark: *mark, for_friends: for_friends.to_vec(), beacon, also }))
            }
            SOME_MARKS if body.len() == MARKS => {
                let (salt, slots) = rest.split_first_chunk::<32>()?;
                Some(Message::Marks(Box::new(Marks { number, time_ms, salt: *salt, slots: slots.try_into().ok()? })))
            }
            _ => None,
        }
    }
}

/// How long the part for friends is on this net, without its seal. The server can open the outer layer
/// on IFF, so the length must not depend on what is in it.
fn private(net: Net) -> usize {
    match net {
        Net::Tacnet => wire::HANDLE,
        Net::Iff => wire::PLAIN + wire::ALSO,
        Net::Stations => 0,
    }
}

/// The key to what a player sends only to friends. It is new with every new set of marks.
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

    pub fn seal(&self, net: Net, from: &Key, number: u64, beacon: &Beacon, also: Option<&Also>) -> Result<Vec<u8>, String> {
        let mut body = Zeroizing::new(wire::write(beacon, also));
        if body.len() > private(net) {
            return Err("The message for friends is too long.".into());
        }
        body.resize(private(net), 0);
        self.cipher().encrypt(&FriendKey::nonce(number).into(), Payload { msg: &body, aad: from }).map_err(|_| "Sealing failed.".into())
    }

    pub fn open(&self, from: &Key, number: u64, sealed: &[u8]) -> Option<(Beacon, Option<Also>)> {
        wire::read(&self.cipher().decrypt(&FriendKey::nonce(number).into(), Payload { msg: sealed, aad: from }).ok()?)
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
    use crate::wire::tests::longest;

    fn message(callsign: &str, ship: Option<String>) -> Message {
        let beacon = Beacon { callsign: callsign.into(), ship, status: Some(Status::Flying), ..Beacon::default() };
        Message::State(State { number: 1, time_ms: 2, mark: random(), for_friends: nothing_for_friends(Net::Tacnet), beacon, also: None })
    }

    fn beacon(message: Option<Message>) -> Option<Beacon> {
        match message? { Message::State(state) => Some(state.beacon), Message::Marks(_) => None }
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
            let (all, private) = match net { Net::Tacnet => (longest(), Some(handle)), Net::Iff => (Beacon::default(), Some(plain)), Net::Stations => (Beacon { ship: None, ..plain }, None) };
            let state = |beacon: &Beacon, private: &Option<Beacon>| {
                let for_friends = private.as_ref().map_or_else(|| nothing_for_friends(net), |private| key.seal(net, &ada.id(), 1, private, Some(&also).filter(|_| net == Net::Iff)).unwrap());
                Message::State(State { number: 1, time_ms: 2, mark: random(), for_friends, beacon: beacon.clone(), also: Some(also.clone()).filter(|_| net == Net::Tacnet) })
            };
            let sealed = group.seal(&ada, &state(&all, &private)).unwrap();
            assert_eq!((sealed.len(), group.seal(&ada, &state(&Beacon::default(), &None)).unwrap().len()), (SEALED_STATE, SEALED_STATE), "{net:?}");
            let Some(Message::State(back)) = group.open(&ada.id(), &sealed) else { panic!() };
            assert_eq!((&back.beacon, back.for_friends.len()), (&all, nothing_for_friends(net).len()));
            assert_eq!(private.is_some().then(|| key.open(&ada.id(), 1, &back.for_friends).unwrap().0), private);
        }
        let marks = Message::Marks(Box::new(Marks { number: 1, time_ms: 2, salt: random(), slots: random() }));
        assert_eq!(group.seal(&ada, &marks).unwrap().len(), SEALED_MARKS);
    }

    #[test]
    fn what_is_for_friends_opens_only_with_their_key_and_for_its_sender() {
        let (ada, eve, key) = (Session::new(), Session::new(), FriendKey::new());
        let beacon = Beacon { handle: Some("Ada_Lovelace".into()), ..Beacon::default() };
        let sealed = key.seal(Net::Tacnet, &ada.id(), 7, &beacon, None).unwrap();
        assert_eq!(key.open(&ada.id(), 7, &sealed), Some((beacon, None)));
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
    fn every_shard_has_its_own_net_on_every_server() {
        let (server, shard) = (random(), "pub_test_1");
        let room = |server: &Key, shard: &str| *Group::stations(server, shard).unwrap().room();
        let here = room(&server, shard);
        assert_eq!(here, room(&server, shard));
        assert!(here != room(&server, "pub_test_2") && here != room(&random(), shard) && here != *Group::iff(&server).room());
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

//! The keys of All stations, where up to 100 strangers come and go.
//!
//! The key that follows from the server only finds the room. It opens nothing that anybody says. For that, everybody who is tuned in makes a key pair for this one
//! visit and says hello with its public half. Everybody who transmits has a key of their own and seals
//! it once for each listener. So a recording is worth nothing later.
//!
//!   chain     the key goes one step on with every message, and no step goes back. Who comes later gets it
//!             as it is then, and can read what is said last, but nothing before
//!   new key   before the first message after somebody has left, and every few minutes
//!   the end   all keys of a visit are gone with it
//!
//! It is still a public call. Everybody on the server can listen, and so can whoever runs it. But they have to be there as a listener, and everybody sees how many there are.
use crate::codes::Key;
use crate::overture::{Slip, SLIP};
use crate::crypto::{random, Group, Message, Session, SEALED_STATE};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::XChaCha20Poly1305;
use hkdf::Hkdf;
use sha2::Sha256;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::{Zeroize, Zeroizing};

const NONCE: usize = 24;
/// The key for one listener: where its chain is, the key, and the seal around both.
pub const SLOT: usize = 8 + 32 + 16;
/// A message: which one of the chain it is, and the rest.
pub const SEALED_CALL: usize = 8 + SEALED_STATE;

/// Many who come at once get the key together, and many who leave cause one new key.
const COME: Duration = Duration::from_secs(1);
const GONE: Duration = Duration::from_secs(5);
/// How old a key gets if nobody leaves.
const AGE: Duration = Duration::from_secs(180);
/// How many messages may be missing in between. The server leaves some out if there are too many.
const MISSING: u64 = 1024;
/// No honest chain gets that far, and it leaves room to count on.
const MAX_NUMBER: u64 = 1 << 48;
/// How many get a key at once. The rest have to wait for the next time.
pub const MAX_KEYS: usize = 100;
const MAX_OTHERS: usize = 256;

fn derive(salt: &[u8], from: &[u8], about: &[u8]) -> Zeroizing<Key> {
    let mut out = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(Some(salt), from).expand(about, &mut *out).expect("32 bytes are not too many");
    out
}

/// The key of one who transmits, before the message `number`.
#[derive(Clone)]
struct Chain {
    number: u64,
    key: Zeroizing<Key>,
}

impl Chain {
    /// The key of this message alone.
    fn message(&self) -> Zeroizing<Key> {
        derive(b"transponder v5 stations chain", &*self.key, b"message")
    }

    fn step(&mut self) {
        self.key = derive(b"transponder v5 stations chain", &*self.key, b"next");
        self.number += 1;
    }

    fn write(&self) -> Zeroizing<Vec<u8>> {
        Zeroizing::new([&self.number.to_be_bytes()[..], &*self.key].concat())
    }

    fn read(bytes: &[u8]) -> Option<Chain> {
        let (number, key) = bytes.split_first_chunk::<8>()?;
        let number = u64::from_be_bytes(*number);
        Some(Chain { number, key: Zeroizing::new(key.try_into().ok()?) }).filter(|_| number < MAX_NUMBER)
    }
}

/// Somebody else who is tuned in.
struct Other {
    /// Seals our key for them, and opens theirs.
    to: Zeroizing<Key>,
    from: Zeroizing<Key>,
    /// Whether they have our key.
    served: bool,
    /// Whether they had it at any time, also if they have said hello again since.
    had: bool,
    /// Their key, if they have sent it.
    chain: Option<Chain>,
    /// What they said last, if we cannot open it yet.
    held: Option<Vec<u8>>,
}

/// What became of a message.
pub enum Call {
    Message(Message),
    /// Their key is still on the way.
    Early,
    Bad,
}

/// One visit: from the moment when the player transmits until they stop.
pub struct Visit {
    me: Key,
    secret: StaticSecret,
    chain: Chain,
    /// The key as it was before the last message, for who comes now.
    last: Option<Chain>,
    made: Instant,
    /// Somebody who has the key is gone.
    stale: bool,
    served: Option<Instant>,
    others: HashMap<Key, Other>,
}

impl Visit {
    pub fn new(me: Key, now: Instant) -> Visit {
        let mut seed: Key = random();
        let secret = StaticSecret::from(seed);
        seed.zeroize();
        Visit { me, secret, chain: Chain { number: 1, key: Zeroizing::new(random()) }, last: None, made: now, stale: false, served: None, others: HashMap::new() }
    }

    /// What to say first in the room. Who was there before a lost connection says hello again.
    pub fn enter(&mut self, room: &Group, session: &Session, now: Instant) -> Result<Vec<u8>, String> {
        self.others.clear();
        self.renew(now);
        room.hello(session, PublicKey::from(&self.secret).as_bytes())
    }

    fn renew(&mut self, now: Instant) {
        self.chain.key = Zeroizing::new(random());
        (self.last, self.made, self.stale) = (None, now, false);
        self.others.values_mut().for_each(|other| (other.served, other.had) = (false, false));
    }

    /// Somebody says hello. False if it is not theirs, or is from another room or server.
    pub fn meet(&mut self, room: &Group, id: &Key, sealed: &[u8]) -> bool {
        let Some(public) = room.read_hello(id, sealed).filter(|_| *id != self.me) else { return false };
        if self.others.len() >= MAX_OTHERS && !self.others.contains_key(id) { return false }
        let shared = self.secret.diffie_hellman(&PublicKey::from(public));
        if !shared.was_contributory() { return false }
        let own = PublicKey::from(&self.secret).to_bytes();
        let pair = |from: [&Key; 2], to: [&Key; 2]| derive(b"transponder v5 stations pair", shared.as_bytes(), &[&room.room()[..], from[0], from[1], to[0], to[1]].concat());
        let (we, they) = ([&self.me, &own], [id, &public]);
        // Who says it again has lost our key. What we have of them stays good, if they still have it.
        let before = self.others.remove(id);
        let (chain, held, had) = before.map_or((None, None, false), |other| (other.chain, other.held, other.had));
        self.others.insert(*id, Other { to: pair(we, they), from: pair(they, we), served: false, had, chain, held });
        true
    }

    pub fn left(&mut self, id: &Key) {
        self.stale |= self.others.remove(id).is_some_and(|other| other.had);
    }

    /// Those who can read what we say, or will be able to in a moment.
    pub fn listeners(&self) -> impl Iterator<Item = &Key> {
        self.others.keys()
    }

    /// Our key for everybody who does not have it: a nonce, and then an id and a place for each. None if
    /// there is nobody, or if the last time was just now. With `speaks`, a message follows, and then it is
    /// the time for a new key, if one is due. In between it would only cost.
    pub fn serve(&mut self, speaks: bool, now: Instant) -> Option<Vec<u8>> {
        let age = now.saturating_duration_since(self.made);
        let new = speaks && (self.stale && age >= GONE || age >= AGE);
        if new { self.renew(now) }
        if !new && self.served.is_some_and(|at| now.saturating_duration_since(at) < COME) { return None }
        let nonce: [u8; NONCE] = random();
        let plain = self.last.as_ref().unwrap_or(&self.chain).write();
        let mut out = nonce.to_vec();
        for (id, other) in self.others.iter_mut().filter(|(_, other)| !other.served).take(MAX_KEYS) {
            let sealed = XChaCha20Poly1305::new(&(*other.to).into()).encrypt(&nonce.into(), &plain[..]).ok()?;
            out.extend(id.iter().chain(&sealed));
            (other.served, other.had) = (true, true);
        }
        if out.len() == NONCE { return None }
        self.served = Some(now);
        Some(out)
    }

    /// Something for this one alone, see `overture`. It looks like a key that they get. None if they are not here.
    pub fn slip(&self, to: &Key, slip: &Slip) -> Option<Vec<u8>> {
        let nonce: [u8; NONCE] = random();
        let sealed = XChaCha20Poly1305::new(&(*self.others.get(to)?.to).into()).encrypt(&nonce.into(), &slip.write()[..]).ok()?;
        Some([&nonce[..], to, &sealed].concat())
    }

    /// What comes instead of a key and is no key.
    pub fn read_slip(&self, from: &Key, sealed: &[u8]) -> Option<Slip> {
        let (nonce, sealed) = sealed.split_first_chunk::<NONCE>().filter(|(_, sealed)| sealed.len() == SLIP + 16)?;
        Slip::read(&XChaCha20Poly1305::new(&(*self.others.get(from)?.from).into()).decrypt(&(*nonce).into(), sealed).ok()?)
    }

    /// Seals a message for all who have our key.
    pub fn seal(&mut self, room: &Group, session: &Session, message: &Message) -> Result<Vec<u8>, String> {
        let sealed = room.with(&self.chain.message()).seal(session, message)?;
        let out = [&self.chain.number.to_be_bytes()[..], &sealed].concat();
        self.last = Some(self.chain.clone());
        self.chain.step();
        Ok(out)
    }

    /// The key of `id`, sealed for us. Then maybe their last message can be opened.
    pub fn take(&mut self, room: &Group, id: &Key, sealed: &[u8]) -> Call {
        let Some(other) = self.others.get_mut(id) else { return Call::Bad };
        let chain = sealed.split_first_chunk::<NONCE>().and_then(|(nonce, sealed)| XChaCha20Poly1305::new(&(*other.from).into()).decrypt(&(*nonce).into(), sealed).ok()).map(Zeroizing::new);
        // An older one than we have was played again.
        match chain.and_then(|chain| Chain::read(&chain)).filter(|new| other.chain.as_ref().is_none_or(|known| new.number >= known.number)) {
            Some(chain) => other.chain = Some(chain),
            None => return Call::Bad,
        }
        // What was kept can be from before this key. The next message says the same and more.
        match other.held.take().map(|held| other.open(room, id, held)) {
            Some(Call::Message(message)) => Call::Message(message),
            _ => Call::Early,
        }
    }

    pub fn hear(&mut self, room: &Group, id: &Key, sealed: &[u8]) -> Call {
        match self.others.get_mut(id) {
            Some(other) if sealed.len() == SEALED_CALL => other.open(room, id, sealed.to_vec()),
            _ => Call::Bad,
        }
    }
}

impl Other {
    fn open(&mut self, room: &Group, id: &Key, sealed: Vec<u8>) -> Call {
        let Some((number, body)) = sealed.split_first_chunk::<8>() else { return Call::Bad };
        let number = u64::from_be_bytes(*number);
        let Some(chain) = &self.chain else {
            self.held = Some(sealed);
            return Call::Early;
        };
        if number < chain.number || number - chain.number > MISSING { return Call::Bad }
        // The server could change the number, so ours only moves if the message is a real one.
        let mut chain = chain.clone();
        while chain.number < number { chain.step() }
        let Some(message) = room.with(&chain.message()).open(id, body) else { return Call::Bad };
        chain.step();
        self.chain = Some(chain);
        Call::Message(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::State;
    use crate::model::Beacon;

    fn room() -> Group {
        Group::new(random())
    }

    struct Person {
        session: Session,
        visit: Visit,
        hello: Vec<u8>,
        number: u64,
    }

    impl Person {
        fn new(room: &Group, now: Instant) -> Person {
            let session = Session::new();
            let mut visit = Visit::new(session.id(), now);
            let hello = visit.enter(room, &session, now).unwrap();
            Person { session, visit, hello, number: 0 }
        }

        fn id(&self) -> Key {
            self.session.id()
        }

        fn says(&mut self, room: &Group) -> Vec<u8> {
            self.number += 1;
            let beacon = Beacon { callsign: format!("{}", self.number), ..Beacon::default() };
            self.visit.seal(room, &self.session, &Message::State(State { signs: Default::default(), number: self.number, time_ms: 1, mark: random(), for_friends: vec![], beacon, also: None })).unwrap()
        }
    }

    fn slot(keys: &[u8], id: &Key) -> Option<Vec<u8>> {
        let (nonce, slots) = keys.split_at(NONCE);
        slots.chunks(32 + SLOT).find(|slot| slot.starts_with(id)).map(|slot| [nonce, &slot[32..]].concat())
    }

    fn text(call: Call) -> Result<String, &'static str> {
        match call {
            Call::Message(Message::State(state)) => Ok(state.beacon.callsign),
            Call::Early => Err("early"),
            _ => Err("bad"),
        }
    }

    fn meet(room: &Group, a: &mut Person, b: &mut Person) {
        assert!(a.visit.meet(room, &b.id(), &b.hello) && b.visit.meet(room, &a.id(), &a.hello));
    }

    #[test]
    fn who_comes_later_reads_what_was_said_last_and_nothing_before() {
        let (room, now) = (room(), Instant::now());
        let (mut ada, mut bob, mut cleo) = (Person::new(&room, now), Person::new(&room, now), Person::new(&room, now));
        meet(&room, &mut ada, &mut bob);
        let keys = ada.visit.serve(true, now).unwrap();
        assert_eq!(text(bob.visit.take(&room, &ada.id(), &slot(&keys, &bob.id()).unwrap())), Err("early"));
        let all: Vec<Vec<u8>> = (0..5).map(|_| ada.says(&room)).collect();
        // Bob misses one, and that does no harm. The same one again is refused.
        for (at, expected) in [(0, Ok("1")), (1, Ok("2")), (3, Ok("4")), (3, Err("bad")), (2, Err("bad")), (4, Ok("5"))] {
            assert_eq!(text(bob.visit.hear(&room, &ada.id(), &all[at])), expected.map(str::to_string), "{at}");
        }
        // Cleo comes. The server gives her what Ada said last, and she keeps it until the key is there.
        meet(&room, &mut ada, &mut cleo);
        assert_eq!(text(cleo.visit.hear(&room, &ada.id(), &all[4])), Err("early"));
        assert!(ada.visit.serve(false, now).is_none(), "many who come at once get it together");
        let keys = ada.visit.serve(false, now + COME).unwrap();
        assert_eq!(keys.len(), NONCE + 32 + SLOT, "Bob has it already");
        assert_eq!(text(cleo.visit.take(&room, &ada.id(), &slot(&keys, &cleo.id()).unwrap())), Ok("5".into()));
        for old in &all { assert_eq!(text(cleo.visit.hear(&room, &ada.id(), old)), Err("bad")) }
        let next = ada.says(&room);
        for person in [&mut bob, &mut cleo] { assert_eq!(text(person.visit.hear(&room, &ada.id(), &next)), Ok("6".into())) }
    }

    #[test]
    fn a_slip_is_for_one_alone_and_looks_like_a_key() {
        use crate::overture::Note;
        let (room, now) = (room(), Instant::now());
        let (mut ada, mut bob, mut eve) = (Person::new(&room, now), Person::new(&room, now), Person::new(&room, now));
        meet(&room, &mut ada, &mut bob);
        meet(&room, &mut ada, &mut eve);
        meet(&room, &mut bob, &mut eve);
        let said = Slip { number: 7, note: Note::Ask("Ada_L".into()) };
        let sent = ada.visit.slip(&bob.id(), &said).unwrap();
        assert_eq!(sent.len(), NONCE + 32 + SLOT);
        let slip = slot(&sent, &bob.id()).unwrap();
        assert_eq!(bob.visit.read_slip(&ada.id(), &slip), Some(said));
        assert_eq!((bob.visit.read_slip(&eve.id(), &slip), eve.visit.read_slip(&ada.id(), &slip)), (None, None));
        // Who does not know it, such as an older version, takes it for no key and loses nothing.
        let keys = ada.visit.serve(true, now).unwrap();
        bob.visit.take(&room, &ada.id(), &slot(&keys, &bob.id()).unwrap());
        assert_eq!(text(bob.visit.take(&room, &ada.id(), &slip)), Err("bad"));
        assert_eq!(bob.visit.read_slip(&ada.id(), &slot(&keys, &bob.id()).unwrap()), None);
        let next = ada.says(&room);
        assert_eq!(text(bob.visit.hear(&room, &ada.id(), &next)), Ok("1".into()));
        assert!(ada.visit.slip(&[9; 32], &Slip { number: 1, note: Note::Over }).is_none());
    }

    #[test]
    fn who_has_left_cannot_read_after_the_change_of_the_key() {
        let (room, now) = (room(), Instant::now());
        let (mut ada, mut bob, mut eve) = (Person::new(&room, now), Person::new(&room, now), Person::new(&room, now));
        meet(&room, &mut ada, &mut bob);
        meet(&room, &mut ada, &mut eve);
        let keys = ada.visit.serve(true, now).unwrap();
        for person in [&mut bob, &mut eve] { person.visit.take(&room, &ada.id(), &slot(&keys, &person.session.id()).unwrap()); }
        ada.visit.left(&eve.id());
        assert!(ada.visit.serve(false, now + GONE).is_none(), "nothing is said, so nothing has to change");
        let keys = ada.visit.serve(true, now + GONE).unwrap();
        assert!(slot(&keys, &eve.id()).is_none());
        let bobs = slot(&keys, &bob.id()).unwrap();
        assert_eq!(text(eve.visit.take(&room, &ada.id(), &bobs)), Err("bad"), "it is sealed for Bob");
        bob.visit.take(&room, &ada.id(), &bobs);
        let next = ada.says(&room);
        assert_eq!((text(bob.visit.hear(&room, &ada.id(), &next)), text(eve.visit.hear(&room, &ada.id(), &next))), (Ok("1".into()), Err("bad")));
        // And without anybody leaving, after some minutes.
        assert!(ada.visit.serve(true, now + GONE + AGE / 2).is_none());
        assert!(ada.visit.serve(true, now + GONE + AGE).is_some());
    }

    #[test]
    fn a_hello_right_before_leaving_does_not_save_the_key() {
        let (room, now) = (room(), Instant::now());
        let (mut ada, mut eve) = (Person::new(&room, now), Person::new(&room, now));
        meet(&room, &mut ada, &mut eve);
        let keys = ada.visit.serve(true, now).unwrap();
        eve.visit.take(&room, &ada.id(), &slot(&keys, &eve.id()).unwrap());
        assert!(ada.visit.meet(&room, &eve.id(), &eve.hello));
        ada.visit.left(&eve.id());
        ada.visit.serve(true, now + GONE);
        let next = ada.says(&room);
        assert_eq!(text(eve.visit.hear(&room, &ada.id(), &next)), Err("bad"));
    }

    #[test]
    fn absurd_numbers_stop_nobody() {
        let (room, now) = (room(), Instant::now());
        let (mut ada, mut eve) = (Person::new(&room, now), Person::new(&room, now));
        meet(&room, &mut ada, &mut eve);
        for (number, good) in [(u64::MAX, false), (MAX_NUMBER, false), (MAX_NUMBER - 1, true)] {
            eve.visit.chain.number = number;
            let keys = eve.visit.serve(true, now).unwrap();
            let taken = ada.visit.take(&room, &eve.id(), &slot(&keys, &ada.id()).unwrap());
            assert_eq!(matches!(taken, Call::Early), good);
            eve.visit.others.values_mut().for_each(|other| other.served = false);
            eve.visit.served = None;
        }
        for _ in 0..3 {
            let call = eve.says(&room);
            assert!(text(ada.visit.hear(&room, &eve.id(), &call)).is_ok());
        }
        let mut far = eve.says(&room);
        far[..8].copy_from_slice(&u64::MAX.to_be_bytes());
        assert_eq!(text(ada.visit.hear(&room, &eve.id(), &far)), Err("bad"));
    }

    #[test]
    fn more_than_a_room_holds_get_the_key_one_part_after_the_other() {
        let (room, now) = (room(), Instant::now());
        let mut ada = Person::new(&room, now);
        for _ in 0..MAX_KEYS + 5 {
            let other = Person::new(&room, now);
            assert!(ada.visit.meet(&room, &other.id(), &other.hello));
        }
        let sizes = [now, now + COME].map(|now| (ada.visit.serve(true, now).unwrap().len() - NONCE) / (32 + SLOT));
        assert_eq!(sizes, [MAX_KEYS, 5]);
    }

    #[test]
    fn the_rooms_key_and_a_recording_open_nothing() {
        let (room, now) = (room(), Instant::now());
        let (mut ada, mut bob) = (Person::new(&room, now), Person::new(&room, now));
        meet(&room, &mut ada, &mut bob);
        let keys = ada.visit.serve(true, now).unwrap();
        let said = ada.says(&room);
        // Eve has the key of the room, and everything that was ever sent there.
        assert!(room.open(&ada.id(), &said).is_none() && room.open(&ada.id(), &said[8..]).is_none());
        let mut eve = Person::new(&room, now);
        assert!(eve.visit.meet(&room, &ada.id(), &ada.hello) && eve.visit.meet(&room, &bob.id(), &bob.hello));
        assert_eq!(text(eve.visit.take(&room, &ada.id(), &slot(&keys, &bob.id()).unwrap())), Err("bad"));
        assert_eq!(text(eve.visit.hear(&room, &ada.id(), &said)), Err("early"));
        // Not even as Bob: his secret was another one in every visit.
        eve.visit.me = bob.id();
        eve.visit.others.clear();
        eve.visit.meet(&room, &ada.id(), &ada.hello);
        assert_eq!(text(eve.visit.take(&room, &ada.id(), &slot(&keys, &bob.id()).unwrap())), Err("bad"));
    }

    #[test]
    fn a_hello_counts_only_in_its_room_and_for_its_visit() {
        let now = Instant::now();
        let here = Group::stations(&random());
        let (mut ada, bob, eve) = (Person::new(&here, now), Person::new(&here, now), Person::new(&here, now));
        assert!(!ada.visit.meet(&here, &eve.id(), &bob.hello), "Bob's, under another temporary id");
        let elsewhere = Group::stations(&random());
        let hello = elsewhere.hello(&bob.session, &[9; 32]).unwrap();
        assert!(elsewhere.read_hello(&bob.id(), &hello).is_some());
        assert!(!ada.visit.meet(&here, &bob.id(), &hello), "from another server");
        // A key that makes a secret which everybody knows.
        assert!(!ada.visit.meet(&here, &eve.id(), &here.hello(&eve.session, &[0; 32]).unwrap()));
        assert!(ada.visit.listeners().next().is_none() && ada.visit.meet(&here, &bob.id(), &bob.hello));
    }

    #[test]
    fn who_comes_back_says_hello_again_and_gets_the_new_key() {
        let (room, now) = (room(), Instant::now());
        let (mut ada, mut bob) = (Person::new(&room, now), Person::new(&room, now));
        meet(&room, &mut ada, &mut bob);
        let first = slot(&ada.visit.serve(true, now).unwrap(), &bob.id()).unwrap();
        bob.visit.take(&room, &ada.id(), &first);
        let said = ada.says(&room);
        bob.hello = bob.visit.enter(&room, &bob.session, now).unwrap();
        meet(&room, &mut ada, &mut bob);
        let again = slot(&ada.visit.serve(false, now + COME).unwrap(), &bob.id()).unwrap();
        bob.visit.take(&room, &ada.id(), &again);
        assert_eq!(text(bob.visit.hear(&room, &ada.id(), &said)), Ok("1".into()));
        let next = ada.says(&room);
        assert_eq!(text(bob.visit.hear(&room, &ada.id(), &next)), Ok("2".into()));
        assert_eq!(text(bob.visit.take(&room, &ada.id(), &first)), Err("bad"), "an old key played again");
        // A false number does not lead Bob astray.
        let next = ada.says(&room);
        let mut wrong = next.clone();
        wrong[6] = 1;
        assert_eq!((text(bob.visit.hear(&room, &ada.id(), &wrong)), text(bob.visit.hear(&room, &ada.id(), &next))), (Err("bad"), Ok("3".into())));
    }
}

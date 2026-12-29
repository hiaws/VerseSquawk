//! The permanent id, and how friends recognise each other without anybody else noticing.
//!
//! The permanent id never leaves this computer except as the friend code that the player gives
//! away. A message has 64 places. For every friend, one of them holds a tag and a key, both hidden
//! by a secret that only these two can compute, and that depends on the temporary id and on a random
//! number in the message. The others are random. A friend finds their place, and with the key opens what is only for friends.
//! Everybody else sees 64 random places, new in every transmission, and cannot tell how many friends
//! there are or whether it is the same player as yesterday.
//! It takes both: a player who only one side has added is not recognised and can open nothing.
use crate::codes::{Code, Key};
use crate::crypto::{random, FriendKey, MAX_FRIENDS, SLOT, SLOTS};
use crate::model::MAX_CALLSIGN;
use crate::names::named;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

const TAG: usize = SLOT / 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Friend {
    pub name: String,
    pub id: Key,
}

pub struct Identity(StaticSecret);

impl Identity {
    pub fn new(secret: Key) -> Identity {
        Identity(StaticSecret::from(secret))
    }

    pub fn id(&self) -> Key {
        PublicKey::from(&self.0).to_bytes()
    }

    /// None for the few ids that would make a secret which everybody knows.
    fn shared(&self, other: &Key) -> Option<Hmac<Sha256>> {
        let shared = self.0.diffie_hellman(&PublicKey::from(*other));
        let key = hkdf::Hkdf::<Sha256>::new(Some(b"transponder v4 friends"), shared.as_bytes());
        let mut out = Zeroizing::new([0; 32]);
        key.expand(b"slot", &mut *out).ok()?;
        shared.was_contributory().then(|| Hmac::new_from_slice(&*out).ok())?
    }

    /// Shows `other` that we have the secret to our id, and not just the id of somebody else.
    pub(crate) fn proof(&self, other: &Key, about: &[u8]) -> Option<Key> {
        let mut mac = self.shared(other)?;
        mac.update(b"transponder v4 proof");
        mac.update(about);
        Some(mac.finalize().into_bytes().into())
    }
}

/// Adds a friend to the list, or gives one a new name or code. Returns the name as it is kept.
pub fn befriend(me: &Identity, friends: &mut Vec<Friend>, name: &str, code: &str) -> Result<String, String> {
    let Code::Friend(id) = Code::read(code)? else { return Err("This is not a friend code. One starts with tpf1.".into()) };
    add(me, friends, name, id)
}

/// For a friend whose id came over the squad, see `ally`. A name that is taken gets a number.
pub fn free_name(friends: &[Friend], name: &str, id: &Key) -> String {
    if let Some(known) = friends.iter().find(|friend| friend.id == *id) {
        return known.name.clone();
    }
    let short: String = name.chars().take(MAX_CALLSIGN - 3).collect();
    let more = (2..=MAX_FRIENDS + 1).map(|n| format!("{} {n}", short.trim()));
    std::iter::once(name.to_string()).chain(more).find(|name| friends.iter().all(|friend| friend.name != *name)).unwrap_or_default()
}

pub fn add(me: &Identity, friends: &mut Vec<Friend>, name: &str, id: Key) -> Result<String, String> {
    let name = named(name);
    if name.is_empty() {
        return Err("Give your friend a name.".into());
    }
    if id == me.id() {
        return Err("This is your own friend code. Your friend needs it, and you need theirs.".into());
    }
    if me.shared(&id).is_none() {
        return Err("This friend code cannot belong to anybody.".into());
    }
    let left = friends.iter().filter(|friend| friend.name != name && friend.id != id).count();
    if left >= MAX_FRIENDS {
        return Err(format!("{MAX_FRIENDS} friends are the limit."));
    }
    friends.retain(|friend| friend.name != name && friend.id != id);
    friends.push(Friend { name: name.clone(), id });
    Ok(name)
}

/// The player and their friends, with everything computed that stays the same.
pub struct Circle {
    id: Key,
    friends: Vec<(Friend, Hmac<Sha256>)>,
}

impl Circle {
    pub fn new(me: &Identity, friends: &[Friend]) -> Circle {
        let friends = friends.iter().filter_map(|friend| Some((friend.clone(), me.shared(&friend.id)?)));
        Circle { id: me.id(), friends: friends.take(MAX_FRIENDS).collect() }
    }

    /// The places for this transmission. Each friend's one holds the key.
    pub fn slots(&self, key: &FriendKey, room: &Key, session: &Key, salt: &Key) -> [u8; SLOTS] {
        let mut slots = random();
        // Every friend gets a random place, so that the order says nothing either.
        let mut places: Vec<(u64, usize)> = (0..MAX_FRIENDS).map(|at| (u64::from_be_bytes(random()), at)).collect();
        places.sort();
        for ((friend, secret), (_, at)) in self.friends.iter().zip(places) {
            let mut slot = Zeroizing::new(mask(secret, [&self.id, &friend.id, room, session, salt]));
            slot[TAG..].iter_mut().zip(key.0.iter()).for_each(|(hidden, key)| *hidden ^= key);
            slots[at * SLOT..][..SLOT].copy_from_slice(&*slot);
        }
        slots
    }

    /// The friend who sent these places, if it is one, and the key for us.
    pub fn recognise(&self, slots: &[u8; SLOTS], room: &Key, session: &Key, salt: &Key) -> Option<(&Friend, FriendKey)> {
        self.friends.iter().find_map(|(friend, secret)| {
            let mask = Zeroizing::new(mask(secret, [&friend.id, &self.id, room, session, salt]));
            let slot = slots.chunks(SLOT).find(|slot| slot[..TAG].ct_eq(&mask[..TAG]).into())?;
            let mut key = Zeroizing::new([0; TAG]);
            key.iter_mut().zip(slot[TAG..].iter().zip(&mask[TAG..])).for_each(|(key, (hidden, mask))| *key = hidden ^ mask);
            Some((friend, FriendKey(key)))
        })
    }
}

/// The tag, and what the key is hidden with: from whom, to whom, the room, the temporary id, the salt.
fn mask(secret: &Hmac<Sha256>, about: [&Key; 5]) -> [u8; SLOT] {
    let mut mac = secret.clone();
    about.iter().for_each(|part| mac.update(*part));
    mac.finalize().into_bytes().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn friend(name: &str, of: &Identity) -> Friend {
        Friend { name: name.into(), id: of.id() }
    }

    fn name(who: &Identity, friends: &[Friend], slots: &[u8; SLOTS], room: &Key, session: &Key) -> Option<String> {
        Circle::new(who, friends).recognise(slots, room, session, &[1; 32]).map(|(friend, _)| friend.name.clone())
    }

    fn slots(who: &Identity, friends: &[Friend], room: &Key, session: &Key) -> [u8; SLOTS] {
        Circle::new(who, friends).slots(&FriendKey::new(), room, session, &[1; 32])
    }

    #[test]
    fn friends_recognise_each_other_and_nobody_else_does() {
        let (ada, bob, eve) = (Identity::new(random()), Identity::new(random()), Identity::new(random()));
        let (room, session): (Key, Key) = (random(), random());
        let sent = slots(&ada, &[friend("Bob", &bob)], &room, &session);
        assert_eq!(name(&bob, &[friend("Eve", &eve), friend("Ada", &ada)], &sent, &room, &session), Some("Ada".into()));
        // Eve knows Ada's code, but Ada has not added Eve.
        assert_eq!(name(&eve, &[friend("Ada", &ada)], &sent, &room, &session), None);
        // Bob has not added Ada.
        assert_eq!(name(&bob, &[friend("Eve", &eve)], &sent, &room, &session), None);
        // Eve sends Ada's places as her own, in her session or in another group.
        assert_eq!(name(&bob, &[friend("Ada", &ada)], &sent, &room, &random()), None);
        assert_eq!(name(&bob, &[friend("Ada", &ada)], &sent, &random(), &session), None);
        // Bob's own places do not come back as Ada.
        assert_eq!(name(&bob, &[friend("Ada", &ada)], &slots(&bob, &[friend("Ada", &ada)], &room, &session), &room, &session), None);
        // After Ada has rerolled, her friends do not know her any more.
        let new = slots(&Identity::new(random()), &[friend("Bob", &bob)], &room, &session);
        assert_eq!(name(&bob, &[friend("Ada", &ada)], &new, &room, &session), None);
    }

    #[test]
    fn every_friend_gets_the_same_key_and_it_stays_hidden() {
        let ada = Identity::new(random());
        let others: Vec<Identity> = (0..MAX_FRIENDS).map(|_| Identity::new(random())).collect();
        let friends: Vec<Friend> = others.iter().map(|other| friend("x", other)).collect();
        let (key, room, session) = (FriendKey::new(), random(), random());
        let sent = Circle::new(&ada, &friends).slots(&key, &room, &session, &[2; 32]);
        for other in &others {
            let circle = Circle::new(other, &[friend("Ada", &ada)]);
            assert_eq!(*circle.recognise(&sent, &room, &session, &[2; 32]).unwrap().1.0, *key.0);
        }
        assert!(!sent.windows(key.0.len()).any(|part| part == &key.0[..]));
    }

    #[test]
    fn the_salt_alone_changes_everything() {
        let (ada, bob) = (Identity::new(random()), Identity::new(random()));
        let circle = Circle::new(&ada, &[friend("Bob", &bob)]);
        let (room, session) = (random(), random());
        let (one, two) = (circle.slots(&FriendKey::new(), &room, &session, &[1; 32]), circle.slots(&FriendKey::new(), &room, &session, &[2; 32]));
        assert!(!one.chunks(TAG).any(|part| two.chunks(TAG).any(|other| other == part)));
        assert!(Circle::new(&bob, &[friend("Ada", &ada)]).recognise(&one, &room, &session, &[2; 32]).is_none());
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let friends = [Friend { name: "Bob".into(), id: [1; 32] }, Friend { name: "Bob 2".into(), id: [2; 32] }];
        assert_eq!(free_name(&friends, "Ada", &[3; 32]), "Ada");
        assert_eq!(free_name(&friends, "Bob", &[3; 32]), "Bob 3");
        assert_eq!(free_name(&friends, "Robert", &[2; 32]), "Bob 2");
    }

    #[test]
    fn two_sessions_have_nothing_in_common() {
        let ada = Identity::new(random());
        let friends: Vec<Friend> = (0..MAX_FRIENDS).map(|_| friend("x", &Identity::new(random()))).collect();
        let room = random();
        let (one, two) = (slots(&ada, &friends, &room, &random()), slots(&ada, &friends, &room, &random()));
        assert!(!one.chunks(TAG).any(|part| two.chunks(TAG).any(|other| other == part)));
    }

    #[test]
    fn a_worthless_id_is_refused() {
        let (me, mut friends) = (Identity::new(random()), Vec::new());
        assert!(befriend(&me, &mut friends, "Nobody", &Code::Friend([0; 32]).write()).is_err());
        assert!(befriend(&me, &mut friends, "Me", &Code::Friend(me.id()).write()).is_err());
        let bob = Code::Friend(Identity::new(random()).id()).write();
        assert_eq!(befriend(&me, &mut friends, " Bob ", &bob), Ok("Bob".into()));
        assert_eq!(befriend(&me, &mut friends, "Bobby", &bob), Ok("Bobby".into()));
        assert_eq!(friends.len(), 1, "the same code with a new name");
    }
}

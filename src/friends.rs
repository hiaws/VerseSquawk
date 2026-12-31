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
use crate::drawers::Set;
use crate::crypto::{random, FriendKey, MAX_FRIENDS, SLOT, SLOTS};
use crate::hands::{Right, Rights, FIRST};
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
#[serde(from = "Kept", into = "Kept")]
pub struct Friend {
    pub name: String,
    pub id: Key,
    /// What the player chose to give them on IFF. None is the standard, which is the same for all.
    pub gives: Option<Set>,
    /// What they may do at the player's controls, see `hands`. It is worth nothing without what else that needs.
    pub lets: Rights,
}

/// How the profile keeps one. 0.9.0 wants exactly seven rights and cannot read a profile with another number of
/// them, so those that came later have a place of their own, at which it does not look.
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    name: String,
    id: Key,
    #[serde(default)]
    gives: Option<Set>,
    #[serde(default)]
    lets: Vec<Right>,
    #[serde(default)]
    lets_more: Vec<Right>,
}

impl From<Kept> for Friend {
    fn from(Kept { name, id, gives, mut lets, lets_more }: Kept) -> Friend {
        lets.resize(FIRST, Right::Off);
        lets.extend(lets_more);
        Friend { name, id, gives, lets: lets.into() }
    }
}

impl From<Friend> for Kept {
    fn from(Friend { name, id, gives, lets }: Friend) -> Kept {
        let (lets, more) = lets.0.split_at(FIRST);
        Kept { name, id, gives, lets: lets.into(), lets_more: more.into() }
    }
}

impl Friend {
    /// Their own choice as it goes out.
    pub fn gets(&self) -> Option<Set> {
        self.gives.map(Set::with_handle)
    }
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

    /// Says whether a name of `other` is the same as before, but not what it is. It stays here, see `alias`.
    pub(crate) fn mark(&self, other: &Key, what: &[u8], name: &str) -> Option<[u8; 16]> {
        let mut mac = self.shared(other)?;
        for part in [&b"verseband name"[..], what, name.as_bytes()] { mac.update(&(part.len() as u32).to_be_bytes()); mac.update(part) }
        mac.finalize().into_bytes()[..16].try_into().ok()
    }

    /// Shows `other` that we have the secret to our id, and not just the id of somebody else.
    pub(crate) fn proof(&self, other: &Key, about: &[u8]) -> Option<Key> {
        let mut mac = self.shared(other)?;
        mac.update(b"transponder v4 proof");
        mac.update(about);
        Some(mac.finalize().into_bytes().into())
    }
}

/// Adds a friend to the list, or gives one a new name. Returns the name as it is kept.
pub fn befriend(me: &Identity, friends: &mut Vec<Friend>, name: &str, code: &str) -> Result<String, String> {
    let Code::Friend(id) = Code::read(code)? else { return Err("This is not a friend code. One starts with tpf1.".into()) };
    add(me, friends, name, id)
}

/// For a friend whose id came over the squad, see `ally`. A name that is taken gets a number.
pub fn free_name(friends: &[Friend], name: &str, id: &Key) -> String {
    if let Some(known) = friends.iter().find(|friend| friend.id == *id) {
        return known.name.clone();
    }
    // As it will be kept, or a taken one could look free here.
    let name = Some(named(name)).filter(|name| !name.is_empty()).unwrap_or_else(|| "Friend".into());
    let short: String = name.chars().take(MAX_CALLSIGN - 3).collect();
    let more = (2..=MAX_FRIENDS + 1).map(|n| format!("{} {n}", short.trim()));
    std::iter::once(name).chain(more).find(|name| friends.iter().all(|friend| friend.name != *name)).unwrap_or_default()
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
    // It never takes the place of somebody else.
    if friends.iter().any(|friend| friend.name == name && friend.id != id) {
        return Err(format!("You already have a friend called {name}. Choose another name, or remove that one first."));
    }
    if !has_room(friends, &id) {
        return Err(format!("{MAX_FRIENDS} friends are the limit."));
    }
    let (gives, lets) = friends.iter().find(|friend| friend.id == id).map_or_else(Default::default, |friend| (friend.gives, friend.lets));
    let new = Friend { name: name.clone(), id, gives, lets };
    match friends.iter_mut().find(|friend| friend.id == id) { Some(friend) => *friend = new, None => friends.push(new) }
    Ok(name)
}

/// Whether this one is there already, or can still be added.
pub fn has_room(friends: &[Friend], id: &Key) -> bool {
    friends.len() < MAX_FRIENDS || friends.iter().any(|friend| friend.id == *id)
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

    /// The places for this transmission. Each friend's one holds the key. With `apart`, those with a choice of
    /// their own get one that opens nothing: they still recognise the player, and the rest is in their drawer.
    pub fn slots(&self, key: &FriendKey, room: &Key, session: &Key, salt: &Key, apart: bool) -> [u8; SLOTS] {
        let mut slots = random();
        // Every friend gets a random place, so that the order says nothing either.
        let mut places: Vec<(u64, usize)> = (0..MAX_FRIENDS).map(|at| (u64::from_be_bytes(random()), at)).collect();
        places.sort();
        for ((friend, secret), (_, at)) in self.friends.iter().zip(places) {
            let mut slot = Zeroizing::new(mask(secret, [&self.id, &friend.id, room, session, salt]));
            let none = FriendKey::new();
            let key = if apart && friend.gives.is_some() { &none } else { key };
            slot[TAG..].iter_mut().zip(key.0.iter()).for_each(|(hidden, key)| *hidden ^= key);
            slots[at * SLOT..][..SLOT].copy_from_slice(&*slot);
        }
        slots
    }

    /// The key to a drawer from the first of these to the second, in one transmission. Both can work it out.
    fn drawer(&self, friend: &Key, from: &Key, to: &Key, room: &Key, session: &Key) -> Option<FriendKey> {
        let mut mac = self.friends.iter().find(|(known, _)| known.id == *friend)?.1.clone();
        mac.update(b"transponder v5 drawer");
        [from, to, room, session].iter().for_each(|part| mac.update(*part));
        let whole = Zeroizing::new(<[u8; 32]>::from(mac.finalize().into_bytes()));
        Some(FriendKey(Zeroizing::new(std::array::from_fn(|at| whole[at]))))
    }

    pub(crate) fn drawer_to(&self, friend: &Key, room: &Key, session: &Key) -> Option<FriendKey> {
        self.drawer(friend, &self.id, friend, room, session)
    }

    pub(crate) fn drawer_from(&self, friend: &Key, room: &Key, session: &Key) -> Option<FriendKey> {
        self.drawer(friend, friend, &self.id, room, session)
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
        Friend { name: name.into(), id: of.id(), gives: None, lets: Default::default() }
    }

    fn name(who: &Identity, friends: &[Friend], slots: &[u8; SLOTS], room: &Key, session: &Key) -> Option<String> {
        Circle::new(who, friends).recognise(slots, room, session, &[1; 32]).map(|(friend, _)| friend.name.clone())
    }

    fn slots(who: &Identity, friends: &[Friend], room: &Key, session: &Key) -> [u8; SLOTS] {
        Circle::new(who, friends).slots(&FriendKey::new(), room, session, &[1; 32], false)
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
        let sent = Circle::new(&ada, &friends).slots(&key, &room, &session, &[2; 32], false);
        for other in &others {
            let circle = Circle::new(other, &[friend("Ada", &ada)]);
            assert_eq!(*circle.recognise(&sent, &room, &session, &[2; 32]).unwrap().1.0, *key.0);
        }
        assert!(!sent.windows(key.0.len()).any(|part| part == &key.0[..]));
    }

    #[test]
    fn a_friend_with_a_choice_of_their_own_gets_no_key_and_only_their_drawer_opens() {
        let (ada, bob, eve) = (Identity::new(random()), Identity::new(random()), Identity::new(random()));
        let friends = [Friend { gives: Some(Set::of([9])), ..friend("Bob", &bob) }, friend("Eve", &eve)];
        let (key, room, session, salt) = (FriendKey::new(), random(), random(), random());
        let ours = Circle::new(&ada, &friends);
        let got = |who: &Identity, apart| {
            let circle = Circle::new(who, &[friend("Ada", &ada)]);
            let sent = ours.slots(&key, &room, &session, &salt, apart);
            let (friend, got) = circle.recognise(&sent, &room, &session, &salt).unwrap();
            assert_eq!(friend.name, "Ada");
            *got.0 == *key.0
        };
        assert_eq!((got(&bob, true), got(&eve, true), got(&bob, false)), (false, true, true));
        let sealed = ours.drawer_to(&bob.id(), &room, &session).unwrap().seal_drawer(&session, 3, b"for Bob").unwrap();
        let open = |who: &Identity, room: &Key, session: &Key| Circle::new(who, &[friend("Ada", &ada)]).drawer_from(&ada.id(), room, session).unwrap().open_drawer(session, 3, &sealed);
        assert_eq!(open(&bob, &room, &session).unwrap().as_slice(), b"for Bob");
        assert!(open(&eve, &room, &session).is_none() && open(&bob, &random(), &session).is_none() && open(&bob, &room, &random()).is_none());
        // What Ada says to Bob does not come back as what Bob says to Ada.
        assert!(ours.drawer_from(&bob.id(), &room, &session).unwrap().open_drawer(&session, 3, &sealed).is_none());
        assert!(ours.drawer_to(&ada.id(), &room, &session).is_none());
    }

    #[test]
    fn the_choice_stays_with_the_person_and_not_with_the_name() {
        let (me, bob, eve) = (Identity::new(random()), Identity::new(random()), Identity::new(random()));
        let lets = Rights([Right::Yes; crate::hands::ACTIONS.len()]);
        let mut friends = vec![Friend { gives: Some(Set::of([9])), lets, ..friend("Bob", &bob) }];
        add(&me, &mut friends, "Bobby", bob.id()).unwrap();
        assert_eq!(friends, [Friend { gives: Some(Set::of([9])), lets, ..friend("Bobby", &bob) }]);
        // Somebody else gets neither the name nor what goes with it.
        assert!(add(&me, &mut friends, "Bobby", eve.id()).is_err());
        friends.clear();
        add(&me, &mut friends, "Bobby", eve.id()).unwrap();
        assert_eq!(friends, [friend("Bobby", &eve)]);
        let old: Friend = serde_json::from_str(&format!("{{\"name\":\"Bob\",\"id\":{:?}}}", [5; 32])).unwrap();
        assert_eq!(old.gives, None, "from a version without it");
    }

    #[test]
    fn the_salt_alone_changes_everything() {
        let (ada, bob) = (Identity::new(random()), Identity::new(random()));
        let circle = Circle::new(&ada, &[friend("Bob", &bob)]);
        let (room, session) = (random(), random());
        let (one, two) = (circle.slots(&FriendKey::new(), &room, &session, &[1; 32], false), circle.slots(&FriendKey::new(), &room, &session, &[2; 32], false));
        assert!(!one.chunks(TAG).any(|part| two.chunks(TAG).any(|other| other == part)));
        assert!(Circle::new(&bob, &[friend("Ada", &ada)]).recognise(&one, &room, &session, &[2; 32]).is_none());
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let friends = [Friend { name: "Bob".into(), id: [1; 32], gives: None, lets: Default::default() }, Friend { name: "Bob 2".into(), id: [2; 32], gives: None, lets: Default::default() }];
        assert_eq!(free_name(&friends, "Ada", &[3; 32]), "Ada");
        assert_eq!(free_name(&friends, "Bob", &[3; 32]), "Bob 3");
        assert_eq!(free_name(&friends, "Robert", &[2; 32]), "Bob 2");
        assert_eq!(free_name(&friends, " Bob \u{200b}", &[3; 32]), "Bob 3", "as it is kept");
        assert_eq!(free_name(&friends, "?!", &[3; 32]), "Friend");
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
        let eve = Code::Friend(Identity::new(random()).id()).write();
        let before = friends.clone();
        assert!(befriend(&me, &mut friends, "Bobby", &eve).is_err() && friends == before, "nobody takes the place of another one");
    }

    #[test]
    fn a_profile_goes_from_0_9_0_to_here_and_back() {
        // As 0.9.0 has written it.
        let id = serde_json::to_string(&[5u8; 32]).unwrap();
        let old = format!(r#"{{"name":"Bob","id":{id},"gives":null,"lets":["yes","off","off","off","off","off","ask"]}}"#);
        let bob: Friend = serde_json::from_str(&old).unwrap();
        assert_eq!((bob.lets.names(Right::Yes), bob.lets.names(Right::Ask)), (vec!["Lights"], vec!["Self-destruct"]));
        // From before there were any.
        assert!(!serde_json::from_str::<Friend>(&format!(r#"{{"name":"Bob","id":{id}}}"#)).unwrap().lets.any());
        let mut more = bob.clone();
        more.lets.0[15] = Right::Yes;
        let now = serde_json::to_value(&more).unwrap();
        assert_eq!(serde_json::from_value::<Friend>(now.clone()).unwrap(), more);
        // 0.9.0 reads exactly seven, and nothing of the others.
        #[derive(Deserialize)]
        struct Before { lets: [Right; 7] }
        assert_eq!(serde_json::from_value::<Before>(now).unwrap().lets, bob.lets.0[..7]);
    }
}

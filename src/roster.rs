//! Who is in the group right now, as this computer knows it. Only in memory.
use crate::codes::Key;
use crate::crypto::{FriendKey, Marks, Message, State};
use crate::friends::Circle;
use crate::model::{Beacon, Net};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The signal of a member is lost this long after the last message: two signs of life, and some time.
/// If the server says that the connection is gone, it is lost at once.
pub const TTL: Duration = Duration::from_secs(35);
/// And this long after it, they are dropped.
pub const DROP: Duration = Duration::from_secs(300);
/// How far apart the clocks of two computers may be.
pub const CLOCKS_MS: u64 = 120_000;
const MAX_MARKED: usize = 256;
/// Who comes and goes under new ids all the time must not keep others out.
const MAX_KNOWN: usize = 8192;

pub struct Member {
    pub beacon: Beacon,
    pub friend: Option<String>,
    pub heard: Instant,
    /// When this visit began. If two have one name, the later one gets the number.
    pub since: Instant,
    /// The server says that they have lost the connection.
    pub away: bool,
    /// Their temporary id on All stations, if they told us and it is really theirs.
    pub also: Option<Key>,
}

impl Member {
    pub fn is_lost(&self, now: Instant) -> bool {
        self.away || now.saturating_duration_since(self.heard) >= TTL
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    NotForUs,
    Clock,
    Replayed,
    Crowded,
}

/// The newest marks of somebody, and which friend it is.
struct Marked {
    marks: Box<Marks>,
    friend: Option<(String, FriendKey)>,
}

#[derive(Default)]
pub struct Roster {
    pub members: HashMap<Key, Member>,
    marks: HashMap<Key, Marked>,
    /// The last message of everybody, also of those who left. One that is older than the clocks
    /// allow is refused for its age, so it can be forgotten here.
    last: HashMap<Key, (u64, u64)>,
}

/// How we listen: on which net, and to which friends. None if this build does without friends.
pub struct Ear {
    pub net: Net,
    pub circle: Option<Circle>,
}

impl Ear {
    fn recognise(&self, marks: &Marks, room: &Key, from: &Key) -> Option<(String, FriendKey)> {
        let (friend, key) = self.circle.as_ref()?.recognise(&marks.slots, room, from, &marks.salt)?;
        Some((friend.name.clone(), key))
    }
}

impl Roster {
    /// Takes in a message that was opened, so it is really from this member. True if it shows that somebody
    /// who was a stranger until now is a friend: they have just added us, and wait to hear from us.
    pub fn receive(&mut self, message: Message, room: &Key, ear: &Ear, from: &Key, time_ms: u64, now: Instant) -> Result<bool, Refused> {
        match message {
            Message::Marks(marks) => self.mark(marks, room, ear, from),
            Message::State(state) => self.state(state, room, ear, from, time_ms, now).map(|()| false),
        }
    }

    /// The server keeps marks for who comes later, so they may be old. Played again, they are only
    /// good for the states that belong to them, and those are refused.
    fn mark(&mut self, marks: Box<Marks>, room: &Key, ear: &Ear, from: &Key) -> Result<bool, Refused> {
        match self.marks.get(from) {
            _ if ear.net == Net::Stations => return Err(Refused::NotForUs),
            Some(known) if known.marks.number >= marks.number => return Err(Refused::Replayed),
            None if self.marks.len() >= MAX_MARKED => return Err(Refused::Crowded),
            _ => {}
        }
        let friend = ear.recognise(&marks, room, from);
        let known = friend.is_some();
        let before = self.marks.insert(*from, Marked { marks, friend });
        Ok(known && before.is_some_and(|before| before.friend.is_none()))
    }

    /// The friends have changed.
    pub fn recognise(&mut self, room: &Key, ear: &Ear) {
        for (from, marked) in &mut self.marks {
            marked.friend = ear.recognise(&marked.marks, room, from);
        }
    }

    fn state(&mut self, state: State, room: &Key, ear: &Ear, from: &Key, time_ms: u64, now: Instant) -> Result<(), Refused> {
        let State { number, time_ms: sent, mark, for_friends, beacon, also } = state;
        if sent.abs_diff(time_ms) > CLOCKS_MS {
            return Err(Refused::Clock);
        }
        let friend = self.marks.get(from).filter(|marked| marked.marks.mark() == mark).and_then(|marked| marked.friend.as_ref());
        // Strangers may be on the IFF net as well. They are nobody to us.
        if ear.net == Net::Iff && friend.is_none() {
            return Err(Refused::NotForUs);
        }
        let (friend, private) = match friend {
            Some((name, key)) => (Some(name.clone()), key.open(from, number, &for_friends).unwrap_or_default()),
            None => Default::default(),
        };
        self.last.retain(|_, (_, last)| last.saturating_add(CLOCKS_MS) >= time_ms);
        match self.last.get(from) {
            Some((last, _)) if *last >= number => return Err(Refused::Replayed),
            None if self.last.len() >= MAX_KNOWN => return Err(Refused::Crowded),
            _ => {}
        }
        // The latest time counts, so that nobody can make us forget them early.
        let sent = self.last.get(from).map_or(0, |(_, sent)| *sent).max(sent);
        self.last.insert(*from, (number, sent));
        let (beacon, also) = match ear.net {
            Net::Tacnet => (Beacon { handle: private.0.handle.or(beacon.handle), ..beacon }, also),
            Net::Iff => private,
            // Whatever else somebody puts in there does not belong on this net.
            Net::Stations => (Beacon { callsign: beacon.callsign, place: beacon.place, ..Beacon::default() }, None),
        };
        // Anybody can name the id of a stranger there. Only the stranger can sign for it.
        let also = also.filter(|also| also.is_true(room, from)).map(|also| also.id);
        let since = self.members.get(from).map_or(now, |member| member.since);
        self.members.insert(*from, Member { beacon, friend, heard: now, since, away: false, also });
        Ok(())
    }

    pub fn away(&mut self, id: &Key) {
        if let Some(member) = self.members.get_mut(id) {
            member.away = true;
        }
    }

    pub fn left(&mut self, id: &Key) {
        self.members.remove(id);
        self.marks.remove(id);
    }

    /// Drops everybody who was not heard for too long.
    pub fn sweep(&mut self, now: Instant) {
        self.members.retain(|_, member| now.saturating_duration_since(member.heard) < DROP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{nothing_for_friends, random, Group, Session};
    use crate::friends::{Friend, Identity};

    const EAR: Ear = Ear { net: Net::Tacnet, circle: None };

    fn hear(roster: &mut Roster, group: &Group, ear: &Ear, from: &Key, sealed: &[u8], time_ms: u64, now: Instant) -> Result<(), Refused> {
        roster.receive(group.open(from, sealed).ok_or(Refused::NotForUs)?, group.room(), ear, from, time_ms, now).map(drop)
    }

    fn sealed(group: &Group, from: &Session, number: u64, time_ms: u64) -> Vec<u8> {
        let beacon = Beacon { callsign: format!("Ada {number}"), ..Beacon::default() };
        group.seal(from, &Message::State(State { number, time_ms, mark: random(), for_friends: nothing_for_friends(Net::Tacnet), beacon, also: None })).unwrap()
    }

    #[test]
    fn old_messages_cannot_be_played_again() {
        let (group, ada, mut roster, now) = (Group::new(random()), Session::new(), Roster::default(), Instant::now());
        let t = 1_000_000;
        let first = sealed(&group, &ada, 1, t);
        let mut receive = |sealed: &[u8], time| hear(&mut roster, &group, &EAR, &ada.id(), sealed, time, now);
        assert_eq!(receive(&first, t), Ok(()));
        assert_eq!(receive(&first, t), Err(Refused::Replayed));
        assert_eq!(receive(&sealed(&group, &ada, 3, t), t), Ok(()));
        assert_eq!(receive(&sealed(&group, &ada, 2, t), t), Err(Refused::Replayed));
        assert_eq!(receive(&sealed(&group, &ada, 4, t), t + CLOCKS_MS + 1), Err(Refused::Clock));
        assert_eq!(receive(&sealed(&group, &ada, 5, t + CLOCKS_MS + 1), t), Err(Refused::Clock));
        assert_eq!(receive(b"nonsense", t), Err(Refused::NotForUs));
    }

    #[test]
    fn a_player_who_left_cannot_be_played_back() {
        let (group, ada, mut roster, now) = (Group::new(random()), Session::new(), Roster::default(), Instant::now());
        let t = 1_000_000;
        // Ada's clock is ahead, which keeps her messages fresh for longer.
        let one = sealed(&group, &ada, 1, t + CLOCKS_MS);
        hear(&mut roster, &group, &EAR, &ada.id(), &one, t, now).unwrap();
        roster.left(&ada.id());
        for later in [0, CLOCKS_MS, 2 * CLOCKS_MS, 2 * CLOCKS_MS + 1, 10 * CLOCKS_MS] {
            assert!(hear(&mut roster, &group, &EAR, &ada.id(), &one, t + later, now).is_err(), "{later}");
        }
        assert!(roster.members.is_empty());
    }

    #[test]
    fn a_lost_signal_stays_for_a_while() {
        let (group, ada, mut roster, now) = (Group::new(random()), Session::new(), Roster::default(), Instant::now());
        hear(&mut roster, &group, &EAR, &ada.id(), &sealed(&group, &ada, 1, 5), 5, now).unwrap();
        assert!(!roster.members[&ada.id()].is_lost(now + TTL / 2) && roster.members[&ada.id()].is_lost(now + TTL));
        roster.sweep(now + DROP - TTL);
        assert_eq!(roster.members.len(), 1);
        roster.sweep(now + DROP);
        assert!(roster.members.is_empty());
    }

    #[test]
    fn friends_get_more_than_the_others_and_on_the_iff_net_only_they_get_anything() {
        let (group, session, now) = (Group::new(random()), Session::new(), Instant::now());
        let (ada, bob, eve) = (Identity::new(random()), Identity::new(random()), Identity::new(random()));
        let know = |me: &Identity, name: &str, other: &Identity| Some(Circle::new(me, &[Friend { name: name.into(), id: other.id() }]));
        let (key, handle) = (FriendKey::new(), Some("Ada_L".to_string()));
        let ours = know(&ada, "Bob", &bob).unwrap();
        let salt = [7; 32];
        let marks = group.seal(&session, &Message::Marks(Box::new(Marks { number: 1, time_ms: 5, salt, slots: ours.slots(&key, group.room(), &session.id(), &salt) }))).unwrap();
        let sealed = |net, mark: &Key, all: Beacon| {
            let private = Beacon { handle: handle.clone(), ..Beacon::default() };
            let for_friends = key.seal(net, &session.id(), 2, &private, None).unwrap();
            group.seal(&session, &Message::State(State { number: 2, time_ms: 5, mark: crate::crypto::mark(mark), for_friends, beacon: all, also: None })).unwrap()
        };
        let heard = |net, circle, sealed: &[u8]| {
            let (mut roster, ear) = (Roster::default(), Ear { net, circle });
            // The marks may be from long ago.
            hear(&mut roster, &group, &ear, &session.id(), &marks, 5 + 9 * CLOCKS_MS, now).unwrap();
            let result = hear(&mut roster, &group, &ear, &session.id(), sealed, 5, now);
            (result, roster.members.remove(&session.id()).map(|m| (m.beacon.callsign, m.beacon.handle, m.friend)), roster.last.len())
        };
        let named = || Beacon { callsign: "Ada".into(), ..Beacon::default() };
        let open = sealed(Net::Tacnet, &salt, named());
        assert_eq!(heard(Net::Tacnet, know(&bob, "Adele", &ada), &open), (Ok(()), Some(("Ada".into(), handle.clone(), Some("Adele".into()))), 1));
        assert_eq!(heard(Net::Tacnet, know(&eve, "Adele", &ada), &open), (Ok(()), Some(("Ada".into(), None, None)), 1));
        assert_eq!(heard(Net::Tacnet, know(&bob, "Adele", &ada), &sealed(Net::Tacnet, &[8; 32], named())).1.unwrap().2, None, "other marks");
        let quiet = sealed(Net::Iff, &salt, Beacon::default());
        assert_eq!(heard(Net::Iff, know(&bob, "Adele", &ada), &quiet), (Ok(()), Some((String::new(), handle.clone(), Some("Adele".into()))), 1));
        assert_eq!(heard(Net::Iff, know(&eve, "Adele", &ada), &quiet), (Err(Refused::NotForUs), None, 0));
        // What a stranger puts into the open part of an IFF message is not shown either.
        assert_eq!(heard(Net::Iff, know(&bob, "Adele", &ada), &sealed(Net::Iff, &salt, named())).1.unwrap().0, "");
        // Bob adds Ada while he hears her.
        let (mut roster, mut ear) = (Roster::default(), Ear { net: Net::Iff, circle: know(&bob, "Eve", &eve) });
        hear(&mut roster, &group, &ear, &session.id(), &marks, 5, now).unwrap();
        assert_eq!(hear(&mut roster, &group, &ear, &session.id(), &quiet, 5, now), Err(Refused::NotForUs));
        ear.circle = know(&bob, "Adele", &ada);
        roster.recognise(group.room(), &ear);
        assert_eq!(hear(&mut roster, &group, &ear, &session.id(), &quiet, 5, now), Ok(()));
    }

    #[test]
    fn a_false_claim_to_the_id_of_a_stranger_is_left_out() {
        let (group, ada, eve, stranger, now) = (Group::new(random()), Session::new(), Session::new(), Session::new(), Instant::now());
        let also = |from: &Session, also| {
            let mut roster = Roster::default();
            let sealed = group.seal(from, &Message::State(State { number: 1, time_ms: 5, mark: random(), for_friends: nothing_for_friends(Net::Tacnet), beacon: Beacon::default(), also: Some(also) })).unwrap();
            hear(&mut roster, &group, &EAR, &from.id(), &sealed, 5, now).unwrap();
            roster.members[&from.id()].also
        };
        let real = stranger.vouch(group.room(), &ada.id());
        assert_eq!(also(&ada, real.clone()), Some(stranger.id()));
        assert_eq!(also(&eve, real), None, "copied from Ada");
        assert_eq!(also(&eve, crate::wire::Also { id: stranger.id(), ..eve.vouch(group.room(), &eve.id()) }), None, "signed by the wrong one");
    }

    #[test]
    fn on_all_stations_there_is_nothing_but_callsign_and_place() {
        let (group, eve, mut roster, now) = (Group::new(random()), Session::new(), Roster::default(), Instant::now());
        let beacon = crate::wire::tests::longest();
        let sealed = group.seal(&eve, &Message::State(State { number: 1, time_ms: 5, mark: random(), for_friends: vec![], beacon: beacon.clone(), also: Some(Session::new().vouch(group.room(), &eve.id())) })).unwrap();
        hear(&mut roster, &group, &Ear { net: Net::Stations, circle: None }, &eve.id(), &sealed, 5, now).unwrap();
        let member = &roster.members[&eve.id()];
        assert_eq!((&member.beacon, member.also), (&Beacon { callsign: beacon.callsign, place: beacon.place, ..Beacon::default() }, None));
        roster.away(&eve.id());
        assert!(roster.members[&eve.id()].is_lost(now));
    }
}

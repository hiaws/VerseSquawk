//! Who is in the group right now, as this computer knows it. Only in memory.
use crate::codes::Key;
use crate::crypto::{Drawer, FriendKey, Marks, Message, State};
use crate::drawers::{self, Given, Set};
use crate::hands::{Lets, Slip};
use crate::friends::{Circle, Friend};
use crate::model::{Beacon, Net};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The signal of a member is lost this long after the last message: two signs of life, and some time.
/// If the server says that the connection is gone, it is lost at once.
pub const TTL: Duration = Duration::from_secs(35);
/// And this long after it, they are dropped.
pub const DROP: Duration = Duration::from_secs(300);
/// How far apart the clocks of two computers may be.
pub const CLOCKS_MS: u64 = 120_000;
/// So much later than usual a message may come. More is said.
pub const LATE: Duration = Duration::from_secs(10);
/// How long the usual time of somebody is remembered after their last message.
const USUAL: Duration = Duration::from_secs(3600);
const MAX_MARKED: usize = 256;
/// Who comes and goes under new ids all the time must not keep others out.
const MAX_KNOWN: usize = 8192;

pub struct Member {
    pub beacon: Beacon,
    pub friend: Option<String>,
    pub heard: Instant,
    /// How much later than usual that came. Zero if it is less than `LATE`.
    pub late: Duration,
    /// When this visit began. If two have one name, the later one gets the number.
    pub since: Instant,
    /// The server says that they have lost the connection.
    pub away: bool,
    /// Their temporary id on All stations, if they told us and it is really theirs.
    pub also: Option<Key>,
    /// What a friend gives us on IFF. None until they have said it.
    pub gift: Option<Gift>,
}

#[derive(Clone)]
pub struct Gift {
    pub given: Arc<Given>,
    pub at: Instant,
    /// As with `Member`. The server can hold back this kind alone.
    pub late: Duration,
    /// Chosen for us, and not what all their friends get. If it is not, it can have come in two messages.
    pub own: bool,
    /// What we may do at their controls, and what became of our last press.
    pub lets: Lets,
    /// The number of the message that said it.
    pub number: u64,
}

/// A friend has pressed, for us. Whether it is new and allowed is still to be seen.
pub struct Pressed {
    pub friend: Key,
    /// Their transmission.
    pub from: Key,
    pub number: u64,
    pub slip: Slip,
}

impl Member {
    /// How old the last sign of life is. A server that holds back everything cannot make it look new.
    pub fn age(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.heard) + self.late
    }

    pub fn is_lost(&self, now: Instant) -> bool {
        self.away || self.age(now) >= TTL
    }

    /// How much later than usual we get what they say. Zero if all is as usual.
    pub fn behind(&self, now: Instant) -> Duration {
        let gift = self.gift.as_ref().map_or(Duration::ZERO, |gift| {
            let age = now.saturating_duration_since(gift.at) + gift.late;
            if age >= TTL { age } else { gift.late }
        });
        self.late.max(gift)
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
    friend: Option<(Friend, FriendKey)>,
}

#[derive(Default)]
pub struct Roster {
    pub members: HashMap<Key, Member>,
    marks: HashMap<Key, Marked>,
    /// The last message of everybody, also of those who left. One that is older than the clocks
    /// allow is refused for its age, so it can be forgotten here.
    last: HashMap<Key, (u64, u64)>,
    /// How long the fastest message of everybody took, and when the last one came. It is the way and the difference of the
    /// clocks together, so it can be less than nothing. From then on nothing should take much longer.
    usual: HashMap<Key, (i64, Instant)>,
    /// Our own clock at the first message. It goes on by itself, so that it does not matter if somebody sets the computer's.
    clock: Option<(Instant, u64)>,
    /// Until the module takes them.
    pub pressed: Vec<Pressed>,
}

/// How we listen: on which net, and to which friends. None if this build does without friends.
pub struct Ear {
    pub net: Net,
    pub circle: Option<Circle>,
}

impl Ear {
    fn recognise(&self, marks: &Marks, room: &Key, from: &Key) -> Option<(Friend, FriendKey)> {
        let (friend, key) = self.circle.as_ref()?.recognise(&marks.slots, room, from, &marks.salt)?;
        Some((friend.clone(), key))
    }
}

impl Roster {
    /// Takes in a message that was opened, so it is really from this member. True if it shows that somebody
    /// who was a stranger until now is a friend: they have just added us, and wait to hear from us.
    pub fn receive(&mut self, message: Message, room: &Key, ear: &Ear, from: &Key, time_ms: u64, now: Instant) -> Result<bool, Refused> {
        match message {
            Message::Marks(marks) => self.mark(marks, room, ear, from),
            Message::State(state) => self.state(state, room, ear, from, time_ms, now).map(|()| false),
            Message::Drawer(drawer) => self.drawer(drawer, room, ear, from, time_ms, now).map(|()| false),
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
        let State { number, time_ms: sent, mark, for_friends, beacon, also, .. } = state;
        if sent.abs_diff(time_ms) > CLOCKS_MS {
            return Err(Refused::Clock);
        }
        let friend = self.marks.get(from).filter(|marked| marked.marks.mark() == mark).and_then(|marked| marked.friend.as_ref());
        // Strangers may be on the IFF net as well. They are nobody to us.
        if ear.net == Net::Iff && friend.is_none() {
            return Err(Refused::NotForUs);
        }
        let (friend, private) = match friend {
            Some((friend, key)) => (Some(friend.name.clone()), key.open(from, number, &for_friends)),
            None => Default::default(),
        };
        self.count(from, number, sent, time_ms)?;
        let late = self.lateness(from, sent, time_ms, now);
        // Who has a choice of their own for us says it in the drawer, and the state only that they are there.
        let before = self.members.get(from).filter(|member| ear.net == Net::Iff && private.is_none() && member.friend == friend);
        let mut gift = before.and_then(|member| member.gift.clone()).filter(|gift| gift.own && now.saturating_duration_since(gift.at) < DROP);
        let before = before.filter(|_| gift.is_some());
        let (beacon, also) = match ear.net {
            Net::Tacnet => (Beacon { handle: private.and_then(|(private, ..)| private.handle).or(beacon.handle), ..beacon }, also),
            Net::Iff => match private {
                Some((beacon, also, standard)) => {
                    // What the state has no room for came before, or comes in a moment. What is not given any more goes at once.
                    let more = self.members.get(from).filter(|member| standard.has_more() && member.friend == friend).and_then(|member| Some((member, member.gift.as_ref().filter(|gift| !gift.own && now.saturating_duration_since(gift.at) < TTL)?)));
                    let (values, beacon) = match more {
                        Some((member, gift)) => {
                            let Beacon { status, condition, .. } = member.beacon.clone().only(standard, None);
                            (gift.given.values.clone(), Beacon { status: beacon.status.or(status), condition, ..beacon })
                        }
                        None => (Vec::new(), beacon),
                    };
                    let (at, late) = more.map_or((now, Duration::ZERO), |(_, gift)| (gift.at, gift.late));
                    gift = Some(Gift { given: Arc::new(Given::new(Set::standard(standard), &beacon, values)), at, late, own: false, lets: Lets::default(), number });
                    (beacon, also)
                }
                // A drawer has said it before.
                None => (before.map(|member| member.beacon.clone()).unwrap_or_default(), None),
            },
            // Whatever else somebody puts in there does not belong on this net.
            Net::Stations => (Beacon { callsign: beacon.callsign, place: beacon.place, intent: beacon.intent, shard: beacon.shard, ..Beacon::default() }, None),
        };
        // Anybody can name the id of a stranger there. Only the stranger can sign for it.
        let also = also.filter(|also| also.is_true(room, from)).map(|also| also.id).or(before.and_then(|member| member.also));
        let since = self.members.get(from).map_or(now, |member| member.since);
        self.members.insert(*from, Member { beacon, friend, heard: now, late, since, away: false, also, gift });
        Ok(())
    }

    /// What a friend gives only us, or all their friends and has no room in the state. Those for others look the
    /// same and do not open. It says nothing about whether they are there: the states do that.
    fn drawer(&mut self, drawer: Drawer, room: &Key, ear: &Ear, from: &Key, time_ms: u64, now: Instant) -> Result<(), Refused> {
        if ear.net != Net::Iff { return Err(Refused::NotForUs) }
        if drawer.time_ms.abs_diff(time_ms) > CLOCKS_MS { return Err(Refused::Clock) }
        let (friend, common) = self.marks.get(from).and_then(|marked| marked.friend.as_ref()).ok_or(Refused::NotForUs)?;
        let key = ear.circle.as_ref().and_then(|circle| circle.drawer_from(&friend.id, room, from)).ok_or(Refused::NotForUs)?;
        let open = |key: &FriendKey| key.open_drawer(from, drawer.number, &drawer.sealed);
        let (body, own) = open(&key).map(|body| (body, true)).or_else(|| Some((open(common)?, false))).ok_or(Refused::NotForUs)?;
        // What is for all friends is never about anybody's controls.
        let found = drawers::read_drawer(&body).map(|(given, beacon, also, lets)| Ok((given, beacon, also, if own { lets } else { Lets::default() })));
        let found = found.or_else(|| Slip::read(&body).filter(|_| own).map(Err)).ok_or(Refused::NotForUs)?;
        let id = friend.id;
        if self.members.get(from).is_none_or(|member| member.friend.as_ref() != Some(&friend.name)) { return Err(Refused::NotForUs) }
        self.count(from, drawer.number, drawer.time_ms, time_ms)?;
        let late = self.lateness(from, drawer.time_ms, time_ms, now);
        let (given, beacon, also, lets) = match found {
            Ok(values) => values,
            Err(slip) => {
                self.pressed.push(Pressed { friend: id, from: *from, number: drawer.number, slip });
                return Ok(());
            }
        };
        if let Some(member) = self.members.get_mut(from) {
            (member.beacon, member.gift) = (beacon, Some(Gift { given: Arc::new(given), at: now, late, own, lets, number: drawer.number }));
            // The state has said that already, if there is one for us.
            if own { member.also = also.filter(|also| also.is_true(room, from)).map(|also| also.id) }
        }
        Ok(())
    }

    /// Takes the number of a message, if it is newer than all before.
    fn count(&mut self, from: &Key, number: u64, sent: u64, time_ms: u64) -> Result<(), Refused> {
        self.last.retain(|_, (_, last)| last.saturating_add(CLOCKS_MS) >= time_ms);
        match self.last.get(from) {
            Some((last, _)) if *last >= number => return Err(Refused::Replayed),
            None if self.last.len() >= MAX_KNOWN => return Err(Refused::Crowded),
            _ => {}
        }
        // A later message with an earlier time: they have set their clock. No server can do that, as it is signed.
        if self.last.get(from).is_some_and(|(_, before)| sent < *before) { self.usual.remove(from); }
        // The latest time counts, so that nobody can make us forget them early.
        let sent = self.last.get(from).map_or(0, |(_, sent)| *sent).max(sent);
        self.last.insert(*from, (number, sent));
        Ok(())
    }

    /// How much later than usual this one is here. A server that holds back everything from the first message on is not
    /// noticed: it looks like a clock that is wrong.
    fn lateness(&mut self, from: &Key, sent: u64, time_ms: u64, now: Instant) -> Duration {
        let (start, at) = *self.clock.get_or_insert((now, time_ms));
        let took = at.saturating_add(now.saturating_duration_since(start).as_millis() as u64) as i64 - sent as i64;
        self.usual.retain(|_, (_, last)| now.saturating_duration_since(*last) < USUAL);
        if self.usual.len() >= MAX_KNOWN && !self.usual.contains_key(from) {
            let oldest = self.usual.iter().min_by_key(|(_, (_, last))| *last).map(|(id, _)| *id);
            if let Some(id) = oldest { self.usual.remove(&id); }
        }
        let usual = self.usual.entry(*from).or_insert((took, now));
        *usual = (usual.0.min(took), now);
        let late = Duration::from_millis((took - usual.0) as u64);
        if late < LATE { Duration::ZERO } else { late }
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
    use crate::friends::Identity;
    use crate::model::Choice;

    const EAR: Ear = Ear { net: Net::Tacnet, circle: None };

    fn hear(roster: &mut Roster, group: &Group, ear: &Ear, from: &Key, sealed: &[u8], time_ms: u64, now: Instant) -> Result<(), Refused> {
        roster.receive(group.open(from, sealed).ok_or(Refused::NotForUs)?, group.room(), ear, from, time_ms, now).map(drop)
    }

    fn sealed(group: &Group, from: &Session, number: u64, time_ms: u64) -> Vec<u8> {
        let beacon = Beacon { callsign: format!("Ada {number}"), ..Beacon::default() };
        group.seal(from, &Message::State(State { signs: Default::default(), number, time_ms, mark: random(), for_friends: nothing_for_friends(Net::Tacnet), beacon, also: None })).unwrap()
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

    /// Up to 0.9.0, somebody could look healthy who had died two minutes ago.
    #[test]
    fn a_server_that_holds_back_cannot_make_old_news_look_new() {
        let (group, ada, mut roster, start) = (Group::new(random()), Session::new(), Roster::default(), Instant::now());
        let t = 1_000_000_000;
        let mut number = 0;
        // Her clock is 40 s ahead of ours, and the way takes a while. At `at` seconds comes what is `old` seconds old.
        let mut comes = |roster: &mut Roster, at: u64, old: u64| {
            number += 1;
            let now = start + Duration::from_secs(at);
            hear(roster, &group, &EAR, &ada.id(), &sealed(&group, &ada, number, t + (at - old + 40) * 1000 - 80), t + at * 1000, now).unwrap();
            let ada = &roster.members[&ada.id()];
            (ada.is_lost(now), ada.behind(now).as_secs(), ada.age(now).as_secs())
        };
        // Who comes in gets the last message, and that may have waited there. The next ones show how long it really takes.
        assert_eq!(comes(&mut roster, 200, 14), (false, 0, 0));
        assert_eq!(comes(&mut roster, 201, 0), (false, 0, 0));
        assert_eq!(comes(&mut roster, 216, 9), (false, 0, 0), "a bad line");
        assert_eq!(comes(&mut roster, 231, 20), (false, 20, 20));
        assert_eq!(comes(&mut roster, 290, 60), (true, 60, 60), "that is no signal");
        // Neither does it help to send her away and back, or to be silent for a while.
        roster.left(&ada.id());
        assert_eq!(comes(&mut roster, 1000, 119), (true, 119, 119));
        assert_eq!(comes(&mut roster, 1010, 0), (false, 0, 0), "as soon as it is over, it is as before");
        // She sets her clock right: from one message to the next it goes back.
        number += 1;
        let now = start + Duration::from_secs(1025);
        hear(&mut roster, &group, &EAR, &ada.id(), &sealed(&group, &ada, number, t + 1_025_000), t + 1_025_000, now).unwrap();
        assert_eq!(roster.members[&ada.id()].behind(now), Duration::ZERO);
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
        let know = |me: &Identity, name: &str, other: &Identity| Some(Circle::new(me, &[Friend { name: name.into(), id: other.id(), gives: None, lets: Default::default() }]));
        let (key, handle) = (FriendKey::new(), Some("Ada_L".to_string()));
        let ours = know(&ada, "Bob", &bob).unwrap();
        let salt = [7; 32];
        let marks = group.seal(&session, &Message::Marks(Box::new(Marks { number: 1, time_ms: 5, salt, slots: ours.slots(&key, group.room(), &session.id(), &salt, false) }))).unwrap();
        let sealed = |net, mark: &Key, all: Beacon| {
            let private = Beacon { handle: handle.clone(), ..Beacon::default() };
            let for_friends = key.seal(net, &session.id(), 2, &private, None, Choice::default()).unwrap();
            group.seal(&session, &Message::State(State { signs: Default::default(), number: 2, time_ms: 5, mark: crate::crypto::mark(mark), for_friends, beacon: all, also: None })).unwrap()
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

    const SHIP: Choice = Choice { callsign: true, handle: true, ship: true, condition: false, place: false, flight: false, money: false, intent: false, friends: true };

    #[test]
    fn a_friend_with_a_choice_of_their_own_gets_that_and_nothing_of_the_standard() {
        let (group, session, now) = (Group::new(random()), Session::new(), Instant::now());
        let (ada, bob, eve) = (Identity::new(random()), Identity::new(random()), Identity::new(random()));
        let chosen = Set::of([crate::drawers::HANDLE, 9, 156]);
        let ours = Circle::new(&ada, &[Friend { name: "Bob".into(), id: bob.id(), gives: Some(chosen), lets: Default::default() }, Friend { name: "Eve".into(), id: eve.id(), gives: None, lets: Default::default() }]);
        let (key, salt, room) = (FriendKey::new(), [7; 32], *group.room());
        let marks = |number, circle: &Circle, salt: &Key| group.seal(&session, &Message::Marks(Box::new(Marks { number, time_ms: 5, salt: *salt, slots: circle.slots(&key, &room, &session.id(), salt, true) }))).unwrap();
        let all = Beacon { callsign: "Ada".into(), handle: Some("Ada_L".into()), ship: Some("Cutlass".into()), place: Some("Daymar".into()), ..Beacon::default() };
        let state = |number, salt: &Key| {
            let for_friends = key.seal(Net::Iff, &session.id(), number, &Beacon { place: None, ..all.clone() }, None, SHIP).unwrap();
            group.seal(&session, &Message::State(State { signs: Default::default(), number, time_ms: 5, mark: crate::crypto::mark(salt), for_friends, beacon: Beacon::default(), also: None })).unwrap()
        };
        let values: Vec<Option<String>> = (0..158).map(|at| Some(format!("value {at}"))).collect();
        let drawer = |number, to: &Identity| {
            let body = drawers::write(&Given::new(chosen, &all, values.clone()), "Ada", None, &Lets::default()).unwrap();
            let sealed = ours.drawer_to(&to.id(), &room, &session.id()).unwrap().seal_drawer(&session.id(), number, &body).unwrap();
            group.seal(&session, &Message::Drawer(Drawer { number, time_ms: 5, sealed })).unwrap()
        };
        let ear = |who: &Identity| Ear { net: Net::Iff, circle: Some(Circle::new(who, &[Friend { name: "Adele".into(), id: ada.id(), gives: None, lets: Default::default() }])) };
        let (mut his, mut hers) = (Roster::default(), Roster::default());
        let hear_both = |his: &mut Roster, hers: &mut Roster, sealed: &[u8]| (hear(his, &group, &ear(&bob), &session.id(), sealed, 5, now), hear(hers, &group, &ear(&eve), &session.id(), sealed, 5, now));
        assert_eq!(hear(&mut his, &group, &ear(&bob), &session.id(), &drawer(1, &bob), 5, now), Err(Refused::NotForUs), "nobody knows yet who it is");
        assert_eq!(hear_both(&mut his, &mut hers, &marks(2, &ours, &salt)), (Ok(()), Ok(())));
        assert_eq!(hear_both(&mut his, &mut hers, &state(3, &salt)), (Ok(()), Ok(())));
        let (bobs, eves) = (&his.members[&session.id()], &hers.members[&session.id()]);
        assert_eq!((&bobs.beacon, bobs.friend.as_deref(), bobs.gift.is_none()), (&Beacon::default(), Some("Adele"), true), "that she is there, and no more");
        let gift = eves.gift.as_ref().unwrap();
        assert_eq!((eves.beacon.ship.as_deref(), gift.own, gift.given.set), (Some("Cutlass"), false, Set::standard(SHIP)));
        let sealed = drawer(4, &bob);
        assert_eq!(hear_both(&mut his, &mut hers, &sealed), (Ok(()), Err(Refused::NotForUs)));
        assert_eq!(hear_both(&mut his, &mut hers, &sealed).0, Err(Refused::Replayed));
        let check = |his: &Roster| {
            let member = &his.members[&session.id()];
            let gift = member.gift.as_ref().unwrap();
            assert_eq!((member.beacon.callsign.as_str(), member.beacon.handle.as_deref(), &member.beacon.ship, &member.beacon.place), ("Ada", Some("Ada_L"), &None, &None));
            assert_eq!((gift.own, gift.given.set, gift.given.values.iter().flatten().map(String::as_str).collect::<Vec<_>>()), (true, chosen, vec!["Ada_L", "value 9", "value 156"]));
        };
        check(&his);
        assert_eq!(hear_both(&mut his, &mut hers, &state(5, &salt)), (Ok(()), Ok(())));
        check(&his); // the state in between does not take it away
        // Ada goes back to the standard, and then gives Bob something of his own again: nothing is left of before.
        let back = Circle::new(&ada, &[Friend { name: "Bob".into(), id: bob.id(), gives: None, lets: Default::default() }]);
        assert_eq!(hear(&mut his, &group, &ear(&bob), &session.id(), &marks(6, &back, &[8; 32]), 5, now), Ok(()));
        assert_eq!(hear(&mut his, &group, &ear(&bob), &session.id(), &state(7, &[8; 32]), 5, now), Ok(()));
        assert!(his.members[&session.id()].gift.as_ref().is_some_and(|gift| !gift.own && gift.given.set == Set::standard(SHIP)));
        assert_eq!(hear(&mut his, &group, &ear(&bob), &session.id(), &marks(8, &ours, &salt), 5, now), Ok(()));
        assert_eq!(hear(&mut his, &group, &ear(&bob), &session.id(), &state(9, &salt), 5, now), Ok(()));
        assert_eq!((&his.members[&session.id()].beacon, his.members[&session.id()].gift.is_none()), (&Beacon::default(), true));
    }

    #[test]
    fn a_false_claim_to_the_id_of_a_stranger_is_left_out() {
        let (group, ada, eve, stranger, now) = (Group::new(random()), Session::new(), Session::new(), Session::new(), Instant::now());
        let also = |from: &Session, also| {
            let mut roster = Roster::default();
            let sealed = group.seal(from, &Message::State(State { signs: Default::default(), number: 1, time_ms: 5, mark: random(), for_friends: nothing_for_friends(Net::Tacnet), beacon: Beacon::default(), also: Some(also) })).unwrap();
            hear(&mut roster, &group, &EAR, &from.id(), &sealed, 5, now).unwrap();
            roster.members[&from.id()].also
        };
        let real = stranger.vouch(group.room(), &ada.id());
        assert_eq!(also(&ada, real.clone()), Some(stranger.id()));
        assert_eq!(also(&eve, real), None, "copied from Ada");
        assert_eq!(also(&eve, crate::wire::Also { id: stranger.id(), ..eve.vouch(group.room(), &eve.id()) }), None, "signed by the wrong one");
    }

    #[test]
    fn on_all_stations_there_is_nothing_but_callsign_place_and_status() {
        let (group, eve, mut roster, now) = (Group::new(random()), Session::new(), Roster::default(), Instant::now());
        let beacon = crate::wire::tests::longest();
        let sealed = group.seal(&eve, &Message::State(State { signs: Default::default(), number: 1, time_ms: 5, mark: random(), for_friends: vec![], beacon: Beacon { squad: Some(crate::model::Team::Alpha), ..beacon.clone() }, also: Some(Session::new().vouch(group.room(), &eve.id())) })).unwrap();
        hear(&mut roster, &group, &Ear { net: Net::Stations, circle: None }, &eve.id(), &sealed, 5, now).unwrap();
        let member = &roster.members[&eve.id()];
        assert_eq!((&member.beacon, member.also), (&Beacon { callsign: beacon.callsign, place: beacon.place, intent: beacon.intent, shard: beacon.shard, ..Beacon::default() }, None));
        assert!(beacon.intent.is_some());
        roster.away(&eve.id());
        assert!(roster.members[&eve.id()].is_lost(now));
    }
}

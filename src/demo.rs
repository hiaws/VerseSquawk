//! Made-up players for the API on this computer, so that somebody who writes an overlay can try it
//! without a squad, a server or the game. Together they show every case that a program has to handle.
//! Nothing is sent or received. What they do depends only on the time since the demo began.
use crate::api::{lock, Board, Group, Seat};
use crate::codes::Key;
use crate::model::{Activity, Alert, Beacon, Call, Condition, Craft, Intent, Mode, Net, Role, Status, System, Team};
use crate::wing::{Kind, Signs};
use crate::roster::{Member, Roster};
use crate::shard::Shard;
use serde::Deserialize;
use std::time::{Duration, Instant};

/// Who plays, and how much happens to them. The usual ones show every case that there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cast {
    pub friends: u8,
    /// Besides the friends who are in the squad, too.
    pub squad: u8,
    pub strangers: u8,
    pub variety: Variety,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Variety {
    /// They stand, fly and land. Everybody is well and connected.
    Calm,
    /// Every case: fights, jumps, going down, a lost connection.
    Mixed,
    /// Everybody fights, and many go down.
    Battle,
}

/// Of each kind. With their friends, more would not fit into a squad.
const MOST: u8 = 30;

impl Default for Cast {
    fn default() -> Cast {
        Cast { friends: 3, squad: 5, strangers: 2, variety: Variety::Mixed }
    }
}

pub struct Demo {
    pub board: Board,
    seats: [Seat; 3],
    began: Instant,
    cast: Cast,
    shard: Shard,
}

/// The one who is on all nets.
const NOMAD: u8 = 5;
const LANTERN: u8 = 8;

/// The temporary id of somebody on a net. A new life is a new id, as after joining again.
fn id(net: Net, who: u8, life: u64) -> Key {
    let mut id = [0xd0; 32];
    (id[0], id[1], id[31]) = (net as u8, who, life as u8);
    id
}

/// Falls from `from` to `to` while `t` goes from `start` to `end`, and stays there. Also rises.
fn slide(t: u64, start: u64, end: u64, from: i64, to: i64) -> u8 {
    let done = t.clamp(start, end) - start;
    (from + (to - from) * done as i64 / (end - start) as i64).clamp(0, 100) as u8
}

fn somebody(name: &str, ship: Option<&str>, place: Option<&str>, status: Status, condition: Condition) -> Beacon {
    Beacon { callsign: format!("Demo {name}"), handle: None, ship: ship.map(Into::into), place: place.map(Into::into), status: Some(status), condition: Some(condition), ..Beacon::default() }
}

fn craft(hull: u8, shields: &[u8], mode: Mode) -> Craft {
    Craft { hull: Some(hull), shields: shields.into(), hydrogen: Some(82), quantum: Some(64), mode: Some(mode), decoys: Some(24), noise: Some(6), ..Craft::default() }
}

/// Every 90 seconds a fight: first the shields, then the hull, then repairs. Two are in this ship.
fn fighter(t: u64, name: &str, role: Role) -> Beacon {
    let t = t % 90;
    let (hit, hull) = (slide(t, 30, 45, 100, 0), if t < 70 { slide(t, 45, 60, 100, 38) } else { slide(t, 70, 85, 38, 100) });
    let shields = if t < 60 { [hit, hit.saturating_add(20).min(100), 100, slide(t, 40, 60, 100, 30)] } else { [slide(t, 60, 80, 0, 100), slide(t, 60, 75, 20, 100), 100, slide(t, 60, 70, 30, 100)] };
    let alert = match t { 30..=33 => Some(Alert::Missile), 34..=49 => Some(Alert::Fire), 50..=59 => Some(Alert::Damage), _ => None };
    let mut craft = craft(hull, &shields, if t < 20 { Mode::Nav } else { Mode::Scm });
    craft.decoys = Some(24 - u16::from(t >= 30) * 4);
    if hull < 60 { craft.warnings = vec![System::Shields, System::Power] }
    somebody(name, Some("Drake Cutlass Black"), Some("Stanton System > Stanton > Crusader > Yela"), Status::Flying, Condition { hp: Some(if t < 60 { slide(t, 50, 60, 100, 71) } else { slide(t, 60, 88, 71, 100) }), role: Some(role), alert, craft: Some(craft) })
}

/// Walks, floats, goes down, is dead, and starts again.
fn walker(t: u64, name: &str) -> Beacon {
    let t = t % 120;
    let (status, hp) = match t { 0..=39 => (Status::OnFoot, 100), 40..=69 => (Status::Eva, 100), 70..=84 => (Status::OnFoot, slide(t, 70, 84, 100, 8)), 85..=99 => (Status::Downed, 5), 100..=109 => (Status::Dead, 0), _ => (Status::OnFoot, 100) };
    let alert = (70..85).contains(&t).then_some(Alert::Damage);
    somebody(name, None, Some("Pyro System > Pyro > Ruin Station"), status, Condition { hp: Some(hp), alert, ..Condition::default() })
}

/// Flies, jumps with a destination and a countdown, and lands.
fn traveller(t: u64, name: &str) -> Beacon {
    let t = t % 120;
    let (from, to) = ("Stanton System > Stanton > microTech > New Babbage", "Stanton System > Stanton > Hurston > Everus Harbor");
    let (status, place) = match t { 0..=19 => (Status::Flying, from), 20..=89 => (Status::Quantum, "Stanton System > Stanton"), _ => (Status::Landed, to) };
    let mut craft = craft(100, &[100, 100], Mode::Nav);
    craft.quantum = Some(slide(t, 20, 89, 90, 40));
    if status == Status::Quantum { (craft.destination, craft.eta_s) = (Some("Everus Harbor".into()), Some((90 - t as u32).div_ceil(10) * 10)) }
    somebody(name, Some("MISC Freelancer"), Some(place), status, Condition { hp: Some(100), role: Some(Role::Pilot), craft: Some(craft), ..Condition::default() })
}

fn landed(name: &str, ship: &str, place: &str) -> Beacon {
    somebody(name, Some(ship), Some(place), Status::Landed, Condition { hp: Some(100), role: Some(Role::Pilot), craft: Some(craft(100, &[100, 100], Mode::Scm)), ..Condition::default() })
}

/// Shares hardly anything.
fn only(name: &str, place: Option<&str>) -> Beacon {
    Beacon { callsign: name.into(), place: place.map(Into::into), ..Beacon::default() }
}

const NAMES: [&str; 15] = ["Anchor", "Birch", "Cobalt", "Drift", "Echo", "Flint", "Gale", "Hazel", "Iron", "Juniper", "Kestrel", "Lynx", "Mica", "Needle", "Opal"];
const SHIPS: [&str; 6] = ["Aegis Gladius", "Anvil Arrow", "RSI Constellation Andromeda", "Crusader C1 Spirit", "MISC Prospector", "Origin 325a"];
/// Where the made-up player is.
const HOME: &str = "Stanton System > Stanton > Hurston > Lorville";
const PLACES: [&str; 5] = ["Stanton System > Stanton > Crusader > Orison", "Stanton System > Stanton > ArcCorp > Area18", "Stanton System > Stanton > Hurston > Lorville", "Pyro System > Pyro > Ruin Station", "Stanton System > Stanton > microTech > New Babbage"];

const INTENTS: [Option<(Option<Call>, Option<Activity>)>; 7] = [
    Some((Some(Call::Lfg), Some(Activity::Mining))), None, Some((Some(Call::Lfm), Some(Activity::HeavyMission))), Some((None, Some(Activity::Hauling))),
    None, Some((Some(Call::CanHelp), Some(Activity::Medical))), Some((Some(Call::Solo), None)),
];

/// From so many on, the squad is split up like this.
const WING: u8 = 10;
const SQUADS: [Option<Team>; 5] = [None, Some(Team::Alpha), Some(Team::Alpha), Some(Team::Bravo), Some(Team::Charlie)];

/// For those who have no part of their own.
fn name(who: usize) -> String {
    let round = who / NAMES.len();
    if round == 0 { NAMES[who].into() } else { format!("{} {}", NAMES[who % NAMES.len()], round + 1) }
}

/// What somebody does. They do not all do it at the same time.
fn act(variety: Variety, t: u64, who: usize, name: &str) -> Beacon {
    let (at, ship, place) = (t + who as u64 * 17, SHIPS[who % SHIPS.len()], PLACES[who % PLACES.len()]);
    let mut beacon = match (variety, who % 4) {
        (Variety::Calm, 0) => somebody(name, None, Some(place), Status::OnFoot, Condition { hp: Some(100), ..Condition::default() }),
        (Variety::Calm, _) if at % 80 < 40 => Beacon { status: Some(Status::Flying), ..landed(name, ship, place) },
        (Variety::Calm, _) | (Variety::Mixed, 3) => landed(name, ship, place),
        (Variety::Battle, 0) | (Variety::Mixed, 0) => walker(if variety == Variety::Battle { 40 + at % 70 } else { at }, name),
        (Variety::Battle, _) => fighter(25 + at % 65, name, Role::Pilot),
        (_, 1) => fighter(at, name, Role::Pilot),
        _ => traveller(at, name),
    };
    if beacon.ship.is_some() { beacon.ship = Some(ship.into()) }
    beacon.intent = INTENTS[who % INTENTS.len()].map(|(call, activity)| Intent { call, activity });
    beacon
}

/// On one net: the number, the life, what they say, the friend's name, and since when nothing was heard
/// if they are lost.
type Part = (Net, u8, u64, Beacon, Option<String>, Option<u64>);

impl Demo {
    pub fn new(cast: Cast, now: Instant) -> Demo {
        let cast = Cast { friends: cast.friends.min(MOST), squad: cast.squad.min(MOST), strangers: cast.strangers.min(MOST), ..cast };
        let (board, shard) = (Board::default(), Shard::random());
        let seats = Net::ALL.map(|net| board.seat(Group { signs: Default::default(), movers: Vec::new(), rally: Default::default(), needs: Default::default(), net, roster: Roster::default(), me: None, server: "https://demo.invalid".into(), connected: true, silent: 0, away: 0, session: None, lead: Some(id(Net::Tacnet, 0, 0)), shard: Some(shard.clone()), place: Some(HOME.into()) }));
        let demo = Demo { board, seats, began: now, cast, shard };
        demo.play(now);
        demo
    }

    /// Puts everybody where they are at this moment.
    pub fn play(&self, now: Instant) {
        let t = now.saturating_duration_since(self.began).as_secs();
        let people = self.people(t);
        let Cast { squad, variety, .. } = self.cast;
        for seat in &self.seats {
            let mut group = lock(&seat.group);
            let net = group.net;
            // Many enough make a wing.
            let split = net == Net::Tacnet && squad >= WING;
            let people = people.iter().filter(|part| part.0 == net).cloned();
            group.roster.members = people.map(|(_, who, life, mut beacon, friend, lost)| {
                // One friend and every third stranger are on another shard.
                let (own, elsewhere) = (id(net, who, life), who == LANTERN || net == Net::Stations && who % 3 == 1);
                beacon.shard = Some(self.shard.mark(if elsewhere { &[0; 32] } else { &own }));
                // A sign of life comes every 15 seconds, and at once if something changes.
                let age = lost.unwrap_or(if matches!(who, 1..=4) { t % 2 } else { (t + u64::from(who) * 4) % 15 });
                if split { beacon.squad = SQUADS[usize::from(who) % SQUADS.len()] }
                let also = (net != Net::Stations && who == NOMAD && self.cast.strangers > 0).then(|| id(Net::Stations, NOMAD, 0));
                (own, Member { beacon, friend, heard: now.checked_sub(Duration::from_secs(age)).unwrap_or(now), late: Duration::ZERO, since: now, away: lost.is_some(), also, gift: None })
            }).collect();
            let mut me = if net == Net::Stations { only("Demo Me", None) } else { landed("Me", "Drake Cutlass Black", HOME) };
            if split { me.squad = SQUADS[1] }
            group.me = Some((id(net, 0, 0), me));
            if split && group.signs == Signs::default() {
                for (squad, kind) in [(Team::Alpha, Kind::LightFighters), (Team::Bravo, Kind::OnFoot), (Team::Charlie, Kind::Mining)] { group.signs.set(squad, Some(kind)) }
            }
            let calm = variety == Variety::Calm;
            (group.silent, group.away) = if net == Net::Tacnet && squad > 0 { (if calm { 0 } else { 2 }, usize::from(squad > 4 && !calm && t % 150 >= 60 && t % 150 < 120)) } else { (0, 0) };
            group.connected = net != Net::Iff || calm || t % 200 < 185; // for a moment this one has no link
        }
    }

    /// Everybody, on every net where they are.
    fn people(&self, t: u64) -> Vec<Part> {
        let Cast { friends, squad, strangers, variety } = self.cast;
        let mixed = variety == Variety::Mixed;
        // Those with a part of their own play it if all kinds of things happen.
        let say = |part: Beacon, who: usize, name: &str| if mixed { part } else { act(variety, t, who, name) };
        // Without a squad or strangers, a friend is only on the net for friends.
        let team = |net: Net| if squad > 0 { net } else { Net::Iff };
        let mut all: Vec<Part> = Vec::new();
        for i in 0..friends {
            let who = usize::from(i);
            let name = match i { 0 => "Falcon".into(), 1 => "Nomad".into(), 2 => "Lantern".into(), _ => name(who - 3) };
            let friend = Some(format!("Demo friend {name}"));
            let part = match i {
                0 => fighter(t, &name, Role::Pilot),
                1 => landed(&name, "RSI Zeus Mk II ES", "Pyro System > Pyro > Bloom > Orbituary"),
                2 => landed(&name, "Origin 300i", "Stanton System > Stanton > Hurston > Lorville"),
                _ => act(variety, t, who, &name),
            };
            let beacon = Beacon { handle: Some(format!("Demo_{}", name.replace(' ', "_"))), ..say(part, who, &name) };
            let number = match i { 0 => 1, 1 => NOMAD, 2 => LANTERN, _ => 20 + i };
            // On IFF nobody says how they are.
            let brief = Beacon { status: None, condition: None, ..beacon.clone() };
            if team(Net::Tacnet) == Net::Tacnet && (i < 2 || i % 2 == 0 && i > 2) { all.push((Net::Tacnet, number, 0, beacon, friend.clone(), None)) }
            if i > 0 || squad == 0 { all.push((Net::Iff, number, 0, brief, friend, None)) }
            if number == NOMAD && strangers > 0 { all.push((Net::Stations, number, 0, only("Demo Nomad", None), None, None)) }
        }
        for i in 0..squad {
            let who = usize::from(i) + 1;
            let name = match i { 0 => "Raven".into(), 1 => "Comet".into(), 2 => "Granite".into(), 3 => "Ember".into(), 4 => "Harbor".into(), _ => name(who + 1) };
            let part = match i {
                0 => fighter(t, &name, Role::Gunner),
                1 => walker(t, &name),
                2 => traveller(t, &name),
                3 => only("Demo Ember", None), // shares only the callsign
                4 => landed(&name, "Argo RAFT", "Stanton System > Stanton > ArcCorp > Area18"),
                _ => act(variety, t, who, &name),
            };
            // Loses the connection, is gone, and comes back with another id.
            let (life, at) = if i % 9 == 4 && variety != Variety::Calm { (t / 150, (t + u64::from(i / 9) * 40) % 150) } else { (0, 0) };
            let number = match i { 0..=2 => i + 2, 3 => 6, 4 => 7, _ => 60 + i };
            if at < 120 { all.push((Net::Tacnet, number, life, say(part, who, &name), None, at.checked_sub(60).filter(|_| at > 0))) }
        }
        for i in 0..strangers {
            let place = PLACES[usize::from(i) % PLACES.len()];
            let beacon = match i {
                0 => only("Demo Onyx", Some("Stanton System > Stanton > Crusader > Seraphim Station")),
                _ if i % 4 == 1 => Beacon::default(), // somebody is there, and that is all
                _ => only(&format!("Demo {}", name(usize::from(i) + 7)), (i % 2 == 0).then_some(place)),
            };
            all.push((Net::Stations, 100 + i, 0, beacon, None, None));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::World;
    use serde_json::Value;
    use std::collections::BTreeSet;

    #[test]
    fn the_demo_shows_every_case_and_marks_everybody() {
        let start = Instant::now();
        let board = World::default();
        board.demo(Some(Cast::default()), start);
        let (mut seen, mut ids) = (BTreeSet::new(), BTreeSet::new());
        for t in 0..620 {
            let now = start + Duration::from_secs(t);
            let (all, frames) = (board.contacts_json(now), board.frames(now));
            assert_eq!(all["demo"], true);
            let contacts = all["contacts"].as_array().unwrap();
            assert_eq!(frames.as_object().unwrap().len(), contacts.len() + 1);
            assert!(frames.as_object().unwrap().values().all(|f| f["transponder"]["demo"] == true));
            for c in contacts.iter().chain([&all["me"]]) {
                for name in ["callsign", "handle", "friend_name"].map(|key| c[key].as_str().unwrap_or_default()) {
                    assert!(name.is_empty() || name.starts_with("Demo"), "{name}");
                }
                if c["callsign"] == "Demo Harbor" { ids.insert(c["id"].to_string()); }
                for key in ["status", "shard", "near", "/condition/alert", "lost", "friend", "group", "/condition/role"] {
                    seen.insert(format!("{key} {}", if key.starts_with('/') { c.pointer(key).unwrap_or(&Value::Null) } else { &c[key] }));
                }
                if c["nets"].as_array().unwrap().len() == 3 && c != &all["me"] { seen.insert("on all nets".into()); }
                if c.pointer("/condition/craft/eta_s").is_some() { seen.insert("eta".into()); }
                if c["distance_gm"].as_f64().is_some_and(|gm| gm > 1.0) { seen.insert("distance".into()); }
                if c["callsign"] == "" { seen.insert("no callsign".into()); }
            }
            if all["nets"]["iff"]["connected"] == false { seen.insert("no link".into()); }
        }
        for case in ["shard \"same\"", "shard \"different\"", "near true", "near false", "near null", "distance", "status null", "status \"on foot\"", "status \"EVA\"", "status \"landed\"", "status \"flying\"", "status \"quantum travel\"", "status \"downed\"", "status \"dead\"",
            "/condition/alert \"incoming missile\"", "/condition/alert \"incoming fire\"", "/condition/alert \"taking damage\"", "/condition/role \"gunner\"", "lost true", "lost false",
            "friend true", "friend false", "group true", "group false", "on all nets", "eta", "no callsign", "no link"] {
            assert!(seen.contains(case), "{case} is missing in {seen:?}");
        }
        assert!(ids.len() >= 4, "coming back is a new id");
    }

    #[test]
    fn as_many_as_wanted_and_as_much_as_wanted() {
        let start = Instant::now();
        for (friends, squad, strangers) in [(0, 0, 0), (4, 0, 0), (0, 3, 0), (0, 0, 9), (3, 5, 2), (30, 30, 30)] {
            for variety in [Variety::Calm, Variety::Mixed, Variety::Battle] {
                let board = World::default();
                board.demo(Some(Cast { friends, squad, strangers, variety }), start);
                let (mut statuses, mut names) = (BTreeSet::new(), BTreeSet::new());
                for t in 0..100 {
                    let all = board.contacts_json(start + Duration::from_secs(t));
                    let contacts = all["contacts"].as_array().unwrap();
                    let count = |is: &dyn Fn(&Value) -> bool| contacts.iter().filter(|c| is(c)).count() as u8;
                    assert_eq!(count(&|c| c["friend"] == true), friends, "{variety:?}");
                    let others = count(&|c| c["group"] == true && c["friend"] == false);
                    assert!(others <= squad && others + 4 >= squad && (variety != Variety::Calm || others == squad), "{others} of {squad}");
                    assert_eq!(count(&|c| c["group"] == false && c["friend"] == false), strangers);
                    let ids: BTreeSet<_> = contacts.iter().map(|c| c["id"].as_str().unwrap()).collect();
                    assert_eq!(ids.len(), contacts.len());
                    statuses.extend(contacts.iter().filter_map(|c| c["status"].as_str().map(str::to_string)));
                    names.extend(contacts.iter().filter_map(|c| c["callsign"].as_str().map(str::to_string)));
                    if variety == Variety::Calm { assert!(contacts.iter().all(|c| c["lost"] == false && c.pointer("/condition/alert").is_none_or(Value::is_null))) }
                }
                let split = board.contacts_json(start);
                assert_eq!(split["me"]["squad"].is_null(), squad < WING);
                assert_eq!(split["contacts"].as_array().unwrap().iter().filter_map(|c| c["squad"].as_str()).collect::<BTreeSet<_>>().len(), if squad < WING { 0 } else { 3 });
                if squad == 30 {
                    assert_eq!(statuses.contains("downed"), variety != Variety::Calm);
                    assert!(names.iter().all(|name| name.is_empty() || name.starts_with("Demo ")));
                }
            }
        }
        // More than fit are not there.
        let board = World::default();
        board.demo(Some(Cast { friends: 255, squad: 255, strangers: 255, variety: Variety::Calm }), start);
        assert_eq!(board.contacts_json(start)["contacts"].as_array().unwrap().len(), 90);
    }

    #[test]
    fn the_demo_never_touches_what_is_real() {
        let real = Board::default();
        let board = World::of(real.clone(), "x");
        board.demo(Some(Cast::default()), Instant::now());
        assert!(real.snapshot()["contacts"].as_array().unwrap().is_empty() && real.vouch(&[0; 32], &[0; 32]).is_none() && board.has_demo());
        board.demo(None, Instant::now());
        let all = board.contacts_json(Instant::now());
        assert!(all["demo"] == false && all["contacts"].as_array().unwrap().is_empty() && all["me"].is_null());
    }
}

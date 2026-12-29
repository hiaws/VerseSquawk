//! Made-up players for the API on this computer, so that somebody who writes an overlay can try it
//! without a squad, a server or the game. Together they show every case that a program has to handle.
//! Nothing is sent or received. What they do depends only on the time since the demo began.
use crate::api::{lock, Board, Group, Seat};
use crate::codes::Key;
use crate::model::{Alert, Beacon, Condition, Craft, Mode, Net, Role, Status, System};
use crate::roster::{Member, Roster};
use std::time::{Duration, Instant};

pub struct Demo {
    pub board: Board,
    seats: [Seat; 3],
    began: Instant,
}

/// The temporary id of somebody on a net. A new life is a new id, as after joining again.
fn id(net: Net, who: u8, life: u64) -> Key {
    let mut id = [0xd0 + who; 32];
    (id[0], id[31]) = (net as u8, life as u8);
    id
}

/// Falls from `from` to `to` while `t` goes from `start` to `end`, and stays there. Also rises.
fn slide(t: u64, start: u64, end: u64, from: i64, to: i64) -> u8 {
    let done = t.clamp(start, end) - start;
    (from + (to - from) * done as i64 / (end - start) as i64).clamp(0, 100) as u8
}

fn somebody(name: &str, ship: Option<&str>, place: Option<&str>, status: Status, condition: Condition) -> Beacon {
    Beacon { callsign: format!("Demo {name}"), handle: None, ship: ship.map(Into::into), place: place.map(Into::into), status: Some(status), condition: Some(condition) }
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
    somebody(name, Some("Drake Cutlass Black"), Some("Stanton > Crusader > Yela"), Status::Flying, Condition { hp: Some(if t < 60 { slide(t, 50, 60, 100, 71) } else { slide(t, 60, 88, 71, 100) }), role: Some(role), alert, craft: Some(craft) })
}

/// Walks, floats, goes down, is dead, and starts again.
fn walker(t: u64) -> Beacon {
    let t = t % 120;
    let (status, hp) = match t { 0..=39 => (Status::OnFoot, 100), 40..=69 => (Status::Eva, 100), 70..=84 => (Status::OnFoot, slide(t, 70, 84, 100, 8)), 85..=99 => (Status::Downed, 5), 100..=109 => (Status::Dead, 0), _ => (Status::OnFoot, 100) };
    let alert = (70..85).contains(&t).then_some(Alert::Damage);
    somebody("Comet", None, Some("Pyro > Ruin Station"), status, Condition { hp: Some(hp), alert, ..Condition::default() })
}

/// Flies, jumps with a destination and a countdown, and lands.
fn traveller(t: u64) -> Beacon {
    let t = t % 120;
    let (from, to) = ("Stanton > microTech > New Babbage", "Stanton > Hurston > Everus Harbor");
    let (status, place) = match t { 0..=19 => (Status::Flying, from), 20..=89 => (Status::Quantum, "Stanton"), _ => (Status::Landed, to) };
    let mut craft = craft(100, &[100, 100], Mode::Nav);
    craft.quantum = Some(slide(t, 20, 89, 90, 40));
    if status == Status::Quantum { (craft.destination, craft.eta_s) = (Some("Everus Harbor".into()), Some((90 - t as u32).div_ceil(10) * 10)) }
    somebody("Granite", Some("MISC Freelancer"), Some(place), status, Condition { hp: Some(100), role: Some(Role::Pilot), craft: Some(craft), ..Condition::default() })
}

impl Demo {
    pub fn new(now: Instant) -> Demo {
        let board = Board::default();
        let seats = Net::ALL.map(|net| board.seat(Group { net, roster: Roster::default(), me: None, server: "https://demo.invalid".into(), connected: true, silent: 0, away: 0 }));
        let demo = Demo { board, seats, began: now };
        demo.play(now);
        demo
    }

    /// Puts everybody where they are at this moment.
    pub fn play(&self, now: Instant) {
        let t = now.saturating_duration_since(self.began).as_secs();
        for seat in &self.seats {
            let mut group = lock(&seat.group);
            let net = group.net;
            let landed = |name: &str, ship: &str, place: &str| somebody(name, Some(ship), Some(place), Status::Landed, Condition { hp: Some(100), role: Some(Role::Pilot), craft: Some(craft(100, &[100, 100], Mode::Scm)), ..Condition::default() });
            let known = |beacon: Beacon, handle: &str| Beacon { handle: Some(handle.into()), ..beacon };
            let only = |name: &str, place: Option<&str>| Beacon { callsign: name.into(), place: place.map(Into::into), ..Beacon::default() };
            // Number, life, what they say, the friend's name, and since when nothing was heard if they are lost.
            let mut people: Vec<(u8, u64, Beacon, Option<&str>, Option<u64>)> = Vec::new();
            let nomad = || known(landed("Nomad", "RSI Zeus Mk II ES", "Pyro > Bloom > Orbituary"), "Demo_Nomad");
            match net {
                Net::Tacnet => {
                    people.push((1, 0, fighter(t, "Falcon", Role::Pilot), Some("Demo friend Falcon"), None));
                    people.push((2, 0, fighter(t, "Raven", Role::Gunner), None, None));
                    people.push((3, 0, walker(t), None, None));
                    people.push((4, 0, traveller(t), None, None));
                    people.push((5, 0, nomad(), Some("Demo friend Nomad"), None));
                    people.push((6, 0, only("Demo Ember", None), None, None)); // shares only the callsign
                    // Loses the connection, is gone, and comes back with another id.
                    let (life, at) = (t / 150, t % 150);
                    if at < 120 { people.push((7, life, landed("Harbor", "Argo RAFT", "Stanton > ArcCorp > Area18"), None, at.checked_sub(60))) }
                }
                Net::Iff => {
                    people.push((5, 0, nomad(), Some("Demo friend Nomad"), None));
                    people.push((8, 0, known(landed("Lantern", "Origin 300i", "Stanton > Hurston > Lorville"), "Demo_Lantern"), Some("Demo friend Lantern"), None));
                }
                Net::Stations => {
                    people.push((5, 0, only("Demo Nomad", None), None, None));
                    people.push((9, 0, only("Demo Onyx", Some("Stanton > Crusader > Seraphim Station")), None, None));
                    people.push((10, 0, Beacon::default(), None, None)); // somebody is there, and that is all
                }
            }
            group.roster.members = people.into_iter().map(|(who, life, beacon, friend, lost)| {
                // A sign of life comes every 15 seconds, and at once if something changes.
                let age = lost.unwrap_or(if matches!(who, 1..=4) { t % 2 } else { (t + u64::from(who) * 4) % 15 });
                let also = (net == Net::Tacnet && who == 5).then(|| id(Net::Stations, 5, 0));
                (id(net, who, life), Member { beacon, friend: friend.map(Into::into), heard: now.checked_sub(Duration::from_secs(age)).unwrap_or(now), away: lost.is_some(), also })
            }).collect();
            let me = if net == Net::Stations { only("Demo Me", None) } else { landed("Me", "Drake Cutlass Black", "Stanton > Hurston > Lorville") };
            group.me = Some((id(net, 0, 0), me));
            (group.silent, group.away) = if net == Net::Tacnet { (2, usize::from(t % 150 >= 60 && t % 150 < 120)) } else { (0, 0) };
            group.connected = net != Net::Iff || t % 200 < 185; // for a moment this one has no link
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::BTreeSet;

    #[test]
    fn the_demo_shows_every_case_and_marks_everybody() {
        let start = Instant::now();
        let board = Board::default();
        board.demo(true, start);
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
                for key in ["status", "/condition/alert", "lost", "friend", "group", "/condition/role"] {
                    seen.insert(format!("{key} {}", if key.starts_with('/') { c.pointer(key).unwrap_or(&Value::Null) } else { &c[key] }));
                }
                if c["nets"].as_array().unwrap().len() == 3 && c != &all["me"] { seen.insert("on all nets".into()); }
                if c.pointer("/condition/craft/eta_s").is_some() { seen.insert("eta".into()); }
                if c["callsign"] == "" { seen.insert("no callsign".into()); }
            }
            if all["nets"]["iff"]["connected"] == false { seen.insert("no link".into()); }
        }
        for case in ["status null", "status \"on foot\"", "status \"EVA\"", "status \"landed\"", "status \"flying\"", "status \"quantum travel\"", "status \"downed\"", "status \"dead\"",
            "/condition/alert \"incoming missile\"", "/condition/alert \"incoming fire\"", "/condition/alert \"taking damage\"", "/condition/role \"gunner\"", "lost true", "lost false",
            "friend true", "friend false", "group true", "group false", "on all nets", "eta", "no callsign", "no link"] {
            assert!(seen.contains(case), "{case} is missing in {seen:?}");
        }
        assert!(ids.len() >= 4, "coming back is a new id");
    }

    #[test]
    fn the_demo_never_touches_what_is_real() {
        let board = Board::default();
        board.demo(true, Instant::now());
        assert!(board.snapshot()["contacts"].as_array().unwrap().is_empty() && board.on_stations().is_none() && board.has_demo());
        board.demo(false, Instant::now());
        let all = board.contacts_json(Instant::now());
        assert!(all["demo"] == false && all["contacts"].as_array().unwrap().is_empty() && all["me"].is_null());
    }
}

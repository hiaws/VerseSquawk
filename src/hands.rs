//! Friends at the player's controls. CIG's terms say that the player controls each action, so this is not
//! there until the player has put a file with a sentence of their own into the program's folder and has
//! taken the risk in the window as well. Then they decide for each friend and each action.
//!
//! Whether something is pressed is decided here, on the computer of the player whose game it is. The
//! server and the friend who presses are not asked. One press per request, never a hold, and nothing
//! that comes from the telemetry, from the APIs or from the mirror leads here.
use crate::crypto::DRAWER;
use crate::codes::Key;
use crate::drawers;
use crate::http2::Status;
use crate::sighting::{fields, Source, Value};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

/// The player writes this file. The program never does.
pub const FILE: &str = "dev.conf";
pub const SENTENCE: &str = "I consent to the risk and allow remote control of my game";

/// Whether the file is there and says exactly that. The end of the line and the mark that some editors put
/// at the start do not count.
pub fn is_allowed(home: &Path) -> bool {
    let mut text = String::new();
    let read = std::fs::File::open(home.join(FILE)).and_then(|file| file.take(1024).read_to_string(&mut text));
    read.is_ok() && text.trim_start_matches('\u{feff}').trim_end() == SENTENCE
}

// ---- what a friend may do

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Right {
    #[default]
    Off,
    /// The friend asks, and the player presses.
    Ask,
    /// The friend presses, and it happens.
    Yes,
}

/// Each has one right. The place in the list is what goes over the net and what the profile remembers.
pub const ACTIONS: [&str; 7] = ["Lights", "Landing gear", "Flight mode", "Quantum drive", "Power", "Doors, locks", "Self-destruct"];
const BOOM: usize = 6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rights(pub [Right; ACTIONS.len()]);

impl Rights {
    pub fn any(&self) -> bool {
        self.0.iter().any(|right| *right != Right::Off)
    }

    pub fn of(&self, press: Press) -> Right {
        self.0[press.action()]
    }

    /// Whether there is more in it than in `before`. That needs the player's hold.
    pub fn adds(&self, before: &Rights) -> bool {
        self.0.iter().zip(before.0).any(|(now, before)| *now > before)
    }

    /// What is in both.
    pub fn less(&self, other: &Rights) -> Rights {
        Rights(std::array::from_fn(|at| self.0[at].min(other.0[at])))
    }

    pub fn names(&self, right: Right) -> Vec<&'static str> {
        ACTIONS.iter().zip(self.0).filter(|(_, of)| *of == right).map(|(name, _)| *name).collect()
    }

    fn write(&self) -> [u8; 2] {
        self.0.iter().enumerate().fold(0u16, |bits, (at, right)| bits | (*right as u16) << (at * 2)).to_be_bytes()
    }

    fn read(bytes: [u8; 2]) -> Rights {
        let bits = u16::from_be_bytes(bytes);
        Rights(std::array::from_fn(|at| match bits >> (at * 2) & 3 { 1 => Right::Ask, 2 => Right::Yes, _ => Right::Off }))
    }
}

/// What can be pressed. Doors and locks are two, with one right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Press { Lights, Gear, Mode, Quantum, Power, Doors, Locks, Destruct }

impl Press {
    pub const ALL: [Press; 8] = [Press::Lights, Press::Gear, Press::Mode, Press::Quantum, Press::Power, Press::Doors, Press::Locks, Press::Destruct];

    pub fn action(self) -> usize {
        match self { Press::Lights => 0, Press::Gear => 1, Press::Mode => 2, Press::Quantum => 3, Press::Power => 4, Press::Doors | Press::Locks => 5, Press::Destruct => BOOM }
    }

    pub fn name(self) -> &'static str {
        match self { Press::Doors => "Doors", Press::Locks => "Door locks", other => ACTIONS[other.action()] }
    }

    /// Which key of the game that is now. If the game says how things are, it is the one for the other way,
    /// so that the player reads what will happen, and it still is that when they press a little later.
    pub fn deed(self, values: &[Option<String>]) -> Deed {
        let now = |path: &str| drawers::item(path).and_then(|at| values.get(at)?.as_deref()).unwrap_or_default();
        let deed = |action, words| Deed { action, words };
        match self {
            Press::Lights => match now("vehicle.state.lights_enabled") {
                "yes" => deed("v_lights_off", "Lights off"),
                "no" => deed("v_lights_on", "Lights on"),
                _ => deed("v_lights", "Lights"),
            },
            Press::Gear => match now("vehicle.state.flight.state.gear") {
                "deployed" | "deploying" => deed("v_retract_landing_system", "Landing gear up"),
                "retracted" | "retracting" => deed("v_deploy_landing_system", "Landing gear down"),
                _ => deed("v_toggle_landing_system", "Landing gear"),
            },
            Press::Mode => match now("vehicle.state.master_mode.mode") {
                "navigation" => deed("v_master_mode_set_scm", "Flight mode to SCM"),
                "scm" => deed("v_master_mode_set_nav", "Flight mode to NAV"),
                _ => deed("v_master_mode_cycle", "Flight mode"),
            },
            Press::Quantum => deed("v_toggle_qdrive_engagement", if now("vehicle.state.quantum_travel.state") == "traveling" { "Quantum travel: stop" } else { "Quantum drive" }),
            Press::Power => match now("vehicle.state.power.powerplants") {
                "yes" => deed("v_power_set_off", "Power off"),
                "no" => deed("v_power_set_on", "Power on"),
                _ => deed("v_power_toggle", "Power"),
            },
            Press::Doors => match now("vehicle.state.doors.open_state") {
                "opened" => deed("v_close_all_doors", "Close the doors"),
                "closed" => deed("v_open_all_doors", "Open the doors"),
                _ => deed("v_toggle_all_doors", "Doors"),
            },
            Press::Locks => match now("vehicle.state.doors.lock_state") {
                "locked" => deed("v_unlock_all_doors", "Unlock the doors"),
                "unlocked" => deed("v_lock_all_doors", "Lock the doors"),
                _ => deed("v_toggle_all_doorlocks", "Door locks"),
            },
            Press::Destruct => deed("v_self_destruct", "Self-destruct"),
        }
    }
}

/// One key of the game, and what it does in the player's words. Only `Press::deed` makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deed {
    action: &'static str,
    pub words: &'static str,
}

/// What became of a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Outcome { Done = 1, Asked, No, Late, Refused, TooMany, NotNow, SwitchedOff, Unknown, NoPass }

impl Outcome {
    const ALL: [Outcome; 10] = [Outcome::Done, Outcome::Asked, Outcome::No, Outcome::Late, Outcome::Refused, Outcome::TooMany, Outcome::NotNow, Outcome::SwitchedOff, Outcome::Unknown, Outcome::NoPass];

    pub fn text(self) -> &'static str {
        match self {
            Outcome::Done => "The game took it.",
            Outcome::Asked => "They are asked now.",
            Outcome::No => "They did not do it.",
            Outcome::Late => "It came too late, so nothing was pressed.",
            Outcome::Refused => "Not allowed any more.",
            Outcome::TooMany => "Too many presses. Wait a moment.",
            Outcome::NotNow => "The game does not do that now.",
            Outcome::SwitchedOff => "The game does not take actions: \"Game Telemetry Actions\" is off there.",
            Outcome::Unknown => "The game did not answer, so nobody knows whether it happened.",
            Outcome::NoPass => "The game did not accept the telemetry passphrase.",
        }
    }
}

// ---- how it looks inside its seal

/// What stands before the values in a drawer: what the friend may do, and what became of their last press,
/// by the number of its message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lets {
    pub rights: Rights,
    pub answer: Option<(u64, Outcome)>,
}

/// Both are as long as each other, and begin with what they are.
const VALUES: u8 = 0;
const A_PRESS: u8 = 1;
pub const HEAD: usize = 1 + 2 + 8 + 1;

impl Lets {
    pub(crate) fn write(&self) -> [u8; HEAD] {
        let (number, outcome) = self.answer.map_or((0, 0), |(number, outcome)| (number, outcome as u8));
        let mut all = [VALUES; HEAD];
        all[1..3].copy_from_slice(&self.rights.write());
        all[3..11].copy_from_slice(&number.to_be_bytes());
        all[11] = outcome;
        all
    }

    pub(crate) fn read(bytes: &[u8; HEAD]) -> Option<Lets> {
        let [VALUES, a, b, number @ .., outcome] = bytes else { return None };
        let number = u64::from_be_bytes(*number);
        Some(Lets { rights: Rights::read([*a, *b]), answer: Outcome::ALL.into_iter().find(|known| *known as u8 == *outcome).map(|outcome| (number, outcome)) })
    }
}

/// A friend presses. It is good only for the transmission of the player that it names, and only for a moment:
/// it says from which drawer the friend knows that they may, and how long ago that came. So it needs no
/// clocks that agree, and nobody on the way can keep it for later.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slip {
    pub to: Key,
    pub drawer: u64,
    pub held: Duration,
    pub press: Press,
}

impl Slip {
    pub(crate) fn write(&self) -> Vec<u8> {
        let held = u32::try_from(self.held.as_millis()).unwrap_or(u32::MAX);
        let mut all = [&[A_PRESS][..], &self.to, &self.drawer.to_be_bytes(), &held.to_be_bytes(), &[self.press as u8]].concat();
        all.resize(DRAWER, 0);
        all
    }

    pub(crate) fn read(bytes: &[u8]) -> Option<Slip> {
        let (kind, rest) = bytes.split_first()?;
        let (to, rest) = rest.split_first_chunk::<32>()?;
        let (drawer, rest) = rest.split_first_chunk::<8>()?;
        let (held, rest) = rest.split_first_chunk::<4>()?;
        let press = *Press::ALL.get(*rest.first()? as usize)?;
        (*kind == A_PRESS).then(|| Slip { to: *to, drawer: u64::from_be_bytes(*drawer), held: Duration::from_millis(u32::from_be_bytes(*held).into()), press })
    }
}

/// How long the drawer and the press may have been on the way together.
const TRAVEL: Duration = Duration::from_secs(5);
/// Two clocks do not run at the same speed, but almost.
const DRIFT: Duration = Duration::from_millis(500);
const KEPT: Duration = Duration::from_secs(600);

/// When which drawer went to whom, in one transmission of the player.
#[derive(Default)]
pub struct Sent(HashMap<Key, VecDeque<(u64, Instant)>>);

impl Sent {
    pub(crate) fn add(&mut self, friend: Key, number: u64, now: Instant) {
        let all = self.0.entry(friend).or_default();
        all.push_back((number, now));
        while all.front().is_some_and(|(_, at)| now.saturating_duration_since(*at) > KEPT) { all.pop_front(); }
    }

    /// Whether this friend has just pressed, and it is about this transmission.
    pub(crate) fn is_new(&self, friend: &Key, slip: &Slip, now: Instant) -> bool {
        let Some((_, at)) = self.0.get(friend).and_then(|all| all.iter().find(|(number, _)| *number == slip.drawer)) else { return false };
        let since = now.saturating_duration_since(*at);
        since <= KEPT && slip.held <= since + DRIFT && since.saturating_sub(slip.held) <= TRAVEL
    }
}

// ---- the limits

const PAUSE: Duration = Duration::from_secs(1);
const WINDOW: Duration = Duration::from_secs(60);
const MOST: usize = 10;

/// What each friend has pressed in the last minute.
#[derive(Default)]
pub struct Gate(HashMap<Key, VecDeque<(Instant, Press)>>);

impl Gate {
    /// Counts the press, if it is not one too many. Self-destruct works once a minute.
    pub fn pass(&mut self, friend: &Key, press: Press, now: Instant) -> bool {
        let all = self.0.entry(*friend).or_default();
        all.retain(|(at, _)| now.saturating_duration_since(*at) < WINDOW);
        let good = all.len() < MOST && all.back().is_none_or(|(at, _)| now.saturating_duration_since(*at) >= PAUSE) && !(press == Press::Destruct && all.iter().any(|(_, before)| *before == press));
        if good { all.push_back((now, press)) }
        good
    }
}

// ---- the game

const PATIENCE: Duration = Duration::from_secs(3);

/// Presses once in the player's own game, and never again, whatever the game says.
pub fn trigger(source: &Source, deed: &Deed) -> Outcome {
    let asked = [&[0x0a, deed.action.len() as u8], deed.action.as_bytes()].concat();
    let Ok(mut stream) = source.call("TriggerGameAction", &asked) else { return Outcome::NotNow };
    match stream.next(PATIENCE) {
        Ok(Some(said)) => {
            let mut status = 0;
            let read = fields(&said, |n, value| { if let (1, Value::Number(value)) = (n, value) { status = value } Some(()) });
            match status { _ if read.is_none() => Outcome::Unknown, 0 => Outcome::Unknown, 1 => Outcome::Done, 4 => Outcome::TooMany, _ => Outcome::NotNow }
        }
        Err(Status::PERMISSION_DENIED | Status::UNIMPLEMENTED) => Outcome::SwitchedOff,
        Err(Status::UNAUTHENTICATED) => Outcome::NoPass,
        Err(Status::RESOURCE_EXHAUSTED) => Outcome::TooMany,
        _ => Outcome::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Rights = Rights([Right::Yes; 7]);

    #[test]
    fn only_the_exact_sentence_opens_it() {
        let folder = std::env::temp_dir().join(format!("versesquawk-hands-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!is_allowed(&folder), "there is no file");
        let says = |text: &[u8]| { std::fs::write(folder.join(FILE), text).unwrap(); is_allowed(&folder) };
        assert!(says(SENTENCE.as_bytes()) && says(format!("\u{feff}{SENTENCE}\r\n").as_bytes()));
        for other in ["", "yes", &SENTENCE.to_lowercase(), &format!("# {SENTENCE}"), &format!("{SENTENCE}."), &format!("{SENTENCE}\nnot"), &SENTENCE[1..]] { assert!(!says(other.as_bytes()), "{other}") }
        assert!(!says(&[0xff, 0xfe, 0x49]));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn rights_come_back_and_know_what_is_more() {
        let mut some = Rights::default();
        (some.0[1], some.0[6]) = (Right::Yes, Right::Ask);
        assert_eq!((Rights::read(some.write()), Rights::read([255, 255]), Rights::read(ALL.write())), (some, Rights::default(), ALL));
        assert!(some.adds(&Rights::default()) && ALL.adds(&some) && !some.adds(&ALL) && !some.adds(&some));
        assert_eq!((ALL.less(&some), some.less(&ALL), some.names(Right::Yes), Rights::default().any()), (some, some, vec!["Landing gear"], false));
        let kept = serde_json::to_string(&some).unwrap();
        assert_eq!(serde_json::from_str::<Rights>(&kept).unwrap(), some);
        for answer in Outcome::ALL { let lets = Lets { rights: some, answer: Some((70_000, answer)) }; assert_eq!(Lets::read(&lets.write()), Some(lets)) }
        // This is the format.
        assert_eq!(Press::ALL.map(|press| (press as usize, press.action())), [(0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 5), (7, 6)]);
    }

    #[test]
    fn a_press_is_good_for_a_moment_and_for_one_friend() {
        let (start, bob, eve) = (Instant::now(), [1; 32], [2; 32]);
        let at = |ms: u64| start + Duration::from_millis(ms);
        let slip = |drawer, held: u64| Slip { to: [9; 32], drawer, held: Duration::from_millis(held), press: Press::Gear };
        assert_eq!(Slip::read(&slip(5, 1234).write()), Some(slip(5, 1234)));
        assert!(Slip::read(&Lets::default().write()).is_none() && Lets::read(slip(5, 1).write().first_chunk().unwrap()).is_none());
        let mut sent = Sent::default();
        sent.add(bob, 5, start);
        assert!(sent.is_new(&bob, &slip(5, 60_000), at(60_200)) && sent.is_new(&bob, &slip(5, 0), at(4_900)));
        assert!(!sent.is_new(&bob, &slip(5, 60_000), at(65_100)), "somebody has kept it");
        assert!(!sent.is_new(&bob, &slip(5, 90_000), at(60_000)), "that cannot be true");
        assert!(!sent.is_new(&eve, &slip(5, 0), at(100)) && !sent.is_new(&bob, &slip(6, 0), at(100)));
        sent.add(bob, 6, at(700_000));
        assert!(!sent.is_new(&bob, &slip(5, 700_000), at(700_000)));
    }

    #[test]
    fn nobody_presses_all_the_time() {
        let (mut gate, start, bob, eve) = (Gate::default(), Instant::now(), [1; 32], [2; 32]);
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        assert!(gate.pass(&bob, Press::Lights, start) && !gate.pass(&bob, Press::Gear, at(0)) && gate.pass(&eve, Press::Gear, start));
        assert!(gate.pass(&bob, Press::Destruct, at(2)) && !gate.pass(&bob, Press::Destruct, at(50)) && gate.pass(&bob, Press::Destruct, at(63)));
        assert_eq!((100..120).filter(|second| gate.pass(&bob, Press::Lights, at(*second))).count(), 9);
        assert!(gate.pass(&bob, Press::Lights, at(200)));
    }

    #[test]
    fn it_says_what_will_happen() {
        let mut values = vec![None; drawers::ITEMS.len()];
        let mut now = |path: &str, value: &str, press: Press| { values[drawers::item(path).unwrap()] = Some(value.to_string()); let deed = press.deed(&values); (deed.action, deed.words) };
        assert_eq!(now("vehicle.state.flight.state.gear", "retracted", Press::Gear), ("v_deploy_landing_system", "Landing gear down"));
        assert_eq!(now("vehicle.state.flight.state.gear", "deployed", Press::Gear), ("v_retract_landing_system", "Landing gear up"));
        assert_eq!(now("vehicle.state.lights_enabled", "yes", Press::Lights), ("v_lights_off", "Lights off"));
        assert_eq!(now("vehicle.state.doors.lock_state", "locked", Press::Locks), ("v_unlock_all_doors", "Unlock the doors"));
        assert_eq!(now("vehicle.state.power.powerplants", "no", Press::Power), ("v_power_set_on", "Power on"));
        assert_eq!(now("vehicle.state.master_mode.mode", "navigation", Press::Mode), ("v_master_mode_set_scm", "Flight mode to SCM"));
        // Without the game's word it is the key that switches, and never one of those that are not on the list.
        let keys: Vec<&str> = Press::ALL.iter().map(|press| press.deed(&[]).action).collect();
        assert_eq!(keys, ["v_lights", "v_toggle_landing_system", "v_master_mode_cycle", "v_toggle_qdrive_engagement", "v_power_toggle", "v_toggle_all_doors", "v_toggle_all_doorlocks", "v_self_destruct"]);
    }
}

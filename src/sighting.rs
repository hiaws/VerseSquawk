//! What the transponder reads from the game's telemetry to send it. Nothing else is decoded here: not the
//! player's money, crimes, contracts, hunger, thirst or heart rate. The list in the player's own window
//! shows those too, see `readout`.
//!
//! The field numbers are those of TelemetryStreamResponse in the Star Citizen SDK 5.0.4. A game
//! patch can change them.
use crate::alias::Own;
use crate::gamelog::GameLog;
use crate::{http2, port, share};
use crate::model::{Alert, Beacon, Choice, Condition, Craft, Intent, Mode, Net, Role, Status, System, Words, MAX_ETA};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use zeroize::Zeroizing;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sighting {
    in_game: bool,
    ship: String,
    class: String,
    place: String,
    vehicle: bool,
    spaceship: bool,
    landed: bool,
    quantum: bool,
    locomotion: u64,
    handle: String,
    role: u64,
    /// Now and at most.
    health: Option<(f32, f32)>,
    hull: Option<f32>,
    shields: Vec<f32>,
    hydrogen: Option<f32>,
    quantum_fuel: Option<f32>,
    mode: u64,
    /// The warning lights, by their field number.
    lights: [u64; 11],
    decoys: Option<u64>,
    noise: Option<u64>,
    destination: String,
    eta: Option<f32>,
    events: Vec<u64>,
    /// Which shard of the game it is. The game says it only with "Game Telemetry Debug Info" on.
    shard: String,
    /// The same from the game's log, which says it always. See `gamelog`.
    pub(crate) logged: Option<String>,
    /// The log says that the player is on none.
    pub(crate) left: bool,
    /// Whether the player's helmet is on, as the log said it last. None if nobody gets to know, see `gamelog`.
    helmet: Option<&'static str>,
    /// All that the game said, for `readout`.
    pub(crate) frame: Arc<[u8]>,
    // What follows from the frames before, see `Tracker`.
    downed: bool,
    alert: Option<Alert>,
}

const HIT: usize = 9;
const MISSILE: usize = 10;
const SYSTEMS: [System; 7] = [System::Power, System::Weapons, System::Thrusters, System::Shields, System::Cooling, System::Quantum, System::Radar];

impl Sighting {
    /// None if it is not a telemetry frame.
    pub fn from_frame(data: &[u8]) -> Option<Sighting> {
        let mut s = Sighting { frame: data.into(), ..Sighting::default() };
        fields(data, |n, v| match n {
            3 => {
                s.vehicle = true;
                child(v, |n, v| if n == 2 { child(v, |n, v| s.vehicle_field(n, v)) } else { Some(()) })
            }
            4 => child(v, |n, v| if n == 5 { s.countermeasure(v) } else { Some(()) }),
            5 => child(v, |n, v| if n == 1 { child(v, |n, v| { if n == 1 { s.events.push(v.number()?) } Some(()) }) } else { Some(()) }),
            6 => child(v, |n, v| match n {
                1 => child(v, |n, v| if n == 1 { s.health = Some(gauge(v)?); Some(()) } else { Some(()) }),
                2 => child(v, |n, v| s.actor_field(n, v)),
                _ => Some(()),
            }),
            9 => child(v, |n, v| match n {
                1 => { s.in_game = v.number()? == 3; Some(()) }
                5 => child(v, |n, v| if n == 10 { text(v, &mut s.shard) } else { Some(()) }),
                _ => Some(()),
            }),
            _ => Some(()),
        })?;
        Some(s)
    }

    fn vehicle_field(&mut self, n: u64, v: Value) -> Option<()> {
        match n {
            1 => text(v, &mut self.ship)?,
            2 => text(v, &mut self.class)?, // only colours the window, see share::own_vehicle
            4 => self.spaceship = v.number()? == 1,
            7 => child(v, |n, v| {
                if let Some(light) = self.lights.get_mut(n as usize) { *light = v.number()? }
                Some(())
            })?,
            8 => child(v, |n, v| match n {
                1 => child(v, |n, v| { if n == 1 { self.landed = v.number()? != 0 } Some(()) }),
                3 => {
                    self.hydrogen = Some(0.0); // the format leaves out a zero
                    child(v, |n, v| {
                        match n {
                            2 => self.hydrogen = Some(v.float()?),
                            3 => self.quantum_fuel = Some(v.float()?),
                            _ => {}
                        }
                        Some(())
                    })
                }
                _ => Some(()),
            })?,
            10 => {
                let mut level = 0.0;
                child(v, |n, v| {
                    match (n, v) {
                        (1, v) => level = v.float()?,
                        (2, Value::Bytes(packed)) => self.shields = packed.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
                        (2, v) => self.shields.push(v.float()?),
                        _ => {}
                    }
                    Some(())
                })?;
                if self.shields.is_empty() { self.shields.push(level) }
            }
            11 => self.hull = Some(v.float()?),
            12 => child(v, |n, v| { if n == 1 { self.mode = v.number()? } Some(()) })?,
            13 => child(v, |n, v| {
                match n {
                    1 => self.quantum = v.number()? == 4,
                    4 => child(v, |n, v| if n == 2 { text(v, &mut self.destination) } else { Some(()) })?,
                    5 => self.eta = Some(v.float()?),
                    _ => {}
                }
                Some(())
            })?,
            _ => {}
        }
        Some(())
    }

    fn actor_field(&mut self, n: u64, v: Value) -> Option<()> {
        match n {
            1 => self.locomotion = v.number()?,
            2 => self.role = v.number()?,
            // The names from the star map, outermost first: Stanton > Hurston > Lorville.
            6 => child(v, |n, v| if n == 1 { child(v, |n, v| if n == 2 {
                let mut name = String::new();
                text(v, &mut name)?;
                if !self.place.is_empty() { self.place.push_str(" > ") }
                self.place.push_str(&name);
                Some(())
            } else { Some(()) }) } else { Some(()) })?,
            9 => text(v, &mut self.handle)?,
            _ => {}
        }
        Some(())
    }

    fn countermeasure(&mut self, v: Value) -> Option<()> {
        let (mut kind, mut amount) = (0, 0);
        child(v, |n, v| {
            match n {
                1 => kind = v.number()?,
                2 => amount = v.number()?,
                _ => {}
            }
            Some(())
        })?;
        let sum = match kind {
            1 => &mut self.decoys,
            2 => &mut self.noise,
            _ => return Some(()),
        };
        *sum = Some(sum.unwrap_or(0).saturating_add(amount));
        Some(())
    }

    /// The class and the name of the vehicle that the player controls. The class stays on this computer.
    pub fn own_vehicle(&self) -> Option<(&str, &str)> {
        (self.in_game && self.vehicle).then_some((self.class.as_str(), self.ship.as_str()))
    }

    /// All that the game said, for `readout::rows`.
    pub fn frame(&self) -> Arc<[u8]> {
        self.frame.clone()
    }

    /// Not sent as it is, see `shard`. The log comes first, so that everybody gets it from the
    /// same place.
    pub fn shard(&self) -> Option<&str> {
        if self.logged.is_some() { return self.logged.as_deref() }
        Some(self.shard.trim()).filter(|shard| self.in_game && !shard.is_empty() && shard.len() <= 200)
    }

    /// Sure to be on no shard. Otherwise a missing one may come back with the next frame.
    pub fn has_left_shard(&self) -> bool {
        self.left && self.shard().is_none()
    }

    /// "on", "off" or "unknown". It is not in the telemetry.
    pub fn helmet(&self) -> Option<&'static str> {
        self.helmet.filter(|_| self.in_game)
    }

    /// Where the player is, for distances to the others. Not during a quantum jump: the place is then the last one.
    pub fn place(&self) -> Option<&str> {
        Some(self.place.as_str()).filter(|place| self.in_game && !place.is_empty() && self.about() != Status::Quantum)
    }

    fn hp(&self) -> Option<f32> {
        self.health.filter(|(_, most)| *most > 0.0).map(|(now, most)| now / most)
    }

    fn lit(&self, light: usize) -> bool {
        self.lights[light] >= 3 // 1 is normal, 2 is off, and the rest are warnings
    }

    pub fn status(&self) -> Status {
        match () {
            _ if self.in_game && self.hp() == Some(0.0) => Status::Dead,
            _ if self.in_game && self.downed => Status::Downed,
            _ => self.about(),
        }
    }

    /// The same without the player's health.
    fn about(&self) -> Status {
        match (self.in_game, self.vehicle, self.locomotion) {
            (false, ..) => Status::NotInGame,
            (_, true, _) if self.quantum => Status::Quantum,
            (_, true, _) if self.landed => Status::Landed,
            (_, true, _) if self.spaceship => Status::Flying,
            (_, true, _) => Status::Driving,
            (.., 1) => Status::OnFoot,
            (.., 2) => Status::Eva,
            (.., 3) => Status::Seated,
            _ => Status::Unknown,
        }
    }

    fn condition(&self) -> Condition {
        let count = |c: Option<u64>| c.map(|c| c.min(u16::MAX.into()) as u16);
        Condition {
            hp: self.hp().and_then(percent),
            role: match self.role { 1 => Some(Role::Pilot), 2 => Some(Role::Gunner), 3 => Some(Role::Crew), _ => None },
            alert: self.alert,
            craft: self.vehicle.then(|| Craft {
                hull: self.hull.and_then(percent),
                shields: self.shields.iter().filter_map(|s| percent(*s)).collect(),
                hydrogen: self.hydrogen.and_then(percent),
                quantum: self.quantum_fuel.and_then(percent),
                mode: match self.mode { 1 => Some(Mode::Nav), 2 => Some(Mode::Scm), 3 => Some(Mode::Stealth), _ => None },
                decoys: count(self.decoys),
                noise: count(self.noise),
                warnings: SYSTEMS.iter().enumerate().filter(|(at, _)| self.lit(at + 1)).map(|(_, system)| *system).collect(),
                destination: Some(self.destination.clone()),
                eta_s: self.eta.filter(|eta| eta.is_finite() && *eta > 0.0).map(|eta| eta.ceil().min(MAX_ETA as f32) as u32),
            }),
        }
    }
}

/// Something above nothing never shows as nothing.
fn percent(part: f32) -> Option<u8> {
    let percent = (part.clamp(0.0, 1.0) * 100.0).round() as u8;
    part.is_finite().then_some(if part > 0.0 { percent.max(1) } else { percent })
}

/// The only way from a frame to something that is sent. Outside the game, and while the game is
/// silent, the ship, the place and the condition are left out.
pub fn words(seen: Option<&Sighting>, net: Net, callsign: &str, choice: Choice, intent: Option<Intent>) -> Words {
    let choice = choice.on(net);
    let playing = seen.filter(|s| s.in_game);
    let handle = seen.map(|s| s.handle.clone()).filter(|handle| !handle.is_empty());
    let whole = Beacon {
        callsign: callsign.into(),
        handle: handle.clone(),
        ship: playing.map(|s| s.ship.clone()),
        place: playing.map(|s| s.place.clone()),
        status: Some(seen.map_or(Status::NoSignal, Sighting::status)),
        condition: playing.map(Sighting::condition),
        intent: intent.filter(|_| playing.is_some() || !net.needs_game()),
        shard: None, // depends on who says it, see `shard`
        squad: None, // the module adds it for the wing
    };
    let beacon = whole.only(choice, Some(seen.map_or(Status::NoSignal, Sighting::about)));
    match net {
        // The ship's name was always there. Whether they fly it goes only with the condition.
        Net::Iff => Words { friends: Some(Beacon { status: beacon.status.filter(|_| choice.condition), ..beacon }.tidied()), ..Words::default() },
        Net::Stations => Words { all: beacon.tidied(), ..Words::default() },
        Net::Tacnet => Words {
            friends: handle.filter(|_| choice.friends).map(|handle| Beacon { handle: Some(handle), ..Beacon::default() }.tidied()),
            all: beacon.tidied(),
            also: None,
        },
    }
}

/// What friends get while the game does not run: who the player is, the status that they have set, and that they
/// are not there. Also if they get no condition otherwise, or they would look for the player in vain.
pub fn away(callsign: &str, choice: Choice, intent: Option<Intent>, status: Status) -> Words {
    let friends = Beacon { callsign: callsign.into(), status: Some(status), intent: intent.filter(|_| choice.intent), ..Beacon::default() };
    Words { friends: Some(friends.tidied()), ..Words::default() }
}

/// How long an alert stays after what caused it.
const ALERT: Duration = Duration::from_secs(10);
/// A smaller loss is no hit: shields and engines move a little by themselves.
const LOSS: f32 = 0.02;

/// Remembers what a single frame does not say: whether the player is down, and whether they are
/// being hit. The game has no value for "in combat", so nothing here claims that.
#[derive(Default)]
struct Tracker {
    downed: Option<f32>, // the health at that moment
    alert: Option<(Alert, Instant)>,
    class: String,
    hp: Option<f32>,
    hull: Option<f32>,
    shields: Vec<f32>,
}

impl Tracker {
    fn add_to(&mut self, s: &mut Sighting, now: Instant) {
        let hp = s.hp();
        for event in &s.events {
            match event {
                6 => self.downed = Some(hp.unwrap_or(0.0)),
                1..=5 => self.downed = None, // spawned, died, sat down, stood up
                _ => {}
            }
        }
        // The game does not say when somebody is up again. Then their health has gone up.
        if self.downed.is_some_and(|then| hp.is_some_and(|hp| hp > then + LOSS)) {
            self.downed = None;
        }
        if self.class != s.class || !s.in_game { // other values belong to another vehicle
            self.class.clone_from(&s.class);
            (self.hull, self.shields) = (None, Vec::new());
        }
        let mut hurt = fell(&mut self.hp, hp);
        hurt |= fell(&mut self.hull, s.hull);
        // Shields that are switched off or lose a side fall as well. Only running ones count.
        if self.shields.len() == s.shields.len() && s.lights[4] != 2 {
            for (before, after) in self.shields.iter_mut().zip(&s.shields) {
                let mut known = Some(*before);
                hurt |= fell(&mut known, Some(*after));
                *before = known.unwrap_or(*after);
            }
        } else {
            self.shields.clone_from(&s.shields);
        }
        let seen = if s.lit(MISSILE) { Some(Alert::Missile) } else if s.lit(HIT) { Some(Alert::Fire) } else { hurt.then_some(Alert::Damage) };
        self.alert = self.alert.filter(|(_, at)| s.in_game && now.saturating_duration_since(*at) < ALERT);
        if let Some(new) = seen {
            // Damage does not hide what is known to cause it.
            let kept = self.alert.map(|(old, _)| old).filter(|old| new == Alert::Damage && *old != Alert::Damage);
            self.alert = Some((kept.unwrap_or(new), now));
        }
        s.downed = self.downed.is_some();
        s.alert = self.alert.map(|(alert, _)| alert).filter(|_| hp != Some(0.0));
    }
}

/// Whether a value lost enough since its last peak or hit.
fn fell(before: &mut Option<f32>, after: Option<f32>) -> bool {
    let lost = matches!((*before, after), (Some(before), Some(after)) if before - after >= LOSS);
    if lost || after.is_none() || *before < after {
        *before = after;
    }
    lost
}

pub(crate) enum Value<'a> {
    Number(u64),
    Float(f32),
    Double(f64),
    Bytes(&'a [u8]),
}

impl Value<'_> {
    fn number(&self) -> Option<u64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    fn float(&self) -> Option<f32> {
        match self {
            Value::Float(f) => Some(*f),
            _ => None,
        }
    }
}

/// A value and its maximum.
fn gauge(value: Value) -> Option<(f32, f32)> {
    let mut gauge = (0.0, 0.0);
    child(value, |n, v| {
        match n {
            1 => gauge.0 = v.float()?,
            2 => gauge.1 = v.float()?,
            _ => {}
        }
        Some(())
    })?;
    Some(gauge)
}

fn child(value: Value, each: impl FnMut(u64, Value) -> Option<()>) -> Option<()> {
    match value {
        Value::Bytes(data) => fields(data, each),
        _ => None,
    }
}

fn text(value: Value, into: &mut String) -> Option<()> {
    let Value::Bytes(data) = value else { return None };
    *into = std::str::from_utf8(data).ok()?.to_string();
    Some(())
}

/// Goes through the fields of a protobuf message.
pub(crate) fn fields<'a>(mut data: &'a [u8], mut each: impl FnMut(u64, Value<'a>) -> Option<()>) -> Option<()> {
    while !data.is_empty() {
        let key = varint(&mut data)?;
        let mut take = |count: usize| {
            let (part, rest) = data.split_at_checked(count)?;
            data = rest;
            Some(part)
        };
        let value = match key & 7 {
            0 => Value::Number(varint(&mut data)?),
            1 => Value::Double(f64::from_le_bytes(*take(8)?.first_chunk()?)),
            5 => Value::Float(f32::from_le_bytes(*take(4)?.first_chunk()?)),
            2 => {
                let length = varint(&mut data)?.try_into().ok()?;
                let (part, rest) = data.split_at_checked(length)?;
                data = rest;
                Value::Bytes(part)
            }
            _ => return None,
        };
        each(key >> 3, value)?;
    }
    Some(())
}

fn varint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (byte, rest) = data.split_first()?;
        *data = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// What the game says at the moment.
#[derive(Clone)]
pub enum Game {
    Starting,
    Playing(Sighting, Instant),
    /// There is no telemetry now, and why. `attend` goes on trying.
    Ended(Ending),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    WrongPassphrase,
    NotRunning,
    Closed,
    Unreadable,
    NotTheGame,
    /// In the game's settings.
    SwitchedOff,
    /// The settings do not have it, or cannot be read. The player can type it.
    NoPassphrase,
}

impl Ending {
    pub fn text(self) -> &'static str {
        match self {
            Ending::WrongPassphrase => "The game refused the telemetry passphrase.",
            Ending::NotRunning => "No answer from the game. Is it running with Game Telemetry set to Yes in Options > Comms, FOIP, VR & Head Tracking?",
            Ending::Closed => "The game ended the telemetry.",
            Ending::SwitchedOff => "Game Telemetry is off. Set it to Yes in Options > Comms, FOIP, VR & Head Tracking.",
            Ending::NoPassphrase => "The telemetry passphrase cannot be read from the game's settings.",
            Ending::NotTheGame => "Another app is using the game's telemetry port. It did not get your passphrase.",
            Ending::Unreadable => "This version cannot read the game's data.",
        }
    }
}

impl Ending {
    /// The same in a few words.
    pub fn brief(self) -> &'static str {
        match self {
            Ending::NotRunning | Ending::Closed => "Waiting for the game",
            Ending::WrongPassphrase => "The game has another passphrase",
            Ending::NoPassphrase => "The game's passphrase is not known",
            Ending::SwitchedOff => "Telemetry is off in the game's options",
            Ending::NotTheGame => "Another app uses the game's port",
            Ending::Unreadable => "This version cannot read the game",
        }
    }
}

/// Who has to listen on the port before it gets the passphrase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Guard {
    /// The game from this folder, where the passphrase was read.
    Folder(PathBuf),
    /// Any StarCitizen.exe: the player typed the passphrase, and we do not know the folder.
    Name,
    /// Anybody. The player named the port.
    None,
}

/// Where the game's telemetry is, and the way in.
#[derive(Clone, PartialEq, Eq)]
pub struct Source {
    pub port: u16,
    pub passphrase: Zeroizing<String>,
    pub guard: Guard,
    /// The folder with the game's log, if we know it.
    pub log: Option<PathBuf>,
}

impl Source {
    pub(crate) fn call(&self, method: &str, asked: &[u8]) -> Result<http2::Stream, Ending> {
        let safe = match &self.guard { Guard::Folder(folder) => port::is_the_games(self.port, Some(folder)), Guard::Name => port::is_the_games(self.port, None), Guard::None => true };
        if !safe {
            return Err(Ending::NotTheGame);
        }
        http2::Stream::call(self.port, Some(&self.passphrase), method, asked).map_err(|_| Ending::NotRunning)
    }
}

/// A passphrase that the player typed, with its port. It is only kept in memory.
pub type Typed = Arc<Mutex<Option<Source>>>;

/// Between two tries to reach the game.
const AGAIN: Duration = Duration::from_secs(2);

/// Listens to the game in a thread of its own, as long as somebody wants to know. If the game does not run
/// or ends, it waits for it: the settings are read again each time, so nobody has to start anything anew.
/// `port` and `folder` are what the player named at the start. `helmet` says whether a friend gets that. Under another
/// name in the game, `own` holds everything back, as if there was no game.
pub fn attend(port: Option<u16>, folder: Option<PathBuf>, typed: Typed, helmet: Arc<AtomicBool>, own: Own) -> watch::Receiver<Game> {
    let (tell, hear) = watch::channel(Game::Starting);
    std::thread::spawn(move || {
        let mut refused: Option<Source> = None;
        while !tell.is_closed() {
            let by_hand = typed.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let ending = match by_hand.map_or_else(|| share::source(port, folder.as_deref()), Ok) {
                // It stays wrong until there is another one.
                Ok(source) if refused.as_ref() == Some(&source) => Ending::WrongPassphrase,
                Ok(source) => {
                    let ending = follow(&source, &tell, &helmet, &own);
                    refused = Some(source).filter(|_| ending == Ending::WrongPassphrase);
                    ending
                }
                Err(ending) => ending,
            };
            tell.send_if_modified(|game| { let new = !matches!(game, Game::Ended(before) if *before == ending); *game = Game::Ended(ending); new });
            let until = Instant::now() + AGAIN;
            while Instant::now() < until && !tell.is_closed() { std::thread::sleep(Duration::from_millis(100)) }
        }
    });
    hear
}

fn follow(source: &Source, tell: &watch::Sender<Game>, helmet: &AtomicBool, own: &Own) -> Ending {
    let mut heard = false;
    let mut tracker = Tracker::default();
    let mut log = source.log.as_deref().map(GameLog::new);
    let ending = |status: http2::Status, heard: bool| match status {
        http2::Status::UNAUTHENTICATED => Ending::WrongPassphrase,
        http2::Status::INTERNAL => Ending::Unreadable,
        _ if heard => Ending::Closed,
        _ => Ending::NotRunning,
    };
    let mut stream = match source.call(http2::STREAM, &[]) {
        Ok(stream) => stream,
        Err(ending) => return ending,
    };
    while !tell.is_closed() {
        match stream.next(Duration::from_millis(500)) {
            Ok(None) => {}
            Ok(Some(frame)) => {
                heard = true;
                let Some(mut sighting) = Sighting::from_frame(&frame) else { return Ending::Unreadable };
                if !own.passes(&sighting.handle, Instant::now()) {
                    tell.send_if_modified(|game| !matches!(std::mem::replace(game, Game::Ended(Ending::Closed)), Game::Ended(Ending::Closed)));
                    continue;
                }
                tracker.add_to(&mut sighting, Instant::now());
                if let Some(log) = &mut log { log.watch(helmet.load(Ordering::Relaxed), &sighting.handle) }
                sighting.logged = log.as_mut().and_then(GameLog::shard).map(str::to_string);
                sighting.left = log.as_ref().is_some_and(GameLog::has_left);
                sighting.helmet = if helmet.load(Ordering::Relaxed) { Some(log.as_ref().and_then(GameLog::helmet).unwrap_or("unknown")) } else { None };
                tell.send_replace(Game::Playing(sighting, Instant::now()));
            }
            Err(status) => return ending(status, heard),
        }
    }
    Ending::Closed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Activity, Call};

    fn part(n: u8, body: &[u8]) -> Vec<u8> {
        [&[n << 3 | 2, body.len() as u8], body].concat()
    }

    fn float(n: u8, value: f32) -> Vec<u8> {
        [&[n << 3 | 5], &value.to_le_bytes()[..]].concat()
    }

    fn frame() -> Vec<u8> {
        let faces: Vec<u8> = [1.0f32, 0.5].iter().flat_map(|f| f.to_le_bytes()).collect();
        let flight = part(8, &[part(1, &[1 << 3, 0]), part(3, &[float(2, 0.4), float(3, 1.0)].concat())].concat());
        let quantum = part(13, &[vec![1 << 3, 4], part(4, &part(2, b"Crusader")), float(5, 41.0)].concat());
        let vehicle = [part(1, b"Cutlass"), part(2, b"DRAK_Cutlass_Black"), vec![4 << 3, 1], part(7, &[1 << 3, 5, 4 << 3, 1]), flight,
            part(10, &[float(1, 0.7), part(2, &faces)].concat()), float(11, 0.9), part(12, &[1 << 3, 1]), quantum].concat();
        let place = |name: &[u8]| part(1, &part(2, name));
        let actor = [vec![1 << 3, 3, 2 << 3, 1, 4 << 3, 99], part(6, &[place(b"Stanton"), place(b"Hurston")].concat()), vec![8 << 3, 5], part(9, b"Ada_L")].concat();
        let vitals = part(1, &[float(1, 82.0), float(2, 100.0)].concat());
        let pods = [part(5, &[1 << 3, 1, 2 << 3, 25]), part(5, &[1 << 3, 1, 2 << 3, 25]), part(5, &[1 << 3, 2, 2 << 3, 10])].concat();
        [part(1, b"\x0a\x04Name"), part(3, &part(2, &vehicle)), part(4, &pods), part(6, &[part(1, &vitals), part(2, &actor)].concat()), part(9, &[vec![1 << 3, 3], part(5, &[1 << 3, 1])].concat())].concat()
    }

    fn json(words: &Words) -> (String, Option<String>) {
        let json = |b: &Beacon| serde_json::to_string(b).unwrap();
        (json(&words.all), words.friends.as_ref().map(json))
    }

    const NOTHING: Choice = Choice { callsign: false, handle: false, ship: false, condition: false, place: false, flight: false, money: false, intent: false, friends: false };
    const ALL: Choice = Choice { callsign: true, handle: true, ship: true, condition: true, place: true, flight: true, money: true, intent: true, friends: true };

    #[test]
    fn the_tacnet_gets_what_belongs_to_it_and_what_was_chosen() {
        let s = Sighting::from_frame(&frame()).unwrap();
        let craft = r#"{"hull":90,"shields":[100,50],"hydrogen":40,"quantum":100,"mode":"NAV","decoys":50,"noise":10,"warnings":["power"]"#;
        // The handle always goes along.
        assert_eq!(json(&words(Some(&s), Net::Tacnet, "Ada", NOTHING, None)), (r#"{"callsign":"Ada","handle":"Ada_L"}"#.into(), Some(r#"{"handle":"Ada_L"}"#.into())));
        let get = |s: &Sighting, choice| json(&words(Some(s), Net::Tacnet, "Ada", choice, None)).0.replace(r#""handle":"Ada_L","#, "").replace(r#","handle":"Ada_L""#, "");
        assert_eq!(get(&s, Choice { ship: true, condition: true, ..NOTHING }), format!(r#"{{"callsign":"Ada","ship":"Cutlass","status":"quantum travel","condition":{{"hp":82,"role":"pilot","craft":{craft}}}}}}}"#));
        // The one does not give away the other.
        let (ship, condition) = (Choice { ship: true, ..NOTHING }, Choice { condition: true, ..NOTHING });
        let hit = Sighting { downed: true, alert: Some(Alert::Fire), ..s.clone() };
        assert_eq!((get(&s, ship), get(&hit, ship)), (r#"{"callsign":"Ada","ship":"Cutlass","status":"quantum travel"}"#.into(), r#"{"callsign":"Ada","ship":"Cutlass","status":"quantum travel"}"#.into()));
        assert_eq!(get(&s, condition), r#"{"callsign":"Ada","condition":{"hp":82}}"#);
        assert_eq!(get(&hit, condition), r#"{"callsign":"Ada","status":"downed","condition":{"hp":82,"alert":"incoming fire"}}"#);
        let most = format!(r#"{{"callsign":"Ada","handle":"Ada_L","ship":"Cutlass","place":"Stanton > Hurston","status":"quantum travel","condition":{{"hp":82,"role":"pilot","craft":{craft},"destination":"Crusader","eta_s":41}}}}}}"#);
        assert_eq!(json(&words(Some(&s), Net::Tacnet, "Ada", ALL, None)).0, most);
        assert!(!most.contains("DRAK"), "the class name is never sent");
        assert_eq!(s.own_vehicle(), Some(("DRAK_Cutlass_Black", "Cutlass")));
    }

    #[test]
    fn all_stations_get_the_callsign_and_the_place_and_nothing_else() {
        let s = Sighting::from_frame(&frame()).unwrap();
        assert_eq!(json(&words(Some(&s), Net::Stations, "Ada", NOTHING, None)), (r#"{"callsign":"Ada"}"#.into(), None));
        assert_eq!(json(&words(Some(&s), Net::Stations, "Ada", ALL, None)), (r#"{"callsign":"Ada","place":"Stanton > Hurston"}"#.into(), None));
    }

    #[test]
    fn a_status_goes_only_where_it_is_given() {
        let s = Sighting::from_frame(&frame()).unwrap();
        let intent = Some(Intent { call: Some(Call::Lfg), activity: Some(Activity::Mining) });
        let away = Sighting { in_game: false, ..Sighting::from_frame(&frame()).unwrap() };
        let only = Choice { intent: true, ..NOTHING };
        for net in [Net::Iff, Net::Tacnet, Net::Stations] {
            let has = |seen, choice, intent| { let (all, friends) = json(&words(seen, net, "Ada", choice, intent)); format!("{all}{friends:?}").contains("mining") };
            assert!(has(Some(&s), only, intent), "{net:?}");
            assert!(!has(Some(&s), Choice { intent: false, ..ALL }, intent) && !has(Some(&s), only, None), "{net:?}");
            // Friends get it without the game, too.
            assert_eq!((has(Some(&away), only, intent), has(None, only, intent)), (net == Net::Iff, net == Net::Iff), "{net:?}");
        }
    }

    #[test]
    fn the_shard_is_only_known_if_the_game_says_it() {
        assert_eq!(Sighting::from_frame(&frame()).unwrap().shard(), None);
        let debug = |shard: &[u8], state| [frame(), part(9, &[vec![1 << 3, state], part(5, &[part(10, shard), part(11, b"Name")].concat())].concat())].concat();
        assert_eq!(Sighting::from_frame(&debug(b"pub_1", 3)).unwrap().shard(), Some("pub_1"));
        assert_eq!(Sighting::from_frame(&debug(b" ", 3)).unwrap().shard(), None);
        assert_eq!(Sighting::from_frame(&debug(b"pub_1", 1)).unwrap().shard(), None, "not in the game");
        let logged = Sighting { logged: Some("pub_2".into()), ..Sighting::from_frame(&debug(b"pub_1", 3)).unwrap() };
        assert_eq!(logged.shard(), Some("pub_2"), "the log comes first");
    }

    #[test]
    fn iff_says_nothing_to_strangers() {
        let s = Sighting::from_frame(&frame()).unwrap();
        let get = |choice| { let (all, friends) = json(&words(Some(&s), Net::Iff, "Ada", choice, None)); assert_eq!(all, "{}"); friends.unwrap() };
        assert_eq!(get(NOTHING), r#"{"callsign":"Ada","handle":"Ada_L"}"#);
        assert_eq!(get(Choice { ship: true, place: true, ..NOTHING }), r#"{"callsign":"Ada","handle":"Ada_L","ship":"Cutlass","place":"Stanton > Hurston"}"#);
        assert!(get(ALL).contains(r#""status":"quantum travel","condition":{"hp":82,"role":"pilot","craft":{"hull":90"#));
    }

    #[test]
    fn outside_the_game_only_the_status_is_left() {
        let away = Sighting { in_game: false, handle: String::new(), ..Sighting::from_frame(&frame()).unwrap() };
        assert_eq!(json(&words(Some(&away), Net::Tacnet, "Ada", ALL, None)), (r#"{"callsign":"Ada","status":"not in game"}"#.into(), None));
        assert_eq!(json(&words(None, Net::Tacnet, "Ada", ALL, None)), (r#"{"callsign":"Ada","status":"no signal"}"#.into(), None));
        assert_eq!(json(&words(None, Net::Iff, "Ada", ALL, None)), ("{}".into(), Some(r#"{"callsign":"Ada","status":"no signal"}"#.into())));
        // Friends get the status that the player has set at all times, and learn that they are not there, whatever they get else.
        let lfg = Some(Intent { call: Some(Call::Lfg), activity: None });
        let gone = |choice, intent| json(&super::away("Ada", choice, intent, Status::NotInGame)).1.unwrap();
        assert_eq!(gone(ALL, lfg), r#"{"callsign":"Ada","status":"not in game","intent":{"call":"lfg","activity":null}}"#);
        assert_eq!(gone(Choice { intent: false, ..Choice::default() }, lfg), r#"{"callsign":"Ada","status":"not in game"}"#);
        assert!(words(None, Net::Iff, "Ada", ALL, lfg).friends.unwrap().intent.is_some());
        assert!([Net::Tacnet, Net::Stations].into_iter().all(|net| words(None, net, "Ada", ALL, lfg).all.intent.is_none()));
    }

    #[test]
    fn hits_are_noticed_and_other_changes_are_not() {
        let (mut tracker, start) = (Tracker::default(), Instant::now());
        let whole = Sighting { health: Some((100.0, 100.0)), hull: Some(1.0), shields: vec![1.0, 1.0], lights: [1; 11], ..Sighting::from_frame(&frame()).unwrap() };
        let mut see = |s: Sighting, seconds: u64| { let mut s = s; tracker.add_to(&mut s, start + Duration::from_secs(seconds)); (s.alert, s.status()) };
        let flying = Status::Quantum;
        assert_eq!(see(whole.clone(), 0), (None, flying));
        assert_eq!(see(Sighting { shields: vec![0.99, 1.0], ..whole.clone() }, 1), (None, flying));
        assert_eq!(see(Sighting { shields: vec![0.9, 1.0], ..whole.clone() }, 2), (Some(Alert::Damage), flying));
        assert_eq!(see(whole.clone(), 11), (Some(Alert::Damage), flying));
        assert_eq!(see(whole.clone(), 12), (None, flying));
        let lit = |light: usize| { let mut s = whole.clone(); s.lights[light] = 5; s };
        assert_eq!(see(lit(MISSILE), 13).0, Some(Alert::Missile));
        assert_eq!(see(Sighting { hull: Some(0.5), ..whole.clone() }, 14).0, Some(Alert::Missile));
        assert_eq!(see(Sighting { class: "OTHER".into(), hull: Some(0.1), shields: vec![0.0], ..whole.clone() }, 40), (None, flying));
        let mut off = whole.clone();
        (off.lights[4], off.shields) = (2, vec![0.0, 0.0]);
        see(whole.clone(), 41);
        assert_eq!(see(off, 42).0, None, "switched off");
        // Down, helped up, down again, dead, and back.
        let hurt = |hp, events: &[u64]| Sighting { health: Some((hp, 100.0)), events: events.to_vec(), ..whole.clone() };
        assert_eq!(see(hurt(10.0, &[6]), 60).1, Status::Downed);
        assert_eq!(see(hurt(9.0, &[]), 61).1, Status::Downed);
        assert_eq!(see(hurt(30.0, &[]), 62).1, flying);
        assert_eq!(see(hurt(5.0, &[6]), 63).1, Status::Downed);
        assert_eq!(see(hurt(0.0, &[2]), 64), (None, Status::Dead));
        assert_eq!(see(hurt(100.0, &[5]), 90), (None, flying));
    }

    #[test]
    fn a_cut_frame_does_no_harm() {
        let whole = frame();
        for end in 0..whole.len() {
            let _ = Sighting::from_frame(&whole[..end]);
        }
        assert!(Sighting::from_frame(b"\xff\xff\xff").is_none());
    }
}

//! What the player gives each friend, value by value. Who has nothing of their own chosen for them gets
//! the standard, which is what the IFF net sends to all friends. The others get a message of their own on
//! that net, see docs/MESSAGES.md, and nothing of the standard one. If the standard has more than fits into
//! the state, that is in a message like theirs, sealed for all friends who get the standard.
//!
//! The texts are those of `readout`. A friend's program sees them as what somebody else wrote.
use crate::crypto::DRAWER;
use crate::hands::{Lets, HEAD, MORE};
use crate::model::{Access, Alert, Beacon, Choice, Condition, Craft, Intent, Net, Status, System, cut, tidy};
use crate::readout::{self, WORDS};
use crate::shard::Mark;
use crate::wire::{self, Also, ALSO, FULL, PLAIN};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;

/// One message goes out this often to one friend, if any friend has a choice of their own. It is the same
/// whether somebody is there and whether something is new, so that the server learns nothing from it.
pub const EVERY: Duration = Duration::from_secs(2);

/// One of the values that can be given.
pub struct Item {
    pub group: &'static str,
    pub label: &'static str,
    /// Its name in the telemetry, or the file that it comes from. What comes several times there, such as the guns, is one value.
    pub path: &'static str,
    /// The most bytes of its text. The 16 are for what is a word, see `WORDS`: those need only one byte.
    max: usize,
}

const fn v(group: &'static str, label: &'static str, path: &'static str, max: usize) -> Item {
    Item { group, label, path, max }
}

pub const GROUPS: [(&str, &str); 8] = [("who", "Who and where"), ("ship", "Ship condition"), ("guns", "Weapons"), ("flight", "Flight"), ("body", "Body and suit"), ("job", "Contract"), ("pc", "PC and game"), ("private", "Money, CrimeStat")];

/// These three are in the beacon, as on the other nets.
pub const HANDLE: usize = 0;
pub const PLACE: usize = 1;
pub const SHIP: usize = 2;
/// Not in the telemetry, but from the game's log, see `gamelog`. It is read only while a friend gets it.
pub const HELMET: usize = 158;

/// The place in this list is what goes over the net and what the profile remembers. So a new value
/// only ever comes at the end, and none is taken out.
pub const ITEMS: [Item; 159] = [
    // Who and where
    v("who", "In-game handle", "actor.state.player_name", 33),
    v("who", "Location", "actor.state.location.hierarchy", 24),
    v("who", "Ship", "vehicle.state.name", 24),
    v("who", "On foot or seated", "actor.state.locomotion", 16),
    v("who", "Crew role", "actor.state.crew_role", 16),
    v("who", "Ship class", "vehicle.state.class_name", 48),
    v("who", "Manufacturer", "vehicle.state.manufacturer", 32),
    v("who", "Type", "vehicle.state.type", 16),
    v("who", "Seat name", "actor.state.seat_name", 32),
    v("who", "Operator mode", "actor.state.operator_mode", 16),
    v("who", "Jurisdiction", "actor.state.location.jurisdiction", 48),
    v("who", "Armistice zone", "actor.state.location.armistice_zone", 16),
    // Ship condition
    v("ship", "Hull", "vehicle.state.health", 24),
    v("ship", "Shields", "vehicle.state.shields.level", 24),
    v("ship", "Shield faces", "vehicle.state.shields.faces", 48),
    v("ship", "Hydrogen fuel", "vehicle.state.flight.instruments.hydrogen_fuel", 24),
    v("ship", "Quantum fuel", "vehicle.state.flight.instruments.quantum_fuel", 24),
    v("ship", "Flight mode", "vehicle.state.master_mode.mode", 16),
    v("ship", "Quantum travel", "vehicle.state.quantum_travel.state", 16),
    v("ship", "Destination", "vehicle.state.quantum_travel.destination", 64),
    v("ship", "Arrival", "vehicle.state.quantum_travel.eta_seconds", 24),
    v("ship", "Lights", "vehicle.state.lights_enabled", 16),
    v("ship", "Doors", "vehicle.state.doors.open_state", 16),
    v("ship", "Door locks", "vehicle.state.doors.lock_state", 16),
    v("ship", "Light: power", "vehicle.state.annunciators.pwr", 16),
    v("ship", "Light: weapons", "vehicle.state.annunciators.wpn", 16),
    v("ship", "Light: thrusters", "vehicle.state.annunciators.thr", 16),
    v("ship", "Light: shields", "vehicle.state.annunciators.shld", 16),
    v("ship", "Light: coolers", "vehicle.state.annunciators.cool", 16),
    v("ship", "Light: quantum", "vehicle.state.annunciators.qdrv", 16),
    v("ship", "Light: radar", "vehicle.state.annunciators.radr", 16),
    v("ship", "Light: proximity", "vehicle.state.annunciators.prox", 16),
    v("ship", "Light: hit", "vehicle.state.annunciators.hit", 16),
    v("ship", "Light: missile", "vehicle.state.annunciators.misl", 16),
    v("ship", "Power: powerplants", "vehicle.state.power.powerplants", 16),
    v("ship", "Power: engines", "vehicle.state.power.engines", 16),
    v("ship", "Power: weapons", "vehicle.state.power.weapons", 16),
    v("ship", "Power: coolers", "vehicle.state.power.coolers", 16),
    v("ship", "Power: life support", "vehicle.state.power.life_support", 16),
    v("ship", "Power: gravity", "vehicle.state.power.gravity_generators", 16),
    v("ship", "Power: sensors", "vehicle.state.power.sensors", 16),
    v("ship", "Power: shields", "vehicle.state.power.shield_generators", 16),
    v("ship", "Power: emitters", "vehicle.state.power.shield_emitters", 16),
    v("ship", "Mode spooled", "vehicle.state.master_mode.spooled", 16),
    v("ship", "Spool ratio", "vehicle.state.quantum_travel.spool_ratio", 24),
    v("ship", "Calibration ratio", "vehicle.state.quantum_travel.calibration_ratio", 24),
    v("ship", "Distance left", "vehicle.state.quantum_travel.remaining_distance_m", 24),
    // Weapons
    v("guns", "Decoys left", "weapons.countermeasures.amount", 32),
    v("guns", "Decoys or noise", "weapons.countermeasures.type", 32),
    v("guns", "Preset name", "weapons.preset_name", 32),
    v("guns", "Fallback convergence", "weapons.settings.fallback_convergence_distance", 16),
    v("guns", "Magnified sights", "weapons.settings.magnified_ui", 16),
    v("guns", "Precision lines", "weapons.settings.precision_lines", 16),
    v("guns", "Staggered fire", "weapons.settings.staggered_fire", 16),
    v("guns", "Lag pips", "weapons.settings.use_lag_pips", 16),
    v("guns", "Single pips", "weapons.settings.use_single_pips", 16),
    v("guns", "Fading pips", "weapons.settings.use_fading_pips", 16),
    v("guns", "Gimbals locked", "weapons.settings.gimbals_locked", 16),
    v("guns", "Preset number", "weapons.preset_index", 24),
    v("guns", "Gun name", "weapons.weapons.name", 160),
    v("guns", "Gun powered", "weapons.weapons.is_powered", 48),
    v("guns", "Gun ready", "weapons.weapons.ready_to_fire", 48),
    v("guns", "Gun in preset", "weapons.weapons.contained_in_preset", 48),
    v("guns", "Turret night vision", "turret.light_amplification", 16),
    // Flight
    v("flight", "Speed", "vehicle.state.flight.instruments.speed", 24),
    v("flight", "Heading", "vehicle.state.flight.instruments.heading", 24),
    v("flight", "Altitude", "vehicle.state.flight.instruments.altitude", 24),
    v("flight", "Landed", "vehicle.state.flight.state.is_landed", 16),
    v("flight", "Gear", "vehicle.state.flight.state.gear", 16),
    v("flight", "VTOL", "vehicle.state.flight.state.vtol", 16),
    v("flight", "Transformation", "vehicle.state.flight.state.transformation", 16),
    v("flight", "Coupled", "vehicle.state.flight.settings.ifcs_coupled", 16),
    v("flight", "ESP", "vehicle.state.flight.settings.ifcs_esp", 16),
    v("flight", "Gravity assist", "vehicle.state.flight.settings.ifcs_gravity_compensation", 16),
    v("flight", "G safe", "vehicle.state.flight.settings.ifcs_g_safe", 16),
    v("flight", "Cruise mode", "vehicle.state.flight.settings.ifcs_cruise_mode", 16),
    v("flight", "Brake with boost", "vehicle.state.flight.settings.ifcs_spacebreak_enables_boost", 16),
    v("flight", "Speed limiter", "vehicle.state.flight.settings.ifcs_speed_limiter", 16),
    v("flight", "Proximity assist", "vehicle.state.flight.settings.ifcs_proximity_assist", 16),
    v("flight", "Landing assist", "vehicle.state.flight.settings.ifcs_proximity_assist_landing", 16),
    v("flight", "Stability", "vehicle.state.flight.settings.ifcs_stability", 16),
    v("flight", "Flight computer", "vehicle.state.flight.settings.ifcs_core", 16),
    v("flight", "HUD in SCM", "vehicle.state.flight.settings.advanced_hud_enabled_scm", 16),
    v("flight", "HUD in NAV", "vehicle.state.flight.settings.advanced_hud_enabled_nav", 16),
    v("flight", "HUD labels", "vehicle.state.flight.settings.advanced_hud_labels", 16),
    v("flight", "Course prediction", "vehicle.state.flight.settings.course_prediction", 16),
    v("flight", "Wind compensation", "vehicle.state.flight.settings.ifcs_wind_compensation", 16),
    v("flight", "G-safe off in boost", "vehicle.state.flight.settings.ifcs_g_safe_disabled_by_boost", 16),
    v("flight", "Command style", "vehicle.state.flight.settings.ifcs_command_behaviour", 16),
    v("flight", "Night vision", "vehicle.state.flight.settings.flight_light_amplification", 16),
    v("flight", "G force", "vehicle.state.flight.instruments.g_meter", 24),
    v("flight", "Boost on", "vehicle.state.flight.instruments.boost.engaged", 16),
    v("flight", "Boost output", "vehicle.state.flight.instruments.boost.output", 24),
    v("flight", "Boost reserves", "vehicle.state.flight.instruments.boost.reserves", 24),
    v("flight", "Boost critical", "vehicle.state.flight.instruments.boost.critical", 16),
    v("flight", "Radar altitude", "vehicle.state.flight.instruments.radar_altitude", 24),
    v("flight", "Vertical speed", "vehicle.state.flight.instruments.vertical_speed_indicator", 24),
    v("flight", "Air density", "vehicle.state.flight.instruments.atmospheric_density", 24),
    // Body and suit
    v("body", "Health", "actor.vitals.health", 24),
    v("body", "Oxygen", "actor.vitals.oxygen", 24),
    v("body", "Hunger", "actor.vitals.hunger", 24),
    v("body", "Thirst", "actor.vitals.thirst", 24),
    v("body", "Body temperature", "actor.vitals.body_temperature", 24),
    v("body", "Heart rate", "actor.vitals.heart_rate", 24),
    v("body", "Gravity", "actor.vitals.gravity", 24),
    v("body", "Pressure", "actor.vitals.pressure", 24),
    v("body", "Drunkenness", "actor.vitals.intoxication_level", 24),
    v("body", "Air temperature", "actor.environment.external_temperature", 24),
    v("body", "Radiation", "actor.environment.ambient_radiation_rate", 24),
    v("body", "Air to breathe", "actor.environment.breathable_atmosphere", 16),
    // Contract
    v("job", "Contract revision", "actor.state.tracked_contract.revision", 24),
    v("job", "Contract id", "actor.state.tracked_contract.details.contract_id", 48),
    v("job", "Title", "actor.state.tracked_contract.details.title", 96),
    v("job", "Giver name", "actor.state.tracked_contract.details.giver_name", 48),
    v("job", "Current goal", "actor.state.tracked_contract.details.current_objective.text", 128),
    v("job", "Goals done", "actor.state.tracked_contract.details.objectives_completed", 24),
    v("job", "Goals in all", "actor.state.tracked_contract.details.objectives_total", 24),
    v("job", "Ends at", "actor.state.tracked_contract.details.ends_at_unix_ms", 24),
    // PC and game
    v("pc", "Frame number", "header.sequence", 24),
    v("pc", "Game time", "header.game_time_unix_ms", 24),
    v("pc", "Last event", "events.events", 64),
    v("pc", "Force x, turn, resistance", "force_feedback.angular.x.resistance", 24),
    v("pc", "Force x, turn, damping", "force_feedback.angular.x.damping", 24),
    v("pc", "Force y, turn, resistance", "force_feedback.angular.y.resistance", 24),
    v("pc", "Force y, turn, damping", "force_feedback.angular.y.damping", 24),
    v("pc", "Force z, turn, resistance", "force_feedback.angular.z.resistance", 24),
    v("pc", "Force z, turn, damping", "force_feedback.angular.z.damping", 24),
    v("pc", "Force x, push, resistance", "force_feedback.linear.x.resistance", 24),
    v("pc", "Force x, push, damping", "force_feedback.linear.x.damping", 24),
    v("pc", "Force y, push, resistance", "force_feedback.linear.y.resistance", 24),
    v("pc", "Force y, push, damping", "force_feedback.linear.y.damping", 24),
    v("pc", "Force z, push, resistance", "force_feedback.linear.z.resistance", 24),
    v("pc", "Force z, push, damping", "force_feedback.linear.z.damping", 24),
    v("pc", "Gunfire", "force_feedback.gunfire", 24),
    v("pc", "Stick shaker", "force_feedback.stick_shaker", 24),
    v("pc", "Game state", "game.state", 16),
    v("pc", "Menu open", "game.menu_open", 16),
    v("pc", "Game mode", "game.game_mode", 32),
    v("pc", "Frame rate", "game.debug.fps", 24),
    v("pc", "Frame time", "game.debug.frame_time_ms", 24),
    v("pc", "Main thread", "game.debug.main_thread_ms", 24),
    v("pc", "Render thread", "game.debug.render_thread_ms", 24),
    v("pc", "GPU time", "game.debug.gpu_ms", 24),
    v("pc", "Video memory used", "game.debug.vram.used_mb", 24),
    v("pc", "Video memory", "game.debug.vram.budget_mb", 24),
    v("pc", "Ping", "game.debug.network.ping_ms", 24),
    v("pc", "Packet loss", "game.debug.network.packet_loss_percent", 24),
    v("pc", "Data in", "game.debug.network.bits_per_second_in", 24),
    v("pc", "Data out", "game.debug.network.bits_per_second_out", 24),
    v("pc", "Server rate", "game.debug.server.fps", 24),
    v("pc", "Server frame, min", "game.debug.server.min_frame_time_ms", 24),
    v("pc", "Server frame, max", "game.debug.server.max_frame_time_ms", 24),
    v("pc", "Server hitches", "game.debug.server.hitch_count", 24),
    v("pc", "Universe time", "game.debug.universe_time_unix_ms", 24),
    v("pc", "Shard id", "game.debug.shard_id", 80),
    v("pc", "Shard name", "game.debug.shard_name", 32),
    // Money, CrimeStat
    v("private", "Money", "actor.state.uec_balance", 24),
    v("private", "CrimeStat", "actor.state.crime_stat", 24),
    // After 0.9.0
    v("body", "Helmet, last reported", "Game.log", 16),
];

const BYTES: usize = 32;

/// A choice of values.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "[u8; BYTES]", into = "[u8; BYTES]")]
pub struct Set([u8; BYTES]);

impl From<[u8; BYTES]> for Set {
    /// Values that this version does not know are left out.
    fn from(bits: [u8; BYTES]) -> Set {
        Set::of((0..ITEMS.len()).filter(|at| bits[at / 8] & 1 << (at % 8) != 0))
    }
}

impl From<Set> for [u8; BYTES] {
    fn from(set: Set) -> [u8; BYTES] {
        set.0
    }
}

impl std::fmt::Debug for Set {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_list().entries(self.all()).finish()
    }
}

/// What belongs to the condition in the standard. Of the ship there is more that can be given, but only to a
/// friend with a choice of their own.
const HEALTH: &str = "actor.vitals.health";
const CONDITION: [&str; 9] = [
    "vehicle.state.health", "vehicle.state.shields.level", "vehicle.state.shields.faces", "vehicle.state.flight.instruments.hydrogen_fuel", "vehicle.state.flight.instruments.quantum_fuel",
    "vehicle.state.master_mode.mode", "vehicle.state.annunciators.hit", "vehicle.state.annunciators.misl", "vehicle.state.annunciators.pwr",
];

impl Set {
    pub fn of(items: impl IntoIterator<Item = usize>) -> Set {
        let mut bits = [0; BYTES];
        for at in items.into_iter().filter(|at| *at < ITEMS.len()) { bits[at / 8] |= 1 << (at % 8) }
        Set(bits)
    }

    /// The in-game handle goes to every friend, whatever was chosen for them.
    pub fn with_handle(mut self) -> Set {
        self.0[HANDLE / 8] |= 1 << (HANDLE % 8);
        self
    }

    /// What all friends get who have no choice of their own.
    pub fn standard(choice: Choice) -> Set {
        let Choice { handle, ship, condition, place, flight, money, .. } = choice;
        Set::of(ITEMS.iter().enumerate().filter(|(at, item)| match (*at, item.group) {
            (HANDLE, _) => handle,
            (PLACE, _) => place,
            (SHIP, _) => ship,
            (_, "flight" | "guns") => flight,
            (_, "private") => money,
            _ => condition && (item.path == HEALTH || ship && CONDITION.contains(&item.path)),
        }).map(|(at, _)| at))
    }

    /// What the program makes of the values, for a friend with a choice of their own. Each part goes only with the
    /// values that it says something about.
    pub fn only(&self, beacon: Beacon) -> Beacon {
        let has = |path: &str| item(path).is_some_and(|at| self.has(at));
        let lit = |system: &System| match system {
            System::Power => has("vehicle.state.annunciators.pwr"),
            System::Weapons => has("vehicle.state.annunciators.wpn"),
            System::Thrusters => has("vehicle.state.annunciators.thr"),
            System::Shields => has("vehicle.state.annunciators.shld"),
            System::Cooling => has("vehicle.state.annunciators.cool"),
            System::Quantum => has("vehicle.state.annunciators.qdrv"),
            System::Radar => has("vehicle.state.annunciators.radr"),
            System::Unknown => false,
        };
        let decoys = has("weapons.countermeasures.amount") && has("weapons.countermeasures.type");
        let (hull, shields) = (has("vehicle.state.health"), has("vehicle.state.shields.faces"));
        let craft = |craft: Craft| Craft {
            hull: craft.hull.filter(|_| hull),
            shields: if shields { craft.shields } else { Vec::new() },
            hydrogen: craft.hydrogen.filter(|_| has("vehicle.state.flight.instruments.hydrogen_fuel")),
            quantum: craft.quantum.filter(|_| has("vehicle.state.flight.instruments.quantum_fuel")),
            mode: craft.mode.filter(|_| has("vehicle.state.master_mode.mode")),
            decoys: craft.decoys.filter(|_| decoys),
            noise: craft.noise.filter(|_| decoys),
            warnings: craft.warnings.into_iter().filter(lit).collect(),
            destination: craft.destination.filter(|_| has("vehicle.state.quantum_travel.destination")),
            eta_s: craft.eta_s.filter(|_| has("vehicle.state.quantum_travel.eta_seconds")),
        };
        Beacon {
            status: beacon.status.filter(|status| match status {
                Status::OnFoot | Status::Eva | Status::Seated | Status::Driving => has("actor.state.locomotion"),
                Status::Landed | Status::Flying => has("vehicle.state.flight.state.is_landed"),
                Status::Quantum => has("vehicle.state.quantum_travel.state"),
                Status::Downed | Status::Dead | Status::NotInGame | Status::NoSignal | Status::Unknown => has(HEALTH),
            }),
            condition: beacon.condition.map(|of| Condition {
                hp: of.hp.filter(|_| has(HEALTH)),
                role: of.role.filter(|_| has("actor.state.crew_role")),
                alert: of.alert.filter(|alert| match alert {
                    Alert::Missile => has("vehicle.state.annunciators.misl"),
                    Alert::Fire => has("vehicle.state.annunciators.hit"),
                    // It can come from any of the three, and must not say more than they do.
                    Alert::Damage | Alert::Unknown => has(HEALTH) && hull && shields,
                }),
                craft: of.craft.map(craft).filter(|craft| *craft != Craft::default()),
            }).filter(|condition| *condition != Condition::default()),
            ..beacon
        }
    }

    pub fn access(&self, at: usize) -> Access {
        Access::of(self.has(at))
    }

    pub fn has(&self, at: usize) -> bool {
        at < ITEMS.len() && self.0[at / 8] & 1 << (at % 8) != 0
    }

    pub fn all(&self) -> impl Iterator<Item = usize> + '_ {
        (0..ITEMS.len()).filter(|at| self.has(*at))
    }

    pub fn count(&self) -> usize {
        self.all().count()
    }

    /// Whether there is nothing in it that is not in `other`.
    pub fn is_within(&self, other: &Set) -> bool {
        self.all().all(|at| other.has(at))
    }
}

/// Whether a friend gets something with the new choice that they do not get now. That needs a hold, and less
/// does not. Without a net that is set up, nobody knows what the standard is, so it counts as more.
pub fn adds(before: Option<Set>, after: Option<Set>, standard: Option<Set>) -> bool {
    let most = Choice { handle: true, ship: true, condition: true, place: true, flight: true, money: true, ..Choice::default() }.on(Net::Iff);
    let now = before.or(standard).unwrap_or_default();
    !after.or(standard).unwrap_or(Set::standard(most)).is_within(&now)
}

/// What a friend gives us, or what we give one.
#[derive(Clone, Debug, PartialEq)]
pub struct Given {
    pub set: Set,
    /// One for each of `ITEMS`. None if it is not given, or if the game does not say it now.
    pub values: Vec<Option<String>>,
    /// The same as on the Tacnet, if it goes with it.
    pub status: Option<Status>,
    pub condition: Option<Condition>,
    pub intent: Option<Intent>,
    pub shard: Option<Mark>,
}

impl Given {
    /// Leaves out what is not in the set. Whether the status and the condition go with it is up to who calls this.
    pub fn new(set: Set, beacon: &Beacon, mut values: Vec<Option<String>>) -> Given {
        values.resize(ITEMS.len(), None);
        for (at, text) in [(HANDLE, &beacon.handle), (PLACE, &beacon.place), (SHIP, &beacon.ship)] { values[at] = text.clone() }
        for (at, value) in values.iter_mut().enumerate() { if !set.has(at) { *value = None } }
        Given { set, values, status: beacon.status, condition: beacon.condition.clone(), intent: beacon.intent, shard: beacon.shard }
    }
}

static PLACES: LazyLock<HashMap<&str, usize>> = LazyLock::new(|| ITEMS.iter().enumerate().map(|(at, item)| (item.path, at)).collect());

/// Where a line of `readout::rows` is in the list.
pub fn item(path: &str) -> Option<usize> {
    let plain: String = path.split('[').enumerate().map(|(n, part)| if n == 0 { part } else { part.split_once(']').map_or("", |(_, rest)| rest) }).collect();
    PLACES.get(plain.as_str()).copied()
}

/// All values of a frame, for the player themself. What of it goes to whom is `Given::new`.
pub fn read(frame: Option<&[u8]>) -> Vec<Option<String>> {
    let mut all: Vec<Option<String>> = vec![None; ITEMS.len()];
    for row in readout::rows(frame) {
        let (Some(at), Some(value)) = (item(&row.path), row.value) else { continue };
        match &mut all[at] {
            Some(before) => { before.push_str(", "); before.push_str(&value) }
            empty => *empty = Some(value),
        }
    }
    all
}

// ---- how it looks inside its seal

/// Nothing now, or how long the text is. From here on, one of the usual words. And a text for which there was no room.
const LONGEST: usize = 170;
const NO_ROOM: u8 = u8::MAX;

/// `tidy` counts letters, and one can have several bytes.
fn fitting(text: &str, at: usize) -> String {
    cut(&tidy(text, ITEMS[at].max), ITEMS[at].max.min(LONGEST))
}

/// Always `DRAWER` bytes: what the friend may do, how long the values are, the set, the values, and the beacon without what is a value.
/// At the very end is what else they may do, see `Rights`.
pub fn write(given: &Given, callsign: &str, also: Option<&Also>, lets: &Lets) -> Result<Vec<u8>, String> {
    let part = |at: usize| given.values.get(at).cloned().flatten().filter(|_| given.set.has(at));
    let beacon = Beacon { callsign: callsign.into(), handle: part(HANDLE), ship: part(SHIP), place: part(PLACE), status: given.status, condition: given.condition.clone(), intent: given.intent, shard: given.shard, squad: None }.tidied();
    let room = DRAWER - HEAD - 2 - BYTES - PLAIN - ALSO - MORE;
    let after = given.set.all().filter(|at| *at > SHIP).count();
    let mut values = Vec::new();
    for (n, at) in given.set.all().filter(|at| *at > SHIP).enumerate() {
        let text = part(at).unwrap_or_default();
        if let Some(word) = WORDS.iter().position(|word| *word == text) {
            values.push((LONGEST + 1 + word) as u8);
            continue;
        }
        let text = fitting(&text, at);
        if values.len() + 1 + text.len() + (after - n - 1) > room {
            values.push(NO_ROOM); // one byte is there for every value that still comes
        } else {
            values.push(text.len() as u8);
            values.extend(text.as_bytes());
        }
    }
    // Only somebody who gives nearly everything, in long texts, has no room for the condition as well.
    let fits = values.len() + FULL <= room + PLAIN;
    let beacon = wire::write(&Beacon { condition: beacon.condition.filter(|_| fits), ..beacon }, also);
    let mut all = [&lets.write()[..], &(values.len() as u16).to_be_bytes(), &given.set.0, &values, &beacon].concat();
    if all.len() > DRAWER - MORE { return Err("The message for a friend is too long.".into()) }
    all.resize(DRAWER - MORE, 0);
    all.extend(lets.rights.write_more());
    Ok(all)
}

/// None if it cannot be read. The texts are from somebody else, so they are tidied here.
pub fn read_drawer(bytes: &[u8]) -> Option<(Given, Beacon, Option<Also>, Lets)> {
    let more = bytes.last_chunk::<MORE>().filter(|_| bytes.len() == DRAWER).copied();
    let (lets, bytes) = bytes.split_first_chunk::<HEAD>()?;
    let lets = Lets::read(lets, more)?;
    let (length, rest) = bytes.split_first_chunk::<2>()?;
    let (bits, rest) = rest.split_first_chunk::<BYTES>()?;
    let (mut values, beacon) = rest.split_at_checked(u16::from_be_bytes(*length) as usize)?;
    let (set, mut found) = (Set::from(*bits), vec![None; ITEMS.len()]);
    // A newer version may give more than this one knows. That comes at the end, so it is only not looked at.
    for at in set.all().filter(|at| *at > SHIP) {
        let (code, rest) = values.split_first()?;
        values = rest;
        let text = match *code as usize {
            0 => continue,
            n @ 1..=LONGEST => {
                let (text, rest) = values.split_at_checked(n)?;
                values = rest;
                fitting(std::str::from_utf8(text).ok()?, at)
            }
            n => match WORDS.get(n - LONGEST - 1) { Some(word) => word.to_string(), None => continue },
        };
        found[at] = Some(text).filter(|text| !text.is_empty());
    }
    let (beacon, also) = wire::read(beacon)?;
    let beacon = Beacon { handle: beacon.handle.filter(|_| set.has(HANDLE)), place: beacon.place.filter(|_| set.has(PLACE)), ship: beacon.ship.filter(|_| set.has(SHIP)), ..beacon };
    Some((Given::new(set, &beacon, found), beacon, also, lets))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Everything, with texts as long as they can be and numbers as the game has them.
    pub fn fullest() -> Given {
        let values = ITEMS.iter().map(|item| Some(match item.max { 16 => "yes".into(), 24 => "12345678.25".into(), max => "x".repeat(max) })).collect();
        let beacon = Beacon { handle: Some("h".repeat(32)), place: Some("p".repeat(128)), ship: Some("s".repeat(64)), ..Beacon::default() };
        Given::new(Set::of(0..ITEMS.len()), &beacon, values)
    }

    #[test]
    fn the_list_is_all_of_the_telemetry_and_its_order_stays() {
        let rows = readout::rows(None);
        let mut found: Vec<usize> = rows.iter().filter(|row| !matches!(row.path.as_str(), "weapons.weapons" | "weapons.countermeasures")).map(|row| item(&row.path).unwrap_or_else(|| panic!("{} cannot be given", row.path))).collect();
        found.extend(ITEMS.iter().enumerate().filter(|(_, item)| item.path.starts_with("weapons.weapons.") || item.path.starts_with("weapons.countermeasures.")).map(|(at, _)| at));
        found.push(HELMET); // the only one from the log
        found.sort();
        assert_eq!(found, (0..ITEMS.len()).collect::<Vec<_>>());
        assert!(ITEMS.iter().all(|item| GROUPS.iter().any(|(key, _)| *key == item.group) && item.max <= LONGEST));
        assert_eq!(item("weapons.weapons[2].name"), item("weapons.weapons.name"));
        let counts = GROUPS.map(|(key, _)| ITEMS.iter().filter(|item| item.group == key).count());
        assert_eq!(counts, [12, 35, 17, 34, 13, 8, 38, 2]);
        // This is the format. If it is wrong now, two versions misread each other and a profile gives something else.
        use sha2::Digest;
        let hash = |all: String| data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(all)[..8]);
        let paths = ITEMS.map(|item| item.path);
        assert_eq!([hash(paths[..HELMET].join(",")), hash(paths.join(",")), hash(WORDS.join(","))], ["32d9d35034962dc7", "45c019c670fb7652", "25126c5e4b50bb93"], "the first is what 0.9.0 has");
    }

    #[test]
    fn everything_fits_and_comes_back() {
        let also = Also { id: [7; 32], proof: [8; 64] };
        let full = fullest();
        let bytes = write(&full, &"\u{e9}".repeat(24), Some(&also), &Lets::default()).unwrap();
        assert_eq!(bytes.len(), DRAWER);
        let (back, beacon, said, _) = read_drawer(&bytes).unwrap();
        let cut: Vec<&str> = ITEMS.iter().zip(full.values.iter().zip(&back.values)).filter(|(_, (a, b))| a != b).map(|(item, _)| item.label).collect();
        assert!(cut.is_empty(), "{cut:?}");
        assert_eq!((back.set, beacon.callsign.len(), said), (full.set, 48, Some(also)));
        // Words are shorter, and what the game does not say stays unknown.
        let set = Set::of([HANDLE, 5, 11, 40]);
        let mut values = vec![Some("secret".to_string()); ITEMS.len()];
        (values[11], values[40]) = (Some("yes".into()), None);
        let some = Given::new(set, &Beacon { ship: Some("Cutlass".into()), handle: Some("Ada_L".into()), ..Beacon::default() }, values);
        let bytes = write(&some, "Ada", None, &Lets::default()).unwrap();
        assert_eq!(bytes.len(), DRAWER);
        assert!(!bytes.windows(7).any(|part| part == b"Cutlass"));
        let (back, beacon, ..) = read_drawer(&bytes).unwrap();
        assert_eq!(back, some);
        assert_eq!(back.values.iter().flatten().collect::<Vec<_>>(), ["Ada_L", "secret", "yes"]);
        assert_eq!((beacon.callsign.as_str(), beacon.ship, beacon.handle.as_deref()), ("Ada", None, Some("Ada_L")));
    }

    #[test]
    fn what_has_no_room_is_left_out_and_nothing_else_moves() {
        let long = Given { values: ITEMS.iter().map(|item| Some("\u{10480}".repeat(item.max / 4))).collect(), ..fullest() };
        let (back, ..) = read_drawer(&write(&long, "Ada", None, &Lets::default()).unwrap()).unwrap();
        assert!(back.values.iter().enumerate().skip(SHIP + 1).all(|(at, value)| value.is_none() || *value == long.values[at]));
        assert!(back.values.iter().filter(|value| value.is_none()).count() > 5 && back.values[SHIP + 1].is_some());
    }

    #[test]
    fn a_broken_one_does_no_harm() {
        let bytes = write(&fullest(), "Ada", None, &Lets::default()).unwrap();
        for at in 0..bytes.len() {
            let mut other = bytes.clone();
            other[at] = other[at].wrapping_add(200);
            if let Some((given, ..)) = read_drawer(&other) { assert!(given.values.iter().enumerate().all(|(at, value)| value.is_none() || given.set.has(at))) }
        }
        (0..200).for_each(|end| assert!(read_drawer(&bytes[..end]).is_none()));
    }

    #[test]
    fn a_choice_says_whether_it_is_more() {
        let (some, more) = (Set::of([HANDLE, SHIP, 9]), Set::of([HANDLE, SHIP, 9, 157]));
        assert!(some.is_within(&more) && !more.is_within(&some) && !Set::of([SHIP]).has(HANDLE) && !some.has(400));
        assert_eq!((some.count(), Set::from([255; BYTES]).count(), Set::from([0; BYTES])), (3, ITEMS.len(), Set::default()));
        let standard = Some(Set::of([SHIP]));
        assert!(adds(None, Some(more), standard) && adds(Some(some), Some(more), standard) && !adds(Some(more), Some(some), standard));
        assert!(!adds(Some(more), None, standard) && adds(Some(Set::of([])), None, standard) && !adds(None, Some(Set::of([SHIP])), standard));
        assert!(adds(Some(more), None, None) && !adds(None, None, standard) && adds(None, Some(more), None));
        let kept = serde_json::to_string(&more).unwrap();
        assert_eq!(serde_json::from_str::<Set>(&kept).unwrap(), more);
    }

    #[test]
    fn the_helmet_goes_to_nobody_who_did_not_get_it() {
        let every = Choice { handle: true, ship: true, condition: true, place: true, flight: true, money: true, intent: true, ..Choice::default() };
        assert!(!Set::standard(every).has(HELMET));
        // In 0.9.0 there were 158 values. Who had all of them, or all of the group, still has just those.
        let all: [u8; BYTES] = std::array::from_fn(|at| match at { 0..19 => 255, 19 => 0b11_1111, _ => 0 });
        let before = Set::from(all);
        assert_eq!((before.count(), before.has(HELMET), ITEMS[HELMET].group), (158, false, "body"));
        assert!(adds(Some(before), Some(Set::of(0..ITEMS.len())), None), "it needs the hold");
        let mut values = vec![None; ITEMS.len()];
        values[HELMET] = Some("on".to_string());
        let said = |set: Set| read_drawer(&write(&Given::new(set, &Beacon::default(), values.clone()), "Ada", None, &Lets::default()).unwrap()).unwrap().0.values[HELMET].clone();
        assert_eq!((said(before), said(Set::of([HELMET]))), (None, Some("on".into())));
    }

    #[test]
    fn the_standard_is_what_the_rows_say() {
        let count = |choice: Choice| Set::standard(choice).count();
        let none = Choice::default();
        assert_eq!([Choice { handle: true, ..none }, Choice { place: true, ..none }, Choice { ship: true, ..none }, Choice { condition: true, ..none }, Choice { money: true, ..none }].map(count), [1, 1, 1, 1, 2]);
        assert_eq!((count(none), count(Choice { flight: true, ..none }), count(Choice { ship: true, condition: true, ..none })), (0, 51, 2 + CONDITION.len()));
        assert!(CONDITION.iter().chain([&HEALTH]).all(|path| item(path).is_some()));
    }

    #[test]
    fn what_the_program_makes_of_the_values_goes_only_with_them() {
        let craft = Craft { hull: Some(90), decoys: Some(5), noise: Some(1), warnings: vec![System::Power, System::Radar], destination: Some("Yela".into()), eta_s: Some(20), ..Craft::default() };
        let all = Beacon { status: Some(Status::Quantum), condition: Some(Condition { hp: Some(50), role: Some(crate::model::Role::Pilot), alert: Some(crate::model::Alert::Fire), craft: Some(craft.clone()) }), ..Beacon::default() };
        assert_eq!(Set::of(0..ITEMS.len()).only(all.clone()), all);
        assert_eq!(Set::of([HANDLE, PLACE, SHIP]).only(all.clone()), Beacon::default());
        let base = Set::standard(Choice { ship: true, condition: true, place: true, ..Choice::default() });
        let got = base.only(all.clone());
        let bare = Craft { decoys: None, noise: None, warnings: vec![System::Power], destination: None, eta_s: None, ..craft };
        assert_eq!((got.status, got.condition), (None, Some(Condition { role: None, craft: Some(bare), ..all.condition.clone().unwrap() })));
        assert_eq!(base.only(Beacon { status: Some(Status::Downed), ..all.clone() }).status, Some(Status::Downed));
        let with = |path: &str| Set::of(base.all().chain([item(path).unwrap()])).only(all.clone());
        assert_eq!(with("vehicle.state.quantum_travel.state").status, all.status);
        assert_eq!(with("vehicle.state.quantum_travel.destination").condition.unwrap().craft.unwrap().destination.as_deref(), Some("Yela"));
        assert!(["actor.state.locomotion", "vehicle.state.flight.state.is_landed", "vehicle.state.annunciators.wpn", "vehicle.state.annunciators.thr", "vehicle.state.annunciators.shld", "vehicle.state.annunciators.cool",
            "vehicle.state.annunciators.qdrv", "vehicle.state.annunciators.radr", "weapons.countermeasures.amount", "weapons.countermeasures.type", "actor.state.crew_role", "vehicle.state.quantum_travel.eta_seconds"].iter().all(|path| item(path).is_some()));
    }

    /// In 0.9.0, one value of the condition that was not given kept back all the others, too.
    #[test]
    fn a_value_that_is_not_set_stands_in_nobodys_way() {
        let craft = Craft { hull: Some(90), shields: vec![80, 70], hydrogen: Some(60), quantum: Some(50), mode: Some(crate::model::Mode::Scm), ..Craft::default() };
        let all = Beacon { status: Some(Status::Dead), condition: Some(Condition { hp: Some(0), alert: Some(Alert::Damage), craft: Some(craft.clone()), role: None }), ..Beacon::default() };
        let base = Set::standard(Choice { ship: true, condition: true, ..Choice::default() });
        let without = |path: &str| Set::of(base.all().filter(|at| ITEMS[*at].path != path)).only(all.clone());
        assert_eq!(base.only(all.clone()), all);
        for path in ["vehicle.state.annunciators.misl", "vehicle.state.annunciators.pwr", "vehicle.state.shields.level"] { assert_eq!(without(path), all, "{path}") }
        let fewer = without("vehicle.state.health").condition.unwrap();
        assert_eq!((fewer.hp, fewer.alert, fewer.craft), (Some(0), None, Some(Craft { hull: None, ..craft.clone() })));
        let ship = without(HEALTH);
        assert_eq!((ship.status, ship.condition.unwrap()), (None, Condition { craft: Some(craft), ..Condition::default() }));
        assert_eq!(Set::of([SHIP]).only(all).condition, None);
        assert_eq!((base.access(SHIP), base.access(PLACE)), (Access::Allow, Access::NotSet));
    }

    #[test]
    fn the_condition_goes_along_if_there_is_room() {
        let longest = wire::tests::longest();
        let few = Given { status: longest.status, condition: longest.condition.clone(), ..Given::new(Set::of([5]), &Beacon::default(), vec![]) };
        let (_, back, ..) = read_drawer(&write(&few, "Ada", Some(&Also { id: [7; 32], proof: [8; 64] }), &Lets::default()).unwrap()).unwrap();
        assert_eq!((back.status, back.condition), (longest.status, longest.condition.clone()));
        let long = Given { values: ITEMS.iter().map(|item| Some("x".repeat(item.max))).collect(), status: longest.status, condition: longest.condition, ..fullest() };
        let (_, back, ..) = read_drawer(&write(&long, "Ada", None, &Lets::default()).unwrap()).unwrap();
        assert_eq!((back.status, back.condition), (longest.status, None));
    }

    #[test]
    fn long_texts_in_any_script_stay_in_their_place() {
        let place = |path: &str| ITEMS.iter().position(|item| item.path == path).unwrap();
        let mode = ITEMS.iter().position(|item| item.label == "Operator mode").unwrap();
        for letter in ["\u{436}", "\u{6f22}", "\u{1f680}", "a"] {
            let mut values = vec![Some("7".to_string()); ITEMS.len()];
            let long: Vec<usize> = (0..ITEMS.len()).filter(|at| ITEMS[*at].max > 24).collect();
            for at in &long { values[*at] = Some(letter.repeat(ITEMS[*at].max)) }
            values[mode] = Some("quantum navigation".into());
            let set = Set::of(long.iter().copied().chain([mode, place("actor.state.uec_balance")]));
            let (back, ..) = read_drawer(&write(&Given { set, values, status: None, condition: None, intent: None, shard: None }, "Ada", None, &Lets::default()).unwrap()).unwrap();
            assert_eq!((back.values[mode].as_deref(), back.values[place("actor.state.uec_balance")].as_deref()), (Some("quantum navigation"), Some("7")));
            for at in long.into_iter().filter(|at| *at > SHIP) {
                let text = back.values[at].as_deref().unwrap();
                assert!(text.len() <= ITEMS[at].max && text.len() + 4 > ITEMS[at].max.min(LONGEST) && text.replace(letter, "").is_empty(), "{}: {text}", ITEMS[at].label);
            }
        }
    }

    #[test]
    fn the_values_come_from_the_frame() {
        assert!(read(None).iter().all(Option::is_none));
        let part = |n: u8, body: &[u8]| [&[n << 3 | 2, body.len() as u8], body].concat();
        let guns = [part(4, &[&part(1, b"Bulldog")[..], &[2 << 3, 1]].concat()), part(4, &part(1, b"Panther"))].concat();
        let all = read(Some(&part(4, &guns)));
        let get = |path: &str| all[item(path).unwrap()].as_deref();
        assert_eq!((get("weapons.weapons.name"), get("weapons.weapons.is_powered"), get("actor.state.uec_balance")), (Some("Bulldog, Panther"), Some("yes, no"), None));
    }
}

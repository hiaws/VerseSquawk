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

/// Something in the game that has one right.
#[derive(Debug, Serialize)]
pub struct Action {
    pub name: &'static str,
    /// What is good to know before a friend may do it.
    pub note: &'static str,
    /// Where it stands in the window.
    pub part: &'static str,
    /// At the wrong moment it can cost the ship, or the player's life.
    pub red: bool,
}

const fn action(part: &'static str, name: &'static str, note: &'static str) -> Action { Action { name, note, part, red: false } }
const fn red(name: &'static str, note: &'static str) -> Action { Action { name, note, part: "Can cost you the ship", red: true } }

/// The place in the list is what goes over the net and what the profile remembers. **New ones only at the end.**
pub const ACTIONS: [Action; 25] = [
    action("Ship", "Lights", ""),
    action("Ship", "Landing gear", ""),
    action("Flight", "Flight mode", "SCM or NAV"),
    action("Flight", "Quantum drive", "Also stops a jump"),
    red("Main power", "Off: no thrust, no shields, no weapons"),
    action("Ship", "Doors, locks", ""),
    red("Self-destruct", "You have 1 to 3 minutes to stop it"),
    action("Fight and work", "Shields, weapons", "Switches the power of each"),
    action("Flight", "Landing, docking", "Contacts landing control, asks for a loading area or for docking"),
    action("Ship", "Ship shape", "VTOL and moving parts, such as wings"),
    action("Ship", "Ports", "Locks and unlocks them"),
    action("Fight and work", "Seat mode", "Flight, guns, mining, salvage, scanning, refueling, quantum"),
    action("Fight and work", "Aiming", "Gimbals, pips, staggered fire"),
    action("Fight and work", "Mining, salvage", "Laser, beams and heads, tractor beam. Consumables are used up"),
    action("Fight and work", "Scanning", "Ping, scan and focus. Only short presses, not tested"),
    action("You", "Emotes", "Other players see them as yours"),
    red("Thrusters", "Off: you cannot steer or brake"),
    red("Flight assists", "G-safe, coupled mode, stability, speed limiter and more"),
    Action { name: "Helmet", note: "Off in bad air: you suffocate. With \"Yes\" you are still asked, unless the game says that you can breathe", part: "Can kill you", red: true },
    action("You", "Suit", "Flashlight, and wiping the visor"),
    action("You", "Night vision", ""),
    action("Ship", "Flight ready", "Switches on what the ship needs to fly"),
    red("Remote turrets", "May take you away from the controls. Not tested"),
    action("You", "Hail target", "Calls the ship that you have as a target, as you"),
    action("You", "Displays", "Advanced HUD, larger weapon display, G meter"),
];
/// The one that needs air to breathe, see `Press::needs_asking`.
const HELMET: usize = 18;
/// The dangerous ones that came later. Who took the risk before did not read about them, so they are asked again.
pub const LATER: [usize; 4] = [16, 17, HELMET, 22];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<Right>", into = "Vec<Right>")]
pub struct Rights(pub [Right; ACTIONS.len()]);

/// What is not in the list is off, and what only a newer version knows is left out.
impl From<Vec<Right>> for Rights {
    fn from(all: Vec<Right>) -> Rights {
        Rights(std::array::from_fn(|at| all.get(at).copied().unwrap_or_default()))
    }
}

impl From<Rights> for Vec<Right> {
    fn from(all: Rights) -> Vec<Right> {
        all.0.into()
    }
}

/// How many of them were there at first. Those are in the head, and all others at the end of the drawer, where
/// 0.9.0 and before do not look. The place after the seven says that there is more, with a value that is no right.
pub const FIRST: usize = 7;
const MARKED: u64 = 3 << (FIRST * 2);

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
        ACTIONS.iter().zip(self.0).filter(|(_, of)| *of == right).map(|(action, _)| action.name).collect()
    }

    /// Without the dangerous ones that came later.
    pub fn as_before(mut self) -> Rights {
        for at in LATER { self.0[at] = Right::Off }
        self
    }

    fn bits(&self) -> u64 {
        self.0.iter().enumerate().fold(0, |bits, (at, right)| bits | (*right as u64) << (at * 2))
    }

    /// The first ones, for the head.
    fn write(&self) -> [u8; 2] {
        ((self.bits() & ((1 << (FIRST * 2)) - 1) | MARKED) as u16).to_be_bytes()
    }

    /// All others, for the end.
    pub(crate) fn write_more(&self) -> [u8; MORE] {
        (self.bits() >> (FIRST * 2)).to_be_bytes()
    }

    /// `more` counts only if the head says that it is there: before, there could be a long text in its place.
    fn read(first: [u8; 2], more: Option<[u8; MORE]>) -> Rights {
        let first = u64::from(u16::from_be_bytes(first));
        let more = more.filter(|_| first & MARKED == MARKED).map_or(0, u64::from_be_bytes);
        Rights(std::array::from_fn(|at| match if at < FIRST { first >> (at * 2) } else { more >> ((at - FIRST) * 2) } & 3 { 1 => Right::Ask, 2 => Right::Yes, _ => Right::Off }))
    }
}

type Way = (&'static str, &'static str);

/// Something that a friend can press.
struct Knob {
    right: usize,
    name: &'static str,
    /// The value of the telemetry that says how it is now, or nothing.
    path: &'static str,
    /// With one of these words there, it is this key of the game.
    ways: [Option<([&'static str; 2], Way)>; 2],
    /// Without. It must not say more than what is certain.
    else_: Way,
}

const fn one(right: usize, name: &'static str, action: &'static str) -> Knob { Knob { right, name, path: "", ways: [None, None], else_: (action, name) } }
const fn flip(right: usize, name: &'static str, path: &'static str, off: Way, on: Way, toggle: &'static str) -> Knob { Knob { right, name, path, ways: [Some((["yes", ""], off)), Some((["no", ""], on))], else_: (toggle, name) } }
const fn moves(right: usize, name: &'static str, path: &'static str, back: Way, out: Way, toggle: &'static str) -> Knob { Knob { right, name, path, ways: [Some((["deployed", "deploying"], back)), Some((["retracted", "retracting"], out))], else_: (toggle, name) } }

/// All there is, whatever else the game offers. The place in the list is what goes over the net. **New ones only
/// at the end.** Never here: ejecting, the emergency exit, dropping
/// cargo, mobiGlas, map and inventory, and what moves the player's head or view.
const KEYS: [Knob; 119] = [
    flip(0, "Lights", "vehicle.state.lights_enabled", ("v_lights_off", "Lights off"), ("v_lights_on", "Lights on"), "v_lights"),
    moves(1, "Landing gear", "vehicle.state.flight.state.gear", ("v_retract_landing_system", "Landing gear up"), ("v_deploy_landing_system", "Landing gear down"), "v_toggle_landing_system"),
    Knob { right: 2, name: "Flight mode", path: "vehicle.state.master_mode.mode", ways: [Some((["navigation", ""], ("v_master_mode_set_scm", "Flight mode to SCM"))), Some((["scm", ""], ("v_master_mode_set_nav", "Flight mode to NAV")))], else_: ("v_master_mode_cycle", "Flight mode") },
    Knob { right: 3, name: "Quantum drive", path: "vehicle.state.quantum_travel.state", ways: [Some((["traveling", ""], ("v_toggle_qdrive_engagement", "Quantum travel: stop"))), None], else_: ("v_toggle_qdrive_engagement", "Quantum drive") },
    flip(4, "Main power", "vehicle.state.power.powerplants", ("v_power_set_off", "Main power off"), ("v_power_set_on", "Main power on"), "v_power_toggle"),
    Knob { right: 5, name: "Doors", path: "vehicle.state.doors.open_state", ways: [Some((["opened", ""], ("v_close_all_doors", "Close the doors"))), Some((["closed", ""], ("v_open_all_doors", "Open the doors")))], else_: ("v_toggle_all_doors", "Doors") },
    Knob { right: 5, name: "Door locks", path: "vehicle.state.doors.lock_state", ways: [Some((["locked", ""], ("v_unlock_all_doors", "Unlock the doors"))), Some((["unlocked", ""], ("v_lock_all_doors", "Lock the doors")))], else_: ("v_toggle_all_doorlocks", "Door locks") },
    one(6, "Self-destruct", "v_self_destruct"),
    flip(7, "Shields", "vehicle.state.power.shield_generators", ("v_power_set_shields_off", "Shields off"), ("v_power_set_shields_on", "Shields on"), "v_power_toggle_shields"),
    flip(7, "Weapons", "vehicle.state.power.weapons", ("v_power_set_weapons_off", "Weapons off"), ("v_power_set_weapons_on", "Weapons on"), "v_power_toggle_weapons"),
    one(8, "Contact landing control", "v_atc_request"),
    one(8, "Ask for a loading area", "v_atc_loading_area_request"),
    one(8, "Docking request", "v_toggle_docking_request"),
    moves(9, "VTOL", "vehicle.state.flight.state.vtol", ("v_vtol_off", "VTOL off"), ("v_vtol_on", "VTOL on"), "v_vtol_toggle"),
    moves(9, "Moving parts", "vehicle.state.flight.state.transformation", ("v_transform_retract", "Moving parts in"), ("v_transform_deploy", "Moving parts out"), "v_transform_cycle"),
    one(10, "Lock the ports", "v_lock_all_ports"),
    one(10, "Unlock the ports", "v_unlock_all_ports"),
    one(11, "Seat mode: flight", "v_set_flight_mode"),
    one(11, "Seat mode: guns", "v_set_guns_mode"),
    one(11, "Seat mode: mining", "v_set_mining_mode"),
    one(11, "Seat mode: salvage", "v_set_salvage_mode"),
    one(11, "Seat mode: scanning", "v_set_scan_mode"),
    one(11, "Seat mode: refueling", "v_set_refuel_mode"),
    one(11, "Seat mode: quantum", "v_set_quantum_mode"),
    flip(12, "Gimbals", "weapons.settings.gimbals_locked", ("v_weapon_gimbals_state_set_unlocked", "Unlock the gimbals"), ("v_weapon_gimbals_state_set_locked", "Lock the gimbals"), "v_weapon_gimbals_state_toggle"),
    flip(12, "Lead or lag pips", "weapons.settings.use_lag_pips", ("v_weapon_pip_set_lead", "Lead pips"), ("v_weapon_pip_set_lag", "Lag pips"), "v_weapon_pip_toggle_lead_lag"),
    flip(12, "Single or combined pips", "weapons.settings.use_single_pips", ("v_weapon_pip_combination_type_set_combined_weapon_group", "Combined pips"), ("v_weapon_pip_combination_type_set_single", "Single pips"), "v_weapon_pip_combination_type_toggle"),
    flip(12, "Fading pips", "weapons.settings.use_fading_pips", ("v_weapon_pip_fade_off", "Fading pips off"), ("v_weapon_pip_fade_on", "Fading pips on"), "v_weapon_pip_fade_toggle"),
    flip(12, "Precision lines", "weapons.settings.precision_lines", ("v_weapon_pip_prec_line_off", "Precision lines off"), ("v_weapon_pip_prec_line_on", "Precision lines on"), "v_weapon_pip_prec_line_toggle"),
    flip(12, "Staggered fire", "weapons.settings.staggered_fire", ("v_weapon_staggered_fire_off", "Staggered fire off"), ("v_weapon_staggered_fire_on", "Staggered fire on"), "v_weapon_staggered_fire_toggle"),
    one(13, "Mining: other laser type", "v_toggle_mining_laser_type"),
    one(13, "Mining: use up consumable 1", "v_mining_use_consumable1"),
    one(13, "Mining: use up consumable 2", "v_mining_use_consumable2"),
    one(13, "Mining: use up consumable 3", "v_mining_use_consumable3"),
    one(13, "Mining: use the permanent module", "v_mining_use_permanent_modifier"),
    one(13, "Salvage: gimbal mode", "v_salvage_toggle_gimbal_mode"),
    one(13, "Salvage: center the gimbal", "v_salvage_reset_gimbal"),
    one(13, "Salvage: beams further apart", "v_salvage_increase_beam_spacing"),
    one(13, "Salvage: beams closer together", "v_salvage_decrease_beam_spacing"),
    one(13, "Salvage: turn the beam axis", "v_salvage_toggle_beam_spacing_axis"),
    one(13, "Salvage: all heads", "v_salvage_focus_all_heads"),
    one(13, "Salvage: left head", "v_salvage_focus_left"),
    one(13, "Salvage: right head", "v_salvage_focus_right"),
    one(13, "Salvage: fracture head", "v_salvage_focus_fracture"),
    one(13, "Salvage: disintegrate head", "v_salvage_focus_disintegrate"),
    one(13, "Salvage: next module, head in use", "v_salvage_cycle_modifiers_focused"),
    one(13, "Salvage: next module, left", "v_salvage_cycle_modifiers_left"),
    one(13, "Salvage: next module, right", "v_salvage_cycle_modifiers_right"),
    one(13, "Salvage: next module, structural", "v_salvage_cycle_modifiers_structural"),
    one(14, "Ping", "v_invoke_ping"),
    one(14, "Scan", "v_scanning_trigger_scan"),
    one(14, "Scan focus up", "v_inc_scan_focus_level"),
    one(14, "Scan focus down", "v_dec_scan_focus_level"),
    one(15, "Emote: agree", "emote_agree"),
    one(15, "Emote: angry", "emote_angry"),
    one(15, "Emote: at ease", "emote_atease"),
    one(15, "Emote: attention", "emote_attention"),
    one(15, "Emote: blah", "emote_blah"),
    one(15, "Emote: bored", "emote_bored"),
    one(15, "Emote: bow", "emote_bow"),
    one(15, "Emote: burp", "emote_burp"),
    one(15, "Emote: cheer", "emote_cheer"),
    one(15, "Emote: chicken", "emote_chicken"),
    one(15, "Emote: clap", "emote_clap"),
    one(15, "Emote: come", "emote_come"),
    one(15, "Emote: cry", "emote_cry"),
    one(15, "Emote: dance", "emote_dance"),
    one(15, "Emote: disagree", "emote_disagree"),
    one(15, "Emote: failure", "emote_failure"),
    one(15, "Emote: flex", "emote_flex"),
    one(15, "Emote: flirt", "emote_flirt"),
    one(15, "Emote: gasp", "emote_gasp"),
    one(15, "Emote: gloat", "emote_gloat"),
    one(15, "Emote: greet", "emote_greet"),
    one(15, "Emote: laugh", "emote_laugh"),
    one(15, "Emote: launch", "emote_launch"),
    one(15, "Emote: point", "emote_point"),
    one(15, "Emote: rude", "emote_rude"),
    one(15, "Emote: salute", "emote_salute"),
    one(15, "Emote: sit", "emote_sit"),
    one(15, "Emote: sleep", "emote_sleep"),
    one(15, "Emote: smell", "emote_smell"),
    one(15, "Emote: taunt", "emote_taunt"),
    one(15, "Emote: threaten", "emote_threaten"),
    one(15, "Emote: wait", "emote_wait"),
    one(15, "Emote: wave", "emote_wave"),
    one(15, "Emote: whistle", "emote_whistle"),
    flip(16, "Thrusters", "vehicle.state.power.engines", ("v_power_set_thrusters_off", "Thrusters off"), ("v_power_set_thrusters_on", "Thrusters on"), "v_power_toggle_thrusters"),
    flip(17, "G-safe", "vehicle.state.flight.settings.ifcs_g_safe", ("v_ifcs_gsafe_off", "G-safe off"), ("v_ifcs_gsafe_on", "G-safe on"), "v_ifcs_toggle_gforce_safety"),
    flip(17, "Coupled mode", "vehicle.state.flight.settings.ifcs_coupled", ("v_ifcs_vector_decoupling_on", "Coupled mode off"), ("v_ifcs_vector_decoupling_off", "Coupled mode on"), "v_ifcs_vector_decoupling_toggle"),
    flip(17, "Stability", "vehicle.state.flight.settings.ifcs_stability", ("v_ifcs_stability_off", "Stability off"), ("v_ifcs_stability_on", "Stability on"), "v_ifcs_stability_toggle"),
    flip(17, "Flight computer", "vehicle.state.flight.settings.ifcs_core", ("v_ifcs_core_off", "Flight computer off"), ("v_ifcs_core_on", "Flight computer on"), "v_ifcs_core_toggle"),
    flip(17, "Gravity assist", "vehicle.state.flight.settings.ifcs_gravity_compensation", ("v_ifcs_gravity_compensation_off", "Gravity assist off"), ("v_ifcs_gravity_compensation_on", "Gravity assist on"), "v_ifcs_gravity_compensation_toggle"),
    flip(17, "Proximity assist", "vehicle.state.flight.settings.ifcs_proximity_assist", ("v_ifcs_proximity_assist_off", "Proximity assist off"), ("v_ifcs_proximity_assist_on", "Proximity assist on"), "v_ifcs_proximity_assist_toggle"),
    flip(17, "Wind compensation", "vehicle.state.flight.settings.ifcs_wind_compensation", ("v_ifcs_wind_compensation_off", "Wind compensation off"), ("v_ifcs_wind_compensation_on", "Wind compensation on"), "v_ifcs_wind_compensation_toggle"),
    flip(17, "Speed limiter", "vehicle.state.flight.settings.ifcs_speed_limiter", ("v_ifcs_speed_limiter_off", "Speed limiter off"), ("v_ifcs_speed_limiter_on", "Speed limiter on"), "v_ifcs_speed_limiter_toggle"),
    flip(17, "ESP", "vehicle.state.flight.settings.ifcs_esp", ("v_ifcs_toggle_esp", "ESP off"), ("v_ifcs_toggle_esp", "ESP on"), "v_ifcs_toggle_esp"),
    // The telemetry does not say whether it is on, so nobody can say which way this goes.
    one(HELMET, "Helmet on or off", "toggleEquipHelmet"),
    one(19, "Flashlight", "toggle_flashlight"),
    one(19, "Wipe the visor", "visor_wipe"),
    flip(20, "Night vision", "vehicle.state.flight.settings.flight_light_amplification", ("v_light_amplification_off", "Night vision off"), ("v_light_amplification_on", "Night vision on"), "v_light_amplification_toggle"),
    one(21, "Flight ready", "v_flightready"),
    one(22, "Enter remote turret 1", "v_enter_remote_turret_1"),
    one(22, "Enter remote turret 2", "v_enter_remote_turret_2"),
    one(22, "Enter remote turret 3", "v_enter_remote_turret_3"),
    one(23, "Hail the target", "v_target_hail"),
    one(24, "Advanced HUD", "v_flight_advanced_hud_toggle"),
    flip(24, "Larger weapon display", "weapons.settings.magnified_ui", ("v_weapon_ui_scale_off", "Larger weapon display off"), ("v_weapon_ui_scale_on", "Larger weapon display on"), "v_weapon_ui_scale_toggle"),
    one(24, "Reset the G meter", "v_ifcs_reset_gmeter_max"),
    one(11, "Seat mode: the one before", "v_operator_mode_cycle_back"),
    one(11, "Seat mode: the next one", "v_operator_mode_cycle_forward"),
    one(17, "Command style", "v_ifcs_command_toggle"),
    one(17, "Speed limit up", "v_ifcs_speed_limiter_up"),
    one(17, "Speed limit down", "v_ifcs_speed_limiter_down"),
    one(17, "Throttle: other mode", "v_ifcs_throttle_swap_mode"),
    one(17, "Throttle: stays where it is", "v_ifcs_throttle_set_sticky"),
    one(17, "Throttle: goes back", "v_ifcs_throttle_set_normal"),
    one(13, "Tractor beam: further away", "tractor_beam_vehicle_increase_distance"),
    one(13, "Tractor beam: closer", "tractor_beam_vehicle_decrease_distance"),
];

/// What can be pressed, by its place in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8")]
pub struct Press(u8);

impl TryFrom<u8> for Press {
    type Error = &'static str;

    fn try_from(at: u8) -> Result<Press, &'static str> {
        if usize::from(at) < KEYS.len() { Ok(Press(at)) } else { Err("There is no such key.") }
    }
}

impl Press {
    pub const LIGHTS: Press = Press(0);
    pub const GEAR: Press = Press(1);
    pub const DESTRUCT: Press = Press(7);

    pub fn all() -> impl Iterator<Item = Press> {
        (0..KEYS.len() as u8).map(Press)
    }

    fn key(self) -> &'static Knob {
        &KEYS[usize::from(self.0)]
    }

    pub fn action(self) -> usize {
        self.key().right
    }

    pub fn name(self) -> &'static str {
        self.key().name
    }

    /// Which key of the game that is now. If the game says how things are, it is the one for the other way,
    /// so that the player reads what will happen, and it still is that when they press a little later.
    pub fn deed(self, values: &[Option<String>]) -> Deed {
        let key = self.key();
        let now = drawers::item(key.path).and_then(|at| values.get(at)?.as_deref()).filter(|now| !now.is_empty());
        let (action, words) = now.and_then(|now| key.ways.iter().flatten().find(|(when, _)| when.contains(&now))).map_or(key.else_, |(_, way)| *way);
        Deed { action, words }
    }
}

impl Press {
    /// Why the player is asked although this friend may press. The helmet goes at once only while the game says that
    /// there is air to breathe, and it is looked up in the moment of the press.
    pub fn needs_asking(self, values: &[Option<String>]) -> Option<&'static str> {
        if self.action() != HELMET { return None }
        match drawers::item("actor.environment.breathable_atmosphere").and_then(|at| values.get(at)?.as_deref()) {
            Some("yes") => None,
            Some("no") => Some("The game says that you cannot breathe here."),
            _ => Some("The game does not say whether you can breathe here."),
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
            Outcome::Unknown => "No answer from the game. It is unknown whether it happened.",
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
/// The very end of a drawer: the rights that have no place in the head.
pub const MORE: usize = 8;

impl Lets {
    pub(crate) fn write(&self) -> [u8; HEAD] {
        let (number, outcome) = self.answer.map_or((0, 0), |(number, outcome)| (number, outcome as u8));
        let mut all = [VALUES; HEAD];
        all[1..3].copy_from_slice(&self.rights.write());
        all[3..11].copy_from_slice(&number.to_be_bytes());
        all[11] = outcome;
        all
    }

    pub(crate) fn read(bytes: &[u8; HEAD], more: Option<[u8; MORE]>) -> Option<Lets> {
        let [VALUES, a, b, number @ .., outcome] = bytes else { return None };
        let number = u64::from_be_bytes(*number);
        Some(Lets { rights: Rights::read([*a, *b], more), answer: Outcome::ALL.into_iter().find(|known| *known as u8 == *outcome).map(|outcome| (number, outcome)) })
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
        let mut all = [&[A_PRESS][..], &self.to, &self.drawer.to_be_bytes(), &held.to_be_bytes(), &[self.press.0]].concat();
        all.resize(DRAWER, 0);
        all
    }

    pub(crate) fn read(bytes: &[u8]) -> Option<Slip> {
        let (kind, rest) = bytes.split_first()?;
        let (to, rest) = rest.split_first_chunk::<32>()?;
        let (drawer, rest) = rest.split_first_chunk::<8>()?;
        let (held, rest) = rest.split_first_chunk::<4>()?;
        let press = Press::try_from(*rest.first()?).ok()?;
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
        let good = all.len() < MOST && all.back().is_none_or(|(at, _)| now.saturating_duration_since(*at) >= PAUSE) && !(press == Press::DESTRUCT && all.iter().any(|(_, before)| *before == press));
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

    const ALL: Rights = Rights([Right::Yes; ACTIONS.len()]);

    #[test]
    fn only_the_exact_sentence_opens_it() {
        let folder = std::env::temp_dir().join(format!("verseband-hands-{}", std::process::id()));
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
        (some.0[7], some.0[17]) = (Right::Ask, Right::Yes);
        let back = |rights: &Rights| Rights::read(rights.write(), Some(rights.write_more()));
        assert_eq!((back(&some), back(&ALL), back(&Rights::default()), Rights::read([255, 255], Some([255; MORE]))), (some, ALL, Rights::default(), Rights::default()));
        // 0.9.0 has seven of them, and long texts where the others are now. It reads two bits for each from the right.
        let old = |bits: u16| Rights::read(bits.to_be_bytes(), Some(*b"xxxxxxxx"));
        assert_eq!((old(0b10), old(0)), (Rights::from(vec![Right::Yes]), Rights::default()));
        assert_eq!((u16::from_be_bytes(some.write()) & 0x3fff, u16::from_be_bytes(ALL.write()) & 0x3fff), (0b01_00_00_00_00_10_00, 0b10_10_10_10_10_10_10));
        assert!(LATER.iter().all(|at| ACTIONS[*at].red) && !ALL.as_before().0.iter().enumerate().any(|(at, right)| LATER.contains(&at) == (*right != Right::Off)));
        assert!(some.adds(&Rights::default()) && ALL.adds(&some) && !some.adds(&ALL) && !some.adds(&some));
        assert_eq!((ALL.less(&some), some.less(&ALL), some.names(Right::Yes), Rights::default().any()), (some, some, vec!["Landing gear", "Flight assists"], false));
        let kept = serde_json::to_string(&some).unwrap();
        assert_eq!(serde_json::from_str::<Rights>(&kept).unwrap(), some);
        assert_eq!(serde_json::from_str::<Rights>(r#"["yes","off","ask","off","off","off","off"]"#).unwrap(), Rights::from(vec![Right::Yes, Right::Off, Right::Ask]));
        for answer in Outcome::ALL { let lets = Lets { rights: some, answer: Some((70_000, answer)) }; assert_eq!(Lets::read(&lets.write(), Some(some.write_more())), Some(lets)) }
        // This is the format.
        let first: Vec<_> = Press::all().take(9).map(|press| (press.0, press.action())).collect();
        assert_eq!(first, [(0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 5), (7, 6), (8, 7)]);
        use sha2::Digest;
        let all: Vec<String> = KEYS.iter().map(|key| format!("{} {}", key.right, key.else_.0)).collect();
        let hash = |some: &[String]| data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(some.join(","))[..8]);
        assert_eq!([hash(&all[..97]), hash(&all)], ["9d66747aede3f073", "1ab9aec8648d654b"], "new ones came only at the end");
    }

    #[test]
    fn a_press_is_good_for_a_moment_and_for_one_friend() {
        let (start, bob, eve) = (Instant::now(), [1; 32], [2; 32]);
        let at = |ms: u64| start + Duration::from_millis(ms);
        let slip = |drawer, held: u64| Slip { to: [9; 32], drawer, held: Duration::from_millis(held), press: Press::GEAR };
        assert_eq!(Slip::read(&slip(5, 1234).write()), Some(slip(5, 1234)));
        assert!(Slip::read(&Lets::default().write()).is_none() && Lets::read(slip(5, 1).write().first_chunk().unwrap(), None).is_none());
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
        assert!(gate.pass(&bob, Press::LIGHTS, start) && !gate.pass(&bob, Press::GEAR, at(0)) && gate.pass(&eve, Press::GEAR, start));
        assert!(gate.pass(&bob, Press::DESTRUCT, at(2)) && !gate.pass(&bob, Press::DESTRUCT, at(50)) && gate.pass(&bob, Press::DESTRUCT, at(63)));
        assert_eq!((100..120).filter(|second| gate.pass(&bob, Press::LIGHTS, at(*second))).count(), 9);
        assert!(gate.pass(&bob, Press::LIGHTS, at(200)));
    }

    fn named(name: &str) -> Press {
        Press::all().find(|press| press.name() == name).unwrap()
    }

    #[test]
    fn it_says_what_will_happen() {
        let mut values = vec![None; drawers::ITEMS.len()];
        let mut now = |path: &str, value: &str, press: &str| { values[drawers::item(path).unwrap()] = Some(value.to_string()); let deed = named(press).deed(&values); (deed.action, deed.words) };
        for (path, value, press, will) in [
            ("vehicle.state.flight.state.gear", "retracted", "Landing gear", ("v_deploy_landing_system", "Landing gear down")),
            ("vehicle.state.flight.state.gear", "deploying", "Landing gear", ("v_retract_landing_system", "Landing gear up")),
            ("vehicle.state.lights_enabled", "yes", "Lights", ("v_lights_off", "Lights off")),
            ("vehicle.state.doors.lock_state", "locked", "Door locks", ("v_unlock_all_doors", "Unlock the doors")),
            ("vehicle.state.power.powerplants", "no", "Main power", ("v_power_set_on", "Main power on")),
            ("vehicle.state.master_mode.mode", "navigation", "Flight mode", ("v_master_mode_set_scm", "Flight mode to SCM")),
            ("vehicle.state.quantum_travel.state", "traveling", "Quantum drive", ("v_toggle_qdrive_engagement", "Quantum travel: stop")),
            ("vehicle.state.power.shield_generators", "yes", "Shields", ("v_power_set_shields_off", "Shields off")),
            ("vehicle.state.power.engines", "yes", "Thrusters", ("v_power_set_thrusters_off", "Thrusters off")),
            ("vehicle.state.flight.state.vtol", "retracted", "VTOL", ("v_vtol_on", "VTOL on")),
            ("weapons.settings.gimbals_locked", "yes", "Gimbals", ("v_weapon_gimbals_state_set_unlocked", "Unlock the gimbals")),
            ("weapons.settings.use_lag_pips", "no", "Lead or lag pips", ("v_weapon_pip_set_lag", "Lag pips")),
            // Decoupled on means coupled off.
            ("vehicle.state.flight.settings.ifcs_coupled", "yes", "Coupled mode", ("v_ifcs_vector_decoupling_on", "Coupled mode off")),
            ("vehicle.state.flight.settings.ifcs_g_safe", "yes", "G-safe", ("v_ifcs_gsafe_off", "G-safe off")),
        ] { assert_eq!(now(path, value, press), will) }
    }

    #[test]
    fn the_helmet_waits_for_the_player_unless_there_is_air() {
        let mut values = vec![None; drawers::ITEMS.len()];
        let mut asks = |air: Option<&str>, press: &str| { values[drawers::item("actor.environment.breathable_atmosphere").unwrap()] = air.map(str::to_string); named(press).needs_asking(&values).is_some() };
        assert_eq!([Some("yes"), Some("no"), None, Some("")].map(|air| asks(air, "Helmet on or off")), [false, true, true, true]);
        assert!(!asks(Some("no"), "Self-destruct") && !asks(None, "Flashlight"));
        assert!(named("Helmet on or off").needs_asking(&[]).is_some());
        assert_eq!((ACTIONS[HELMET].name, named("Helmet on or off").action()), ("Helmet", HELMET));
    }

    #[test]
    fn every_key_is_one_of_the_game_and_none_that_is_never_possible() {
        let mut seen = std::collections::HashSet::new();
        for key in &KEYS {
            assert!(seen.insert(key.name) && ACTIONS.get(key.right).is_some(), "{}", key.name);
            assert!(key.path.is_empty() || drawers::item(key.path).is_some(), "{} looks at {}, which is not there", key.name, key.path);
            assert_eq!(key.path.is_empty(), key.ways.iter().all(Option::is_none), "{}", key.name);
            for (when, _) in key.ways.iter().flatten() { assert!(when.iter().all(|word| word.is_empty() || crate::readout::WORDS.contains(word)), "{}", key.name) }
            // Without the game's word it does not say which way it goes.
            assert!(key.path.is_empty() || key.else_.1 == key.name && !key.name.ends_with(" on") && !key.name.ends_with(" off"), "{}", key.name);
            for (action, words) in key.ways.iter().flatten().map(|(_, way)| *way).chain([key.else_]) {
                assert!(!words.is_empty() && action.len() < 128);
                let taboo = ["eject", "exit", "jettison", "mobiglas", "starmap", "inventory", "foip", "headtrack", "hmd"];
                assert!(!taboo.iter().any(|word| action.contains(word)), "{action}");
                assert!(action == "v_self_destruct" || !action.contains("destruct"));
            }
        }
        // All that the game offered on 2026-12-30 is here, or left out on purpose.
        let keys: std::collections::HashSet<&str> = KEYS.iter().flat_map(|key| key.ways.iter().flatten().map(|(_, way)| way.0).chain([key.else_.0])).collect();
        let game: std::collections::HashSet<&str> = include_str!("../tests/data/actions.txt").lines().collect();
        let never = ["foip_cyclechannel", "foip_viewownplayer", "headtrack_enabled", "headtrack_recenter_device", "hmd_recenter", "hmd_theater_mode_toggle", "hmd_toggle", "mobiglas", "pc_pit_inventory", "v_eject", "v_emergency_exit", "v_jettison_volatile_cargo", "v_starmap"];
        // For these there is another key that does the same, and the telemetry does not say which of the two it would be.
        let same = ["v_flight_advanced_hud_off", "v_flight_advanced_hud_on", "v_ifcs_command_off", "v_ifcs_command_on", "v_toggle_all_portlocks"];
        let mut left: Vec<&str> = game.difference(&keys).copied().collect();
        let mut meant = [&never[..], &same].concat();
        (left.sort(), meant.sort());
        assert_eq!((left, keys.difference(&game).count()), (meant, 0));
        assert_eq!((0..ACTIONS.len()).filter(|at| !KEYS.iter().any(|key| key.right == *at)).count(), 0);
        assert_eq!((Press::DESTRUCT.name(), Press::DESTRUCT.action(), Press::GEAR.name(), Press::LIGHTS.name()), ("Self-destruct", 6, "Landing gear", "Lights"));
        assert!(Press::try_from(KEYS.len() as u8).is_err() && serde_json::from_str::<Press>("200").is_err());
        assert_eq!(serde_json::from_str::<Press>("7").unwrap(), Press::DESTRUCT);
    }
}

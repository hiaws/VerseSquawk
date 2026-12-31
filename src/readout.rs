//! Everything that the game's telemetry says at the moment, for the player's own window: also what no
//! net sends by itself, such as the money. It is read while the player has that list open, and for the friends to whom
//! they give more than the standard, see `drawers`. All else that is sent comes from `sighting::words`.
//!
//! The names are those of the Star Citizen SDK 5.0.4. tools/fields.py makes the file from it.
use crate::sighting::{fields, Value};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Names {
    /// The fields of each message by their number: the name, and what it is.
    messages: HashMap<String, BTreeMap<u64, (String, String)>>,
    states: HashMap<String, HashMap<u64, String>>,
}

static NAMES: LazyLock<Names> = LazyLock::new(|| serde_json::from_str(include_str!("fields.json")).expect("the file is part of the program"));

/// The words that a value can be, in an order that is the same in every program of this version.
pub static WORDS: LazyLock<Vec<&str>> = LazyLock::new(|| {
    let mut all: Vec<&str> = NAMES.states.values().flat_map(HashMap::values).map(String::as_str).chain(["yes", "no", "on", "off", "not available", "none"]).collect();
    all.sort();
    all.dedup();
    all
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Such as "vehicle.state.name".
    pub path: String,
    /// None if the game does not say it now.
    pub value: Option<String>,
}

/// All of a frame, in the order of the SDK. What is missing in the frame is there without a value.
pub fn rows(frame: Option<&[u8]>) -> Vec<Row> {
    let mut all = Vec::new();
    message("TelemetryStreamResponse", frame, "", &mut all);
    all
}

/// Under which names in a message to the others this value goes out, if the net and the player's choice
/// have them. Whether they do shows in the message. "shard" is no part of it: only a key made from it is used.
pub fn sent_as(path: &str) -> &'static [&'static str] {
    match path.split('[').next().unwrap_or(path) {
        "vehicle.state.name" => &["ship"],
        "actor.state.player_name" => &["handle"],
        "actor.state.location.hierarchy" => &["place"],
        "game.state" | "actor.state.locomotion" | "vehicle.state.type" | "vehicle.state.flight.state.is_landed" | "vehicle.state.quantum_travel.state" | "events.events" => &["status"],
        "actor.vitals.health" => &["condition.hp", "condition.alert"],
        "actor.state.crew_role" => &["condition.role"],
        "vehicle.state.annunciators.hit" | "vehicle.state.annunciators.misl" => &["condition.alert"],
        "vehicle.state.health" => &["condition.craft.hull", "condition.alert"],
        "vehicle.state.shields.level" | "vehicle.state.shields.faces" => &["condition.craft.shields", "condition.alert"],
        "vehicle.state.flight.instruments.hydrogen_fuel" => &["condition.craft.hydrogen"],
        "vehicle.state.flight.instruments.quantum_fuel" => &["condition.craft.quantum"],
        "vehicle.state.master_mode.mode" => &["condition.craft.mode"],
        "weapons.countermeasures" | "weapons.countermeasures.amount" | "weapons.countermeasures.type" => &["condition.craft.decoys", "condition.craft.noise"],
        "vehicle.state.annunciators.pwr" | "vehicle.state.annunciators.wpn" | "vehicle.state.annunciators.thr" | "vehicle.state.annunciators.shld"
            | "vehicle.state.annunciators.cool" | "vehicle.state.annunciators.qdrv" | "vehicle.state.annunciators.radr" => &["condition.craft.warnings"],
        "vehicle.state.quantum_travel.destination" => &["condition.craft.destination"],
        "vehicle.state.quantum_travel.eta_seconds" => &["condition.craft.eta_s"],
        "game.debug.shard_id" => &["shard"],
        _ => &[],
    }
}

fn message(kind: &str, data: Option<&[u8]>, before: &str, all: &mut Vec<Row>) {
    let mut found = all_of(data);
    for (n, (name, what)) in &NAMES.messages[kind] {
        let path = if before.is_empty() { name.clone() } else { format!("{before}.{name}") };
        let (many, maybe, what) = (what.starts_with('+'), what.starts_with('?'), what.trim_start_matches(['+', '?']));
        let values = found.remove(n).unwrap_or_default();
        if !NAMES.messages.contains_key(what) {
            let value = match values.last() {
                Some(_) if many => Some(values.iter().flat_map(|value| list(value, what)).collect::<Vec<_>>().join(", ")),
                Some(value) => one(value, what),
                // The format leaves out zeros. So a missing one is a zero, if the rest of the message is there.
                None => data.filter(|_| !many && !maybe).and_then(|_| one(&if what == "string" { Value::Bytes(b"") } else { Value::Number(0) }, what)),
            };
            all.push(Row { path, value: value.filter(|value| !value.is_empty()) });
        } else if matches!(what, "Gauge" | "Availability" | "LocationName" | "GameEvent") {
            let said: Vec<String> = values.iter().filter_map(|value| short(value, what)).collect();
            all.push(Row { path, value: Some(said.join(if what == "LocationName" { " > " } else { ", " })).filter(|said| !said.is_empty()) });
        } else if many {
            if values.is_empty() { all.push(Row { path: path.clone(), value: None }) }
            for (at, value) in values.iter().enumerate() { message(what, bytes(value), &format!("{path}[{}]", at + 1), all) }
        } else {
            message(what, values.last().and_then(bytes), &path, all);
        }
    }
}

/// The values of a message by the number of their field. A message that cannot be read has none.
fn all_of(data: Option<&[u8]>) -> HashMap<u64, Vec<Value<'_>>> {
    let mut found: HashMap<u64, Vec<Value>> = HashMap::new();
    if data.is_some_and(|data| fields(data, |n, value| { found.entry(n).or_default().push(value); Some(()) }).is_none()) { found.clear() }
    found
}

fn bytes<'a>(value: &Value<'a>) -> Option<&'a [u8]> {
    match value { Value::Bytes(data) => Some(data), _ => None }
}

/// Small messages that are easier to read as one value.
fn short(value: &Value, what: &str) -> Option<String> {
    let found = all_of(Some(bytes(value)?));
    let get = |n: u64| found.get(&n).and_then(|values| values.last());
    let float = |n| match get(n) { Some(Value::Float(value)) => *value, _ => 0.0 };
    let on = |n| matches!(get(n), Some(Value::Number(1..)));
    match what {
        "Gauge" => Some(format!("{} / {}", number(float(1).into()), number(float(2).into()))),
        "Availability" => Some(if !on(1) { "not available" } else if on(2) { "on" } else { "off" }.into()),
        "LocationName" => one(get(2).or(get(1))?, "string"),
        _ => one(get(1)?, "GameEventType"),
    }
}

fn one(value: &Value, what: &str) -> Option<String> {
    match (value, what) {
        (Value::Float(value), _) => Some(number((*value).into())),
        (Value::Double(value), _) => Some(number(*value)),
        (Value::Number(value), "bool") => Some(if *value == 0 { "no" } else { "yes" }.into()),
        (Value::Number(value), "int32" | "int64") => Some((*value as i64).to_string()),
        (Value::Number(value), "uint32" | "uint64" | "float" | "double") => Some(value.to_string()),
        (Value::Number(0), _) => None,
        (Value::Number(value), _) => Some(NAMES.states.get(what).and_then(|names| names.get(value)).cloned().unwrap_or_else(|| format!("unknown ({value})"))),
        // A name from the game. The page shows it as text.
        (Value::Bytes(text), _) => Some(crate::model::tidy(&String::from_utf8_lossy(text), 200)),
    }
}

/// Many numbers can come as one piece.
fn list(value: &Value, what: &str) -> Vec<String> {
    match (value, what) {
        (Value::Bytes(packed), "float") => packed.chunks_exact(4).map(|b| number(f32::from_le_bytes([b[0], b[1], b[2], b[3]]).into())).collect(),
        _ => one(value, what).into_iter().collect(),
    }
}

/// The game says "none" with the largest number there is.
fn number(value: f64) -> String {
    if !value.is_finite() || value.abs() >= f64::from(f32::MAX) { return "none".into() }
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Alert, Beacon, Condition, Craft, Mode, Role, Status, System};

    fn part(n: u8, body: &[u8]) -> Vec<u8> {
        [&[n << 3 | 2, body.len() as u8], body].concat()
    }

    #[test]
    fn the_list_is_complete_and_says_what_is_missing() {
        let empty = rows(None);
        assert!(empty.len() > 130 && empty.iter().all(|row| row.value.is_none()), "{}", empty.len());
        let gauge = [&[1 << 3 | 5][..], &82f32.to_le_bytes(), &[2 << 3 | 5], &100f32.to_le_bytes()].concat();
        let place = |name: &[u8]| part(1, &part(2, name));
        let state = [vec![1 << 3, 3, 4 << 3, 99], part(6, &[place(b"Stanton"), place(b"Hurston")].concat()), part(9, b"Ada_L")].concat();
        let actor = [part(1, &part(1, &gauge)), part(2, &state)].concat();
        let weapons = [part(5, &[1 << 3, 1, 2 << 3, 25]), part(5, &[1 << 3, 2, 2 << 3, 10])].concat();
        let full = rows(Some(&[part(4, &weapons), part(6, &actor)].concat()));
        let get = |path: &str| full.iter().find(|row| row.path == path).unwrap_or_else(|| panic!("{path}")).value.as_deref();
        assert_eq!(get("actor.vitals.health"), Some("82 / 100"));
        assert_eq!(get("actor.state.locomotion"), Some("seated"));
        assert_eq!(get("actor.state.uec_balance"), Some("99"));
        assert_eq!(get("actor.state.location.hierarchy"), Some("Stanton > Hurston"));
        assert_eq!(get("actor.state.crime_stat"), Some("0"), "left out by the format, and still known");
        assert_eq!((get("actor.state.crew_role"), get("actor.vitals.hunger"), get("vehicle.state.name")), (None, None, None));
        assert_eq!((get("weapons.countermeasures[2].type"), get("weapons.countermeasures[2].amount")), (Some("noise"), Some("10")));
        assert_eq!(number(f64::from(f32::MAX)), "none");
    }

    #[test]
    fn everything_that_can_be_sent_is_marked() {
        let craft = Craft { hull: Some(1), shields: vec![1], hydrogen: Some(1), quantum: Some(1), mode: Some(Mode::Nav), decoys: Some(1), noise: Some(1), warnings: vec![System::Power], destination: Some("a".into()), eta_s: Some(1) };
        let condition = Condition { hp: Some(1), role: Some(Role::Pilot), alert: Some(Alert::Fire), craft: Some(craft) };
        let beacon = Beacon { callsign: "a".into(), handle: Some("a".into()), ship: Some("a".into()), place: Some("a".into()), status: Some(Status::Flying), condition: Some(condition), intent: None, shard: None, squad: None };
        fn names(value: &serde_json::Value, before: &str, all: &mut Vec<String>) {
            match value {
                serde_json::Value::Object(parts) => parts.iter().for_each(|(name, value)| names(value, &format!("{before}{name}."), all)),
                _ => all.push(before.trim_end_matches('.').into()),
            }
        }
        let mut sent = Vec::new();
        names(&serde_json::to_value(beacon).unwrap(), "", &mut sent);
        let listed: Vec<&str> = rows(None).iter().flat_map(|row| sent_as(&row.path)).copied().collect();
        for name in sent {
            assert!(name == "callsign" || listed.contains(&name.as_str()), "{name} is sent, and the list does not say so");
        }
        assert!(listed.iter().filter(|name| **name == "status").count() == 6 && listed.contains(&"shard"));
    }

    #[test]
    fn a_broken_frame_does_no_harm() {
        let whole = part(6, &part(2, &part(9, b"Ada_L")));
        for end in 0..whole.len() { rows(Some(&whole[..end])); }
        rows(Some(b"\xff\xff\xff"));
    }
}

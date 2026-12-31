//! Every player on the net in the shape of the game's own telemetry, so that a program which reads
//! that can read this:
//!
//!   GET http://127.0.0.1:2952/v1/telemetry
//!   { "<temporary id>": { "vehicle": { "state": { "name": "Drake Cutlass Black", ...
//!
//! The names are those of TelemetryStreamResponse in the Star Citizen SDK 5.0.4. What a player does
//! not send is null, and "..._UNSPECIFIED" where the game has named states. So "no" always means no.
//! A part such as `vehicle` is null when nothing of it was sent, as the game leaves it out as well.
//! `transponder` is not in the game's telemetry: it holds what only this program knows.
use crate::codes::Key;
use crate::model::{Beacon, Mode, Net, Role, Status};
use data_encoding::BASE64URL_NOPAD;
use serde_json::{json, Map, Value};
use std::sync::LazyLock;

/// All fields of a frame, with nothing in them. tools/shape.py makes the file from the SDK.
static EMPTY: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("telemetry.json")).expect("the file is part of the program"));

/// What this program knows about a player besides the message.
pub struct About<'a> {
    pub me: bool,
    /// Made up, see `demo`.
    pub demo: bool,
    /// What the screen shows for them.
    pub name: &'a str,
    /// The name that the player gave this friend.
    pub friend: Option<&'a str>,
    /// Whether they are in the player's squad.
    pub group: bool,
    /// On which nets they are heard.
    pub nets: &'a [Net],
    pub age_s: u64,
    pub late_s: u64,
    pub lost: bool,
}

pub fn frame(beacon: &Beacon, about: &About) -> Value {
    let mut frame = EMPTY.clone();
    let mut sent: Vec<&str> = Vec::new();
    let mut set = |path: &'static str, value: Value| {
        if value.is_null() { return }
        // A name that is not in the game's telemetry would show in the test.
        let Some(place) = frame.pointer_mut(path) else { return debug_assert!(false, "{path}") };
        *place = value;
        sent.extend(path.split('/').nth(1));
    };
    let ratio = |percent: Option<u8>| percent.map(|p| f64::from(p) / 100.0);

    if beacon.status.is_some_and(|s| !matches!(s, Status::NotInGame | Status::NoSignal | Status::Unknown)) {
        set("/game/state", json!("GAME_STATE_IN_GAME"));
    }
    match beacon.status {
        Some(Status::OnFoot) => set("/actor/state/locomotion", json!("ACTOR_LOCOMOTION_STATE_ON_FOOT")),
        Some(Status::Eva) => set("/actor/state/locomotion", json!("ACTOR_LOCOMOTION_STATE_EVA")),
        Some(Status::Seated) => set("/actor/state/locomotion", json!("ACTOR_LOCOMOTION_STATE_SEATED")),
        Some(Status::Landed) => set("/vehicle/state/flight/state/is_landed", json!(true)),
        Some(Status::Flying) => {
            set("/vehicle/state/type", json!("VEHICLE_TYPE_SPACESHIP"));
            set("/vehicle/state/flight/state/is_landed", json!(false));
        }
        Some(Status::Quantum) => set("/vehicle/state/quantum_travel/state", json!("QUANTUM_TRAVEL_STATE_TRAVELING")),
        _ => {}
    }
    set("/actor/state/player_name", json!(beacon.handle));
    set("/vehicle/state/name", json!(beacon.ship));
    if let Some(place) = &beacon.place {
        set("/actor/state/location/hierarchy", place.split(" > ").map(|name| json!({ "id": null, "display_name": name })).collect());
    }
    if let Some(condition) = &beacon.condition {
        // The message has it in percent of the most that this player can have.
        if let Some(hp) = condition.hp {
            set("/actor/vitals/health/current", json!(hp));
            set("/actor/vitals/health/max", json!(100));
        }
        set("/actor/state/crew_role", match condition.role {
            Some(Role::Pilot) => json!("ACTOR_CREW_ROLE_PILOT"),
            Some(Role::Gunner) => json!("ACTOR_CREW_ROLE_GUNNER"),
            Some(Role::Crew) => json!("ACTOR_CREW_ROLE_CREW"),
            _ => Value::Null,
        });
        if let Some(craft) = &condition.craft {
            set("/vehicle/state/health", json!(ratio(craft.hull)));
            if !craft.shields.is_empty() {
                let faces: Vec<f64> = craft.shields.iter().map(|face| f64::from(*face) / 100.0).collect();
                // The overall level is not sent. This is the mean of the sides.
                let mean = faces.iter().sum::<f64>() / faces.len() as f64;
                set("/vehicle/state/shields/level", json!((mean * 100.0).round() / 100.0));
                set("/vehicle/state/shields/faces", json!(faces));
            }
            set("/vehicle/state/flight/instruments/hydrogen_fuel", json!(ratio(craft.hydrogen)));
            set("/vehicle/state/flight/instruments/quantum_fuel", json!(ratio(craft.quantum)));
            set("/vehicle/state/master_mode/mode", match craft.mode {
                Some(Mode::Nav) => json!("VEHICLE_MASTER_MODE_NAVIGATION"),
                Some(Mode::Scm) => json!("VEHICLE_MASTER_MODE_SCM"),
                Some(Mode::Stealth) => json!("VEHICLE_MASTER_MODE_STEALTH"),
                _ => Value::Null,
            });
            let stock: Vec<Value> = [("DECOY", craft.decoys), ("NOISE", craft.noise)].into_iter()
                .filter_map(|(kind, amount)| Some(json!({ "type": format!("COUNTERMEASURE_TYPE_{kind}"), "amount": amount? }))).collect();
            if !stock.is_empty() {
                set("/weapons/countermeasures", json!(stock));
            }
            set("/vehicle/state/quantum_travel/destination/display_name", json!(craft.destination));
            set("/vehicle/state/quantum_travel/eta_seconds", json!(craft.eta_s));
        }
    }

    for part in ["vehicle", "weapons", "events", "actor", "force_feedback", "turret"] {
        if !sent.contains(&part) {
            frame[part] = Value::Null;
        }
    }
    let condition = beacon.condition.as_ref();
    frame["transponder"] = json!({
        "callsign": Some(&beacon.callsign).filter(|callsign| !callsign.is_empty()),
        "name": about.name,
        "handle": beacon.handle,
        "me": about.me,
        "demo": about.demo,
        // Two facts that do not depend on each other. A net that comes later needs no new meaning.
        "friend": about.friend.is_some(),
        "friend_name": about.friend,
        "group": about.group,
        "squad": beacon.squad,
        "nets": about.nets,
        "age_s": about.age_s,
        "late_s": about.late_s,
        "lost": about.lost,
        "status": beacon.status,
        // What the player has set by hand, not the game.
        "intent": beacon.intent,
        // Neither is an official state: the game has no value for "in combat".
        "alert": condition.and_then(|c| c.alert),
        "warnings": condition.and_then(|c| c.craft.as_ref()).map(|craft| &craft.warnings),
    });
    frame
}

/// All players by their temporary id.
pub fn frames<'a>(players: impl Iterator<Item = (&'a Key, &'a Beacon, About<'a>)>) -> Value {
    Value::Object(players.map(|(id, beacon, about)| (BASE64URL_NOPAD.encode(id), frame(beacon, &about))).collect::<Map<_, _>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Condition, Craft};

    const ABOUT: About = About { name: "Ada", me: false, demo: false, friend: None, group: true, nets: &[Net::Tacnet], age_s: 1, late_s: 0, lost: false };

    #[test]
    fn has_the_names_of_the_game_and_never_claims_what_was_not_sent() {
        let craft = Craft { hull: Some(90), shields: vec![100, 50], hydrogen: Some(0), quantum: Some(40), mode: Some(Mode::Scm), decoys: Some(8), destination: Some("Crusader".into()), eta_s: Some(30), ..Craft::default() };
        let full = Beacon {
            callsign: "Ada".into(), handle: Some("Ada_L".into()), ship: Some("Drake Cutlass Black".into()), place: Some("Stanton > Hurston".into()), status: Some(Status::Flying),
            condition: Some(Condition { hp: Some(87), role: Some(Role::Pilot), alert: None, craft: Some(craft) }),
            intent: None,
            shard: None,
            squad: None,
        };
        let f = frame(&full, &ABOUT);
        for (path, value) in [
            ("/transponder/callsign", json!("Ada")), ("/transponder/handle", json!("Ada_L")), ("/actor/state/player_name", json!("Ada_L")), ("/vehicle/state/name", json!("Drake Cutlass Black")),
            ("/actor/state/location/hierarchy/1/display_name", json!("Hurston")), ("/actor/vitals/health/current", json!(87)), ("/vehicle/state/health", json!(0.9)), ("/vehicle/state/shields/level", json!(0.75)),
            ("/vehicle/state/flight/instruments/hydrogen_fuel", json!(0.0)), ("/vehicle/state/flight/state/is_landed", json!(false)), ("/vehicle/state/quantum_travel/destination/display_name", json!("Crusader")), ("/weapons/countermeasures/0/amount", json!(8)),
            // never sent
            ("/actor/state/uec_balance", Value::Null), ("/actor/state/crime_stat", Value::Null), ("/vehicle/state/class_name", Value::Null), ("/vehicle/state/flight/instruments/speed", Value::Null), ("/turret", Value::Null), ("/events", Value::Null),
            ("/vehicle/state/annunciators/hit", json!("ANNUNCIATOR_STATE_UNSPECIFIED")),
        ] {
            assert_eq!(f.pointer(path), Some(&value), "{path}");
        }
        for status in [Status::OnFoot, Status::Eva, Status::Seated, Status::Driving, Status::Landed, Status::Quantum, Status::Dead, Status::NoSignal] {
            frame(&Beacon { status: Some(status), ..full.clone() }, &ABOUT); // every name is one of the game's
        }
        // Only a handle, as for a friend on the IFF net.
        let f = frame(&Beacon { handle: Some("Bob".into()), ..Beacon::default() }, &ABOUT);
        assert!(f["vehicle"].is_null() && f["weapons"].is_null() && f["transponder"]["callsign"].is_null());
        assert_eq!((&f["actor"]["state"]["player_name"], &f["game"]["state"]), (&json!("Bob"), &json!("GAME_STATE_UNSPECIFIED")));
    }
}

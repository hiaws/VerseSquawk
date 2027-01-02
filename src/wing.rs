//! What the squads of a wing do: an icon for each, from a fixed list, so nobody can send a text or a picture with it.
//! There is one table for the whole wing, and every state that is sent has it. So who comes later knows it at once, and
//! no message is needed for it.
use crate::model::Team;
use crate::places;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The order is the format, and 0 is none. New ones only ever come at the end, and there is room for 31.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mixed = 1,
    LightFighters,
    HeavyFighters,
    Bombers,
    Gunships,
    Capital,
    OnFoot,
    Vehicles,
    Boarding,
    Snipers,
    Dropships,
    Turrets,
    Industry,
    Mining,
    Salvage,
    Cargo,
    Trading,
    Exploring,
    Support,
    Medical,
    Repair,
    Scouts,
    Escort,
    Command,
}

impl Kind {
    pub const ALL: [Kind; 24] = [
        Kind::Mixed, Kind::LightFighters, Kind::HeavyFighters, Kind::Bombers, Kind::Gunships, Kind::Capital,
        Kind::OnFoot, Kind::Vehicles, Kind::Boarding, Kind::Snipers, Kind::Dropships, Kind::Turrets,
        Kind::Industry, Kind::Mining, Kind::Salvage, Kind::Cargo, Kind::Trading, Kind::Exploring,
        Kind::Support, Kind::Medical, Kind::Repair, Kind::Scouts, Kind::Escort, Kind::Command,
    ];
}

/// How long it is in a state.
pub const SIGNS: usize = 1 + 7;
const BITS: usize = 5;

/// The icons of all squads, by their numbers. One that only a newer version knows is kept and passed on, and not shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Signs {
    /// Goes up with every change, and after 255 comes 1. 0 is a table that knows nothing yet.
    version: u8,
    of: [u8; Team::ALL.len()],
}

/// Where everybody is to meet: one of the known places, or none. Who leads sets it, or an officer. Nobody else is believed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rally {
    /// As in `Signs`.
    version: u8,
    at: Option<&'static str>,
}

impl Rally {
    /// None if this is not a place from the table.
    pub fn read(version: u8, at: Option<&str>) -> Option<Rally> {
        Some(Rally { version, at: match at { Some(at) => Some(places::spot(at)?), None => None } })
    }

    pub fn set(&mut self, at: Option<&'static str>) {
        *self = Rally { version: self.version.checked_add(1).unwrap_or(1), at };
    }

    /// As with the icons. Whoever has just come has none, and takes what there is.
    pub fn hear(&mut self, other: Rally) -> bool {
        let newer = match (self.version, other.version) {
            (_, 0) => false,
            (0, _) => true,
            (mine, theirs) if mine == theirs => other.at > self.at,
            (mine, theirs) => theirs.wrapping_sub(mine) < 128,
        };
        if newer { *self = other }
        newer
    }

    pub fn version(&self) -> u8 {
        self.version
    }

    pub fn at(&self) -> Option<&'static str> {
        self.at
    }
}

/// For the API and the window: the system and the name.
impl Serialize for Rally {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.at.and_then(|at| at.split_once(',')).map(|(system, name)| BTreeMap::from([("system", system), ("name", name)])).serialize(to)
    }
}

impl Signs {
    pub fn set(&mut self, squad: Team, kind: Option<Kind>) {
        self.of[squad as usize - 1] = kind.map_or(0, |kind| kind as u8);
        self.version = self.version.checked_add(1).unwrap_or(1);
    }

    /// Takes over what somebody else has, if it is newer. Of two with the same number, all take the same one. The
    /// numbers go round, so nobody can send one after which nothing could be changed any more.
    pub fn hear(&mut self, other: Signs) -> bool {
        let newer = match (self.version, other.version) {
            (_, 0) => false,
            (0, _) => true,
            (mine, theirs) if mine == theirs => other.of > self.of,
            (mine, theirs) => theirs.wrapping_sub(mine) < 128,
        };
        if newer { *self = other }
        newer
    }

    pub fn write(&self) -> [u8; SIGNS] {
        let all = self.of.iter().enumerate().fold(0u64, |all, (at, kind)| all | u64::from(*kind) << (at * BITS));
        let mut bytes = all.to_be_bytes();
        bytes[0] = self.version; // ten times five bits leave it free
        bytes
    }

    pub fn read(mut bytes: [u8; SIGNS]) -> Signs {
        let version = std::mem::take(&mut bytes[0]);
        let all = u64::from_be_bytes(bytes);
        Signs { version, of: std::array::from_fn(|at| (all >> (at * BITS)) as u8 & 31) }
    }

    /// For the window and the API.
    pub fn all(&self) -> BTreeMap<Team, Kind> {
        Team::ALL.into_iter().zip(self.of).filter_map(|(squad, kind)| Some((squad, *Kind::ALL.get(usize::from(kind).checked_sub(1)?)?))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rally_point_is_a_known_place_and_the_newest_counts() {
        let (yela, orison) = (Some("stanton,Yela"), Some("stanton,Orison"));
        assert_eq!((Rally::read(1, Some("stanton,My house")), Rally::read(1, Some("Yela"))), (None, None));
        let (mut ada, mut bob) = (Rally::default(), Rally::default());
        assert_eq!(serde_json::to_value(ada).unwrap(), serde_json::Value::Null);
        ada.set(yela);
        assert!(bob.hear(Rally::read(ada.version(), ada.at()).unwrap()) && bob == ada && !bob.hear(ada) && !bob.hear(Rally::default()));
        assert_eq!(serde_json::to_value(bob).unwrap(), serde_json::json!({ "system": "stanton", "name": "Yela" }));
        // Both at once: all take the same one.
        (ada.set(orison), bob.set(yela));
        let (a, b) = (ada, bob);
        (ada.hear(b), bob.hear(a));
        assert_eq!((ada, ada.at()), (bob, yela));
        ada.set(None);
        assert!(bob.hear(ada) && bob.at().is_none());
        for _ in 0..600 { ada.set(yela); assert!(bob.hear(ada), "the numbers go round"); }
    }

    /// The window has the same squads and icons with the same words.
    #[test]
    fn the_window_knows_every_squad_and_icon() {
        let (page, status) = (include_str!("window/wing.js"), include_str!("window/status.js"));
        let word = |value: serde_json::Value| value.as_str().unwrap().to_string();
        for squad in Team::ALL { assert!(page.contains(&format!("'{}'", word(serde_json::to_value(squad).unwrap())))) }
        for kind in Kind::ALL {
            let word = word(serde_json::to_value(kind).unwrap());
            assert!(page.contains(&format!("{word}: word('")) && [page, status].iter().any(|page| page.contains(&format!("{word}: 'M")) || page.contains(&format!("{word}: ICONS."))), "{word}");
        }
    }

    #[test]
    fn the_newest_table_reaches_everybody() {
        assert!(Kind::ALL.iter().enumerate().all(|(at, kind)| *kind as usize == at + 1));
        let mut ada = Signs::default();
        for (at, squad) in Team::ALL.into_iter().enumerate() { ada.set(squad, Some(Kind::ALL[at * 2 + 1])) }
        assert_eq!((Signs::read(ada.write()), ada.all().len(), ada.all()[&Team::Juliett]), (ada, 10, Kind::Medical));
        assert_eq!((Signs::read([0; SIGNS]), Signs::default().all().len()), (Signs::default(), 0));
        // Who comes later takes it, and has nothing to say about it before.
        let mut bob = Signs::default();
        assert!(!ada.hear(bob) && bob.hear(ada) && bob == ada && !bob.hear(ada));
        bob.set(Team::Alpha, None);
        assert!(ada.hear(bob) && !ada.all().contains_key(&Team::Alpha));
        // Both at once: they end with the same.
        (ada.set(Team::Bravo, Some(Kind::Mixed)), bob.set(Team::Bravo, Some(Kind::Command)));
        let (a, b) = (ada, bob);
        (ada.hear(b), bob.hear(a));
        assert_eq!(ada, bob);
        // It goes on after any number, also after the highest one.
        for _ in 0..600 {
            ada.set(Team::Golf, Some(Kind::Mining));
            assert!(ada.version != 0 && bob.hear(ada) && !ada.hear(Signs { version: ada.version.wrapping_sub(1).max(1), ..Signs::default() }) || ada.version < 3);
            bob = ada;
        }
        let newer = Signs { version: 1, of: [31; 10] };
        assert!(newer.all().is_empty() && Signs::read(newer.write()) == newer);
    }
}

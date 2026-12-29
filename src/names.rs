//! Whether two callsigns look the same. Nobody owns a callsign, so anybody can take that of a friend. The
//! program cannot forbid it, but it can say so.
use crate::model::{cut, tidy, MAX_CALLSIGN, MAX_CALLSIGN_BYTES};
use std::collections::HashMap;

/// What the program itself says in its log, such as "You took Ada out of the squad".
const OURS: [&str; 3] = ["You", "Friend", "Server"];

pub const NO_CALLSIGN: &str = "This callsign cannot be used. It needs at least one letter or number, and \"You\", \"Friend\" and \"Server\" are taken by the program itself.";

/// A name for somebody, or nothing if there is no letter and no number in it.
pub fn named(name: &str) -> String {
    Some(tidy(name, MAX_CALLSIGN)).filter(|name| name.contains(char::is_alphanumeric)).unwrap_or_default()
}

/// A callsign as it is sent and shown. Nothing if it cannot be one: then this player has no name.
pub fn callsign(name: &str) -> String {
    let name = cut(&named(name), MAX_CALLSIGN_BYTES);
    let look = Look::new(&name);
    if OURS.iter().any(|ours| Look::new(ours).alike(&look).is_some()) { String::new() } else { name }
}

/// Letters of other alphabets that look like ours.
const TWINS: [(&str, char); 24] = [
    ("аαɑạ", 'a'), ("вβ", 'b'), ("сϲ", 'c'), ("ԁ", 'd'), ("еεєё", 'e'), ("һнη", 'h'), ("іιїįı", 'i'), ("јϳ", 'j'), ("кκ", 'k'), ("ӏ", 'i'), ("мμ", 'm'), ("ո", 'n'),
    ("оοօøσ", 'o'), ("рρ", 'p'), ("ԛ", 'q'), ("гг", 'r'), ("ѕ", 's'), ("тτ", 't'), ("υս", 'u'), ("ѵν", 'v'), ("ѡωԝ", 'w'), ("хχ", 'x'), ("уγү", 'y'), ("ᴢ", 'z'),
];

/// The accents that the common letters of Europe have.
const ACCENTS: [(&str, char); 8] = [("àáâãäåāă", 'a'), ("çćč", 'c'), ("èéêëēė", 'e'), ("ìíîïī", 'i'), ("ñńň", 'n'), ("òóôõöō", 'o'), ("ùúûüū", 'u'), ("ýÿ", 'y')];

/// What is left of a name if one only looks at it quickly. Empty if there is no letter and no digit in it.
fn shape(name: &str) -> String {
    // Full-width letters are the usual ones at another place.
    let wide = |c: char| if ('\u{ff01}'..='\u{ff5e}').contains(&c) { char::from_u32(c as u32 - 0xfee0).unwrap_or(c) } else { c };
    let letters: Vec<char> = tidy(name, 200).chars().map(wide).flat_map(char::to_lowercase).filter(|c| c.is_alphanumeric()).collect();
    let number = letters.iter().rposition(|c| !c.is_ascii_digit()).map_or(0, |at| at + 1);
    let mut shape = String::new();
    for (at, c) in letters.into_iter().enumerate() {
        let known = |table: &[(&str, char)]| table.iter().find(|(twins, _)| twins.contains(c)).map(|(_, plain)| *plain);
        let plain = match known(&TWINS).or_else(|| known(&ACCENTS)).unwrap_or(c) { '0' => 'o', '1' | 'l' => 'i', '3' => 'e', '4' => 'a', '5' => 's', '7' => 't', '8' => 'b', c => c };
        // Rook, Roook and R00k. But Echo 11 is somebody else than Echo 1.
        if at < number && shape.ends_with(plain) { continue }
        shape.push(plain);
    }
    shape.replace("rn", "m").replace("vv", "w")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Likeness {
    Same,
    Similar,
}

/// A name, ready to be compared with many others.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Look {
    name: String,
    shape: String,
}

impl Look {
    pub fn new(name: &str) -> Look {
        Look { name: name.trim().to_lowercase(), shape: shape(name) }
    }

    /// Two names with the same one are alike. None for no name.
    fn key(&self) -> Option<&str> {
        [&self.shape, &self.name].into_iter().find(|key| !key.is_empty()).map(String::as_str)
    }

    pub fn alike(&self, other: &Look) -> Option<Likeness> {
        if self.name.is_empty() || other.name.is_empty() {
            None
        } else if self.name == other.name {
            Some(Likeness::Same)
        } else {
            (self.shape == other.shape && !self.shape.is_empty()).then_some(Likeness::Similar)
        }
    }
}

/// The names on the screen. Each is there only once, so that the player and the log can tell people apart.
#[derive(Default)]
pub struct Taken {
    /// For each look who has it, and with which number to go on.
    names: HashMap<String, (Option<String>, u32)>,
}

impl Taken {
    /// `owner` is for a friend, who can have the same name in the list and as a callsign.
    pub fn take(&mut self, look: &Look, owner: Option<&str>) {
        if let Some(key) = look.key() {
            self.names.entry(key.into()).or_insert((owner.map(String::from), 2));
        }
    }

    pub fn is_free(&self, look: &Look, owner: Option<&str>) -> bool {
        look.key().and_then(|key| self.names.get(key)).is_none_or(|(by, _)| owner.is_some() && by.as_deref() == owner)
    }

    /// The name with the first number that is free, or the one from before if that still is.
    pub fn name(&mut self, name: &str, look: &Look, before: Option<&str>) -> String {
        let numbered = |more: &str| more.is_empty() || more.strip_prefix(' ').is_some_and(|n| n.parse::<u32>().is_ok());
        if let Some(before) = before.filter(|before| before.strip_prefix(name).is_some_and(numbered)) {
            let look = Look::new(before);
            if self.is_free(&look, None) {
                self.take(&look, None);
                return before.into();
            }
        }
        let (mut free, mut look, key) = (name.to_string(), look.clone(), look.key().map(String::from));
        while !self.is_free(&look, None) {
            let Some((_, next)) = key.as_ref().and_then(|key| self.names.get_mut(key)) else { break };
            free = format!("{name} {next}");
            *next += 1;
            look = Look::new(&free);
        }
        self.take(&look, None);
        free
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alike(one: &str, other: &str) -> Option<Likeness> {
        Look::new(one).alike(&Look::new(other))
    }

    #[test]
    fn a_callsign_can_be_read_and_is_not_ours() {
        for name in ["Ada", "Дима", "7", "Yousef", "Friendly", "Serverus", "ज़िंदगी", "★ Ada ★"] {
            assert_eq!(callsign(name), name);
        }
        for name in ["", "--", "🚀", "★", "\u{301}\u{302}", "\u{2800}", "You", " you ", "Y0U", "Y\u{43e}u", "y-o-u", "FRIEND", "Fr1end", "ѕerver", "Ｙｏｕ", "Yo\u{301}u"] {
            assert_eq!(callsign(name), "", "{name:?}");
        }
        // Never more than a message has room for, and never half a letter.
        let long = callsign(&"\u{10480}".repeat(24));
        assert!(!long.is_empty() && long.len() <= MAX_CALLSIGN_BYTES);
    }

    #[test]
    fn every_name_is_there_once() {
        let mut taken = Taken::default();
        let mut name = |name: &str, before| taken.name(name, &Look::new(name), before);
        assert_eq!([name("Ada", None), name("Ada", None), name("\u{410}da", None), name("Bob", None)], ["Ada", "Ada 2", "\u{410}da 3", "Bob"]);
        assert_eq!([name("Ada 4", None), name("Ada", None), name("Viper 1", None), name("Viper 1", None)], ["Ada 4", "Ada 5", "Viper 1", "Viper 1 2"]);
        // Who has a number keeps it, also after the first one has left.
        let mut taken = Taken::default();
        assert_eq!(taken.name("Ada", &Look::new("Ada"), Some("Ada 2")), "Ada 2");
        assert_eq!(taken.name("Ada", &Look::new("Ada"), None), "Ada");
        assert_eq!(taken.name("Ada", &Look::new("Ada"), Some("Ada 2")), "Ada 3");
        assert_eq!(taken.name("Eve", &Look::new("Eve"), Some("Ada 9")), "Eve", "another callsign now");
        let look = Look::new("Rook");
        taken.take(&look, Some("Rook"));
        assert!(taken.is_free(&look, Some("Rook")) && !taken.is_free(&look, Some("Bob")) && !taken.is_free(&look, None));
    }

    #[test]
    fn copies_are_noticed_and_other_names_are_not() {
        assert_eq!((alike("Rook", "rook "), alike("", ""), alike("--", "-")), (Some(Likeness::Same), None, None));
        for (one, other) in [("Rook", "R00k"), ("Rook", "Ro_ok"), ("Rook", "Roook"), ("Rook", "R\u{43e}\u{43e}k"), ("Rook", "Ｒｏｏｋ"), ("Viper 1", "ViperI"), ("Malice", "Ma1ice"), ("Corner", "Comer"), ("Zoé", "Zoe"), ("-Ada-", "Ada")] {
            assert_eq!(alike(one, other), Some(Likeness::Similar), "{one} {other}");
        }
        for (one, other) in [("Rook", "Brook"), ("Rook", "Rock"), ("Alpha 1", "Alpha 2"), ("Echo 1", "Echo 11"), ("Ada", "Adele"), ("Bob", "Rob"), ("Дима", "Маша")] {
            assert_eq!(alike(one, other), None, "{one} {other}");
        }
    }
}

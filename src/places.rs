//! How far it is from one place to another, by the names that the star map gives them.
//!
//! The game says at which place a player is and not where exactly, so this is the distance between the two places. It is
//! worked out on this computer from what the others share anyway, and nothing is sent for it.
use std::collections::HashMap;
use std::sync::LazyLock;

/// Under so many Gm two places count as near: 1 Mm, which is 1,000 km. A Gm is a million km.
pub const NEAR: f64 = 0.001;
const SYSTEMS: [&str; 3] = ["stanton", "pyro", "nyx"];

type Point = [f64; 3];

static PLACES: LazyLock<HashMap<(&str, String), Point>> = LazyLock::new(|| {
    let row = |line: &'static str| {
        let mut parts = line.split(',');
        let (system, name) = (parts.next()?, parts.next()?);
        let mut number = || parts.next()?.parse().ok();
        Some(((system, fold(name)), [number()?, number()?, number()?]))
    };
    include_str!("places.csv").lines().filter_map(row).collect()
});

/// The places as the table has them, with the system: `stanton,Seraphim Station`.
static SPOTS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    let named = |line: &'static str| line.match_indices(',').nth(1).map(|(end, _)| &line[..end]);
    include_str!("places.csv").lines().filter(|line| !line.starts_with('#')).filter_map(named).collect()
});

/// One of the places in the table, and nothing else. So nobody can send a text of their own with it.
pub fn spot(text: &str) -> Option<&'static str> {
    SPOTS.iter().find(|spot| **spot == text).copied()
}

/// The game is not strict with capital letters and hyphens.
fn fold(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The system, and the smallest known place. None if that is only the star: whoever is there can be anywhere.
fn find(place: &str) -> Option<(&'static str, Point)> {
    let (first, rest) = place.split_once(" > ")?;
    let first = fold(first);
    let system = SYSTEMS.into_iter().find(|system| first.contains(system))?;
    rest.rsplit(" > ").find_map(|name| PLACES.get(&(system, fold(name)))).map(|point| (system, *point))
}

/// As it is told: to 0.1 Gm, and to 1 Mm below 1 Gm.
pub fn round(gm: f64) -> f64 {
    let parts = if gm < 1.0 { 1000.0 } else { 10.0 };
    (gm * parts).round() / parts
}

/// In Gm. None if one of the places is not known, or they are in different systems.
pub fn apart(a: &str, b: &str) -> Option<f64> {
    let ((here, a), (there, b)) = (find(a)?, find(b)?);
    (here == there).then(|| a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_of_the_table_is_a_place_with_a_name_of_its_own() {
        let lines: Vec<&str> = include_str!("places.csv").lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!((lines.len(), lines.len()), (PLACES.len(), SPOTS.len()));
        assert_eq!((spot("stanton,Seraphim Station"), spot("stanton,seraphim station"), spot("stanton"), spot("")), (Some("stanton,Seraphim Station"), None, None, None));
        assert!(lines.iter().all(|line| line.split(',').count() == 5 && SYSTEMS.iter().any(|system| line.starts_with(&format!("{system},")))));
    }

    #[test]
    fn the_distance_is_that_between_the_smallest_known_places() {
        let gm = |a: &str, b: &str| apart(a, b).map(round);
        let lorville = "Stanton System > Stanton > Hurston > Lorville";
        assert_eq!(gm(lorville, "Stanton System > Stanton > Crusader > Orison"), Some(31.9));
        assert_eq!(gm("Stanton System > Stanton > Crusader > Orison", lorville), Some(31.9));
        assert_eq!(gm("Stanton > Hurston > Lorville", "STANTON SYSTEM > Stanton > Hur-L1"), gm(lorville, "Stanton System > Stanton > HUR L1"), "written in another way");
        for near in ["Stanton System > Stanton > Hurston > Everus Harbor", lorville] {
            assert!(apart(lorville, near).unwrap() < NEAR, "{near}");
        }
        assert_eq!(gm(lorville, "Stanton System > Stanton > Hurston > Aberdeen"), Some(0.07), "a moon");
        assert_eq!(gm(lorville, "Stanton System > Stanton > Hurston > Some new outpost"), Some(0.001), "only the planet is known, so its middle counts");
        assert_eq!([0.0012, 0.0694, 0.9996, 31.94].map(round), [0.001, 0.069, 1.0, 31.9]);
        // A real one from the game's telemetry.
        assert_eq!(gm("Nyx System > Nyx > People's Service Station Alpha", "Nyx System > Nyx > Levski"), Some(36.3));
    }

    #[test]
    fn what_is_not_known_has_no_distance() {
        let lorville = "Stanton System > Stanton > Hurston > Lorville";
        for other in ["", "Stanton System", "Stanton System > Stanton", "Stanton System > Stanton > Somewhere", "Terra System > Terra > Hurston",
            "Pyro System > Pyro > Stanton Gateway", "Nyx System > Nyx > Asteroid Cluster"] {
            assert_eq!((apart(lorville, other), apart(other, lorville)), (None, None), "{other}");
        }
        assert_eq!(apart("Nyx System > Nyx > QV Breaker Station", "Nyx System > Nyx > QV Breaker Station"), None, "there are many with this name");
        // Two stations with one name, each at its own end of the tunnel.
        assert_eq!(apart("Stanton System > Stanton > Pyro Gateway", "Nyx System > Nyx > Pyro Gateway"), None);
    }
}

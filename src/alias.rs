//! What names mean for who somebody is. Everybody is known by the permanent id and by nothing else.
//!
//! The player's own name in the game: another one makes another person of them. They get a new id and begin without
//! friends, so nobody can tell that the two names belong together. Not even one message may go out in between, so
//! this is decided where the game's data comes in, see `Own`.
//!
//! The callsign of a friend: another one is only news. Friends are promised that their names are not kept here, so
//! what stays on the disk is a mark of it, made with the secret that only these two share. It says whether the name is
//! the same, but not what it was.
use crate::codes::Key;
use crate::friends::Identity;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub type Mark = [u8; 16];

/// What the profile keeps about the names of one friend.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub id: Key,
    #[serde(default)]
    callsign: Option<Mark>,
}

/// Whether a friend who is there has another callsign than before. The first one is no news. And whether there is
/// something to save.
pub fn look(me: &Identity, seen: &mut Vec<Seen>, id: &Key, callsign: &str) -> (bool, bool) {
    let Some(mark) = Some(callsign).filter(|name| !name.is_empty()).and_then(|name| me.mark(id, b"callsign", name)) else { return (false, false) };
    match seen.iter_mut().find(|one| one.id == *id) {
        Some(known) => { let before = known.callsign.replace(mark); (before.is_some_and(|before| before != mark), before != Some(mark)) }
        None => { seen.push(Seen { id: *id, callsign: Some(mark) }); (false, true) }
    }
}

/// How long the game has to say another name before it counts. Nothing goes out in the meantime.
const SURE: Duration = Duration::from_secs(3);

/// What has come of the player's own name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    /// This is the first one, and its mark has to be kept.
    First(Mark),
    /// It is another one. The player needs a new id, and until `Own::is` was called with it, nothing passes.
    Other,
}

/// Lets the game's data pass only as long as it is about the same player.
#[derive(Clone, Default)]
pub struct Own(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// None in a build without friends. There, nobody has an id.
    me: Option<Identity>,
    known: Option<Mark>,
    first: bool,
    /// Another name, since when, and when the last time.
    other: Option<(Mark, Instant, Instant)>,
}

impl Own {
    /// Who the player is, and the mark of their name in the game, if it was heard before.
    pub fn is(&self, me: Option<Identity>, known: Option<Mark>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = State { me, known, first: false, other: None };
    }

    /// Whether what the game says now may go on. No name says nothing: the game is in its menu.
    pub fn passes(&self, handle: &str, now: Instant) -> bool {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // The game makes no difference between large and small letters in a name.
        let Some(mark) = state.me.as_ref().filter(|_| !handle.is_empty()).and_then(|me| me.mark(&me.id(), b"own", &handle.to_lowercase())) else { return state.other.is_none() };
        if state.known.is_none() { (state.known, state.first) = (Some(mark), true) }
        if state.known == Some(mark) {
            state.other = None;
            return true;
        }
        state.other = match state.other { Some((other, since, _)) if other == mark => Some((mark, since, now)), _ => Some((mark, now, now)) };
        false
    }

    pub fn is_other(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).other.is_some_and(|(_, since, last)| last.saturating_duration_since(since) >= SURE)
    }

    /// What there is to do. The first name is said once, another one until `is`.
    pub fn named(&self) -> Option<Named> {
        if self.is_other() { return Some(Named::Other) }
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if std::mem::take(&mut state.first) { state.known.map(Named::First) } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_callsign_of_a_friend_is_news_once_and_no_name_is_kept() {
        let (me, bob, eve) = (Identity::new([1; 32]), Identity::new([2; 32]).id(), Identity::new([3; 32]).id());
        let mut seen = Vec::new();
        assert_eq!(look(&me, &mut seen, &bob, "Raven"), (false, true), "the first time is no news");
        assert_eq!((look(&me, &mut seen, &bob, "Raven"), look(&me, &mut seen, &bob, "")), ((false, false), (false, false)));
        let disk = serde_json::to_string(&seen).unwrap();
        assert!(!disk.contains("Raven"));
        let mut seen: Vec<Seen> = serde_json::from_str(&disk).unwrap();
        assert_eq!((look(&me, &mut seen, &bob, "Crow"), look(&me, &mut seen, &bob, "Crow")), ((true, true), (false, false)));
        look(&me, &mut seen, &eve, "Crow");
        assert_ne!(seen[0].callsign, seen[1].callsign, "the same name of somebody else has another mark");
    }

    #[test]
    fn nothing_passes_under_another_name_until_there_is_a_new_id() {
        let (start, own) = (Instant::now(), Own::default());
        let at = |s: u64| start + Duration::from_secs(s);
        assert!(own.passes("Ada_L", at(0)) && own.named().is_none(), "nobody has an id");
        own.is(Some(Identity::new([1; 32])), None);
        assert!(own.passes("", at(0)) && own.named().is_none());
        assert!(own.passes("Ada_L", at(0)));
        let Some(Named::First(mark)) = own.named() else { panic!() };
        assert!(own.named().is_none() && own.passes("ada_l", at(1)) && own.passes("", at(1)));
        // For a moment only: it comes to nothing, but it has not passed either.
        assert!(!own.passes("Ida_N", at(2)) && !own.passes("Ida_N", at(4)) && !own.passes("", at(4)) && own.named().is_none());
        assert!(own.passes("Ada_L", at(5)) && !own.passes("Ida_N", at(6)) && own.named().is_none());
        assert!(!own.passes("Ida_N", at(9)));
        assert_eq!((own.named(), own.named()), (Some(Named::Other), Some(Named::Other)));
        own.is(Some(Identity::new([2; 32])), None);
        assert!(own.passes("Ida_N", at(10)));
        let Some(Named::First(new)) = own.named() else { panic!() };
        assert_ne!(new, mark);
        // After a restart as well.
        own.is(Some(Identity::new([2; 32])), Some(new));
        assert!(!own.passes("Ada_L", at(20)) && own.passes("Ida_N", at(21)) && own.named().is_none());
    }
}

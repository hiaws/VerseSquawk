//! Two strangers form a squad. Who asks says their in-game handle first. The other one says theirs
//! with the yes, and only then gets the squad's code. Both have held a button for it, see the window.
//!
//! What they say to each other has the size of a key on All stations and goes the same way, sealed for the other
//! one alone. So the server passes it on like a key, and a version that does not know it takes it for a broken
//! one and drops it. A key begins with a number below 2^48, and this with a byte that no such number has.
//!
//!   ask       a number that is higher than any before, and the handle
//!   yes       the same number, and the other handle
//!   code      the same number, and the squad's short code
//!   over      the same number: called off
//!   instead   the same number, and the other handle: yes, but into my squad. From here on the two have changed places,
//!             so this is a question that takes a yes and a code
//!   befriend  a number as with ask, and the handle: a question of another kind, see `bond`
//!   agree     the same number, and the other handle
//!   part      the same number, and a piece of a step on the way to become friends
//!
//! Who declines is not reported to who asked. A handle cannot be verified.
use crate::codes::{is_name, letters_from, Key, Name, Short};
use crate::model::{Beacon, MAX_HANDLE};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

pub const SLIP: usize = 8 + MAX_HANDLE;
const MARK: u8 = 0xff;
/// The kinds from here on are pieces of a step.
const PARTS: u8 = 8;
const LAST: u8 = PARTS + 8;

/// How long somebody waits for an answer. Who is asked has a little less, so that no yes comes too late.
const PATIENCE: Duration = Duration::from_secs(120);
const ASKED: Duration = Duration::from_secs(110);
/// From the yes to the code. The squad may have to start first.
const HANDOVER: Duration = Duration::from_secs(60);
/// The same one can ask again only after so long. Who asks waits longer, so that it is never in vain.
const AGAIN: Duration = Duration::from_secs(30);
const ASK_AGAIN: Duration = Duration::from_secs(40);
/// So many may wait for the player's answer at once.
const OPEN: usize = 8;
/// No more than ever fit into the room during one transmission, with those who come and go.
const KNOWN: usize = 2048;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    Ask(String),
    Yes(String),
    Code(Name, Short),
    Over,
    Instead(String),
    Befriend(String),
    Agree(String),
    /// Which one, and what it says.
    Part(u8, Key),
}

/// A note, and which overture it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slip {
    pub number: u64,
    pub note: Note,
}

impl Slip {
    pub fn write(&self) -> [u8; SLIP] {
        let mut out = [0; SLIP];
        let (kind, text): (u8, Vec<u8>) = match &self.note {
            Note::Ask(handle) => (1, handle.clone().into_bytes()),
            Note::Yes(handle) => (2, handle.clone().into_bytes()),
            Note::Code(name, secret) => (3, [&name[..], secret].concat()),
            Note::Over => (4, Vec::new()),
            Note::Instead(handle) => (5, handle.clone().into_bytes()),
            Note::Befriend(handle) => (6, handle.clone().into_bytes()),
            Note::Agree(handle) => (7, handle.clone().into_bytes()),
            Note::Part(at, bytes) => (PARTS + at, bytes.to_vec()),
        };
        (out[0], out[1]) = (MARK, kind);
        out[2..8].copy_from_slice(&self.number.to_be_bytes()[2..]);
        out[8..].iter_mut().zip(text).for_each(|(to, byte)| *to = byte);
        out
    }

    /// None for a key, and for what makes no sense.
    pub fn read(bytes: &[u8]) -> Option<Slip> {
        let bytes: &[u8; SLIP] = bytes.try_into().ok()?;
        if bytes[0] != MARK { return None }
        let mut number = [0; 8];
        number[2..].copy_from_slice(&bytes[2..8]);
        let text = &bytes[8..];
        let handle = || {
            let end = text.iter().rposition(|byte| *byte != 0)? + 1;
            tidy(std::str::from_utf8(&text[..end]).ok()?)
        };
        let note = match bytes[1] {
            1 => Note::Ask(handle()?),
            2 => Note::Yes(handle()?),
            3 => {
                let (name, secret) = (*text.first_chunk::<5>()?, *text[5..].first_chunk::<4>()?);
                if !is_name(&name) || !is_name(&[&secret[..], &letters_from([0])].concat()) { return None }
                Note::Code(name, secret)
            }
            4 => Note::Over,
            5 => Note::Instead(handle()?),
            6 => Note::Befriend(handle()?),
            7 => Note::Agree(handle()?),
            kind @ PARTS..=LAST => Note::Part(kind - PARTS, text.try_into().ok()?),
            _ => return None,
        };
        Some(Slip { number: u64::from_be_bytes(number), note })
    }
}

/// A handle as it is shown and sent. None if nothing is left of it.
pub fn tidy(handle: &str) -> Option<String> {
    Beacon { handle: Some(handle.into()), ..Beacon::default() }.tidied().handle
}

/// How far it is, for the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The player has asked.
    Asked,
    /// Somebody asks the player, and this is their handle.
    Wants(String),
    /// The player has asked, and this one wants them in their own squad instead. This is their handle.
    Invites(String),
    /// The player has said yes, and the code is on its way.
    Said,
    /// The other one has said yes, and this is their handle. Now they need the code.
    Agreed(String),
    /// The code of the other one's squad.
    Code(Name, Short),
    /// The other one has the code.
    Sent,
    Over(&'static str),
}

/// What the player wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    Ask,
    Yes,
    /// Yes, but into the player's own squad.
    Bring,
    No,
    CallOff,
    Code(Name, Short),
}

struct Open {
    with: Key,
    number: u64,
    until: Instant,
}

/// All that is going on during one transmission.
#[derive(Default)]
pub struct Overtures {
    /// The player's own question, and whether the other one has said yes.
    mine: Option<(Open, bool)>,
    /// Those who wait for the player.
    theirs: Vec<Open>,
    /// The player has said yes to this one.
    said: Option<Open>,
    /// The newest number of everybody who has asked, and when that was.
    heard: HashMap<Key, (u64, Instant)>,
    /// To whom the player has said no. They cannot ask again.
    refused: HashSet<Key>,
    asked: HashMap<Key, Instant>,
    number: u64,
}

type Done = (Option<Slip>, Option<Step>);

impl Overtures {
    /// The number for a new question to them, unless it comes too soon after the one before.
    pub fn start(&mut self, with: Key, time_ms: u64, now: Instant) -> Result<u64, &'static str> {
        if self.asked.get(&with).is_some_and(|at| now.saturating_duration_since(*at) < ASK_AGAIN) { return Err("You have just asked them. Wait a moment.") }
        self.number = (self.number + 1).max(time_ms) & 0xffff_ffff_ffff;
        self.asked.insert(with, now);
        Ok(self.number)
    }

    /// Whether the player gets to see a question from them. One that is played again has an old number.
    pub fn knock(&mut self, from: Key, number: u64, ears: bool, now: Instant) -> bool {
        let known = self.heard.get(&from);
        if known.is_some_and(|(last, at)| number <= *last || now.saturating_duration_since(*at) < AGAIN) || known.is_none() && self.heard.len() >= KNOWN { return false }
        self.heard.insert(from, (number, now));
        ears && !self.refused.contains(&from)
    }

    pub fn refuse(&mut self, with: Key) {
        self.refused.insert(with);
    }

    /// The player's wish about somebody who is there. `handle` is the player's own, if the game has said it.
    pub fn wish(&mut self, with: Key, wish: Wish, handle: Option<String>, time_ms: u64, now: Instant) -> Done {
        const NO_HANDLE: Step = Step::Over("Your in-game name is not known yet. Nothing was sent.");
        let slip = |number, note| Some(Slip { number, note });
        match wish {
            Wish::Ask => {
                if self.mine.is_some() || self.said.is_some() { return (None, None) }
                let Some(handle) = handle else { return (None, Some(NO_HANDLE)) };
                if let Err(why) = self.start(with, time_ms, now) { return (None, Some(Step::Over(why))) }
                self.mine = Some((Open { with, number: self.number, until: now + PATIENCE }, false));
                (slip(self.number, Note::Ask(handle)), Some(Step::Asked))
            }
            Wish::Yes => {
                if self.said.is_some() { return (None, None) }
                let Some(at) = self.theirs.iter().position(|open| open.with == with && now < open.until) else { return (None, None) };
                let Some(handle) = handle else { return (None, Some(NO_HANDLE)) };
                let open = self.theirs.remove(at);
                // If both have asked each other, one yes decides whose squad it is.
                self.mine.take_if(|(open, _)| open.with == with);
                let number = open.number;
                self.said = Some(Open { until: now + HANDOVER, ..open });
                (slip(number, Note::Yes(handle)), Some(Step::Said))
            }
            Wish::Bring => {
                if self.said.is_some() || self.mine.as_ref().is_some_and(|(open, _)| open.with != with) { return (None, None) }
                let Some(at) = self.theirs.iter().position(|open| open.with == with && now < open.until) else { return (None, None) };
                let Some(handle) = handle else { return (None, Some(NO_HANDLE)) };
                let open = self.theirs.remove(at);
                let number = open.number;
                self.mine = Some((Open { until: now + PATIENCE, ..open }, false));
                (slip(number, Note::Instead(handle)), Some(Step::Asked))
            }
            Wish::No => {
                let before = self.theirs.len();
                self.theirs.retain(|open| open.with != with);
                self.refused.insert(with);
                (None, (self.theirs.len() < before).then_some(Step::Over("")))
            }
            Wish::CallOff => match self.mine.take_if(|(open, _)| open.with == with).map(|(open, _)| open).or(self.said.take_if(|open| open.with == with)) {
                Some(open) => (slip(open.number, Note::Over), Some(Step::Over(""))),
                None => (None, None),
            },
            // Only to who has said yes to this very question.
            Wish::Code(name, secret) => match self.mine.take_if(|(open, yes)| open.with == with && *yes) {
                Some((open, _)) => (slip(open.number, Note::Code(name, secret)), Some(Step::Sent)),
                None => (None, None),
            },
        }
    }

    /// `ears`: whether the player sees this one, and has not muted them.
    pub fn hear(&mut self, from: Key, Slip { number, note }: Slip, ears: bool, now: Instant) -> Done {
        match note {
            Note::Ask(handle) => {
                let before = self.heard.get(&from).copied();
                let welcome = self.knock(from, number, ears, now);
                if self.heard.get(&from).copied() == before { return (None, None) }
                self.theirs.retain(|open| open.with != from);
                if !welcome || self.theirs.len() >= OPEN { return (None, None) }
                self.theirs.push(Open { with: from, number, until: now + ASKED });
                (None, Some(Step::Wants(handle)))
            }
            Note::Yes(handle) => match &mut self.mine {
                Some((open, yes)) if open.with == from && open.number == number => {
                    if std::mem::replace(yes, true) { return (None, None) }
                    open.until = now + HANDOVER;
                    self.theirs.retain(|open| open.with != from);
                    (None, Some(Step::Agreed(handle)))
                }
                // It was called off in the meantime. Else they would wait for nothing.
                _ => (Some(Slip { number, note: Note::Over }), None),
            },
            // Only as an answer. The player has to say yes to it, as others get their handle then.
            Note::Instead(handle) => match self.mine.take_if(|(open, yes)| open.with == from && open.number == number && !*yes) {
                Some((open, _)) => {
                    self.theirs.retain(|open| open.with != from);
                    self.theirs.push(Open { until: now + ASKED, ..open });
                    (None, Some(Step::Invites(handle)))
                }
                None => (Some(Slip { number, note: Note::Over }), None),
            },
            // Nobody gets the player into a squad who was not told yes.
            Note::Code(name, secret) => (None, self.said.take_if(|open| open.with == from && open.number == number).map(|_| Step::Code(name, secret))),
            // Those are for `bond`.
            Note::Befriend(_) | Note::Agree(_) | Note::Part(..) => (None, None),
            Note::Over => {
                let mut over = self.said.take_if(|open| open.with == from && open.number == number).is_some() | self.mine.take_if(|(open, _)| open.with == from && open.number == number).is_some();
                self.theirs.retain(|open| { let ends = open.with == from && open.number == number; over |= ends; !ends });
                (None, over.then_some(Step::Over("They called it off.")))
            }
        }
    }

    pub fn left(&mut self, id: &Key) -> Option<Step> {
        let before = self.theirs.len();
        self.theirs.retain(|open| open.with != *id);
        let any = self.theirs.len() < before || self.mine.take_if(|(open, _)| open.with == *id).is_some() | self.said.take_if(|open| open.with == *id).is_some();
        any.then_some(Step::Over("They are gone."))
    }

    /// What has taken too long.
    pub fn sweep(&mut self, now: Instant) -> Vec<(Key, Step)> {
        let mut over = Vec::new();
        if let Some((open, yes)) = self.mine.take_if(|(open, _)| now >= open.until) { over.push((open.with, Step::Over(if yes { "Your squad did not start in time." } else { "No answer." }))) }
        if let Some(open) = self.said.take_if(|open| now >= open.until) { over.push((open.with, Step::Over("The code of their squad did not come."))) }
        self.theirs.retain(|open| { let ends = now >= open.until; if ends { over.push((open.with, Step::Over(""))) } !ends });
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADA: Key = [1; 32];
    const BOB: Key = [2; 32];
    const EVE: Key = [3; 32];
    const CODE: (Name, Short) = (*b"K7M2Q", *b"83TF");

    fn handle(name: &str) -> Option<String> {
        Some(name.into())
    }

    /// Ada asks Bob. Returns her slip.
    fn asked(ada: &mut Overtures, bob: &mut Overtures, now: Instant) -> Slip {
        let (slip, step) = ada.wish(BOB, Wish::Ask, handle("Ada_L"), 1000, now);
        assert_eq!(step, Some(Step::Asked));
        let slip = Slip::read(&slip.unwrap().write()).unwrap();
        assert_eq!(bob.hear(ADA, slip.clone(), true, now), (None, Some(Step::Wants("Ada_L".into()))));
        slip
    }

    #[test]
    fn a_slip_is_read_as_it_was_written_and_is_never_a_key() {
        let long = "x".repeat(MAX_HANDLE);
        for note in [Note::Ask("Ada_L".into()), Note::Yes(long), Note::Code(CODE.0, CODE.1), Note::Over, Note::Instead("Bob_B".into())] {
            let slip = Slip { number: 0xffff_ffff_ffff, note };
            assert_eq!(Slip::read(&slip.write()), Some(slip));
        }
        assert_eq!(Slip::read(&[&(1u64 << 47).to_be_bytes()[..], &[7; 32]].concat()), None, "a key");
        let mut empty = Slip { number: 1, note: Note::Ask("a".into()) }.write();
        empty[8] = 0;
        assert_eq!(Slip::read(&empty), None, "no handle");
        let mut bad = Slip { number: 1, note: Note::Code(CODE.0, CODE.1) }.write();
        bad[14] = b'!';
        assert_eq!(Slip::read(&bad), None, "no code");
        assert_eq!(Slip::read(&bad[1..]), None);
    }

    #[test]
    fn who_asks_is_known_first_and_the_code_comes_last() {
        let (mut ada, mut bob, now) = (Overtures::default(), Overtures::default(), Instant::now());
        asked(&mut ada, &mut bob, now);
        assert_eq!(ada.wish(BOB, Wish::Code(CODE.0, CODE.1), None, 0, now), (None, None), "not before the yes");
        let (yes, step) = bob.wish(ADA, Wish::Yes, handle("Bob_B"), 0, now);
        assert_eq!(step, Some(Step::Said));
        let yes = yes.unwrap();
        assert_eq!(ada.hear(EVE, yes.clone(), true, now).1, None, "somebody else's yes");
        assert_eq!(ada.hear(BOB, yes.clone(), true, now), (None, Some(Step::Agreed("Bob_B".into()))));
        assert_eq!(ada.hear(BOB, yes, true, now), (None, None), "only once");
        let (code, step) = ada.wish(BOB, Wish::Code(CODE.0, CODE.1), None, 0, now);
        assert_eq!(step, Some(Step::Sent));
        let code = code.unwrap();
        assert_eq!(bob.hear(EVE, code.clone(), true, now), (None, None), "somebody else's code");
        assert_eq!(bob.hear(ADA, code.clone(), true, now), (None, Some(Step::Code(CODE.0, CODE.1))));
        assert_eq!(bob.hear(ADA, code, true, now), (None, None), "only once");
    }

    /// Bob has a squad already and wants Ada in it. She has not agreed to that yet, so she is asked.
    #[test]
    fn who_is_asked_can_offer_their_own_squad() {
        let (mut ada, mut bob, now) = (Overtures::default(), Overtures::default(), Instant::now());
        assert_eq!(bob.wish(ADA, Wish::Bring, handle("Bob_B"), 0, now), (None, None), "nobody has asked");
        asked(&mut ada, &mut bob, now);
        let (instead, step) = bob.wish(ADA, Wish::Bring, handle("Bob_B"), 0, now);
        assert_eq!(step, Some(Step::Asked));
        let instead = instead.unwrap();
        assert_eq!(ada.hear(EVE, instead.clone(), true, now).1, None, "somebody else's squad");
        assert_eq!(ada.hear(BOB, instead.clone(), true, now), (None, Some(Step::Invites("Bob_B".into()))));
        assert!(matches!(ada.hear(BOB, instead, true, now), (Some(Slip { note: Note::Over, .. }), None)), "only once");
        assert_eq!(bob.wish(ADA, Wish::Code(CODE.0, CODE.1), None, 0, now), (None, None), "not before her yes");
        assert_eq!(ada.wish(BOB, Wish::Code(CODE.0, CODE.1), None, 0, now), (None, None), "it is not her squad any more");
        let (yes, step) = ada.wish(BOB, Wish::Yes, handle("Ada_L"), 0, now);
        assert_eq!(step, Some(Step::Said));
        assert_eq!(bob.hear(ADA, yes.unwrap(), true, now), (None, Some(Step::Agreed("Ada_L".into()))));
        let (code, step) = bob.wish(ADA, Wish::Code(CODE.0, CODE.1), None, 0, now);
        assert_eq!(step, Some(Step::Sent));
        assert_eq!(ada.hear(BOB, code.unwrap(), true, now), (None, Some(Step::Code(CODE.0, CODE.1))));
        // Ada calls it off before she hears of it: then Bob does not wait for nothing.
        let (mut ada, mut bob) = (Overtures::default(), Overtures::default());
        asked(&mut ada, &mut bob, now);
        ada.wish(BOB, Wish::CallOff, None, 0, now);
        let (over, _) = ada.hear(BOB, bob.wish(ADA, Wish::Bring, handle("Bob_B"), 0, now).0.unwrap(), true, now);
        assert_eq!(bob.hear(ADA, over.unwrap(), true, now), (None, Some(Step::Over("They called it off."))));
    }

    #[test]
    fn nothing_is_said_without_a_question_or_a_handle() {
        let (mut ada, mut bob, now) = (Overtures::default(), Overtures::default(), Instant::now());
        assert!(matches!(ada.wish(BOB, Wish::Ask, None, 0, now), (None, Some(Step::Over(_)))));
        assert_eq!(bob.wish(ADA, Wish::Yes, handle("Bob_B"), 0, now), (None, None), "nobody has asked");
        assert_eq!(bob.hear(ADA, Slip { number: 5, note: Note::Code(CODE.0, CODE.1) }, true, now), (None, None), "no yes was said");
        asked(&mut ada, &mut bob, now);
        assert!(matches!(bob.wish(ADA, Wish::Yes, None, 0, now), (None, Some(Step::Over(_)))));
        assert_eq!(bob.wish(ADA, Wish::Yes, handle("Bob_B"), 0, now + ASKED), (None, None), "too late");
    }

    #[test]
    fn a_no_is_not_told_and_ends_the_asking() {
        let (mut ada, mut bob, now) = (Overtures::default(), Overtures::default(), Instant::now());
        let first = asked(&mut ada, &mut bob, now);
        assert_eq!(bob.wish(ADA, Wish::No, handle("Bob_B"), 0, now), (None, Some(Step::Over(""))));
        assert_eq!(ada.sweep(now + PATIENCE), [(BOB, Step::Over("No answer."))]);
        let later = now + PATIENCE;
        let (again, _) = ada.wish(BOB, Wish::Ask, handle("Ada_L"), 0, later);
        assert!(again.as_ref().unwrap().number > first.number);
        assert_eq!(bob.hear(ADA, again.unwrap(), true, later), (None, None));
    }

    #[test]
    fn an_old_question_or_many_of_them_do_not_come_through() {
        let (mut ada, mut bob, now) = (Overtures::default(), Overtures::default(), Instant::now());
        let slip = asked(&mut ada, &mut bob, now);
        let later = now + AGAIN * 2;
        assert_eq!(bob.hear(ADA, slip.clone(), true, later), (None, None), "played again");
        assert_eq!(bob.hear(ADA, Slip { number: slip.number + 1, ..slip.clone() }, true, now), (None, None), "too soon");
        assert!(matches!(bob.hear(ADA, Slip { number: slip.number + 1, ..slip.clone() }, true, later), (None, Some(Step::Wants(_)))));
        assert_eq!(bob.hear(EVE, slip.clone(), false, now), (None, None), "the player does not want to be asked");
        let open = (10..30).filter(|n| bob.hear([*n; 32], slip.clone(), true, later).1.is_some()).count();
        assert_eq!(open, OPEN - 1);
    }

    #[test]
    fn if_both_ask_one_yes_decides_and_two_end_it() {
        let now = Instant::now();
        let both = || {
            let (mut ada, mut bob) = (Overtures::default(), Overtures::default());
            asked(&mut ada, &mut bob, now);
            let (slip, _) = bob.wish(ADA, Wish::Ask, handle("Bob_B"), 5000, now);
            assert!(matches!(ada.hear(BOB, slip.unwrap(), true, now), (None, Some(Step::Wants(_)))));
            (ada, bob)
        };
        let (mut ada, mut bob) = both();
        let (yes, _) = bob.wish(ADA, Wish::Yes, handle("Bob_B"), 0, now);
        assert!(matches!(ada.hear(BOB, yes.unwrap(), true, now), (None, Some(Step::Agreed(_)))));
        assert_eq!(ada.wish(BOB, Wish::Yes, handle("Ada_L"), 0, now), (None, None), "it is decided");
        let (mut ada, mut bob) = both();
        let (yes, also) = (bob.wish(ADA, Wish::Yes, handle("Bob_B"), 0, now).0.unwrap(), ada.wish(BOB, Wish::Yes, handle("Ada_L"), 0, now).0.unwrap());
        let (over, end) = (ada.hear(BOB, yes, true, now).0.unwrap(), bob.hear(ADA, also, true, now).0.unwrap());
        assert!(matches!((ada.hear(BOB, end, true, now).1, bob.hear(ADA, over, true, now).1), (Some(Step::Over(_)), Some(Step::Over(_)))));
    }

    #[test]
    fn who_calls_it_off_or_goes_ends_it_for_both() {
        let (mut ada, mut bob, now) = (Overtures::default(), Overtures::default(), Instant::now());
        asked(&mut ada, &mut bob, now);
        let (yes, _) = bob.wish(ADA, Wish::Yes, handle("Bob_B"), 0, now);
        let (over, _) = ada.wish(BOB, Wish::CallOff, None, 0, now);
        // The yes was on its way already. The answer to it says that it is over.
        let (answer, step) = ada.hear(BOB, yes.unwrap(), true, now);
        assert_eq!((&answer, step), (&over, None));
        assert_eq!(bob.hear(ADA, over.unwrap(), true, now).1, Some(Step::Over("They called it off.")));
        assert_eq!(bob.hear(ADA, answer.unwrap(), true, now).1, None);
        let (mut ada, mut bob) = (Overtures::default(), Overtures::default());
        asked(&mut ada, &mut bob, now);
        assert_eq!((ada.left(&BOB), ada.left(&BOB)), (Some(Step::Over("They are gone.")), None));
    }
}

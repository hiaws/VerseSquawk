//! Two strangers form a squad. Who asks says their in-game handle first, and the other one says theirs with the yes.
//! Then both programs have a number of six digits, made as in `ally`, and the squad's code goes out, sealed with the key
//! behind that number. 0.10.0 to 0.10.2 showed it to both players, and the code waited until both had compared it. Since
//! then the programs say the yes to it themselves, see `overtured` in `comms`: that was too much for a squad. So a
//! dishonest server can stand between the two, take the code and come in as the other one. Friends still compare.
//!
//! What they say to each other has the size of a key on All stations and goes the same way, sealed for the other
//! one alone. So the server passes it on like a key, and a version that does not know it takes it for a broken
//! one and drops it. A key begins with a number below 2^48, and this with a byte that no such number has.
//!
//!   ask       a number that is higher than any before, and the handle. Then the promise about a half of the key
//!   yes       the same number, and the other handle. Then the other half
//!   open      the first half. Then what shows that it is the promised one
//!   same      the number is the same, as the program or the player says, with a proof that only the other one can make
//!   code      the squad's short code, sealed
//!   over      called off
//!   instead   the other handle, then the other half: yes, but into my squad. From here on the two have changed places,
//!             so this is a question. Its yes is `open`
//!   befriend  a number as with ask, and the handle: a question of another kind, see `bond`
//!   agree     the same number, and the other handle
//!   part      the same number, and a piece of a step on the way to become friends
//!
//! 0.9.0 has no number. It asks with another byte and does not know the bytes from here, so it never gets a code.
//! If the squad requires something of its members, that is in the kind of the slip with the promise, or with the half of an
//! `instead`. So whoever is invited sees it before they say yes. The squad itself says it once more at its door, see
//! `comms`, so a wrong one here gets nobody to share more than they have seen. Up to 0.10.2 nobody knows these kinds: they
//! could not show it, and do not hear of the invite.
//! Who declines is not reported to who asked. A handle cannot be verified.
use crate::ally::{promise, Half, Shared, SQUAD};
use crate::codes::{is_name, letters_from, Key, Name, Short};
use crate::model::{Beacon, Needs, MAX_HANDLE};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::XChaCha20Poly1305;
use hkdf::Hkdf;
use sha2::Sha256;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

pub const SLIP: usize = 8 + MAX_HANDLE;
const MARK: u8 = 0xff;
/// The kinds from here on are pieces of a step.
const PARTS: u8 = 8;
const LAST: u8 = PARTS + 8;
/// From here on, 16 kinds each: a promise, and a half, with what the squad requires.
const PROMISES: u8 = 0x20;
const HALVES: u8 = 0x30;
/// A squad's code, sealed.
const SEALED: usize = 5 + 4 + 16;

/// How long somebody waits for an answer. Who is asked has a little less, so that no yes comes too late.
const PATIENCE: Duration = Duration::from_secs(120);
const ASKED: Duration = Duration::from_secs(110);
/// From the last yes to the code. The squad may have to start first.
const HANDOVER: Duration = Duration::from_secs(60);
/// The same one can ask again only after so long. Who asks waits longer, so that it is never in vain.
const AGAIN: Duration = Duration::from_secs(30);
const ASK_AGAIN: Duration = Duration::from_secs(40);
/// So many may wait for the player's answer at once.
const OPEN: usize = 8;
/// No more than ever fit into the room during one transmission, with those who come and go.
const KNOWN: usize = 2048;
const BROKEN: &str = "The check failed, so there is no squad. The connection may be intercepted.";
const DIFFER: &str = "The numbers do not match, so there is no squad. The connection may be intercepted.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    Ask(String),
    /// And what the squad requires.
    Promise(Key, Needs),
    Yes(String),
    Instead(String),
    /// The half that comes with a yes, and what their squad requires if it is that one.
    Half(Key, Needs),
    Open(Key),
    Nonce(Key),
    Same(Key),
    Code([u8; SEALED]),
    Over,
    /// How 0.9.0 asks.
    Old(String),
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
            Note::Old(handle) => (1, handle.clone().into_bytes()), // 2, 3 and 5 were its yes, code and instead
            Note::Over => (4, Vec::new()),
            Note::Befriend(handle) => (6, handle.clone().into_bytes()),
            Note::Agree(handle) => (7, handle.clone().into_bytes()),
            Note::Part(at, bytes) => (PARTS + at, bytes.to_vec()),
            Note::Ask(handle) => (17, handle.clone().into_bytes()),
            Note::Promise(promise, needs) => (if needs.any() { PROMISES + needs.byte() } else { 18 }, promise.to_vec()),
            Note::Yes(handle) => (19, handle.clone().into_bytes()),
            Note::Instead(handle) => (20, handle.clone().into_bytes()),
            Note::Half(half, needs) => (if needs.any() { HALVES + needs.byte() } else { 21 }, half.to_vec()),
            Note::Open(half) => (22, half.to_vec()),
            Note::Nonce(nonce) => (23, nonce.to_vec()),
            Note::Same(proof) => (24, proof.to_vec()),
            Note::Code(sealed) => (25, sealed.to_vec()),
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
        let key = || text.first_chunk::<32>().copied();
        let note = match bytes[1] {
            1 => Note::Old(handle()?),
            4 => Note::Over,
            6 => Note::Befriend(handle()?),
            7 => Note::Agree(handle()?),
            kind @ PARTS..=LAST => Note::Part(kind - PARTS, key()?),
            17 => Note::Ask(handle()?),
            18 => Note::Promise(key()?, Needs::default()),
            kind @ PROMISES..HALVES => Note::Promise(key()?, Needs::read(kind - PROMISES)?),
            19 => Note::Yes(handle()?),
            20 => Note::Instead(handle()?),
            21 => Note::Half(key()?, Needs::default()),
            kind @ HALVES.. => Note::Half(key()?, Needs::read(kind - HALVES)?),
            22 => Note::Open(key()?),
            23 => Note::Nonce(key()?),
            24 => Note::Same(key()?),
            25 => Note::Code(*text.first_chunk()?),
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
    /// Somebody asks the player, and this is their handle, and what their squad requires.
    Wants(String, Needs),
    /// The player has asked, and this one wants them in their own squad instead. The same about them.
    Invites(String, Needs),
    /// The player has said yes, and the number is next.
    Said,
    /// Both have said yes. This is the handle of the other one, and the number to compare.
    Compare(String, String),
    /// We have said that it is the same, and the other one has not yet, or their squad is not ready.
    Waiting,
    /// Both have, and this is their handle. Now they need the code.
    Agreed(String),
    /// The code of the other one's squad.
    Code(Name, Short),
    /// The other one has the code.
    Sent,
    Over(&'static str),
    /// Somebody asks with a version that knows no number, and this is their handle. Nothing comes of it.
    Old(String),
}

/// What the player wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    /// With what the player's squad requires, as with `Bring`.
    Ask(Needs),
    Yes,
    /// Yes, but into the player's own squad.
    Bring(Needs),
    No,
    /// The number on both screens is the same, and this is it. So a yes to something else cannot count for it.
    Same(String),
    /// Also if the numbers differ.
    CallOff,
    Code(Name, Short),
}

struct Open {
    with: Key,
    number: u64,
    until: Instant,
    /// Theirs, as soon as they have said it.
    handle: String,
    half: Half,
    /// Their promise, if they have asked. None if we have.
    promise: Option<Key>,
    /// Their half, while our player has not said yes to their squad yet.
    theirs: Option<Key>,
    shared: Option<Shared>,
    /// Whether our player has said that the number is the same, and theirs.
    same: bool,
    they: bool,
}

impl Open {
    fn new(with: Key, number: u64, until: Instant, handle: String, promise: Option<Key>) -> Open {
        Open { with, number, until, handle, half: Half::new(), promise, theirs: None, shared: None, same: false, they: false }
    }

    /// Their half is here. None if it is a trick.
    fn agree(&mut self, me: &Key, theirs: &Key) -> Option<Step> {
        self.shared = self.half.agree(&SQUAD, self.promise.is_none(), me, &self.with, theirs);
        self.shared.as_ref().map(|shared| Step::Compare(self.handle.clone(), shared.number.clone()))
    }

    /// Our half, and that it is the one from the promise.
    fn opened(&self) -> Vec<Note> {
        vec![Note::Open(self.half.open()), Note::Nonce(self.half.nonce)]
    }

    /// That a player has said it is the same number: ours, or the other one.
    fn proof(&self, ours: bool) -> Option<Key> {
        let mut proof = [0; 32];
        let first = self.promise.is_none() == ours;
        Hkdf::<Sha256>::new(None, &self.shared.as_ref()?.key[..]).expand(&[b"same", &[u8::from(first)][..]].concat(), &mut proof).ok()?;
        Some(proof)
    }

    /// Only for the code, and that goes once. So the nonce can be the same.
    fn cipher(&self) -> Option<XChaCha20Poly1305> {
        let mut key = zeroize::Zeroizing::new([0; 32]);
        Hkdf::<Sha256>::new(None, &self.shared.as_ref()?.key[..]).expand(b"code", &mut key[..]).ok()?;
        Some(XChaCha20Poly1305::new(&(*key).into()))
    }

    fn slips(&self, notes: Vec<Note>) -> Vec<Slip> {
        notes.into_iter().map(|note| Slip { number: self.number, note }).collect()
    }

    fn late(&self) -> &'static str {
        if self.shared.is_some() && !(self.same && self.they) { "The number was not confirmed in time." } else { "Your squad did not start in time." }
    }
}

/// All that is going on during one transmission.
#[derive(Default)]
pub struct Overtures {
    /// Who is to join the player's squad.
    mine: Option<Open>,
    /// Those who wait for the player.
    theirs: Vec<Open>,
    /// The player has said yes to this one.
    said: Option<Open>,
    /// The newest number of everybody who has asked, and when that was.
    heard: HashMap<Key, (u64, Instant)>,
    /// To whom the player has said no. They cannot ask again.
    refused: HashSet<Key>,
    asked: HashMap<Key, Instant>,
    /// What came in two slips, and only the first is here.
    begun: HashMap<Key, Slip>,
    number: u64,
}

/// What to say to them, and what the player gets to see.
pub type Done = (Vec<Slip>, Option<Step>);

const NOTHING: Done = (Vec::new(), None);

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
    pub fn wish(&mut self, me: &Key, with: Key, wish: Wish, handle: Option<String>, time_ms: u64, now: Instant) -> Done {
        const NO_HANDLE: Step = Step::Over("Your in-game name is not known yet. Nothing was sent.");
        match wish {
            Wish::Ask(needs) => {
                if self.mine.is_some() || self.said.is_some() { return NOTHING }
                let Some(handle) = handle else { return (vec![], Some(NO_HANDLE)) };
                if let Err(why) = self.start(with, time_ms, now) { return (vec![], Some(Step::Over(why))) }
                let open = Open::new(with, self.number, now + PATIENCE, String::new(), None);
                let slips = open.slips(vec![Note::Ask(handle), Note::Promise(promise(&SQUAD, &open.half.open(), &open.half.nonce, me, &with), needs)]);
                self.mine = Some(open);
                (slips, Some(Step::Asked))
            }
            Wish::Yes => {
                if self.said.is_some() { return NOTHING }
                let Some(at) = self.theirs.iter().position(|open| open.with == with && now < open.until) else { return NOTHING };
                let Some(handle) = handle else { return (vec![], Some(NO_HANDLE)) };
                let mut open = self.theirs.remove(at);
                // If both have asked each other, one yes decides whose squad it is.
                self.mine.take_if(|open| open.with == with);
                let (notes, step) = match open.theirs.take() {
                    // Into the squad of who was asked. They have said everything already, so the number is next.
                    Some(theirs) => {
                        open.until = now + PATIENCE;
                        let Some(step) = open.agree(me, &theirs) else { return (open.slips(vec![Note::Over]), Some(Step::Over(BROKEN))) };
                        (open.opened(), step)
                    }
                    None => {
                        open.until = now + HANDOVER;
                        (vec![Note::Yes(handle), Note::Half(open.half.open(), Needs::default())], Step::Said)
                    }
                };
                let slips = open.slips(notes);
                self.said = Some(open);
                (slips, Some(step))
            }
            Wish::Bring(needs) => {
                if self.said.is_some() || self.mine.as_ref().is_some_and(|open| open.with != with) { return NOTHING }
                // Not back and forth: who was invited says yes or no.
                let Some(at) = self.theirs.iter().position(|open| open.with == with && open.theirs.is_none() && now < open.until) else { return NOTHING };
                let Some(handle) = handle else { return (vec![], Some(NO_HANDLE)) };
                let open = Open { until: now + PATIENCE, ..self.theirs.remove(at) };
                let slips = open.slips(vec![Note::Instead(handle), Note::Half(open.half.open(), needs)]);
                self.mine = Some(open);
                (slips, Some(Step::Asked))
            }
            Wish::No => {
                let before = self.theirs.len();
                self.theirs.retain(|open| open.with != with);
                self.refused.insert(with);
                (vec![], (self.theirs.len() < before).then_some(Step::Over("")))
            }
            Wish::Same(number) => {
                let joins = self.said.as_ref().is_some_and(|open| open.with == with);
                let Some(open) = self.mine.iter_mut().chain(&mut self.said).find(|open| open.with == with) else { return NOTHING };
                if open.same || open.shared.as_ref().is_none_or(|shared| shared.number != number) { return NOTHING }
                open.same = true;
                let step = if joins {
                    open.until = now + PATIENCE + HANDOVER;
                    Step::Waiting
                } else if open.they {
                    open.until = now + HANDOVER;
                    Step::Agreed(open.handle.clone())
                } else { Step::Waiting };
                (open.slips(open.proof(true).map(Note::Same).into_iter().collect()), Some(step))
            }
            Wish::CallOff => match self.mine.take_if(|open| open.with == with).or(self.said.take_if(|open| open.with == with)) {
                Some(open) => {
                    let differ = open.shared.is_some() && !open.same;
                    if differ { self.refused.insert(with); }
                    (open.slips(vec![Note::Over]), Some(Step::Over(if differ { DIFFER } else { "" })))
                }
                None => NOTHING,
            },
            // Only if both players have said that it is the same number.
            Wish::Code(name, secret) => match self.mine.take_if(|open| open.with == with && open.same && open.they) {
                Some(open) => {
                    let sealed = open.cipher().and_then(|cipher| cipher.encrypt(&[0; 24].into(), &[&name[..], &secret].concat()[..]).ok()?.try_into().ok());
                    match sealed { Some(sealed) => (open.slips(vec![Note::Code(sealed)]), Some(Step::Sent)), None => (open.slips(vec![Note::Over]), Some(Step::Over(BROKEN))) }
                }
                None => NOTHING,
            },
        }
    }

    /// `ears`: whether the player sees this one, and has not muted them.
    pub fn hear(&mut self, me: &Key, from: Key, Slip { number, note }: Slip, ears: bool, now: Instant) -> Done {
        let over = |step| (vec![Slip { number, note: Note::Over }], step);
        // What came right before, if this is the rest of it.
        let before = self.begun.remove(&from).filter(|slip| slip.number == number).map(|slip| slip.note);
        let ours = |open: &mut Open| open.with == from && open.number == number;
        match (note, before) {
            (note @ (Note::Ask(_) | Note::Yes(_) | Note::Instead(_) | Note::Open(_)), _) => {
                if self.begun.len() < KNOWN { self.begun.insert(from, Slip { number, note }); }
                NOTHING
            }
            (Note::Promise(promise, needs), Some(Note::Ask(handle))) => {
                let before = self.heard.get(&from).copied();
                let welcome = self.knock(from, number, ears, now);
                if self.heard.get(&from).copied() == before { return NOTHING }
                self.theirs.retain(|open| open.with != from);
                if !welcome || self.theirs.len() >= OPEN { return NOTHING }
                self.theirs.push(Open::new(from, number, now + ASKED, handle.clone(), Some(promise)));
                (vec![], Some(Step::Wants(handle, needs)))
            }
            (Note::Old(handle), _) => (vec![], self.knock(from, number, ears, now).then_some(Step::Old(handle))),
            (Note::Half(half, _), Some(Note::Yes(handle))) => match self.mine.take_if(|open| ours(open) && open.promise.is_none()) {
                Some(open) if open.shared.is_some() => { self.mine = Some(open); NOTHING }
                Some(open) => {
                    let mut open = Open { until: now + PATIENCE, handle, ..open };
                    self.theirs.retain(|open| open.with != from);
                    let Some(step) = open.agree(me, &half) else { return over(Some(Step::Over(BROKEN))) };
                    let slips = open.slips(open.opened());
                    self.mine = Some(open);
                    (slips, Some(step))
                }
                // It was called off in the meantime. Else they would wait for nothing.
                None => over(None),
            },
            // Only as an answer. The player has to say yes to it, as others get their handle then.
            (Note::Half(half, needs), Some(Note::Instead(handle))) => match self.mine.take_if(|open| ours(open) && open.promise.is_none() && open.shared.is_none()) {
                Some(open) => {
                    self.theirs.retain(|open| open.with != from);
                    self.theirs.push(Open { until: now + ASKED, theirs: Some(half), handle: handle.clone(), ..open });
                    (vec![], Some(Step::Invites(handle, needs)))
                }
                None => over(None),
            },
            // Only after our player's yes, and only the promised half. Else they could try until the number fits.
            (Note::Nonce(nonce), Some(Note::Open(half))) => {
                let Some(open) = self.mine.iter_mut().chain(&mut self.said).find(|open| open.with == from && open.number == number && open.shared.is_none()) else { return NOTHING };
                let Some(promised) = open.promise else { return NOTHING };
                let step = (promised == promise(&SQUAD, &half, &nonce, &from, me)).then(|| open.agree(me, &half)).flatten();
                open.until = now + PATIENCE;
                if step.is_some() { return (vec![], step) }
                self.drop_with(&from);
                over(Some(Step::Over(BROKEN)))
            }
            (Note::Same(proof), _) => {
                let joins = self.said.as_mut().is_some_and(ours);
                let Some(open) = self.mine.iter_mut().chain(&mut self.said).find(|open| open.with == from && open.number == number && open.shared.is_some()) else { return NOTHING };
                if !open.proof(false).is_some_and(|right| right.ct_eq(&proof).into()) {
                    self.drop_with(&from);
                    return over(Some(Step::Over(BROKEN)));
                }
                if std::mem::replace(&mut open.they, true) || joins || !open.same { return NOTHING }
                open.until = now + HANDOVER;
                (vec![], Some(Step::Agreed(open.handle.clone())))
            }
            // Nobody gets the player into a squad who was not told yes, and that the number is the same.
            (Note::Code(sealed), _) => {
                let Some(open) = self.said.take_if(|open| ours(open) && open.same) else { return NOTHING };
                let code = open.cipher().and_then(|cipher| cipher.decrypt(&[0; 24].into(), &sealed[..]).ok());
                let code = code.and_then(|code| Some((*code.first_chunk::<5>()?, *code.get(5..)?.first_chunk::<4>()?)));
                (vec![], Some(match code.filter(|(name, secret)| is_name(name) && is_name(&[&secret[..], &letters_from([0])].concat())) {
                    Some((name, secret)) => Step::Code(name, secret),
                    None => Step::Over(BROKEN),
                }))
            }
            (Note::Over, _) => {
                let mut why = None;
                for open in self.mine.take_if(ours).into_iter().chain(self.said.take_if(ours)) {
                    why = Some(if open.shared.is_some() && !open.they { "They did not confirm the number, so there is no squad." } else { "They called it off." });
                }
                self.theirs.retain(|open| { let ends = open.with == from && open.number == number; if ends { why = Some("They called it off.") } !ends });
                (vec![], why.map(Step::Over))
            }
            // Those are for `bond`, or half of something.
            (Note::Befriend(_) | Note::Agree(_) | Note::Part(..) | Note::Promise(..) | Note::Half(..) | Note::Nonce(_), _) => NOTHING,
        }
    }

    fn drop_with(&mut self, id: &Key) -> bool {
        self.mine.take_if(|open| open.with == *id).is_some() | self.said.take_if(|open| open.with == *id).is_some()
    }

    pub fn left(&mut self, id: &Key) -> Option<Step> {
        let before = self.theirs.len();
        self.theirs.retain(|open| open.with != *id);
        self.begun.remove(id);
        let any = self.drop_with(id) | (self.theirs.len() < before);
        any.then_some(Step::Over("They are gone."))
    }

    /// What has taken too long, and what to say to them about it.
    pub fn sweep(&mut self, now: Instant) -> Vec<(Key, Done)> {
        let mut over = Vec::new();
        if let Some(open) = self.mine.take_if(|open| now >= open.until) {
            // They have forgotten a question by themselves. From the yes on they wait.
            let yes = open.shared.is_some();
            over.push((open.with, (if yes { open.slips(vec![Note::Over]) } else { vec![] }, Some(Step::Over(if yes { open.late() } else { "No answer. Perhaps they have an older version, which cannot do this." })))));
        }
        if let Some(open) = self.said.take_if(|open| now >= open.until) {
            let why = if open.shared.is_some() && !open.same { open.late() } else { "The code of their squad did not come." };
            over.push((open.with, (open.slips(vec![Note::Over]), Some(Step::Over(why)))));
        }
        self.theirs.retain(|open| { let ends = now >= open.until; if ends { over.push((open.with, (vec![], Some(Step::Over(""))))) } !ends });
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADA: Key = [1; 32];
    const BOB: Key = [2; 32];
    const EVE: Key = [3; 32];
    const NEEDS: Needs = Needs::PLACE_ONLY;
    const CODE: (Name, Short) = (*b"K7M2Q", *b"83TF");

    /// One of the players, with everything they got to see.
    struct Side { all: Overtures, me: Key, handle: &'static str, seen: Vec<Step>, now: Instant }

    impl Side {
        fn new(me: Key, handle: &'static str, now: Instant) -> Side { Side { all: Overtures::default(), me, handle, seen: vec![], now } }
        fn see(&mut self, (slips, step): Done) -> Vec<Slip> { self.seen.extend(step); slips }
        fn wish(&mut self, with: Key, wish: Wish) -> Vec<Slip> {
            let handle = Some(self.handle.to_string()).filter(|handle| !handle.is_empty());
            let done = self.all.wish(&self.me, with, wish, handle, 1000, self.now);
            self.see(done)
        }
        /// As they go over the net.
        fn hear(&mut self, from: Key, slips: &[Slip]) -> Vec<Slip> {
            slips.iter().flat_map(|slip| { let slip = Slip::read(&slip.write()).expect("readable"); let done = self.all.hear(&self.me, from, slip, true, self.now); self.see(done) }).collect()
        }
        fn number(&self) -> String { self.seen.iter().rev().find_map(|step| match step { Step::Compare(_, number) => Some(number.clone()), _ => None }).expect("a number") }
        fn last(&self) -> &Step { self.seen.last().expect("a step") }
        fn code(&mut self, with: Key) -> Vec<Slip> { self.wish(with, Wish::Code(CODE.0, CODE.1)) }
    }

    fn two() -> (Side, Side) {
        let now = Instant::now();
        (Side::new(ADA, "Ada_L", now), Side::new(BOB, "Bob_B", now))
    }

    fn settle(a: &mut Side, b: &mut Side, mut to_b: Vec<Slip>, mut to_a: Vec<Slip>) {
        while !(to_a.is_empty() && to_b.is_empty()) { (to_a, to_b) = (b.hear(a.me, &to_b), a.hear(b.me, &to_a)); }
    }

    /// Ada asks Bob. Returns her slips.
    fn asked(ada: &mut Side, bob: &mut Side) -> Vec<Slip> {
        let slips = ada.wish(bob.me, Wish::Ask(NEEDS));
        assert_eq!(ada.last(), &Step::Asked);
        assert!(bob.hear(ada.me, &slips).is_empty());
        assert_eq!(bob.last(), &Step::Wants(ada.handle.into(), NEEDS));
        slips
    }

    /// Bob has said yes, and both see a number.
    fn compared() -> (Side, Side) {
        let (mut ada, mut bob) = two();
        asked(&mut ada, &mut bob);
        let yes = bob.wish(ADA, Wish::Yes);
        assert_eq!(bob.last(), &Step::Said);
        settle(&mut ada, &mut bob, vec![], yes);
        assert_eq!((ada.last(), bob.last()), (&Step::Compare("Bob_B".into(), bob.number()), &Step::Compare("Ada_L".into(), ada.number())));
        (ada, bob)
    }

    /// Whoever of the two has the squad: no code before both have said that the number is the same.
    fn joins(host: &mut Side, guest: &mut Side) {
        assert!(host.code(guest.me).is_empty(), "not before anybody has compared");
        let yes = guest.wish(host.me, Wish::Same(guest.number()));
        assert_eq!(guest.last(), &Step::Waiting);
        settle(host, guest, vec![], yes);
        assert!(host.code(guest.me).is_empty(), "not with their yes alone");
        for number in ["", "000 0000"] { assert!(host.wish(guest.me, Wish::Same(number.into())).is_empty(), "a yes to something else") }
        let yes = host.wish(guest.me, Wish::Same(host.number()));
        assert_eq!(host.last(), &Step::Agreed(guest.handle.into()));
        settle(guest, host, vec![], yes);
        let code = host.code(guest.me);
        assert_eq!((host.last(), code.len()), (&Step::Sent, 1));
        assert!(!code[0].write().windows(4).any(|part| part == CODE.1), "sealed");
        let before = guest.seen.len();
        guest.hear(EVE, &code);
        assert_eq!(guest.seen.len(), before, "somebody else's code");
        guest.hear(host.me, &code);
        assert_eq!(guest.last(), &Step::Code(CODE.0, CODE.1));
        guest.hear(host.me, &code);
        assert_eq!((guest.seen.len(), host.code(guest.me).len()), (before + 1, 0), "only once");
    }

    #[test]
    fn a_slip_is_read_as_it_was_written_and_is_never_a_key() {
        let long = "x".repeat(MAX_HANDLE);
        for note in [Note::Ask("Ada_L".into()), Note::Promise([7; 32], NEEDS), Note::Yes(long), Note::Instead("Bob_B".into()), Note::Half([0; 32], NEEDS), Note::Half([0; 32], Needs::default()), Note::Open([1; 32]), Note::Nonce([2; 32]), Note::Same([3; 32]), Note::Code([4; SEALED]), Note::Over, Note::Old("Ada_L".into())] {
            let slip = Slip { number: 0xffff_ffff_ffff, note };
            assert_eq!(Slip::read(&slip.write()), Some(slip));
        }
        assert_eq!(Slip::read(&[&(1u64 << 47).to_be_bytes()[..], &[7; 32]].concat()), None, "a key");
        let mut empty = Slip { number: 1, note: Note::Ask("a".into()) }.write();
        empty[8] = 0;
        assert_eq!(Slip::read(&empty), None, "no handle");
        assert_eq!(Slip::read(&empty[1..]), None);
    }

    #[test]
    fn who_asks_is_known_first_and_the_code_comes_last() {
        let (mut ada, mut bob) = compared();
        joins(&mut ada, &mut bob);
        let (mut ada, mut bob) = two();
        asked(&mut ada, &mut bob);
        let yes = bob.wish(ADA, Wish::Yes);
        let before = ada.seen.len();
        ada.hear(EVE, &yes);
        assert_eq!(ada.seen.len(), before, "somebody else's yes");
        ada.hear(BOB, &yes);
        ada.hear(BOB, &yes);
        assert_eq!(ada.seen.len(), before + 1, "only once");
    }

    /// Bob has a squad already and wants Ada in it. She has not agreed to that yet, so she is asked.
    #[test]
    fn who_is_asked_can_offer_their_own_squad() {
        let (mut ada, mut bob) = two();
        assert!(bob.wish(ADA, Wish::Bring(NEEDS)).is_empty(), "nobody has asked");
        asked(&mut ada, &mut bob);
        let instead = bob.wish(ADA, Wish::Bring(NEEDS));
        assert_eq!(bob.last(), &Step::Asked);
        let before = ada.seen.len();
        ada.hear(EVE, &instead);
        assert_eq!(ada.seen.len(), before, "somebody else's squad");
        assert!(ada.hear(BOB, &instead).is_empty());
        assert_eq!(ada.last(), &Step::Invites("Bob_B".into(), NEEDS));
        assert!(matches!(ada.hear(BOB, &instead)[..], [Slip { note: Note::Over, .. }]), "only once");
        assert!(ada.wish(BOB, Wish::Bring(NEEDS)).is_empty(), "not back and forth");
        assert!(bob.code(ADA).is_empty() && ada.code(BOB).is_empty(), "not before her yes, and it is not her squad any more");
        let yes = ada.wish(BOB, Wish::Yes);
        settle(&mut bob, &mut ada, vec![], yes);
        assert_eq!(ada.number(), bob.number());
        joins(&mut bob, &mut ada);
        // Ada calls it off before she hears of it: then Bob does not wait for nothing.
        let (mut ada, mut bob) = two();
        asked(&mut ada, &mut bob);
        ada.wish(BOB, Wish::CallOff);
        let over = ada.hear(BOB, &bob.wish(ADA, Wish::Bring(NEEDS)));
        bob.hear(ADA, &over);
        assert_eq!(bob.last(), &Step::Over("They called it off."));
    }

    /// What a dishonest server can do: it is "Bob" for Ada and "Ada" for Bob.
    #[test]
    fn somebody_in_between_shows_in_the_number_or_breaks_the_promise() {
        let (mut ada, mut bob) = two();
        let (mut as_bob, mut as_ada) = (Side::new(BOB, "Bob_B", ada.now), Side::new(ADA, "Ada_L", ada.now));
        asked(&mut ada, &mut as_bob);
        asked(&mut as_ada, &mut bob);
        let (one, two_) = (as_bob.wish(ADA, Wish::Yes), bob.wish(ADA, Wish::Yes));
        settle(&mut ada, &mut as_bob, vec![], one);
        settle(&mut as_ada, &mut bob, vec![], two_);
        assert_ne!(ada.number(), bob.number());
        // The one in between says yes to everything. Ada sees another number than Bob, and says so.
        let yes = as_bob.wish(ADA, Wish::Same(as_bob.number()));
        ada.hear(BOB, &yes);
        assert!(ada.code(BOB).is_empty(), "no code without Ada's own yes");
        let over = ada.wish(BOB, Wish::CallOff);
        assert!(matches!((ada.last(), &over[..]), (Step::Over(DIFFER), [Slip { note: Note::Over, .. }])));
        assert!(ada.code(BOB).is_empty());
        // Another half than the promised one, to make the number fit.
        let (mut ada, mut bob) = two();
        let slips = asked(&mut ada, &mut bob);
        bob.wish(ADA, Wish::Yes);
        let other = Half::new();
        let lie = [Note::Open(other.open()), Note::Nonce(other.nonce)].map(|note| Slip { number: slips[0].number, note });
        assert!(matches!(bob.hear(ADA, &lie)[..], [Slip { note: Note::Over, .. }]));
        assert_eq!(bob.last(), &Step::Over(BROKEN));
        // A yes that the other player did not give.
        let (mut ada, _) = compared();
        ada.wish(BOB, Wish::Same(ada.number()));
        ada.hear(BOB, &[Slip { number: 1000, note: Note::Same([9; 32]) }]);
        assert!(ada.last() == &Step::Over(BROKEN) && ada.code(BOB).is_empty());
    }

    /// The first half before the player has said yes to the question would show the number too early.
    #[test]
    fn nothing_is_skipped() {
        let (mut ada, mut bob) = two();
        let slips = asked(&mut ada, &mut bob);
        let open = ada.all.mine.as_ref().unwrap();
        let early = open.slips(open.opened());
        let before = bob.seen.len();
        assert!(bob.hear(ADA, &early).is_empty() && bob.seen.len() == before);
        assert!(bob.hear(ADA, &[Slip { number: slips[0].number, note: Note::Code([0; SEALED]) }]).is_empty() && bob.seen.len() == before, "no yes was said");
        let (_, mut bob) = compared();
        let before = bob.seen.len();
        assert!(bob.hear(ADA, &[Slip { number: 1000, note: Note::Code([0; SEALED]) }]).is_empty() && bob.seen.len() == before, "the number was not confirmed");
    }

    #[test]
    fn nothing_is_said_without_a_question_or_a_handle() {
        let (mut ada, mut bob) = two();
        ada.handle = "";
        assert!(ada.wish(BOB, Wish::Ask(NEEDS)).is_empty() && matches!(ada.last(), Step::Over(_)));
        assert!(bob.wish(ADA, Wish::Yes).is_empty(), "nobody has asked");
        ada.handle = "Ada_L";
        asked(&mut ada, &mut bob);
        bob.handle = "";
        assert!(bob.wish(ADA, Wish::Yes).is_empty() && matches!(bob.last(), Step::Over(_)));
        (bob.handle, bob.now) = ("Bob_B", bob.now + ASKED);
        assert!(bob.wish(ADA, Wish::Yes).is_empty(), "too late");
    }

    /// 0.9.0 sends the code without a number. It gets no answer, and is not asked in a way that it understands.
    #[test]
    fn an_older_version_gets_no_code() {
        let (mut ada, mut bob) = two();
        assert!(bob.hear(ADA, &[Slip { number: 5, note: Note::Old("Ada_L".into()) }]).is_empty());
        assert_eq!(bob.last(), &Step::Old("Ada_L".into()));
        assert!(bob.wish(ADA, Wish::Yes).is_empty() && bob.wish(ADA, Wish::Bring(NEEDS)).is_empty() && bob.code(ADA).is_empty());
        let known = 1..=5;
        assert!(ada.wish(BOB, Wish::Ask(NEEDS)).iter().all(|slip| !known.contains(&slip.write()[1])));
        for kind in [2, 3, 5] {
            let mut slip = Slip { number: 1000, note: Note::Old("K7M2Q83TF".into()) }.write();
            slip[1] = kind;
            assert_eq!(Slip::read(&slip), None);
        }
    }

    #[test]
    fn a_no_is_not_told_and_ends_the_asking() {
        let (mut ada, mut bob) = two();
        let first = asked(&mut ada, &mut bob);
        assert!(bob.wish(ADA, Wish::No).is_empty() && bob.last() == &Step::Over(""));
        ada.now += PATIENCE;
        let swept = ada.all.sweep(ada.now);
        assert!(matches!(&swept[..], [(BOB, (slips, Some(Step::Over(_))))] if slips.is_empty()));
        let (again, before) = (ada.wish(BOB, Wish::Ask(NEEDS)), bob.seen.len());
        assert!(again[0].number > first[0].number);
        bob.now = ada.now;
        assert!(bob.hear(ADA, &again).is_empty() && bob.seen.len() == before);
    }

    #[test]
    fn who_waits_after_the_yes_is_told_that_it_took_too_long() {
        let (mut ada, mut bob) = compared();
        let swept = ada.all.sweep(ada.now + PATIENCE);
        let [(BOB, (slips, Some(Step::Over(_))))] = &swept[..] else { panic!("{swept:?}") };
        bob.hear(ADA, slips);
        assert!(matches!(bob.last(), Step::Over(_)) && bob.all.sweep(bob.now + PATIENCE * 2).is_empty());
    }

    #[test]
    fn an_old_question_or_many_of_them_do_not_come_through() {
        let (mut ada, mut bob) = two();
        let slips = asked(&mut ada, &mut bob);
        let next = |by: u64| slips.iter().map(|slip| Slip { number: slip.number + by, ..slip.clone() }).collect::<Vec<_>>();
        let before = bob.seen.len();
        bob.hear(ADA, &next(1));
        bob.now += AGAIN * 2;
        bob.hear(ADA, &slips);
        assert_eq!(bob.seen.len(), before, "too soon, or played again");
        bob.hear(ADA, &next(1));
        assert_eq!(bob.seen.len(), before + 1);
        for slip in &slips { assert_eq!(bob.all.hear(&BOB, EVE, slip.clone(), false, bob.now), NOTHING, "the player does not want to be asked") }
        (10..30).for_each(|n| { bob.hear([n; 32], &slips); });
        assert_eq!(bob.seen.len() - before - 1, OPEN - 1);
    }

    #[test]
    fn if_both_ask_one_yes_decides_and_two_end_it() {
        let both = || {
            let (mut ada, mut bob) = two();
            asked(&mut ada, &mut bob);
            let slips = bob.wish(ADA, Wish::Ask(NEEDS));
            ada.hear(BOB, &slips);
            assert_eq!(ada.last(), &Step::Wants("Bob_B".into(), NEEDS));
            (ada, bob)
        };
        let (mut ada, mut bob) = both();
        let yes = bob.wish(ADA, Wish::Yes);
        settle(&mut ada, &mut bob, vec![], yes);
        assert!(ada.wish(BOB, Wish::Yes).is_empty(), "it is decided");
        joins(&mut ada, &mut bob);
        let (mut ada, mut bob) = both();
        let (yes, also) = (bob.wish(ADA, Wish::Yes), ada.wish(BOB, Wish::Yes));
        settle(&mut ada, &mut bob, also, yes);
        assert!(matches!((ada.last(), bob.last()), (Step::Over(_), Step::Over(_))));
    }

    #[test]
    fn who_calls_it_off_or_goes_ends_it_for_both() {
        let (mut ada, mut bob) = two();
        asked(&mut ada, &mut bob);
        let yes = bob.wish(ADA, Wish::Yes);
        let over = ada.wish(BOB, Wish::CallOff);
        // The yes was on its way already. The answer to it says that it is over.
        assert_eq!(ada.hear(BOB, &yes), over);
        bob.hear(ADA, &over);
        assert_eq!(bob.last(), &Step::Over("They called it off."));
        let before = bob.seen.len();
        bob.hear(ADA, &over);
        assert_eq!(bob.seen.len(), before);
        let (mut ada, mut bob) = compared();
        let over = bob.wish(ADA, Wish::CallOff);
        ada.hear(BOB, &over);
        assert!(bob.last() == &Step::Over(DIFFER) && matches!(ada.last(), Step::Over(why) if why.contains("did not confirm")));
        let (mut ada, mut bob) = two();
        asked(&mut ada, &mut bob);
        assert_eq!((ada.all.left(&BOB), ada.all.left(&BOB)), (Some(Step::Over("They are gone.")), None));
    }
}

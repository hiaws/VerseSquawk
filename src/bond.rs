//! Two strangers become friends, with the same steps as two members of a squad, see `ally`. They do not know each
//! other's in-game handle yet, so who asks says theirs with the question, and who accepts says theirs with the yes.
//! Both have held a button for it.
//!
//! It goes the way of an overture: in slips of the size of a key, sealed for the other one alone. What does not fit
//! into one goes in several. Who says no to the question, or never answers it, tells the other one nothing.
use crate::ally::{Ally, Sight, Step};
use crate::codes::Key;
use crate::friends::Identity;
use crate::overture::{Note, Overtures, Slip};
use std::time::Instant;

struct With {
    who: Key,
    number: u64,
    /// Their in-game handle, as soon as they have said it.
    handle: Option<String>,
}

/// One at a time, during one transmission.
#[derive(Default)]
pub struct Bond {
    ally: Ally,
    with: Option<With>,
    /// Somebody's question, of which only the handle is here yet.
    coming: Option<With>,
    /// The one before, who may have missed the end.
    last: Option<With>,
    /// The player's own handle, as they said it.
    mine: String,
    half: Option<Key>,
    id: [Option<Key>; 2],
}

/// What to say to them, and what the player gets to see.
pub type Said = (Vec<Slip>, Option<Sight>);

const NOTHING: Said = (Vec::new(), None);

fn split(step: Step) -> Vec<Note> {
    let part = |at, bytes: &[u8]| {
        let mut part = [0; 32];
        part[..bytes.len()].copy_from_slice(bytes);
        Note::Part(at, part)
    };
    match step {
        Step::Ask { promise } => vec![part(0, &promise)],
        Step::Take { half } => vec![part(1, &half)],
        Step::Open { half, nonce } => vec![part(2, &half), part(3, &nonce)],
        Step::Id { nonce, sealed } => [&nonce[..], &sealed].concat().chunks(32).zip(4..).map(|(bytes, at)| part(at, bytes)).collect(),
        Step::Proof { proof } => vec![part(7, &proof)],
        Step::More => vec![part(8, &[])],
        Step::No => vec![Note::Over],
    }
}

impl Bond {
    /// Their handle, for the player to see.
    pub fn handle(&self, who: &Key) -> Option<String> {
        self.with.iter().chain(&self.coming).chain(&self.last).find(|with| with.who == *who)?.handle.clone()
    }

    fn slips(&self, number: u64, steps: Vec<Step>) -> Vec<Slip> {
        let hello = |step: &Step| matches!(step, Step::Take { .. }).then(|| Note::Agree(self.mine.clone()));
        steps.into_iter().flat_map(|step| hello(&step).into_iter().chain(split(step))).map(|note| Slip { number, note }).collect()
    }

    /// Whoever is done or gone is no longer with us.
    fn tidy(&mut self) {
        if self.ally.with().is_none() {
            if let Some(with) = self.with.take() { self.last = Some(with) }
            (self.half, self.id) = (None, [None; 2]);
        }
    }

    /// Our player wants this stranger as a friend, and has agreed to say `handle`.
    pub fn ask(&mut self, gate: &mut Overtures, me: &Key, who: Key, handle: String, time_ms: u64, now: Instant) -> Said {
        if self.ally.with().is_some() { return NOTHING }
        let number = match gate.start(who, time_ms, now) { Ok(number) => number, Err(why) => return (vec![], Some(Sight::Over(why))) };
        let (steps, sight) = self.ally.ask(me, who);
        self.mine = handle.clone();
        self.with = Some(With { who, number, handle: None });
        let mut slips = vec![Slip { number, note: Note::Befriend(handle) }];
        slips.extend(self.slips(number, steps));
        (slips, sight)
    }

    /// Our player's answer. With a yes to the question, they have agreed to say `handle`.
    pub fn answer(&mut self, gate: &mut Overtures, mine: &Identity, who: &Key, yes: bool, same: Option<&str>, handle: Option<String>) -> Said {
        let Some(number) = self.with.as_ref().filter(|with| with.who == *who).map(|with| with.number) else { return NOTHING };
        let question = self.ally.is_question();
        if question && yes {
            let Some(handle) = handle else { return NOTHING };
            self.mine = handle;
        }
        let (steps, sight) = self.ally.answer(mine, who, yes, same);
        let slips = if question && !yes { gate.refuse(*who); vec![] } else { self.slips(number, steps) };
        self.tidy();
        (slips, sight)
    }

    /// `ears`: whether the player sees this one, and has not muted them.
    pub fn hear(&mut self, gate: &mut Overtures, mine: &Identity, me: &Key, from: &Key, Slip { number, note }: Slip, ears: bool, now: Instant) -> Said {
        let current = self.with.as_ref().is_some_and(|with| with.who == *from && with.number == number);
        let step = match note {
            Note::Befriend(handle) => {
                if gate.knock(*from, number, ears, now) { self.coming = Some(With { who: *from, number, handle: Some(handle) }) }
                return NOTHING;
            }
            Note::Part(0, promise) => {
                let Some(coming) = self.coming.take_if(|with| with.who == *from && with.number == number) else { return NOTHING };
                let (steps, sight) = self.ally.hear(mine, me, from, Step::Ask { promise });
                // Both have asked. Who has the smaller id goes on with the own question, and knows their handle now.
                let ours = steps.is_empty() && sight.is_none();
                if ours {
                    if let Some(with) = self.with.as_mut().filter(|with| with.who == *from) { with.handle = coming.handle }
                    return NOTHING;
                }
                // Busy, or not welcome. That is nobody's business.
                if matches!(steps[..], [Step::No]) { return NOTHING }
                self.with = Some(coming);
                return (self.slips(number, steps), sight);
            }
            Note::Agree(handle) => {
                if let Some(with) = self.with.as_mut().filter(|_| current) { with.handle = Some(handle) }
                return NOTHING;
            }
            Note::Over if current => Step::No,
            Note::Part(8, _) if current || self.last.as_ref().is_some_and(|last| last.who == *from && last.number == number) => Step::More,
            Note::Part(at, bytes) if current => match (at, self.half, self.id) {
                (1, ..) => Step::Take { half: bytes },
                (2, ..) => { self.half = Some(bytes); return NOTHING }
                (3, Some(half), _) => Step::Open { half, nonce: bytes },
                (4 | 5, ..) => { self.id[usize::from(at - 4)] = Some(bytes); return NOTHING }
                (6, _, [Some(one), Some(two)]) => {
                    let all = [&one[..], &two, &bytes[..8]].concat();
                    let Some((nonce, sealed)) = all.split_first_chunk::<24>() else { return NOTHING };
                    Step::Id { nonce: *nonce, sealed: sealed.into() }
                }
                (7, ..) => Step::Proof { proof: bytes },
                _ => return NOTHING,
            },
            _ => return NOTHING,
        };
        // Nobody becomes a friend without a handle.
        if matches!(step, Step::Take { .. }) && self.with.as_ref().is_none_or(|with| with.handle.is_none()) {
            self.ally.end(None);
            self.tidy();
            return (vec![Slip { number, note: Note::Over }], Some(Sight::Over("Their in-game name is not known, so nobody was added.")));
        }
        let (steps, sight) = self.ally.hear(mine, me, from, step);
        let slips = self.slips(number, steps);
        self.tidy();
        (slips, sight)
    }

    /// What to say again, and whom we waited for in vain.
    pub fn sweep(&mut self, mine: &Identity) -> Option<(Key, Said)> {
        let number = self.with.as_ref()?.number;
        let question = self.ally.is_question();
        if let Some(who) = self.ally.late() {
            self.tidy();
            let slips = if question { vec![] } else { vec![Slip { number, note: Note::Over }] };
            return Some((who, (slips, Some(Sight::Over(if question { "" } else { "There was no answer for two minutes." })))));
        }
        let (who, steps) = self.ally.again(mine)?;
        Some((who, (self.slips(number, steps), None)))
    }

    /// This one is gone, or without a name we are.
    pub fn end(&mut self, who: Option<&Key>) -> Option<Key> {
        let who = self.ally.end(who);
        self.tidy();
        who
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::random;

    struct Side { bond: Bond, gate: Overtures, me: Key, id: Identity, seen: Vec<Sight> }

    impl Side {
        fn new(first: u8) -> Side { let mut me: Key = random(); me[0] = first; Side { bond: Bond::default(), gate: Overtures::default(), me, id: Identity::new(random()), seen: vec![] } }
        fn see(&mut self, (slips, sight): Said) -> Vec<Slip> { self.seen.extend(sight); slips }
        fn ask(&mut self, who: &Side, handle: &str) -> Vec<Slip> { let said = self.bond.ask(&mut self.gate, &self.me, who.me, handle.into(), 1000, Instant::now()); self.see(said) }
        fn answer(&mut self, who: &Key, yes: bool, same: Option<&str>, handle: &str) -> Vec<Slip> { let said = self.bond.answer(&mut self.gate, &self.id, who, yes, same, Some(handle.into()).filter(|h: &String| !h.is_empty())); self.see(said) }
        fn hear(&mut self, from: &Key, slips: Vec<Slip>, ears: bool) -> Vec<Slip> {
            // As they go over the net.
            slips.into_iter().flat_map(|slip| { let slip = Slip::read(&slip.write()).expect("readable"); let said = self.bond.hear(&mut self.gate, &self.id, &self.me, from, slip, ears, Instant::now()); self.see(said) }).collect()
        }
        fn number(&self) -> Option<String> { self.seen.iter().find_map(|sight| match sight { Sight::Compare(number) => Some(number.clone()), _ => None }) }
        fn friend(&self) -> Option<Key> { self.seen.iter().find_map(|sight| match sight { Sight::Done(id) => Some(*id), _ => None }) }
    }

    fn settle(a: &mut Side, b: &mut Side, mut to_b: Vec<Slip>, mut to_a: Vec<Slip>) {
        while !(to_a.is_empty() && to_b.is_empty()) {
            let (from_b, from_a) = (b.hear(&a.me, std::mem::take(&mut to_b), true), a.hear(&b.me, std::mem::take(&mut to_a), true));
            (to_a, to_b) = (from_b, from_a);
        }
    }

    fn confirm(a: &mut Side, b: &mut Side) {
        let number = a.number().expect("a number");
        assert_eq!(Some(&number), b.number().as_ref());
        let (one, two) = (a.answer(&b.me, true, Some(&number), ""), b.answer(&a.me, true, Some(&number), ""));
        settle(a, b, one, two);
        assert_eq!((a.friend(), b.friend()), (Some(b.id.id()), Some(a.id.id())));
    }

    #[test]
    fn two_strangers_become_friends_and_know_each_others_handle() {
        let (mut a, mut b) = (Side::new(1), Side::new(2));
        let ask = a.ask(&b, "Ada_L");
        settle(&mut a, &mut b, ask, vec![]);
        assert_eq!((&b.seen[..], b.bond.handle(&a.me).as_deref(), a.bond.handle(&b.me)), (&[Sight::Wants][..], Some("Ada_L"), None));
        assert!(b.answer(&a.me, true, None, "").is_empty(), "not without a handle of our own");
        let yes = b.answer(&a.me, true, None, "Bob_B");
        settle(&mut a, &mut b, vec![], yes);
        assert_eq!(a.bond.handle(&b.me).as_deref(), Some("Bob_B"));
        confirm(&mut a, &mut b);
    }

    #[test]
    fn both_ask_at_once() {
        for (one, two) in [(1, 2), (2, 1)] {
            let (mut a, mut b) = (Side::new(one), Side::new(two));
            let (from_a, from_b) = (a.ask(&b, "Ada_L"), b.ask(&a, "Bob_B"));
            settle(&mut a, &mut b, from_a, from_b);
            assert_eq!((a.bond.handle(&b.me).as_deref(), b.bond.handle(&a.me).as_deref()), (Some("Bob_B"), Some("Ada_L")));
            confirm(&mut a, &mut b);
        }
    }

    #[test]
    fn a_no_is_not_reported_and_they_cannot_ask_again() {
        let (mut a, mut b) = (Side::new(1), Side::new(2));
        let ask = a.ask(&b, "Ada_L");
        b.hear(&a.me, ask, true);
        assert!(b.answer(&a.me, false, None, "").is_empty());
        let (mut later, before) = (Side { me: a.me, ..Side::new(1) }, b.seen.len());
        let ask = later.ask(&b, "Ada_L");
        assert!(b.hear(&a.me, ask, true).is_empty() && b.seen.len() == before);
    }

    #[test]
    fn who_is_muted_or_comes_while_another_one_asks_is_not_heard() {
        let (mut a, mut b, mut c) = (Side::new(1), Side::new(2), Side::new(3));
        let ask = a.ask(&b, "Ada_L");
        assert!(b.hear(&a.me, ask, false).is_empty() && b.seen.is_empty(), "muted");
        let mut b = Side::new(2);
        let (one, two) = (Side { me: a.me, ..Side::new(1) }.ask(&b, "Ada_L"), c.ask(&b, "Eve_E"));
        b.hear(&a.me, one, true);
        assert!(b.hear(&c.me, two, true).is_empty() && b.seen == [Sight::Wants] && b.bond.handle(&a.me).as_deref() == Some("Ada_L"));
    }

    #[test]
    fn a_yes_without_a_handle_makes_no_friend() {
        let (mut a, mut b) = (Side::new(1), Side::new(2));
        let ask = a.ask(&b, "Ada_L");
        settle(&mut a, &mut b, ask, vec![]);
        let yes: Vec<Slip> = b.answer(&a.me, true, None, "Bob_B").into_iter().filter(|slip| !matches!(slip.note, Note::Agree(_))).collect();
        settle(&mut a, &mut b, vec![], yes);
        assert!(matches!(a.seen[..], [Sight::Asked, Sight::Over(_)]) && matches!(b.seen.last(), Some(Sight::Over(_))));
    }

    #[test]
    fn a_lost_end_comes_again() {
        let (mut a, mut b) = (Side::new(1), Side::new(2));
        let ask = a.ask(&b, "Ada_L");
        settle(&mut a, &mut b, ask, vec![]);
        let yes = b.answer(&a.me, true, None, "Bob_B");
        settle(&mut a, &mut b, vec![], yes);
        let number = a.number().unwrap();
        let (one, _) = (a.answer(&b.me, true, Some(&number), ""), b.answer(&a.me, true, Some(&number), "")); // hers is lost
        let back = b.hear(&a.me, one, true);
        settle(&mut a, &mut b, vec![], back);
        // One of them is done, and the other one asks for more.
        let more = |number| vec![Slip { number, note: Note::Part(8, [0; 32]) }];
        let (to_a, to_b) = (more(1000), more(1000));
        settle(&mut a, &mut b, to_b, to_a);
        settle(&mut a, &mut b, more(1000), more(1000));
        assert_eq!((a.friend(), b.friend()), (Some(b.id.id()), Some(a.id.id())));
    }
}

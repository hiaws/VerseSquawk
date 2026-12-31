//! How two members of a squad become friends without copying codes. Everything goes through the
//! squad, where the others can read it, so the two first agree on a key of their own:
//!
//!   one    a promise about their half of the key
//!   other  their half
//!   one    the first half, as promised
//!
//! From both halves follows a number of six digits, which both screens show. If anybody in between
//! had put in halves of their own, the numbers would differ, and because of the promise nobody can
//! try until they fit: there is one chance in a million. So the two read the number to each other.
//! Only when both say that it is the same do they send their permanent ids, sealed. A message can get
//! lost, so who still waits says it again.
use crate::codes::Key;
use crate::crypto::random;
use crate::friends::Identity;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::XChaCha20Poly1305;
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

const PATIENCE: Duration = Duration::from_secs(120);
/// How often the last steps are said again while the other one's are missing.
const AGAIN: Duration = Duration::from_secs(5);
/// After so many tries that did not fit, a member cannot ask any more.
const STRIKES: u8 = 3;

#[derive(Clone, Serialize, Deserialize)]
pub enum Step {
    Ask { promise: Key },
    Take { half: Key },
    Open { half: Key, nonce: Key },
    /// The permanent id, sealed.
    Id { nonce: [u8; 24], sealed: Vec<u8> },
    /// That the id is really ours.
    Proof { proof: Key },
    /// Something of you is still missing here.
    More,
    No,
}

/// What the player gets to see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sight {
    Asked,
    Wants,
    Compare(String),
    Waiting,
    /// The permanent id of the new friend.
    Done(Key),
    Over(&'static str),
}

/// What follows from both halves.
pub(crate) struct Shared {
    pub key: Zeroizing<Key>,
    pub about: Key,
    /// Six digits, for both screens.
    pub number: String,
}

/// What the key is for, so that nothing made for the one is good for the other.
pub(crate) struct Purpose {
    promise: &'static [u8],
    key: &'static [u8],
}

const FRIENDS: Purpose = Purpose { promise: b"transponder v4 promise", key: b"transponder v4 ally" };
/// See `overture`.
pub(crate) const SQUAD: Purpose = Purpose { promise: b"transponder v5 pact promise", key: b"transponder v5 pact" };

/// Our half of such a key.
pub(crate) struct Half {
    secret: StaticSecret,
    pub nonce: Key,
}

impl Half {
    pub fn new() -> Half {
        Half { secret: StaticSecret::from(random::<32>()), nonce: random() }
    }

    pub fn open(&self) -> Key {
        PublicKey::from(&self.secret).to_bytes()
    }

    /// `first`: whether we are the one who has made the promise. None if their half is a trick.
    pub fn agree(&self, purpose: &Purpose, first: bool, me: &Key, with: &Key, theirs: &Key) -> Option<Shared> {
        let shared = self.secret.diffie_hellman(&PublicKey::from(*theirs));
        if !shared.was_contributory() {
            return None;
        }
        let mine = self.open();
        let parts = if first { [me, with, &mine, theirs] } else { [with, me, theirs, &mine] };
        let from = Hkdf::<Sha256>::new(Some(purpose.key), shared.as_bytes());
        let (mut key, mut about, mut number) = (Zeroizing::new([0; 32]), [0; 32], [0; 8]);
        for (label, out) in [(&b"key"[..], &mut key[..]), (b"about", &mut about[..]), (b"number", &mut number[..])] {
            from.expand(&[label, &parts.map(|part| &part[..]).concat()].concat(), out).ok()?;
        }
        let number = u64::from_be_bytes(number) % 1_000_000;
        Some(Shared { key, about, number: format!("{:03} {:03}", number / 1000, number % 1000) })
    }
}

struct Talk {
    with: Key,
    first: bool,
    half: Half,
    promise: Option<Key>,
    /// Whether we have shown our half. Only then can the other one open theirs.
    taken: bool,
    shared: Option<Shared>,
    /// Whether our player has said that the number is the same.
    same: bool,
    their_id: Option<Key>,
    since: Instant,
    said: Instant,
}

/// One at a time.
#[derive(Default)]
pub struct Ally {
    talk: Option<Talk>,
    /// Members to whom the player said no. They cannot ask again.
    refused: HashSet<Key>,
    /// How often it did not fit with a member.
    strikes: HashMap<Key, u8>,
    /// The last one that worked, in case the other side has missed the end.
    done: Option<(Key, Vec<Step>)>,
}

type Said = (Vec<Step>, Option<Sight>);

pub(crate) fn promise(purpose: &Purpose, half: &Key, nonce: &Key, first: &Key, second: &Key) -> Key {
    let mut hash = Sha256::new_with_prefix(purpose.promise);
    [half, nonce, first, second].iter().for_each(|part| hash.update(part));
    hash.finalize().into()
}

impl Talk {
    fn new(with: Key, first: bool, promise: Option<Key>) -> Talk {
        Talk { with, first, half: Half::new(), promise, taken: false, shared: None, same: false, their_id: None, since: Instant::now(), said: Instant::now() }
    }

    fn agree(&mut self, me: &Key, theirs: &Key) -> Option<String> {
        self.shared = Some(self.half.agree(&FRIENDS, self.first, me, &self.with, theirs)?);
        self.shared.as_ref().map(|shared| shared.number.clone())
    }

    /// Our id, and if we know theirs, the proof that it is ours.
    fn show(&self, mine: &Identity) -> Vec<Step> {
        let Some(shared) = self.shared.as_ref().filter(|_| self.same) else { return vec![] };
        let (nonce, side): ([u8; 24], _) = (random(), [u8::from(self.first)]);
        let cipher = XChaCha20Poly1305::new(&(*shared.key).into());
        let sealed = cipher.encrypt(&nonce.into(), Payload { msg: &mine.id(), aad: &side }).unwrap_or_default();
        let proof = self.their_id.and_then(|theirs| mine.proof(&theirs, &[&shared.about[..], &side].concat()));
        std::iter::once(Step::Id { nonce, sealed }).chain(proof.map(|proof| Step::Proof { proof })).collect()
    }
}

impl Ally {
    pub fn with(&self) -> Option<Key> {
        self.talk.as_ref().map(|talk| talk.with)
    }

    /// Whether somebody waits for our player's first yes or no.
    pub fn is_question(&self) -> bool {
        self.talk.as_ref().is_some_and(|talk| !talk.first && !talk.taken)
    }

    /// Our player wants this member as a friend.
    pub fn ask(&mut self, me: &Key, with: Key) -> Said {
        if self.talk.is_some() {
            return (vec![], None);
        }
        let talk = Talk::new(with, true, None);
        let step = Step::Ask { promise: promise(&FRIENDS, &talk.half.open(), &talk.half.nonce, me, &with) };
        self.talk = Some(talk);
        (vec![step], Some(Sight::Asked))
    }

    /// Our player answered: to the question of somebody else, or whether the number is the same. A yes
    /// to the number has to name it, so that a yes to the question cannot count for both.
    pub fn answer(&mut self, mine: &Identity, with: &Key, yes: bool, number: Option<&str>) -> Said {
        let Some(talk) = self.talk.as_mut().filter(|talk| talk.with == *with) else { return (vec![], None) };
        if !yes {
            if !talk.first && talk.shared.is_none() {
                self.refused.insert(talk.with);
            }
            let differ = talk.shared.is_some() && !talk.same;
            if differ {
                *self.strikes.entry(talk.with).or_default() += 1;
            }
            let why = if differ { "The numbers do not match, so nobody was added. The connection may be intercepted." } else { "Not added." };
            self.talk = None;
            return (vec![Step::No], Some(Sight::Over(why)));
        }
        match &talk.shared {
            // The question. Two people who asked each other are both `first`, see `hear`.
            None if !talk.first && !talk.taken && number.is_none() => {
                talk.taken = true;
                (vec![Step::Take { half: talk.half.open() }], Some(Sight::Asked))
            }
            Some(shared) if !talk.same && number == Some(&shared.number) => {
                (talk.same, talk.said) = (true, Instant::now());
                (talk.show(mine), Some(Sight::Waiting))
            }
            _ => (vec![], None),
        }
    }

    /// `from` said this to us. The squad has made sure that it was them.
    pub fn hear(&mut self, mine: &Identity, me: &Key, from: &Key, step: Step) -> Said {
        const BROKEN: Sight = Sight::Over("The check failed, so nobody was added. The connection may be intercepted.");
        let current = self.talk.as_mut().filter(|talk| talk.with == *from);
        let result: Option<Said> = match (step, current) {
            (Step::Ask { promise }, None) => {
                if self.talk.is_some() || self.refused.contains(from) || self.strikes.get(from).is_some_and(|strikes| *strikes >= STRIKES) {
                    return (vec![Step::No], None);
                }
                self.talk = Some(Talk::new(*from, false, Some(promise)));
                return (vec![], Some(Sight::Wants));
            }
            // Both asked at the same time. The one with the smaller id goes on as the one who asked.
            (Step::Ask { promise }, Some(talk)) if talk.first && talk.shared.is_none() => {
                if me < from {
                    return (vec![], None);
                }
                *talk = Talk { taken: true, ..Talk::new(*from, false, Some(promise)) };
                Some((vec![Step::Take { half: talk.half.open() }], None))
            }
            (Step::Take { half }, Some(talk)) if talk.first && talk.shared.is_none() => {
                let open = Step::Open { half: talk.half.open(), nonce: talk.half.nonce };
                talk.agree(me, &half).map(|number| (vec![open], Some(Sight::Compare(number))))
            }
            (Step::Open { half, nonce }, Some(talk)) if talk.taken && talk.shared.is_none() => {
                let kept = talk.promise == Some(promise(&FRIENDS, &half, &nonce, from, me));
                kept.then(|| talk.agree(me, &half)).flatten().map(|number| (vec![], Some(Sight::Compare(number))))
            }
            (Step::Id { nonce, sealed }, Some(talk)) if talk.shared.is_some() => {
                let key = talk.shared.as_ref().map_or([0; 32], |shared| *shared.key);
                let id = XChaCha20Poly1305::new(&key.into()).decrypt(&nonce.into(), Payload { msg: &sealed, aad: &[u8::from(!talk.first)] }).ok();
                let id: Option<Key> = id.and_then(|id| id.try_into().ok()).filter(|id| *id != mine.id() && talk.their_id.is_none_or(|known| known == *id));
                id.map(|id| {
                    let new = talk.their_id.replace(id).is_none();
                    // Our own id is known there already, only the proof was not possible before.
                    let steps = talk.show(mine).into_iter().filter(|step| new && matches!(step, Step::Proof { .. })).collect();
                    (steps, None)
                })
            }
            (Step::Proof { proof }, Some(talk)) if talk.same && talk.shared.is_some() => match (&talk.shared, talk.their_id) {
                (Some(shared), Some(id)) => {
                    let right = mine.proof(&id, &[&shared.about[..], &[u8::from(!talk.first)]].concat()).is_some_and(|right| right.ct_eq(&proof).into());
                    right.then(|| {
                        self.done = Some((*from, talk.show(mine)));
                        (vec![], Some(Sight::Done(id)))
                    })
                }
                _ => return (vec![], None), // their id got lost, and will come again
            },
            (Step::Proof { .. }, Some(_)) => return (vec![], None),
            (Step::More, Some(talk)) => return (talk.show(mine), None),
            (Step::More, None) => return (self.done.as_ref().filter(|(with, _)| with == from).map(|(_, steps)| steps.clone()).unwrap_or_default(), None),
            (Step::No, Some(talk)) => {
                let why = if talk.shared.is_some() { "They did not confirm the number, so nobody was added." } else { "They did not accept." };
                Some((vec![], Some(Sight::Over(why))))
            }
            (_, None) => return (vec![], None),
            _ => None,
        };
        let (steps, sight) = result.unwrap_or_else(|| {
            *self.strikes.entry(*from).or_default() += 1;
            (vec![Step::No], Some(BROKEN))
        });
        if matches!(sight, Some(Sight::Done(_) | Sight::Over(_))) {
            self.talk = None;
        }
        (steps, sight)
    }

    /// What to say again, because an answer is missing.
    pub fn again(&mut self, mine: &Identity) -> Option<(Key, Vec<Step>)> {
        let talk = self.talk.as_mut().filter(|talk| talk.same && talk.said.elapsed() >= AGAIN)?;
        talk.said = Instant::now();
        let mut steps = talk.show(mine);
        steps.push(Step::More);
        Some((talk.with, steps))
    }

    /// Whom we waited for in vain.
    pub fn late(&mut self) -> Option<Key> {
        self.talk.take_if(|talk| talk.since.elapsed() > PATIENCE).map(|talk| talk.with)
    }

    /// The other one is gone, or we are.
    pub fn end(&mut self, with: Option<&Key>) -> Option<Key> {
        self.talk.take_if(|talk| with.is_none_or(|with| talk.with == *with)).map(|talk| talk.with)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Side { ally: Ally, me: Key, id: Identity, number: String, done: Option<Key> }

    impl Side {
        fn new() -> Side { Side { ally: Ally::default(), me: random(), id: Identity::new(random()), number: String::new(), done: None } }
        fn see(&mut self, (steps, sight): Said) -> Vec<Step> {
            match sight { Some(Sight::Compare(number)) => self.number = number, Some(Sight::Done(id)) => self.done = Some(id), _ => {} }
            steps
        }
        fn hear(&mut self, from: &Key, steps: Vec<Step>) -> Vec<Step> {
            steps.into_iter().flat_map(|step| { let said = self.ally.hear(&self.id, &self.me, from, step); self.see(said) }).collect()
        }
    }

    /// Passes everything on until nobody says anything more.
    fn settle(a: &mut Side, b: &mut Side, mut to_b: Vec<Step>, mut to_a: Vec<Step>) {
        while !(to_a.is_empty() && to_b.is_empty()) {
            let (from_b, from_a) = (b.hear(&a.me, std::mem::take(&mut to_b)), a.hear(&b.me, std::mem::take(&mut to_a)));
            (to_a, to_b) = (from_b, from_a);
        }
    }

    fn agreed() -> (Side, Side) {
        let (mut a, mut b) = (Side::new(), Side::new());
        let ask = a.ally.ask(&a.me, b.me);
        let ask = a.see(ask);
        settle(&mut a, &mut b, ask, vec![]);
        let take = b.ally.answer(&b.id, &a.me, true, None);
        let take = b.see(take);
        settle(&mut a, &mut b, vec![], take);
        assert!(!a.number.is_empty() && a.number == b.number, "{} {}", a.number, b.number);
        (a, b)
    }

    #[test]
    fn two_who_compare_the_number_get_each_others_real_id() {
        let (mut a, mut b) = agreed();
        let said = a.ally.answer(&a.id, &b.me, true, Some(&a.number.clone()));
        let said = a.see(said);
        settle(&mut a, &mut b, said, vec![]);
        assert!(a.done.is_none() && b.done.is_none(), "one alone is not enough");
        let said = b.ally.answer(&b.id, &a.me, true, Some(&b.number.clone()));
        let said = b.see(said);
        settle(&mut a, &mut b, vec![], said);
        assert_eq!((a.done, b.done), (Some(b.id.id()), Some(a.id.id())));
    }

    #[test]
    fn a_no_sends_no_id() {
        let (mut a, mut b) = agreed();
        let (steps, _) = a.ally.answer(&a.id, &b.me, false, None);
        assert!(matches!(steps[..], [Step::No]));
        settle(&mut a, &mut b, steps, vec![]);
        assert!(b.ally.answer(&b.id, &a.me, true, Some(&b.number.clone())).0.is_empty());
        // Who was refused at the first question cannot ask again.
        let (mut a, mut b) = (Side::new(), Side::new());
        let ask = a.ally.ask(&a.me, b.me).0;
        settle(&mut a, &mut b, ask, vec![]);
        b.ally.answer(&b.id, &a.me, false, None);
        a.ally.end(None);
        let ask = a.ally.ask(&a.me, b.me).0;
        assert!(matches!(b.hear(&a.me, ask)[..], [Step::No]));
    }

    #[test]
    fn somebody_in_between_shows_in_the_number_or_breaks_the_promise() {
        let (mut a, mut b, mut eve) = (Side::new(), Side::new(), Side::new());
        // Eve sits between them, and is "b" for a and "a" for b.
        let ask = a.ally.ask(&a.me, b.me).0;
        let (mut to_a, mut to_b) = (Side { me: b.me, ..Side::new() }, Side { me: a.me, ..Side::new() });
        to_a.hear(&a.me, ask);
        let take = to_a.ally.answer(&to_a.id, &a.me, true, None).0;
        let open = a.hear(&b.me, take);
        to_a.hear(&a.me, open);
        let ask = to_b.ally.ask(&a.me, b.me).0;
        b.hear(&a.me, ask);
        let take = b.ally.answer(&b.id, &a.me, true, None).0;
        let open = to_b.hear(&b.me, take);
        b.hear(&a.me, open);
        assert_eq!((&a.number, &b.number), (&to_a.number, &to_b.number));
        assert_ne!(a.number, b.number);
        // Another half than the promised one.
        let (mut a, mut b) = (Side::new(), Side::new());
        let ask = a.ally.ask(&a.me, b.me).0;
        b.hear(&a.me, ask);
        b.ally.answer(&b.id, &a.me, true, None);
        let answer = b.hear(&a.me, vec![Step::Open { half: PublicKey::from(&StaticSecret::from(random::<32>())).to_bytes(), nonce: random() }]);
        assert!(matches!(answer[..], [Step::No]) && b.number.is_empty());
        eve.hear(&a.me, vec![Step::Proof { proof: random() }]);
        assert!(eve.done.is_none());
    }

    #[test]
    fn an_id_of_somebody_else_is_noticed() {
        let (mut a, mut b) = agreed();
        let carol = Identity::new(random()).id();
        let said = a.ally.answer(&a.id, &b.me, true, Some(&a.number.clone())).0;
        b.hear(&a.me, said);
        b.ally.answer(&b.id, &a.me, true, Some(&b.number.clone()));
        let shared = b.ally.talk.as_ref().unwrap().shared.as_ref().unwrap();
        let nonce = random();
        let sealed = XChaCha20Poly1305::new(&(*shared.key).into()).encrypt(&nonce.into(), Payload { msg: &carol[..], aad: &[0] }).unwrap();
        let proof = b.id.proof(&a.id.id(), &[&shared.about[..], &[0]].concat()).unwrap();
        a.hear(&b.me, vec![Step::Id { nonce, sealed }, Step::Proof { proof }]);
        assert!(a.done.is_none() && a.ally.with().is_none());
    }

    #[test]
    fn two_who_ask_at_once_meet() {
        let (mut a, mut b) = (Side::new(), Side::new());
        let (one, two) = (a.ally.ask(&a.me, b.me).0, b.ally.ask(&b.me, a.me).0);
        settle(&mut a, &mut b, one, two);
        assert!(!a.number.is_empty() && a.number == b.number);
    }

    #[test]
    fn one_yes_is_not_good_for_two_questions() {
        let (mut a, mut b) = (Side::new(), Side::new());
        let ask = a.ally.ask(&a.me, b.me).0;
        b.hear(&a.me, ask);
        // The half before the player has said yes to the question.
        let early = a.ally.talk.as_ref().map(|talk| Step::Open { half: talk.half.open(), nonce: talk.half.nonce }).unwrap();
        assert!(matches!(b.hear(&a.me, vec![early])[..], [Step::No]) && b.number.is_empty());
        let (_, mut b) = agreed();
        let with = b.ally.with().unwrap();
        for number in [None, Some("000 0000")] {
            assert!(b.ally.answer(&b.id, &with, true, number).0.is_empty(), "a yes to something else");
        }
    }

    #[test]
    fn a_lost_step_comes_again() {
        let (mut a, mut b) = agreed();
        let number = a.number.clone();
        a.ally.answer(&a.id, &b.me, true, Some(&number)); // lost
        let said = b.ally.answer(&b.id, &a.me, true, Some(&number)).0;
        let lost = a.hear(&b.me, said);
        assert!(matches!(lost[..], [Step::Proof { .. }]) && a.done.is_none() && b.done.is_none());
        let again = |side: &mut Side| {
            side.ally.talk.as_mut().unwrap().said = Instant::now().checked_sub(AGAIN).unwrap();
            side.ally.again(&side.id).unwrap().1
        };
        // Now one is through, and what the other one needs gets lost once more.
        let more = again(&mut b);
        a.hear(&b.me, more);
        let more = again(&mut a);
        b.hear(&a.me, more);
        assert!(b.done.is_some() && a.done.is_none() && b.ally.with().is_none());
        let more = again(&mut a);
        let answer = b.hear(&a.me, more);
        assert!(a.hear(&b.me, answer).is_empty());
        assert_eq!((a.done, b.done), (Some(b.id.id()), Some(a.id.id())));
    }

    #[test]
    fn after_three_tries_that_did_not_fit_a_member_cannot_ask() {
        let (mut a, mut b) = (Side::new(), Side::new());
        for left in (0..=STRIKES).rev() {
            let ask = a.ally.ask(&a.me, b.me).0;
            let answer = b.hear(&a.me, ask);
            assert_eq!(answer.is_empty(), left > 0);
            b.ally.answer(&b.id, &a.me, true, None);
            b.hear(&a.me, vec![Step::Open { half: random(), nonce: random() }]);
            a.ally.end(None);
        }
    }
}

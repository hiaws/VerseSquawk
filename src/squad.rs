//! A squad on the Tacnet, and its key. The key is not a code that people pass on: the members agree
//! on it with MLS (RFC 9420), which the library OpenMLS does. It is a new one whenever somebody
//! comes or goes, so who left cannot read on, and who came cannot read what was before.
//!
//! The server only puts the changes in order. It cannot add anybody or learn the key.
use data_encoding::BASE64URL_NOPAD;
use crate::codes::{letters_from, Key, Name, Short};
use crate::crypto::{Message, Session, MARKS, STATE};
use crate::model::{Needs, Team};
use openmls::prelude::{tls_codec::Deserialize as _, *};
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::signatures::{Signer, SignerError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519;
/// Messages from just before a change may arrive after it.
const PAST: usize = 2;
/// The last byte says what it is. 0 and 1 are those of `Message`.
const TALK: u8 = 2;
/// What the squad requires of its members. It is part of the group's own context, which every member signs and checks, so
/// neither the server nor a member can say something else, and `fits` lets no change touch it. Every program from this
/// version on says that it knows it. Up to 0.10.2 they do not, so they cannot be let into a squad that requires something.
const REQUIRES: u16 = 0xf5a1;
/// How far the number of a new code may be ahead. Else somebody could send the highest one, and
/// nobody could make a newer code any more.
const JUMP: u32 = 100;

impl Signer for Session {
    fn sign(&self, payload: &[u8]) -> Result<Vec<u8>, SignerError> {
        Ok(Session::sign(self, payload).to_vec())
    }

    fn signature_scheme(&self) -> SignatureScheme {
        SignatureScheme::ED25519
    }
}

/// The secrets that let somebody in: a short one to read out, and a long one to copy.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Secrets {
    /// Goes up with every new code. Of two with the same number, all members take the same one.
    pub version: u32,
    pub short: Short,
    pub long: Key,
}

impl Secrets {
    /// Whether these replace `old` ones, when a member sends them.
    pub fn replace(&self, old: &Secrets) -> bool {
        self > old && self.version <= old.version.saturating_add(JUMP)
    }
}

/// How often the short code was tried. It is told once a second, so that knocking at the door cannot
/// make a member send more than the server allows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    /// It counts as wrong until it turns out to be right.
    pub tried: u8,
    pub passed: u8,
    pub wrong: u8,
}

/// What the programs of the members tell each other. It looks like a state to the server.
#[derive(Serialize, Deserialize)]
pub enum Talk {
    /// The player starts to transmit, or is back. Whoever transmits says again how they are.
    Hello,
    /// The player ended the transmission, so the others need not wait for them.
    Cut,
    /// Says nothing, but only a member can say it. Who is silent for too long loses the key.
    Alive,
    /// The door as it is now.
    Door { secrets: Secrets, tried: u8 },
    Tally(Tally),
    /// Two members who become friends, see `ally`.
    Ally { to: Key, step: crate::ally::Step },
    /// These members are put into another squad of the wing, by who leads or by who may do it, too. They are named by
    /// `short`, so that many fit. Their own programs do it, and up to 0.9.0 they do not know this.
    Move { to: Vec<String>, squad: Option<Team> },
    /// Who may move others apart from who leads: all of them, with their whole ids. Only who leads is believed.
    Movers { of: Vec<String> },
    /// This member is here because of whoever says it: a stranger whom they have asked, and with whom they have compared
    /// the number. Nobody can say it for somebody else. Up to 0.10.2 they do not know this.
    Brought { who: Key },
    /// Where everybody is to meet, by who leads or an officer, as one of the known places or none. See `wing::Rally`.
    /// Up to 0.10.2 they do not know this, nor the next one.
    Rally { version: u8, at: Option<String> },
    /// Who leads closes the squad for everybody. Right after it they take all others out.
    Closing,
}

pub enum Heard {
    Message(Box<Message>),
    /// And whether it was sealed with the newest key.
    Talk(Talk, bool),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Closed {
    /// Another key, another sender, a changed byte, or heard before.
    Wrong,
    /// It says that it has a newer key than ours. Then the server may have hidden a change from us.
    Newer,
}

/// Who came and who went with a change of the key.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub came: Vec<Key>,
    pub went: Vec<Key>,
    /// We are not in it any more.
    pub out: bool,
}

pub struct Squad {
    provider: OpenMlsRustCrypto,
    group: MlsGroup,
    pub me: Session,
}

/// Somebody who wants to come in.
pub struct Newcomer {
    provider: OpenMlsRustCrypto,
    me: Session,
    pub package: Vec<u8>,
}

fn credential(id: &Key) -> CredentialWithKey {
    CredentialWithKey { credential: BasicCredential::new(id.to_vec()).into(), signature_key: id.to_vec().into() }
}

/// The temporary id is the key that a member signs with. The name in the credential is the same.
fn id_of(credential: &Credential, signature_key: &[u8]) -> Option<Key> {
    (credential.serialized_content() == signature_key).then(|| signature_key.try_into().ok())?
}

/// What a change is about, as the server has told everybody: who comes in, and who has no place any more.
/// The server cannot see into the change. So the members check that it is about nobody else.
#[derive(Clone, Copy, Default)]
pub struct About<'a> {
    pub comes: Option<&'a Key>,
    pub gone: &'a [Key],
}

/// Members come and go, or somebody renews their own key. Nothing else belongs into a change, and
/// everybody keeps an id that can be shown. Nobody can take out a member who still has a place.
fn fits(change: &StagedCommit, from: &Key, about: About, member: impl Fn(LeafNodeIndex) -> Option<Key>) -> bool {
    let shown = |leaf: &LeafNode| id_of(leaf.credential(), leaf.signature_key().as_slice());
    change.queued_proposals().all(|p| matches!(p.proposal(), Proposal::Add(_) | Proposal::Remove(_)))
        && change.add_proposals().count() == usize::from(about.comes.is_some())
        && change.add_proposals().all(|p| shown(p.add_proposal().key_package().leaf_node()).as_ref() == about.comes)
        && change.remove_proposals().all(|p| member(p.remove_proposal().removed()).is_some_and(|id| about.gone.contains(&id)))
        && change.update_path_leaf_node().is_none_or(|leaf| shown(leaf) == Some(*from))
}

fn able() -> Capabilities {
    Capabilities::new(None, Some(&[SUITE]), Some(&[ExtensionType::Unknown(REQUIRES)]), None, Some(&[CredentialType::Basic]))
}

fn join_config() -> MlsGroupJoinConfig {
    MlsGroupJoinConfig::builder().wire_format_policy(PURE_CIPHERTEXT_WIRE_FORMAT_POLICY).max_past_epochs(PAST).use_ratchet_tree_extension(true).build()
}

impl Newcomer {
    pub fn new(me: Session) -> Option<Newcomer> {
        let provider = OpenMlsRustCrypto::default();
        let bundle = KeyPackage::builder().leaf_node_capabilities(able()).build(SUITE, &provider, &me, credential(&me.id())).ok()?;
        let package = MlsMessageOut::from(bundle.key_package().clone()).to_bytes().ok()?;
        Some(Newcomer { provider, me, package })
    }

    /// `from` is the member who let us in, as the exchange of the code has shown.
    pub fn enter(self, welcome: &[u8], from: &Key) -> Option<Squad> {
        let MlsMessageBodyIn::Welcome(welcome) = MlsMessageIn::tls_deserialize_exact(welcome).ok()?.extract() else { return None };
        let staged = StagedWelcome::new_from_welcome(&self.provider, &join_config(), welcome, None).ok()?;
        let sender = staged.welcome_sender().ok()?;
        if id_of(sender.credential(), sender.signature_key().as_slice()) != Some(*from) {
            return None;
        }
        let group = staged.into_group(&self.provider).ok()?;
        let squad = Squad { provider: self.provider, group, me: self.me };
        squad.sound().then_some(squad)
    }
}

impl Squad {
    /// One that requires nothing.
    pub fn found(me: Session) -> Option<Squad> {
        Squad::requiring(me, Needs::default())
    }

    /// What it requires is there from the start, and nobody can change it later.
    pub fn requiring(me: Session, needs: Needs) -> Option<Squad> {
        let provider = OpenMlsRustCrypto::default();
        let config = MlsGroupCreateConfig::builder().ciphersuite(SUITE).wire_format_policy(PURE_CIPHERTEXT_WIRE_FORMAT_POLICY).max_past_epochs(PAST).use_ratchet_tree_extension(true).capabilities(able());
        let config = if needs.any() { config.with_group_context_extensions(Extensions::single(Extension::Unknown(REQUIRES, UnknownExtension(vec![needs.byte()]))).ok()?) } else { config }.build();
        let group = MlsGroup::new(&provider, &me, &config, credential(&me.id())).ok()?;
        Some(Squad { provider, group, me })
    }

    /// Every member has an id that can be shown, and only one.
    fn sound(&self) -> bool {
        self.group.members().all(|m| id_of(&m.credential, &m.signature_key).is_some())
    }

    /// None if it requires something that this version does not know.
    pub fn needs(&self) -> Option<Needs> {
        match self.group.extensions().unknown(REQUIRES) {
            None => Some(Needs::default()),
            Some(UnknownExtension(said)) => match said[..] { [byte] => Needs::read(byte), _ => None },
        }
    }

    pub fn epoch(&self) -> u64 {
        self.group.epoch().as_u64()
    }

    /// For the friends' places: the same for all members, and for no other squad.
    pub fn room(&self) -> Key {
        Sha256::new().chain_update(b"transponder v4 squad").chain_update(self.group.group_id().as_slice()).finalize().into()
    }

    /// Everybody who has the key, in the same order for all of them.
    pub fn members(&self) -> Vec<Key> {
        self.group.members().filter_map(|m| id_of(&m.credential, &m.signature_key)).collect()
    }

    pub fn seal(&mut self, message: &Message) -> Result<Vec<u8>, String> {
        self.send(message.write()?)
    }

    pub fn talk(&mut self, talk: &Talk) -> Result<Vec<u8>, String> {
        let text = serde_json::to_vec(talk).map_err(|e| e.to_string())?;
        let mut body = [&(text.len() as u16).to_be_bytes()[..], &text].concat();
        if body.len() > STATE {
            return Err("The message is too long.".into());
        }
        body.resize(STATE, 0);
        body.push(TALK);
        self.send(body)
    }

    /// The code that follows from the key of now. After somebody has gone, all members take this one,
    /// and who has gone cannot know it. Nobody has to send it.
    pub fn door(&self, version: u32) -> Option<Secrets> {
        let secret = self.group.export_secret(self.provider.crypto(), "transponder v4 door", &[], 36).ok()?;
        let (short, long) = secret.as_slice().split_first_chunk::<4>()?;
        Some(Secrets { version, short: letters_from(*short), long: long.try_into().ok()? })
    }

    /// Nothing that was sealed before the last change can be opened any more.
    pub fn forget_past(&mut self) {
        let _ = self.group.delete_past_epoch_secrets(&self.provider, PastEpochDeletion::delete_all());
    }

    fn send(&mut self, body: Vec<u8>) -> Result<Vec<u8>, String> {
        let sealed = self.group.create_message(&self.provider, &self.me, &body).ok().and_then(|sealed| sealed.to_bytes().ok());
        sealed.ok_or_else(|| "Sealing failed.".into())
    }

    fn take(&mut self, sealed: &[u8]) -> Result<(Key, u64, ProcessedMessageContent), Closed> {
        let message = MlsMessageIn::tls_deserialize_exact(sealed).ok().and_then(|message| message.try_into_protocol_message().ok()).ok_or(Closed::Wrong)?;
        let epoch = message.epoch().as_u64();
        if epoch > self.epoch() {
            return Err(Closed::Newer);
        }
        let done = self.group.process_message(&self.provider, message).map_err(|_| Closed::Wrong)?;
        let from = match done.sender() {
            Sender::Member(leaf) => self.group.member_at(*leaf).and_then(|m| id_of(&m.credential, &m.signature_key)),
            _ => None,
        };
        // After somebody left, the place may belong to another. The credential is from the message's own time.
        let from = from.filter(|from| done.credential().serialized_content() == from).ok_or(Closed::Wrong)?;
        Ok((from, epoch, done.into_content()))
    }

    pub fn open(&mut self, from: &Key, sealed: &[u8]) -> Result<Heard, Closed> {
        let (sender, epoch, ProcessedMessageContent::ApplicationMessage(message)) = self.take(sealed)? else { return Err(Closed::Wrong) };
        if sender != *from {
            return Err(Closed::Wrong);
        }
        let bytes = message.into_bytes();
        let heard = match bytes.split_last() {
            Some((&TALK, body)) if body.len() == STATE => body.split_first_chunk::<2>().and_then(|(length, rest)| {
                let talk = serde_json::from_slice(rest.get(..u16::from_be_bytes(*length) as usize)?).ok()?;
                Some(Heard::Talk(talk, epoch == self.epoch()))
            }),
            Some((_, body)) if [STATE, MARKS].contains(&body.len()) => Message::read(&bytes).map(|message| Heard::Message(Box::new(message))),
            _ => None,
        };
        heard.ok_or(Closed::Wrong)
    }

    /// The change that lets somebody in, and what they need for it. It counts once the server has
    /// put it in order, see `accepted`.
    pub fn add(&mut self, id: &Key, package: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let MlsMessageBodyIn::KeyPackage(package) = MlsMessageIn::tls_deserialize_exact(package).ok()?.extract() else { return None };
        let package = package.validate(self.provider.crypto(), ProtocolVersion::Mls10).ok()?;
        let leaf = package.leaf_node();
        if id_of(leaf.credential(), leaf.signature_key().as_slice()) != Some(*id) {
            return None;
        }
        let (commit, welcome, _) = self.group.add_members(&self.provider, &self.me, &[package]).ok()?;
        Some((commit.to_bytes().ok()?, welcome.to_bytes().ok()?))
    }

    /// The change that takes the key from somebody who is gone.
    pub fn remove(&mut self, ids: &[Key]) -> Option<Vec<u8>> {
        let gone = |m: &Member| id_of(&m.credential, &m.signature_key).is_some_and(|id| ids.contains(&id));
        let leaves: Vec<LeafNodeIndex> = self.group.members().filter(gone).map(|m| m.index).collect();
        let (commit, ..) = self.group.remove_members(&self.provider, &self.me, &leaves).ok()?;
        commit.to_bytes().ok()
    }

    /// A new key without anybody coming or going. Who once got hold of the old one is out then.
    pub fn renew(&mut self) -> Option<Vec<u8>> {
        self.group.self_update(&self.provider, &self.me, LeafNodeParameters::default()).ok()?.into_commit().to_bytes().ok()
    }

    /// Our own change was the next one.
    pub fn accepted(&mut self) -> Option<Change> {
        let before = self.members();
        self.group.merge_pending_commit(&self.provider).ok()?;
        Some(self.since(&before))
    }

    /// Our own change was not the next one.
    pub fn withdraw(&mut self) {
        let _ = self.group.clear_pending_commit(self.provider.storage());
    }

    /// Somebody else's change. None if it does not fit. Then nothing has changed here, and not at any
    /// other member either, because all check the same.
    pub fn follow(&mut self, from: &Key, commit: &[u8], about: About) -> Option<Change> {
        self.withdraw();
        let before = self.members();
        let (sender, _, ProcessedMessageContent::StagedCommitMessage(staged)) = self.take(commit).ok()? else { return None };
        let member = |leaf| self.group.member_at(leaf).and_then(|m| id_of(&m.credential, &m.signature_key));
        if sender != *from || !fits(&staged, from, about, member) {
            return None;
        }
        self.group.merge_staged_commit(&self.provider, *staged).ok()?;
        Some(self.since(&before))
    }

    fn since(&self, before: &[Key]) -> Change {
        let now = self.members();
        Change {
            came: now.iter().filter(|id| !before.contains(id)).copied().collect(),
            went: before.iter().filter(|id| !now.contains(id)).copied().collect(),
            out: !self.group.is_active(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{random, Marks, State};
    use crate::model::Beacon;

    fn message(callsign: &str) -> Message {
        Message::State(State { signs: Default::default(), number: 1, time_ms: 2, mark: random(), for_friends: vec![], beacon: Beacon { callsign: callsign.into(), ..Beacon::default() }, also: None })
    }

    fn heard(squad: &mut Squad, from: &Key, sealed: &[u8]) -> Option<String> {
        match squad.open(from, sealed).ok()? { Heard::Message(m) => match *m { Message::State(s) => Some(s.beacon.callsign), _ => None }, Heard::Talk(..) => None }
    }

    /// `host` lets somebody in, and the others follow.
    fn let_in(host: &mut Squad, others: &mut [&mut Squad]) -> Squad {
        let new = Newcomer::new(Session::new()).unwrap();
        let id = new.me.id();
        let (commit, welcome) = host.add(&id, &new.package).unwrap();
        assert_eq!(host.accepted().unwrap().came, [id]);
        for other in others.iter_mut() {
            assert_eq!(other.follow(&host.me.id(), &commit, About { comes: Some(&id), gone: &[] }).unwrap().came, [id]);
        }
        new.enter(&welcome, &host.me.id()).unwrap()
    }

    /// As a version up to 0.10.2 comes: it does not say that it knows what a squad can require.
    fn older() -> Newcomer {
        let (provider, me) = (OpenMlsRustCrypto::default(), Session::new());
        let bundle = KeyPackage::builder().build(SUITE, &provider, &me, credential(&me.id())).unwrap();
        let package = MlsMessageOut::from(bundle.key_package().clone()).to_bytes().unwrap();
        Newcomer { provider, me, package }
    }

    #[test]
    fn what_a_squad_requires_is_known_to_all_and_stays_as_it_is() {
        let all = Needs::read(15).unwrap();
        let mut ada = Squad::requiring(Session::new(), all).unwrap();
        let mut bob = let_in(&mut ada, &mut []);
        let eve = let_in(&mut bob, &mut [&mut ada]);
        let (from, change) = (bob.me.id(), bob.renew().unwrap());
        bob.accepted().unwrap();
        ada.follow(&from, &change, About::default()).unwrap();
        assert_eq!([ada.needs(), bob.needs(), eve.needs()], [Some(all); 3]);
        // Nobody can say something else later, not even who has started it.
        for other in [Some(1), None] {
            let with = other.map_or_else(Extensions::empty, |byte| Extensions::from_vec(vec![Extension::RequiredCapabilities(RequiredCapabilitiesExtension::new(&[ExtensionType::Unknown(REQUIRES)], &[], &[])), Extension::Unknown(REQUIRES, UnknownExtension(vec![byte]))]).unwrap());
            let (change, ..) = ada.group.update_group_context_extensions(&ada.provider, with, &ada.me).unwrap();
            let change = change.to_bytes().unwrap();
            assert!(bob.follow(&ada.me.id(), &change, About::default()).is_none());
            ada.withdraw();
            assert_eq!(bob.needs(), Some(all));
        }
        // An older program could not show it to its player, so it does not get in. Where nothing is required, it does.
        let old = older();
        assert!(bob.add(&old.me.id(), &old.package).is_none());
        let mut plain = Squad::found(Session::new()).unwrap();
        let (_, welcome) = plain.add(&old.me.id(), &old.package).unwrap();
        plain.accepted().unwrap();
        assert_eq!(old.enter(&welcome, &plain.me.id()).unwrap().needs(), Some(Needs::default()));
        // What only a newer version knows is not taken for nothing.
        let config = MlsGroupCreateConfig::builder().ciphersuite(SUITE).capabilities(able()).with_group_context_extensions(Extensions::single(Extension::Unknown(REQUIRES, UnknownExtension(vec![16]))).unwrap()).build();
        let (provider, me) = (OpenMlsRustCrypto::default(), Session::new());
        let group = MlsGroup::new(&provider, &me, &config, credential(&me.id())).unwrap();
        assert_eq!(Squad { provider, group, me }.needs(), None);
    }

    #[test]
    fn who_comes_reads_nothing_from_before_and_who_goes_nothing_after() {
        let mut ada = Squad::found(Session::new()).unwrap();
        let mut bob = let_in(&mut ada, &mut []);
        let early = ada.seal(&message("early")).unwrap();
        assert_eq!(heard(&mut bob, &ada.me.id(), &early), Some("early".into()));
        assert_eq!(heard(&mut bob, &ada.me.id(), &early), None, "heard before");
        let missed = ada.seal(&message("missed")).unwrap();
        let mut eve = let_in(&mut ada, &mut [&mut bob]);
        assert_eq!(heard(&mut eve, &ada.me.id(), &missed), None);
        assert_eq!(heard(&mut bob, &ada.me.id(), &missed), Some("missed".into()), "it was still on its way");
        assert_eq!((ada.room(), ada.members()), (eve.room(), eve.members()));
        let all = bob.seal(&message("all")).unwrap();
        assert_eq!(heard(&mut eve, &bob.me.id(), &all), Some("all".into()));
        let commit = bob.remove(&[eve.me.id()]).unwrap();
        assert_eq!(bob.accepted().unwrap().went, [eve.me.id()]);
        assert_eq!(ada.follow(&bob.me.id(), &commit, About { comes: None, gone: &[eve.me.id()] }).unwrap(), Change { came: vec![], went: vec![eve.me.id()], out: false });
        assert!(eve.follow(&bob.me.id(), &commit, About { comes: None, gone: &[eve.me.id()] }).unwrap().out);
        let later = ada.seal(&message("later")).unwrap();
        assert_eq!(heard(&mut eve, &ada.me.id(), &later), None);
        assert!(eve.seal(&message("eve")).is_err());
        assert_eq!(heard(&mut bob, &ada.me.id(), &later), Some("later".into()));
    }

    #[test]
    fn nobody_speaks_for_another_and_no_byte_changes() {
        let mut ada = Squad::found(Session::new()).unwrap();
        let mut bob = let_in(&mut ada, &mut []);
        let mut eve = let_in(&mut ada, &mut [&mut bob]);
        let sealed = eve.seal(&message("Ada")).unwrap();
        assert_eq!(heard(&mut bob, &ada.me.id(), &sealed), None);
        let sealed = ada.seal(&message("Ada")).unwrap();
        for at in (0..sealed.len()).step_by(97) {
            let mut other = sealed.clone();
            other[at] ^= 1;
            assert_eq!(heard(&mut bob, &ada.me.id(), &other), None, "{at}");
        }
    }

    #[test]
    fn all_messages_look_alike() {
        let mut ada = Squad::found(Session::new()).unwrap();
        let lengths: Vec<usize> = (0..300).map(|n| ada.seal(&message(if n % 2 == 0 { "A" } else { "somebody else" })).unwrap().len()).collect();
        assert!(lengths.iter().all(|length| *length == lengths[0]));
        assert_eq!(ada.talk(&Talk::Cut).unwrap().len(), lengths[0]);
        let id = crate::ally::Step::Id { nonce: [255; 24], sealed: vec![255; 48] };
        assert_eq!(ada.talk(&Talk::Ally { to: [255; 32], step: id }).unwrap().len(), lengths[0], "the longest");
        let moves = Talk::Move { to: vec![short(&[255; 32]); BATCH], squad: Some(Team::Juliett) };
        let movers = Talk::Movers { of: vec![BASE64URL_NOPAD.encode(&[255; 32]); MOVERS] };
        assert_eq!((ada.talk(&moves).unwrap().len(), ada.talk(&movers).unwrap().len()), (lengths[0], lengths[0]), "as many as there can be");
        let rally = Talk::Rally { version: 255, at: Some("x".repeat(100)) };
        assert_eq!(ada.talk(&rally).unwrap().len(), lengths[0]);
        let marks = Message::Marks(Box::new(Marks { number: u64::MAX, time_ms: 2, salt: random(), slots: random() }));
        assert!(ada.seal(&marks).unwrap().len() <= crate::relay::MAX_MESSAGE);
        let mut bob = let_in(&mut ada, &mut []);
        assert_eq!(bob.seal(&message("B")).unwrap().len(), lengths[0]);
        assert!(lengths[0] <= crate::relay::MAX_MESSAGE);
    }

    #[test]
    fn a_change_that_was_not_the_next_one_is_made_again() {
        let mut ada = Squad::found(Session::new()).unwrap();
        let mut bob = let_in(&mut ada, &mut []);
        let (one, two) = (Newcomer::new(Session::new()).unwrap(), Newcomer::new(Session::new()).unwrap());
        let (first, _) = ada.add(&one.me.id(), &one.package).unwrap();
        bob.add(&two.me.id(), &two.package).unwrap();
        ada.accepted().unwrap();
        bob.follow(&ada.me.id(), &first, About { comes: Some(&one.me.id()), gone: &[] }).unwrap();
        let (second, welcome) = bob.add(&two.me.id(), &two.package).unwrap();
        bob.accepted().unwrap();
        ada.follow(&bob.me.id(), &second, About { comes: Some(&two.me.id()), gone: &[] }).unwrap();
        let two = two.enter(&welcome, &bob.me.id()).unwrap();
        assert_eq!(ada.members(), two.members());
        // An id that is not that of the package, and a welcome from somebody else.
        let eve = Newcomer::new(Session::new()).unwrap();
        assert!(ada.add(&random(), &eve.package).is_none());
        let (_, welcome) = ada.add(&eve.me.id(), &eve.package).unwrap();
        assert!(eve.enter(&welcome, &bob.me.id()).is_none());
    }

    #[test]
    fn who_has_gone_does_not_know_the_new_code() {
        let mut ada = Squad::found(Session::new()).unwrap();
        let mut bob = let_in(&mut ada, &mut []);
        let mut eve = let_in(&mut ada, &mut [&mut bob]);
        let door = |squad: &Squad| squad.door(2).map(|secrets| (secrets.short, secrets.long));
        let before = door(&eve);
        assert!(before.is_some() && before == door(&ada));
        let commit = ada.remove(&[eve.me.id()]).unwrap();
        ada.accepted().unwrap();
        bob.follow(&ada.me.id(), &commit, About { comes: None, gone: &[eve.me.id()] }).unwrap();
        assert!(eve.follow(&ada.me.id(), &commit, About { comes: None, gone: &[eve.me.id()] }).unwrap().out);
        assert!(door(&ada).is_some() && door(&ada) == door(&bob) && door(&ada) != before && door(&eve).is_none());
        // A new key without anybody coming or going.
        let commit = bob.renew().unwrap();
        bob.accepted().unwrap();
        assert_eq!(ada.follow(&bob.me.id(), &commit, About::default()).unwrap(), Change::default());
        let sealed = ada.seal(&message("on")).unwrap();
        assert_eq!(heard(&mut bob, &ada.me.id(), &sealed), Some("on".into()));
        // A code with a number far ahead is refused, else no newer one could be made.
        let old = Secrets { version: 1, short: *b"AAAA", long: [0; 32] };
        let new = |version| Secrets { version, ..old.clone() };
        assert!(new(2).replace(&old) && !new(1).replace(&old) && !new(u32::MAX).replace(&old));
    }

    #[test]
    fn a_change_that_does_not_fit_is_left_out() {
        let mut ada = Squad::found(Session::new()).unwrap();
        let mut bob = let_in(&mut ada, &mut []);
        let mut eve = let_in(&mut ada, &mut [&mut bob]);
        // Eve makes one that ends the group for all, and one that is nothing at all.
        let odd = eve.group.commit_builder().force_self_update(true).load_psks(eve.provider.storage()).unwrap()
            .build(eve.provider.rand(), eve.provider.crypto(), &eve.me, |_| true).unwrap().stage_commit(&eve.provider).unwrap().into_commit().to_bytes().unwrap();
        assert_eq!(bob.follow(&ada.me.id(), &odd, About::default()), None, "from somebody else");
        assert_eq!(bob.follow(&eve.me.id(), b"nonsense", About::default()), None);
        eve.withdraw();
        let sealed = ada.seal(&message("on")).unwrap();
        assert_eq!((heard(&mut bob, &ada.me.id(), &sealed), heard(&mut eve, &ada.me.id(), &sealed)), (Some("on".into()), Some("on".into())));
        // Who missed a change notices it by the next message.
        let commit = ada.remove(&[eve.me.id()]).unwrap();
        ada.accepted().unwrap();
        let sealed = ada.seal(&message("new")).unwrap();
        assert_eq!(bob.open(&ada.me.id(), &sealed).err(), Some(Closed::Newer));
        bob.follow(&ada.me.id(), &commit, About { comes: None, gone: &[eve.me.id()] }).unwrap();
        assert_eq!(heard(&mut bob, &ada.me.id(), &sealed), Some("new".into()));
    }

    #[test]
    fn a_change_is_about_nobody_but_those_whom_the_server_named() {
        let mut ada = Squad::found(Session::new()).unwrap();
        let mut bob = let_in(&mut ada, &mut []);
        let mut eve = let_in(&mut ada, &mut [&mut bob]);
        // Eve takes Ada out, and tells the server that it is about nothing, or about somebody who has gone.
        let commit = eve.remove(&[ada.me.id()]).unwrap();
        for gone in [&[][..], &[random()], &[eve.me.id()]] {
            assert_eq!(bob.follow(&eve.me.id(), &commit, About { comes: None, gone }), None);
        }
        eve.withdraw();
        // Or she lets in somebody whom the server does not know.
        let mallory = Newcomer::new(Session::new()).unwrap();
        let (commit, _) = eve.add(&mallory.me.id(), &mallory.package).unwrap();
        for comes in [None, Some(&random())] {
            assert_eq!(bob.follow(&eve.me.id(), &commit, About { comes, gone: &[] }), None);
        }
        eve.withdraw();
        // Or she names somebody and does not give them the key.
        let commit = eve.renew().unwrap();
        assert_eq!(bob.follow(&eve.me.id(), &commit, About { comes: Some(&random()), gone: &[] }), None);
        eve.withdraw();
        // Nothing has happened to the others.
        let sealed = ada.seal(&message("on")).unwrap();
        assert_eq!((heard(&mut bob, &ada.me.id(), &sealed), heard(&mut eve, &ada.me.id(), &sealed)), (Some("on".into()), Some("on".into())));
    }

    #[test]
    fn a_full_squad_fits_into_the_frames() {
        let mut ada = Squad::found(Session::new()).unwrap();
        let mut largest = 0;
        for _ in 0..99 {
            let new = Newcomer::new(Session::new()).unwrap();
            let (commit, welcome) = ada.add(&new.me.id(), &new.package).unwrap();
            ada.accepted().unwrap();
            largest = largest.max(commit.len() + welcome.len());
        }
        let gone: Vec<Key> = ada.members()[2..98].to_vec();
        largest = largest.max(ada.remove(&gone).unwrap().len());
        assert!(largest + 2000 < crate::relay::MAX_CHANGE, "{largest}");
    }
}

/// How many are named in one `Talk::Move`, and how many may move others.
pub const BATCH: usize = 24;
pub const MOVERS: usize = 10;

/// Enough of an id that nobody can make another one with the same.
pub fn short(id: &Key) -> String {
    BASE64URL_NOPAD.encode(&id[..12])
}

/// A squad's name on the server, as the room that one signs for.
pub fn room_of(name: &Name) -> Key {
    let mut room = [0; 32];
    room[..name.len()].copy_from_slice(name);
    room
}

//! The server. It connects the members of a squad, or friends, and passes on their sealed messages.
//! It has no key to them, stores nothing, and writes no log.
//!
//! On IFF and on All stations it keeps the last message of everybody who transmits, sealed as it is,
//! and gives it to who comes later. So nobody has to say again how they are. On All stations the
//! newcomer can open it as soon as the sender has sealed the key for them, see `stations`.
//!
//! For a squad it also puts the changes of the key in order, and keeps the place of a member whose
//! connection is lost for some minutes. All of that is only in memory, and it can read none of it.
//!
//! Clients come over HTTP or HTTPS, see `web`. Inside, after the server's own TLS, both sides send
//! frames: a length of four bytes, then a kind of one byte, then the rest. A client that is connected
//! is in no group until it joins one, and nobody learns of it before.
//!
//! A server that is full first lets go of connections that are in no group. A squad's member whose
//! connection was lost gets in even then. A private server turns away who does not have its pass.
use crate::codes::{letters, Key, Pass};
use crate::fit::{self, About, Fit, Part};
use crate::crypto::{may_join, random, Group, MARKS, SEALED_DRAWER, SEALED_HELLO, SEALED_MARKS, SEALED_STATE};
use crate::squad::{room_of, MOVERS};
use crate::stations::{MAX_KEYS, SEALED_CALL, SLOT};
use crate::web;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, Notify, Semaphore};
use tokio::time::{timeout, Instant};
use tokio_rustls::rustls::{self, pki_types::PrivatePkcs8KeyDer};
use tokio_rustls::TlsAcceptor;

pub const PORT: u16 = 8470;
pub const ALPN: &[u8] = b"transponder/5";
/// The longest message of a squad, sealed.
pub const MAX_MESSAGE: usize = MARKS + 300;
/// The longest change of a squad's key, with the way in for a newcomer.
pub const MAX_CHANGE: usize = 48 * 1024;
pub const MAX_FRAME: usize = 1 + 80 + MAX_CHANGE;
/// How long a member who has lost the connection keeps the place.
pub const SEAT: Duration = Duration::from_secs(300);

/// The kinds of frames.
pub mod kind {
    pub const CHALLENGE: u8 = 1; // server: 32 random bytes to sign, and PRIVATE and ONLY_BACK
    pub const JOIN: u8 = 2; // client: the IFF net, temporary id, signature
    pub const MESSAGE: u8 = 3; // client: sealed; server: temporary id of the sender, sealed
    pub const HERE: u8 = 4; // server: somebody is connected
    pub const GONE: u8 = 5; // server: somebody has left, or was away for too long
    pub const FULL: u8 = 6; // server: no room for you
    pub const JOINED: u8 = 7; // server: you are in, and what follows is about this group. With a 1: put together again
    pub const LEAVE: u8 = 8; // client: out of the group, but still connected
    pub const WAIT: u8 = 9; // client: still here
    // For squads. The first three begin like JOIN.
    pub const FOUND: u8 = 10; // client: a new squad; server: its name
    pub const KNOCK: u8 = 11; // client: the name, and the first message of `knock`; then only the next one
                              // server, to a member: temporary id of the newcomer, the message
    pub const RESUME: u8 = 12; // client: back in the squad, the number of the next change, and the last paper
    pub const ANSWER: u8 = 13; // client: the newcomer, a message; server: the member, the message
    pub const CHANGE: u8 = 14; // client: number, newcomer or zeros, length, change, way in or who is gone
                               // server: who, number, newcomer or zeros, how many are gone, who, change
    pub const STALE: u8 = 15; // server: the change with this number does not count
    pub const WELCOME: u8 = 16; // server, to a newcomer: the member, the way in
    pub const AWAY: u8 = 17; // server: somebody has lost the connection
    pub const NOBODY: u8 = 18; // server: there is no such squad, or nobody of it is connected
    pub const TUNE: u8 = 19; // client: a room for strangers, begins like JOIN. Up to 0.7.0 each shard has one
    pub const KEYS: u8 = 20; // client: a nonce, then an id and a sealed key for each listener
                             // server, to a listener: the sender, the nonce, the key
    pub const PASS: u8 = 21; // client: shows that it has the pass of a private server; server: come in
    pub const PRIVATE: u8 = 22; // server: that is not the pass
    pub const LEAD: u8 = 23; // client, who leads: who does from now on, and who comes next. Only to a server that can do it, see `fit`
                              // server: who leads and may take others out, at first who has been there the longest
    pub const TAKE: u8 = 24; // client, who leads: takes these out; server: who did it, and whom
    pub const PAPER: u8 = 25; // server: what to show if the server was restarted, see `Office`
    pub const ABOUT: u8 = 26; // both: the version, see `fit`. The client says it once, and only to a server that did
}

/// Instead of a kind: the connection ends without a word, so the client takes it as lost and tries again.
const LATER: u8 = 0;

const MAX_SQUADS: usize = 256;
const MAX_SHARDS: usize = 256;
/// In a squad, with those at its door. And in a room for everybody.
const MAX_MEMBERS: usize = 100;
const MAX_OPEN: usize = 100;
const MAX_CONNECTIONS: usize = 1024;
/// More than that, for members of a squad who have lost the connection. Whoever comes from an address where
/// such a member was may try, and a few others, because an address can change.
const RESERVE: usize = 256;
const MAX_TRIALS: usize = 32;
/// Those who are not through the door yet: HTTP, TLS and the pass.
const MAX_ARRIVING: usize = 512;
/// How long a connection may be in no room before it can lose its place to somebody else.
const IDLE: Duration = Duration::from_secs(5);
/// What one address may have: connections, places in one open room, and squads that it started.
/// All but the first do not count for the server's own computer. With IPv6, the networks around it have limits of
/// their own, see `circles`.
const MAX_PER_ADDRESS: usize = 40;
const MAX_PLACES: usize = 4;
const MAX_FOUNDED: usize = 4;
const MAX_ALONE: usize = 8; // shards with nobody from another address
const MAX_KNOCKING: usize = 4; // at a squad at the same time
const MAX_KEPT: usize = 1024 * 1024; // bytes of changes, for members who are away
/// What one member may have in there. Else they could push out what the others need to come back. Somebody
/// who lets in a full squad alone needs almost half of it.
const MAX_OWN: (usize, usize) = (200, MAX_KEPT / 2);
/// What waits for one connection that does not keep up, and for all together. Above that, whoever has the most waiting has
/// to go, and never somebody who keeps up.
const MAX_WAITING: usize = 512 * 1024;
const MAX_WAITING_ALL: usize = 256 << 20;
const QUEUE: usize = 1024;
const HURRY: Duration = Duration::from_secs(10); // to connect, and to take a message
const SILENCE: Duration = Duration::from_secs(20);
/// How long after its start the server takes papers from before it.
const REBUILD: Duration = Duration::from_secs(900);
/// How long somebody may stand at the door, and how long a squad stays that never had a second member.
const AT_DOOR: Duration = Duration::from_secs(30);
/// How many a second, and how many at once: the messages of a connection.
const MESSAGES: (f64, f64) = (4.0, 10.0);
/// Bytes that an address makes the server send: the length, for everybody who gets it. What cannot be left out may
/// go as far below nothing again. A squad of 100 needs 5 MB at once at most.
const UPLOAD: (f64, f64) = (512.0 * 1024.0, 4.0 * 1024.0 * 1024.0);
/// New connections of one address. After a restart of the server a whole household comes back at once, each
/// with up to three nets. Does not count for the server's own computer.
const ARRIVALS: (f64, f64) = (1.0, 40.0);
/// Knocks at a squad: from one address, and from all.
const KNOCKS: (f64, f64) = (1.0 / 3.0, 3.0);
const KNOCKS_ALL: (f64, f64) = (2.0, 10.0);

/// How much somebody may still do. It fills up again with time.
#[derive(Clone, Copy)]
struct Bucket {
    left: f64,
    at: Instant,
    rate: f64,
    most: f64,
}

impl Bucket {
    fn new((rate, most): (f64, f64)) -> Bucket {
        Bucket { left: most, at: Instant::now(), rate, most }
    }

    fn fill(&mut self) -> f64 {
        self.left = (self.left + self.at.elapsed().as_secs_f64() * self.rate).min(self.most);
        self.at = Instant::now();
        self.left
    }

    /// False if there is not enough. Then nothing is taken.
    fn take(&mut self, amount: f64) -> bool {
        let enough = self.fill() >= amount;
        if enough { self.left -= amount }
        enough
    }

    /// For what cannot be left out. It can go below nothing.
    fn charge(&mut self, amount: f64) {
        self.fill();
        self.left = (self.left - amount).max(-self.most);
    }

    /// Whether that much may still go below nothing.
    fn bears(&mut self, amount: f64) -> bool {
        self.fill() - amount >= -self.most
    }

    fn is_full(&mut self) -> bool {
        self.fill() >= self.most
    }
}

pub async fn read_frame(from: &mut (impl AsyncRead + Unpin)) -> std::io::Result<(u8, Vec<u8>)> {
    let length = from.read_u32().await? as usize;
    if length == 0 || length > MAX_FRAME {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut frame = vec![0; length];
    from.read_exact(&mut frame).await?;
    let kind = frame.remove(0);
    Ok((kind, frame))
}

pub fn frame(kind: u8, parts: &[&[u8]]) -> Vec<u8> {
    let length = 1 + parts.iter().map(|part| part.len()).sum::<usize>();
    let mut out = (length as u32).to_be_bytes().to_vec();
    out.push(kind);
    parts.iter().for_each(|part| out.extend_from_slice(part));
    out
}

/// The server's own certificate. It is made once, because the clients remember it.
#[derive(Serialize, Deserialize)]
pub struct Certificate {
    certificate: Vec<u8>,
    key: Vec<u8>,
}

impl Drop for Certificate {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.key);
    }
}

pub fn fingerprint(certificate: &[u8]) -> Key {
    Sha256::digest(certificate).into()
}

/// The library warns that this one has no protection against future quantum computers. TLS only hides
/// the temporary ids and the timing here. The messages are sealed with a key that never passes it.
#[allow(deprecated)]
pub fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

impl Certificate {
    pub fn new() -> Result<Certificate, String> {
        let make = || {
            let key = rcgen::KeyPair::generate()?;
            let mut about = rcgen::CertificateParams::new(vec![crate::link::SERVER_NAME.to_string()])?;
            about.distinguished_name = rcgen::DistinguishedName::new();
            Ok(Certificate { certificate: about.self_signed(&key)?.der().to_vec(), key: key.serialize_der() })
        };
        make().map_err(|e: rcgen::Error| format!("The certificate could not be made: {e}"))
    }

    pub fn fingerprint(&self) -> Key {
        fingerprint(&self.certificate)
    }

    /// What the papers are signed with. It is the same after a restart.
    fn office_key(&self) -> Key {
        Sha256::new().chain_update(b"transponder v5 papers").chain_update(&self.key).finalize().into()
    }

    fn acceptor(&self, protocols: &[&[u8]]) -> Result<TlsAcceptor, String> {
        let config = rustls::ServerConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .and_then(|config| config.with_no_client_auth().with_single_cert(vec![self.certificate.clone().into()], PrivatePkcs8KeyDer::from(self.key.clone()).into()));
        let mut config = config.map_err(|e| format!("The certificate cannot be used: {e}"))?;
        config.alpn_protocols = protocols.iter().map(|protocol| protocol.to_vec()).collect();
        Ok(TlsAcceptor::from(Arc::new(config)))
    }
}

/// The way to one connection, with what waits there.
#[derive(Clone)]
struct Line {
    connection: u64,
    queue: mpsc::Sender<Arc<[u8]>>,
    backlog: Backlog,
}

impl Line {
    fn new(all: &Arc<Waiting>) -> (Line, mpsc::Receiver<Arc<[u8]>>) {
        let (queue, frames) = mpsc::channel(QUEUE);
        (Line { connection: 0, queue, backlog: Backlog { here: Arc::default(), all: all.clone() } }, frames)
    }

    /// False if too much waits there already.
    fn put(&self, frame: impl Into<Arc<[u8]>>) -> bool {
        let frame = frame.into();
        let length = frame.len();
        let Backlog { here, all } = &self.backlog;
        // Only one at a time puts something in, because of the lock around the rooms.
        if here.bytes.load(Ordering::SeqCst) + length > MAX_WAITING { return false }
        all.make_room(length);
        if here.cut.load(Ordering::SeqCst) || all.bytes.load(Ordering::SeqCst) + length > MAX_WAITING_ALL { return false }
        here.bytes.fetch_add(length, Ordering::SeqCst);
        all.bytes.fetch_add(length, Ordering::SeqCst);
        let put = self.queue.try_send(frame).is_ok();
        if !put { self.backlog.written(length) }
        put
    }
}

/// What waits for one connection.
#[derive(Default)]
struct Load {
    bytes: AtomicUsize,
    /// It has to go, for the others. Nothing more is written to it.
    cut: AtomicBool,
    end: Notify,
}

/// What waits for all together, and for whom.
#[derive(Default)]
struct Waiting {
    bytes: AtomicUsize,
    each: Mutex<Vec<(IpAddr, Weak<Load>)>>,
}

impl Waiting {
    fn add(&self, address: IpAddr, load: &Arc<Load>) {
        let mut each = self.each.lock().unwrap_or_else(PoisonError::into_inner);
        each.retain(|(_, load)| load.strong_count() > 0);
        each.push((address, Arc::downgrade(load)));
    }

    /// Takes the address with the most, and its connection with the most, until there is room. So many who take nothing
    /// only push out each other.
    fn make_room(&self, length: usize) {
        while self.bytes.load(Ordering::SeqCst) + length > MAX_WAITING_ALL {
            let each = self.each.lock().unwrap_or_else(PoisonError::into_inner);
            let all: Vec<(IpAddr, Arc<Load>, usize)> = each.iter().filter_map(|(address, load)| { let load = load.upgrade()?; let bytes = load.bytes.load(Ordering::SeqCst); (bytes > 0).then_some((*address, load, bytes)) }).collect();
            let mut sums: HashMap<IpAddr, usize> = HashMap::new();
            for (address, _, bytes) in &all { *sums.entry(*address).or_default() += bytes }
            let Some((worst, _)) = sums.into_iter().max_by_key(|(_, sum)| *sum) else { return };
            let Some((_, load, _)) = all.iter().filter(|(address, ..)| *address == worst).max_by_key(|(.., bytes)| *bytes) else { return };
            load.cut.store(true, Ordering::SeqCst);
            self.bytes.fetch_sub(load.bytes.swap(0, Ordering::SeqCst), Ordering::SeqCst);
            load.end.notify_one();
        }
    }
}

/// Counts what is written. What is never written stops counting with the connection.
#[derive(Clone)]
struct Backlog {
    here: Arc<Load>,
    all: Arc<Waiting>,
}

impl Backlog {
    fn written(&self, length: usize) {
        // It can have been cut in this moment, and then nothing of it counts any more.
        let mut before = self.here.bytes.load(Ordering::SeqCst);
        while let Err(now) = self.here.bytes.compare_exchange(before, before.saturating_sub(length), Ordering::SeqCst, Ordering::SeqCst) { before = now }
        self.all.bytes.fetch_sub(before.min(length), Ordering::SeqCst);
    }

    fn give_up(&self) {
        self.all.bytes.fetch_sub(self.here.bytes.swap(0, Ordering::SeqCst), Ordering::SeqCst);
    }
}

struct Member {
    id: Key,
    address: IpAddr,
    /// None while they are away.
    line: Option<Line>,
    since: Instant,
    /// The last marks and the last state, in a room for everybody.
    last: [Option<Arc<[u8]>>; 2],
    /// How often they were asked to let somebody in.
    asked: usize,
    /// Who came earlier has a lower number.
    came: u64,
}

impl Member {
    fn new(id: Key, address: IpAddr, line: Line) -> Member {
        Member { id, address, line: Some(line), since: Instant::now(), last: [None, None], asked: 0, came: 0 }
    }

    /// Somebody who has not come back yet after a restart. Nobody told us from where they were.
    fn away(id: Key) -> Member {
        Member { id, address: Ipv6Addr::UNSPECIFIED.into(), line: None, since: Instant::now(), last: [None, None], asked: 0, came: 0 }
    }
}

/// Somebody at the door of a squad.
struct Guest {
    id: Key,
    address: IpAddr,
    line: Line,
    /// The member who answers.
    host: Key,
    since: Instant,
    /// How many answers there were. More than two make no sense.
    answers: u8,
    /// Whether they have sent the second message of `knock`. There is no third.
    shown: bool,
}

#[derive(Default)]
struct Room {
    members: Vec<Member>,
    squad: Option<Squad>,
}

/// What a room has if it is a squad's.
struct Squad {
    epoch: u64,
    /// The last changes, for members who come back.
    changes: VecDeque<(u64, Arc<[u8]>, Instant)>,
    guests: Vec<Guest>,
    founder: IpAddr,
    /// Whether there was ever a second member.
    grown: bool,
    /// Tells it from a later squad of the same name.
    mark: [u8; 16],
    /// The number of the last paper.
    papers: u64,
    /// The numbers of the paper that it was put together from after a restart, and of the next change then.
    base: Option<(u64, u64, Instant)>,
    /// How many have to be back before there are new papers, and who is. Else somebody who was taken out could
    /// come first with an old paper, get a new one, and be right after the next restart.
    waits: Option<(usize, HashSet<Key>)>,
    knocks: Bucket,
    knockers: HashMap<Net, Bucket>,
}

/// The server keeps nothing on disk. So that a squad outlives a restart, every member gets a paper that
/// says who is in it, and gives it back afterwards. Only the server can write one: it is signed with a key that
/// comes from its certificate. There is nothing in it that the members do not know.
///
/// It lets nobody read anything. The squad's key is not in it, and the members go on with the one they have.
struct Office {
    key: Key,
    /// A new one for every start.
    run: [u8; 16],
    since: Instant,
}

struct Paper {
    run: [u8; 16],
    mark: [u8; 16],
    number: u64,
    epoch: u64,
    /// The one who leads comes first.
    members: Vec<Key>,
}

impl Office {
    fn new(key: Key) -> Office {
        Office { key, run: random::<16>(), since: Instant::now() }
    }

    fn sign(&self, room: &Key, text: &[u8]) -> Hmac<Sha256> {
        Hmac::<Sha256>::new_from_slice(&self.key).expect("any length will do").chain_update(room).chain_update(text)
    }

    fn write(&self, room: &Key, squad: &Squad, members: impl Iterator<Item = Key>) -> Vec<u8> {
        let mut text = [&self.run[..], &squad.mark, &squad.papers.to_be_bytes(), &squad.epoch.to_be_bytes()].concat();
        members.for_each(|id| text.extend(id));
        let sign = self.sign(room, &text).finalize().into_bytes();
        text.extend(sign);
        text
    }

    /// Only one from before the restart, and only for a while after it. Who comes later has lost the place.
    fn read(&self, room: &Key, paper: &[u8]) -> Option<Paper> {
        let (text, sign) = paper.split_last_chunk::<32>()?;
        self.sign(room, text).verify_slice(sign).ok()?;
        let (run, rest) = text.split_first_chunk::<16>()?;
        let (mark, rest) = rest.split_first_chunk::<16>()?;
        let (number, rest) = rest.split_first_chunk::<8>()?;
        let (epoch, rest) = rest.split_first_chunk::<8>()?;
        let paper = Paper { run: *run, mark: *mark, number: u64::from_be_bytes(*number), epoch: u64::from_be_bytes(*epoch), members: rest.as_chunks::<32>().0.to_vec() };
        (paper.run != self.run && self.since.elapsed() < REBUILD).then_some(paper)
    }
}

/// An address, or a wider network of IPv6 with the length of its beginning.
type Net = (IpAddr, u8);

/// The address, and with IPv6 the networks around it. One customer often gets 256 networks or more, and could be as many
/// addresses. So each has a limit too, that many times higher, because it can also be many customers.
fn circles(address: IpAddr) -> impl Iterator<Item = (Net, usize)> {
    let wider = move |length: u8| match address {
        IpAddr::V6(v6) if !v6.is_loopback() => Some(IpAddr::V6(Ipv6Addr::from(u128::from(v6) >> (128 - length) << (128 - length)))),
        _ => None,
    };
    let around = [(56, 2), (48, 4)].into_iter().filter_map(move |(length, times)| Some(((wider(length)?, length), times)));
    std::iter::once(((address, 0), 1)).chain(around)
}

fn is_within(address: IpAddr, net: Net) -> bool {
    circles(address).any(|(one, _)| one == net)
}

/// Whether there are as many of these as this address may have, or the networks around it. The server's own computer may
/// have any number.
fn is_enough(address: IpAddr, most: usize, there: impl Iterator<Item = IpAddr> + Clone) -> bool {
    !is_near(&address) && circles(address).any(|(net, times)| there.clone().filter(|one| is_within(*one, net)).count() >= most * times)
}

/// What comes from an address or a network.
struct Visitor {
    connections: usize,
    upload: Bucket,
    arrivals: Bucket,
}

#[derive(Default)]
struct Visitors(HashMap<Net, Visitor>);

impl Visitors {
    fn of(&mut self, net: Net, times: usize) -> &mut Visitor {
        let more = |(rate, most): (f64, f64)| Bucket::new((rate * times as f64, most * times as f64));
        self.0.entry(net).or_insert_with(|| Visitor { connections: 0, upload: more(UPLOAD), arrivals: more(ARRIVALS) })
    }

    /// Only if all of them have enough left.
    fn upload(&mut self, address: IpAddr, amount: f64) -> bool {
        let enough = circles(address).all(|(net, times)| self.of(net, times).upload.fill() >= amount);
        if enough { circles(address).for_each(|(net, times)| self.of(net, times).upload.charge(amount)) }
        enough
    }

    /// The same for what cannot be left out. False if even that is too much, and then it does not count.
    fn must_upload(&mut self, address: IpAddr, amount: f64) -> bool {
        let bears = is_near(&address) || circles(address).all(|(net, times)| self.of(net, times).upload.bears(amount));
        if bears { circles(address).for_each(|(net, times)| self.of(net, times).upload.charge(amount)) }
        bears
    }

    /// Whether at least half is left after that.
    fn has_plenty(&mut self, address: IpAddr, amount: f64) -> bool {
        circles(address).all(|(net, times)| { let upload = &mut self.of(net, times).upload; upload.fill() - amount >= upload.most / 2.0 })
    }

    /// One more connection.
    fn arrive(&mut self, address: IpAddr) -> bool {
        if circles(address).any(|(net, times)| self.of(net, times).connections >= MAX_PER_ADDRESS * times) { return false }
        if !is_near(&address) {
            if !circles(address).all(|(net, times)| self.of(net, times).arrivals.fill() >= 1.0) { return false }
            circles(address).for_each(|(net, times)| self.of(net, times).arrivals.charge(1.0));
        }
        circles(address).for_each(|(net, times)| self.of(net, times).connections += 1);
        true
    }

    fn go(&mut self, address: IpAddr) {
        circles(address).for_each(|(net, times)| self.of(net, times).connections -= 1);
    }
}

/// One of the places on the server.
struct Place {
    /// Since when it is in no room. None while it is in one.
    idle: Option<Instant>,
    /// It is one too many, and only for a squad's member who comes back.
    trial: bool,
    /// Somebody else needs the place.
    go: Arc<Notify>,
}

struct Rooms {
    rooms: HashMap<Key, Room>,
    /// The one room of the IFF net.
    iff: Key,
    addresses: Visitors,
    connections: u64,
    waiting: Arc<Waiting>,
    places: HashMap<u64, Place>,
    /// How many there are without the reserve.
    most: usize,
    office: Office,
}

/// What is to become of a frame.
#[derive(Debug, PartialEq, Eq)]
enum Passed {
    Yes,
    /// This connection may not send it.
    No,
}

impl From<bool> for Passed {
    fn from(yes: bool) -> Passed {
        if yes { Passed::Yes } else { Passed::No }
    }
}

impl Room {
    fn member(&mut self, id: &Key) -> Option<&mut Member> {
        self.members.iter_mut().find(|member| member.id == *id)
    }

    fn is_member(&self, connection: u64) -> bool {
        self.members.iter().any(|m| m.line.as_ref().is_some_and(|line| line.connection == connection))
    }

    /// Who does not keep up loses the connection, and can come back.
    fn tell(&mut self, except: Option<&Key>, frame: Vec<u8>) {
        self.tell_those(|id| Some(id) != except, frame);
    }

    fn tell_one(&mut self, to: &Key, frame: Vec<u8>) {
        self.tell_those(|id| id == to, frame);
    }

    fn tell_those(&mut self, whom: impl Fn(&Key) -> bool, frame: Vec<u8>) {
        let frame: Arc<[u8]> = frame.into();
        let mut away = Vec::new();
        for member in self.members.iter_mut().filter(|member| whom(&member.id)) {
            if member.line.as_ref().is_some_and(|line| !line.put(frame.clone())) {
                (member.line, member.since) = (None, Instant::now());
                away.push(member.id);
            }
        }
        if self.squad.is_none() {
            self.members.retain(|member| member.line.is_some());
        }
        for id in away {
            self.tell(None, self::frame(kind::AWAY, &[&id]));
        }
    }

    /// Tells a member who else is there, and in a room for everybody what they said last.
    fn introduce(&self, to: &Key, line: &Line) -> bool {
        self.members.iter().filter(|member| member.id != *to).all(|member| {
            line.put(frame(if member.line.is_some() { kind::HERE } else { kind::AWAY }, &[&member.id])) && member.last.iter().flatten().all(|last| line.put(last.clone()))
        })
    }
}

fn is_near(address: &IpAddr) -> bool {
    address.to_canonical().is_loopback()
}

impl Rooms {
    fn new(iff: Key, most: usize, key: Key) -> Rooms {
        Rooms { office: Office::new(key), rooms: HashMap::new(), iff, addresses: Visitors::default(), connections: 0, waiting: Arc::default(), places: HashMap::new(), most }
    }

    /// A place for a new connection, if there is one. Who is in no room makes way for it, the longest
    /// first. Such a client comes back by itself when it is needed.
    fn admit(&mut self, address: IpAddr) -> Option<(u64, Arc<Notify>, bool)> {
        let mut trial = false;
        if self.places.len() >= self.most {
            let idle = self.places.iter().filter_map(|(number, place)| Some((place.idle?, *number)));
            match idle.filter(|(since, _)| since.elapsed() >= IDLE).min() {
                Some((_, number)) => if let Some(place) = self.places.remove(&number) { place.go.notify_one() },
                None => {
                    trial = true;
                    let trials = self.places.values().filter(|place| place.trial).count();
                    let awaited = self.rooms.values().filter(|room| room.squad.is_some()).flat_map(|room| &room.members).any(|member| member.line.is_none() && member.address == address);
                    if self.places.len() >= self.most + RESERVE || !awaited && trials >= MAX_TRIALS { return None }
                }
            }
        }
        self.connections += 1;
        let go = Arc::new(Notify::new());
        self.places.insert(self.connections, Place { idle: Some(Instant::now()), trial, go: go.clone() });
        Some((self.connections, go, trial))
    }

    fn number(&mut self, line: &mut Line, address: IpAddr) -> u64 {
        self.waiting.add(address, &line.backlog.here);
        self.connections += 1;
        line.connection = self.connections;
        self.connections
    }

    /// Enters somebody who transmits into the room of the IFF net, or of strangers, and introduces
    /// everybody. A connection with the same id is an old one of the same player, since only that
    /// player can sign for it.
    fn join(&mut self, kind: u8, key: Key, id: Key, address: IpAddr, mut line: Line) -> Result<u64, u8> {
        let connection = self.number(&mut line, address);
        let shards = self.rooms.iter().filter(|(room, r)| r.squad.is_none() && **room != self.iff).count();
        let is_iff = key == self.iff;
        let alone = |net: Net| self.rooms.iter().filter(|(room, r)| r.squad.is_none() && **room != self.iff && r.members.iter().all(|m| is_within(m.address, net))).count();
        let is_new = !is_iff && !self.rooms.contains_key(&key);
        if is_iff != (kind == kind::JOIN) || key[5..] == [0; 27] || is_new && (shards >= MAX_SHARDS || !is_near(&address) && circles(address).any(|(net, times)| alone(net) >= MAX_ALONE * times)) {
            return Err(kind::FULL);
        }
        // The old connection stays until it is sure that the new one gets in. Otherwise nobody would hear
        // that somebody is gone.
        let others = || self.rooms.get(&key).into_iter().flat_map(|room| &room.members).filter(|member| member.id != id);
        let news: usize = others().map(|m| 40 + m.last.iter().flatten().map(|last| last.len()).sum::<usize>()).sum();
        if others().count() >= MAX_OPEN || is_enough(address, MAX_PLACES, others().map(|member| member.address)) || !self.addresses.upload(address, news as f64) {
            return Err(kind::FULL);
        }
        let room = self.rooms.entry(key).or_default();
        if !line.put(frame(kind::JOINED, &[])) || !room.introduce(&id, &line) {
            return Err(kind::FULL);
        }
        room.members.retain(|member| member.id != id);
        room.members.push(Member::new(id, address, line));
        room.tell(Some(&id), frame(kind::HERE, &[&id]));
        Ok(connection)
    }

    /// A new squad with one member.
    fn found(&mut self, id: Key, address: IpAddr, mut line: Line) -> Result<(Key, u64), u8> {
        let connection = self.number(&mut line, address);
        if !self.has_room_for_squad(address) {
            return Err(kind::FULL);
        }
        let name = std::iter::repeat_with(letters::<5>).find(|name| !self.rooms.contains_key(&room_of(name)));
        let name = name.ok_or(kind::FULL)?;
        line.put(frame(kind::FOUND, &[&name]));
        let mut room = Room { members: vec![Member::new(id, address, line)], squad: Some(Squad::new(address)) };
        room.write_papers(&self.office, &room_of(&name));
        self.rooms.insert(room_of(&name), room);
        Ok((room_of(&name), connection))
    }

    /// Somebody wants to come in. The members take turns in answering.
    fn knock(&mut self, room: &Key, id: Key, address: IpAddr, first: &[u8], mut line: Line) -> Result<u64, u8> {
        let connection = self.number(&mut line, address);
        let room = self.rooms.get_mut(room).ok_or(kind::NOBODY)?;
        let squad = room.squad.as_mut().ok_or(kind::NOBODY)?;
        if room.members.len() + squad.guests.len() >= MAX_MEMBERS || squad.guests.len() >= MAX_KNOCKING || room.members.iter().any(|m| m.id == id) || squad.guests.iter().any(|g| g.id == id) || is_enough(address, 1, squad.guests.iter().map(|g| g.address)) {
            return Err(kind::FULL);
        }
        // Each knock makes a member work, and may be a guess.
        let mut may = |(net, times): (Net, usize)| squad.knockers.entry(net).or_insert_with(|| Bucket::new((KNOCKS.0 * times as f64, KNOCKS.1 * times as f64))).take(1.0);
        if !circles(address).all(&mut may) || !squad.knocks.take(1.0) {
            return Err(kind::FULL);
        }
        let here = room.members.iter().filter(|m| m.line.is_some()).count();
        // Who is back first after a restart is not alone with somebody who has an old code.
        if squad.base.is_some_and(|(.., at)| at.elapsed() < AT_DOOR) && here == 1 && room.members.len() > 1 { return Err(kind::FULL) }
        let host = room.members.iter_mut().filter(|m| m.line.is_some()).min_by_key(|m| m.asked).ok_or(kind::NOBODY)?;
        host.asked += 1;
        if !host.line.as_ref().is_some_and(|to| to.put(frame(kind::KNOCK, &[&id, first]))) {
            return Err(kind::NOBODY);
        }
        squad.guests.push(Guest { id, address, line, host: host.id, since: Instant::now(), answers: 0, shown: false });
        Ok(connection)
    }

    /// Puts a squad together again as it was before a restart. The newest paper counts: who was taken out
    /// has an older one, and loses the place again if they were here first.
    fn rebuild(&mut self, key: &Key, paper: Paper, address: IpAddr) {
        let Paper { mark, number, epoch, members, .. } = paper;
        let base = Some((number, epoch, Instant::now()));
        if let Some(room) = self.rooms.get_mut(key) {
            let Some(squad) = &mut room.squad else { return };
            let Some((_, first, _)) = squad.base.filter(|(older, ..)| squad.mark == mark && *older < number) else { return };
            // They have the same key only if there was no change in between, and none since then.
            let same = first == epoch && squad.epoch == epoch;
            (squad.base, squad.epoch, squad.papers) = (base, epoch, squad.papers.max(number));
            squad.changes.clear();
            let guests = std::mem::take(&mut squad.guests);
            squad.waits = Some((members.len() / 2 + 1, HashSet::new()));
            guests.iter().for_each(|guest| room.guest_gone(guest));
            let mut before = std::mem::take(&mut room.members);
            room.members = members.into_iter().map(|id| match before.iter().position(|member| same && member.id == id) {
                Some(at) => before.remove(at),
                None => Member::away(id),
            }).collect();
            room.number();
            let here: Vec<Key> = room.members.iter().filter(|member| member.line.is_some()).map(|member| member.id).collect();
            here.iter().for_each(|id| room.is_back(id));
            for Member { id, line, .. } in before {
                if let Some(line) = line { line.put(frame(kind::NOBODY, &[])); } // and with that the connection ends
                room.tell(None, frame(kind::GONE, &[&id]));
            }
        } else if !members.is_empty() && self.has_room_for_squad(address) {
            let squad = Squad { epoch, mark, papers: number, base, waits: Some((members.len() / 2 + 1, HashSet::new())), grown: members.len() > 1, ..Squad::new(address) };
            let mut room = Room { members: members.into_iter().map(Member::away).collect(), squad: Some(squad) };
            room.number();
            self.rooms.insert(*key, room);
        }
    }

    fn has_room_for_squad(&self, address: IpAddr) -> bool {
        let squads = || self.rooms.values().filter_map(|room| room.squad.as_ref());
        squads().count() < MAX_SQUADS && !is_enough(address, MAX_FOUNDED, self.rooms.values().filter_map(|room| Some(room.squad.as_ref()?.founder)))
    }

    /// Somebody is back in the squad, within the time. Gives them the changes since `epoch`. If the server
    /// was restarted since then, their paper says that they were in it.
    fn resume(&mut self, key: &Key, id: Key, epoch: u64, paper: &[u8], address: IpAddr, mut line: Line) -> Result<u64, u8> {
        let connection = self.number(&mut line, address);
        let paper = self.office.read(key, paper).filter(|paper| paper.epoch == epoch && paper.members.contains(&id));
        let again = paper.is_some();
        if let Some(paper) = paper { self.rebuild(key, paper, address) }
        let room = self.rooms.get_mut(key).ok_or(kind::NOBODY)?;
        let squad = room.squad.as_ref().ok_or(kind::NOBODY)?;
        let kept = squad.changes.front().map_or(squad.epoch, |(first, ..)| *first);
        if !(kept..=squad.epoch).contains(&epoch) || !room.members.iter().any(|m| m.id == id) {
            return Err(kind::NOBODY);
        }
        let news = squad.changes.iter().filter(|(number, ..)| *number >= epoch).map(|(_, change, _)| change.len()).sum::<usize>() + 40 * room.members.len();
        if !self.addresses.must_upload(address, news as f64) { return Err(LATER) }
        // Without one of the changes, all that follow are worth nothing.
        let all = squad.changes.iter().filter(|(number, ..)| *number >= epoch).all(|(_, change, _)| line.put(change.clone()));
        let joined = if again { frame(kind::JOINED, &[&[1]]) } else { frame(kind::JOINED, &[]) };
        if !all || !line.put(joined) || !room.introduce(&id, &line) {
            return Err(kind::NOBODY);
        }
        if let Some(member) = room.member(&id) {
            (member.line, member.since, member.address) = (Some(line), Instant::now(), address);
        }
        room.tell(Some(&id), frame(kind::HERE, &[&id]));
        room.is_back(&id);
        room.write_papers(&self.office, key);
        Ok(connection)
    }

    /// Whether this is an answer to somebody at the door. It does not count as a message of the
    /// member, who has not asked for it.
    fn is_answer(&self, room: &Key, id: &Key, kind: u8, body: &[u8]) -> bool {
        let guests = self.rooms.get(room).and_then(|room| room.squad.as_ref()).map(|squad| &squad.guests);
        kind == kind::ANSWER && guests.into_iter().flatten().any(|g| g.host == *id && body.starts_with(&g.id) && g.answers < 2)
    }

    /// Passes a frame on.
    fn pass(&mut self, key: &Key, connection: u64, id: &Key, address: IpAddr, kind: u8, body: &[u8]) -> Passed {
        let is_iff = *key == self.iff;
        let Some(room) = self.rooms.get_mut(key) else { return Passed::No };
        let member = room.is_member(connection);
        let squad = room.squad.is_some();
        let cost = (body.len() * room.members.len()) as f64;
        let papers = (room.members.len() * room.members.len() * 32) as f64;
        let visitors = &mut self.addresses;
        match kind {
            kind::WAIT => body.is_empty().into(),
            kind::MESSAGE if member && if squad { body.len() <= MAX_MESSAGE } else if is_iff { [SEALED_STATE, SEALED_MARKS, SEALED_DRAWER].contains(&body.len()) } else { [SEALED_CALL, SEALED_HELLO].contains(&body.len()) } => {
                // What is too much is left out. The next message says the same and more. But a hello comes
                // only once.
                let is_hello = !is_iff && !squad && body.len() == SEALED_HELLO;
                if is_hello && !visitors.must_upload(address, cost) { return Passed::No }
                // What is for one friend gives way first, so that it never costs a squad behind the same address
                // its messages.
                let room_left = body.len() != SEALED_DRAWER || squad || visitors.has_plenty(address, cost);
                if is_hello || room_left && visitors.upload(address, cost) {
                    let message = frame(kind::MESSAGE, &[id, body]);
                    if let Some(member) = room.member(id).filter(|_| !squad && body.len() != SEALED_DRAWER) { // the next one comes by itself
                        member.last[usize::from([SEALED_STATE, SEALED_CALL].contains(&body.len()))] = Some(message.clone().into());
                    }
                    room.tell(Some(id), message);
                }
                Passed::Yes
            }
            // Each listener gets only their own. Without it they hear nothing, so it only counts.
            kind::KEYS if member && !squad && !is_iff => {
                let Some((nonce, slots)) = body.split_first_chunk::<24>() else { return Passed::No };
                let (slots, rest) = slots.as_chunks::<{ 32 + SLOT }>();
                // One for each, so that nobody can flood somebody with them.
                let mut served = HashSet::new();
                if slots.len() > MAX_KEYS || !rest.is_empty() || !slots.iter().all(|slot| served.insert(&slot[..32])) { return Passed::No }
                if !visitors.must_upload(address, body.len() as f64) { return Passed::No }
                for slot in slots {
                    let Some((to, key)) = slot.split_first_chunk::<32>() else { continue };
                    room.tell_one(to, frame(kind::KEYS, &[id, nonce, key]));
                }
                Passed::Yes
            }
            kind::KNOCK if !member && squad && body.len() <= MAX_MESSAGE => {
                // Each one makes a member answer, out of what that member may send. So who goes on knocking has to go.
                let guest = room.squad.iter_mut().flat_map(|s| &mut s.guests).find(|g| g.line.connection == connection);
                let Some(host) = guest.and_then(|g| (!std::mem::replace(&mut g.shown, true)).then_some(g.host)) else { return Passed::No };
                let line = room.member(&host).and_then(|host| host.line.clone());
                if let Some(line) = line { line.put(frame(kind::KNOCK, &[id, body])); }
                Passed::Yes
            }
            kind::ANSWER if member && squad => {
                let Some((to, answer)) = body.split_first_chunk::<32>().filter(|(_, answer)| answer.len() <= MAX_MESSAGE) else { return Passed::No };
                let guest = room.squad.iter_mut().flat_map(|s| &mut s.guests).find(|g| g.id == *to && g.host == *id);
                if let Some(guest) = guest {
                    guest.answers = guest.answers.saturating_add(1);
                    guest.line.put(frame(kind::ANSWER, &[id, answer]));
                }
                Passed::Yes
            }
            // It cannot be left out in silence, or the squad would be over. If it is far too much, they have to try again.
            kind::CHANGE if member && squad => {
                if !visitors.must_upload(address, cost + papers) {
                    let Some(number) = body.first_chunk::<8>() else { return Passed::No };
                    room.member(id).and_then(|member| member.line.clone()).map(|line| line.put(frame(kind::STALE, &[number])));
                    return Passed::Yes;
                }
                let Some(counts) = room.change(id, body) else { return Passed::No };
                if counts { room.write_papers(&self.office, key) }
                Passed::Yes
            }
            // Who asks and does not lead maybe only does not know it yet.
            kind::TAKE if member && squad => {
                let (ids, []) = body.as_chunks::<32>() else { return Passed::No };
                if room.leader() == Some(*id) && room.take_out(id, ids) { room.write_papers(&self.office, key) }
                Passed::Yes
            }
            kind::LEAD if member && squad => {
                let (ids, []) = body.as_chunks::<32>() else { return Passed::No };
                let Some((lead, next)) = ids.split_first().filter(|(_, next)| next.len() <= MOVERS) else { return Passed::No };
                if room.leader() == Some(*id) && visitors.must_upload(address, papers) && room.line_up(lead, next) {
                    room.write_papers(&self.office, key);
                }
                Passed::Yes
            }
            _ => Passed::No,
        }
    }

    /// The connection has ended. Who left on purpose loses the place at once.
    fn leave(&mut self, key: &Key, id: &Key, connection: u64, on_purpose: bool) {
        let Some(room) = self.rooms.get_mut(key) else { return };
        if let Some(squad) = &mut room.squad {
            if let Some(at) = squad.guests.iter().position(|g| g.line.connection == connection) {
                let guest = squad.guests.remove(at);
                return room.guest_gone(&guest);
            }
        }
        if !room.is_member(connection) { return } // a newer connection has taken over, or nobody is there any more
        if room.squad.is_none() || on_purpose {
            room.members.retain(|member| member.id != *id);
        } else if let Some(member) = room.member(id) {
            (member.line, member.since) = (None, Instant::now());
        }
        if room.members.is_empty() {
            self.rooms.remove(key);
        } else {
            room.tell(Some(id), frame(if on_purpose { kind::GONE } else { kind::AWAY }, &[id]));
            if on_purpose { room.write_papers(&self.office, key) }
        }
    }

    /// Gives up the places of those who were away for too long, and squads that nobody needs. Sends
    /// away who only stands at a door.
    fn sweep(&mut self, seat: Duration) {
        for (key, room) in &mut self.rooms {
            let late = |member: &Member| member.line.is_none() && member.since.elapsed() >= seat;
            let gone: Vec<Key> = room.members.iter().filter(|m| late(m)).map(|m| m.id).collect();
            room.members.retain(|member| !late(member));
            gone.iter().for_each(|id| room.tell(None, frame(kind::GONE, &[id])));
            // From then on, nobody has an older paper that is worth anything.
            let waited = self.office.since.elapsed() >= REBUILD && room.squad.as_mut().is_some_and(|squad| squad.waits.take().is_some());
            if !gone.is_empty() || waited { room.write_papers(&self.office, key) }
            if let Some(squad) = &mut room.squad {
                squad.trim(seat);
                squad.knockers.retain(|_, knocks| !knocks.is_full());
                let (stay, late): (Vec<Guest>, _) = std::mem::take(&mut squad.guests).into_iter().partition(|guest| guest.since.elapsed() < AT_DOOR);
                squad.guests = stay;
                late.iter().for_each(|guest| room.guest_gone(guest)); // and with the guest goes the connection
            }
        }
        self.rooms.retain(|_, room| {
            let left = room.squad.as_ref().is_some_and(|s| !s.grown) && room.members.iter().all(|m| m.line.is_none() && m.since.elapsed() >= AT_DOOR);
            !room.members.is_empty() && !left
        });
        self.addresses.0.retain(|_, visitor| visitor.connections > 0 || !visitor.upload.is_full() || !visitor.arrivals.is_full());
    }
}

impl Squad {
    fn new(founder: IpAddr) -> Squad {
        Squad { epoch: 0, changes: VecDeque::new(), guests: Vec::new(), founder, grown: false, mark: random::<16>(), papers: 0, base: None, waits: None, knocks: Bucket::new(KNOCKS_ALL), knockers: HashMap::new() }
    }

    fn trim(&mut self, seat: Duration) {
        while self.changes.front().is_some_and(|(_, _, at)| at.elapsed() > seat + HURRY) || self.changes.iter().map(|(_, change, _)| change.len()).sum::<usize>() > MAX_KEPT {
            self.changes.pop_front();
        }
    }
}

impl Room {
    fn guest_gone(&mut self, guest: &Guest) {
        if let Some(line) = self.member(&guest.host).and_then(|host| host.line.clone()) {
            line.put(frame(kind::GONE, &[&guest.id]));
        }
    }

    /// Members stand in the order in which they get to lead: who leads, then who may put others into squads, then the
    /// others, and each time in the order in which they came. So whoever is gone, the right one is first.
    fn leader(&self) -> Option<Key> {
        self.members.first().map(|member| member.id)
    }

    fn is_back(&mut self, id: &Key) {
        let Some(squad) = &mut self.squad else { return };
        if let Some((enough, back)) = &mut squad.waits {
            back.insert(*id);
            if back.len() >= *enough { squad.waits = None }
        }
    }

    /// After every change of who is in the squad.
    fn write_papers(&mut self, office: &Office, key: &Key) {
        let lead = self.leader();
        let Some(squad) = &mut self.squad else { return };
        let news = squad.waits.is_none();
        squad.papers += u64::from(news);
        let paper = news.then(|| office.write(key, squad, self.members.iter().map(|member| member.id)));
        if let Some(lead) = lead { self.tell(None, frame(kind::LEAD, &[&lead])) }
        if let Some(paper) = paper { self.tell(None, frame(kind::PAPER, &[&paper])) }
    }

    /// Puts them in that order. Only somebody who is connected can be given the lead, or nobody could take others out
    /// for a while. False if nothing has changed.
    fn line_up(&mut self, lead: &Key, next: &[Key]) -> bool {
        if !self.members.iter().any(|member| member.id == *lead && member.line.is_some()) { return false }
        let order = |member: &Member| (member.id != *lead, !next.contains(&member.id), member.came);
        if self.members.is_sorted_by_key(order) { return false }
        self.members.sort_by_key(order);
        true
    }

    /// After a restart, only the order of the paper is known.
    fn number(&mut self) {
        for (came, member) in (0..).zip(&mut self.members) { member.came = came }
    }

    /// Takes the places from these. All hear of it, they as well, and then have no business here any more.
    fn take_out(&mut self, leader: &Key, ids: &[Key]) -> bool {
        let out: Vec<Key> = self.members.iter().map(|member| member.id).filter(|id| id != leader && ids.contains(id)).collect();
        if out.is_empty() { return false }
        self.tell(None, frame(kind::TAKE, &[leader, out.as_flattened()]));
        self.members.retain(|member| !out.contains(&member.id));
        true
    }

    /// A change of the key counts if it is the next one, if the newcomer is still at the door, and if those who
    /// are to lose the key have no place here any more. All members get to know what it was about, and check
    /// that it is nothing else. So all come to the same end. False if it does not count.
    fn change(&mut self, id: &Key, body: &[u8]) -> Option<bool> {
        let (number, rest) = body.split_first_chunk::<8>()?;
        let (to, rest) = rest.split_first_chunk::<32>()?;
        let (length, rest) = rest.split_first_chunk::<4>()?;
        let (change, way_in) = rest.split_at_checked(u32::from_be_bytes(*length) as usize)?;
        let squad = self.squad.as_mut()?;
        let guest = squad.guests.iter().position(|g| g.id == *to && g.host == *id);
        let (gone, []) = (if guest.is_none() { way_in } else { &[] }).as_chunks::<32>() else { return None };
        // With what we add, it still has to fit into a frame.
        if gone.len() > MAX_MEMBERS || change.len() + way_in.len() > MAX_CHANGE { return None }
        let own = || squad.changes.iter().map(|(_, told, _)| told).filter(|told| told[5..].starts_with(id));
        if own().count() >= MAX_OWN.0 || own().map(|told| told.len()).sum::<usize>() + change.len() > MAX_OWN.1 { return None }
        let still_here = self.members.iter().any(|member| gone.contains(&member.id));
        if u64::from_be_bytes(*number) != squad.epoch || (*to != [0; 32] && guest.is_none()) || still_here {
            self.member(id)?.line.clone()?.put(frame(kind::STALE, &[number]));
            return Some(false);
        }
        squad.epoch += 1;
        let told = frame(kind::CHANGE, &[id, number, to, &[gone.len() as u8], gone.as_flattened(), change]);
        squad.changes.push_back((squad.epoch - 1, told.clone().into(), Instant::now()));
        squad.trim(SEAT);
        let guest = guest.map(|at| squad.guests.remove(at));
        squad.grown |= guest.is_some();
        self.tell(None, told);
        if let Some(Guest { id: new, address, line, .. }) = guest {
            line.put(frame(kind::WELCOME, &[id, way_in]));
            self.introduce(&new, &line);
            // Who is new is not asked before the others have had their turn.
            let asked = self.members.iter().map(|member| member.asked).max().unwrap_or(0);
            let came = self.members.iter().map(|member| member.came).max().map_or(0, |last| last + 1);
            self.members.push(Member { asked, came, ..Member::new(new, address, line) });
            self.tell(Some(&new), frame(kind::HERE, &[&new]));
        }
        Some(true)
    }
}

/// One household counts as one address, also with IPv6.
fn household(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(v6) if !v6.is_loopback() => IpAddr::V6(Ipv6Addr::from(u128::from(v6) & !u128::from(u64::MAX))),
        one => one,
    }
}

type Shared = Arc<Mutex<Rooms>>;

fn lock(rooms: &Shared) -> MutexGuard<'_, Rooms> {
    rooms.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One of the connections that an address may have. It is free again when this goes.
struct Seat {
    rooms: Shared,
    address: IpAddr,
}

impl Seat {
    fn take(rooms: &Shared, address: IpAddr) -> Option<Seat> {
        let address = household(address);
        if !lock(rooms).addresses.arrive(address) { return None }
        Some(Seat { rooms: rooms.clone(), address })
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        // `sweep` forgets the address when it has used up nothing any more.
        lock(&self.rooms).addresses.go(self.address);
    }
}

/// One of the places on the server. The same.
struct Ticket {
    rooms: Shared,
    number: u64,
    go: Arc<Notify>,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        lock(&self.rooms).places.remove(&self.number); // if somebody else has not got it already
    }
}

/// How a server is run.
#[derive(Clone)]
pub struct Rules {
    /// Only connections from Cloudflare's addresses or from this computer are accepted, where its tunnel
    /// runs, and the address that it names counts for the limits. Anybody else could name a new address
    /// for every connection.
    pub cloudflare: bool,
    /// How long a member who has lost the connection keeps the place in the squad.
    pub seat: Duration,
    /// Set for a private server.
    pub pass: Option<Pass>,
    /// How many connections there can be.
    pub places: usize,
    /// What this server says about itself.
    pub about: About,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules { cloudflare: false, seat: SEAT, pass: None, places: MAX_CONNECTIONS, about: About::new(Part::Server, crate::update::MINE) }
    }
}

/// What the challenge says besides, before the version: a private server wants to see the pass, or there is only room for who comes
/// back to a squad.
pub const PRIVATE: u8 = 1;
pub const ONLY_BACK: u8 = 2;

/// Shows a private server that we have its pass. It is good for one connection to one server only.
pub fn show_pass(pass: &Pass, certificate: &Key, challenge: &Key) -> Key {
    shown(pass, certificate, challenge).finalize().into_bytes().into()
}

fn shown(pass: &Pass, certificate: &Key, challenge: &Key) -> Hmac<Sha256> {
    let mac = Hmac::<Sha256>::new_from_slice(pass).expect("any length will do");
    mac.chain_update(b"transponder v5 pass").chain_update(certificate).chain_update(challenge)
}

/// Serves until something breaks.
pub async fn serve(listener: TcpListener, certificate: &Certificate, rules: Rules) -> Result<(), String> {
    let (outside, inside) = (certificate.acceptor(&[b"http/1.1"])?, certificate.acceptor(&[ALPN, fit::ASK])?);
    let fingerprint = certificate.fingerprint();
    let Rules { cloudflare, seat, pass, places, about } = rules;
    let rooms: Shared = Arc::new(Mutex::new(Rooms::new(*Group::iff(&fingerprint).room(), places, certificate.office_key())));
    let doors = Arc::new(Semaphore::new(MAX_ARRIVING));
    let swept = Arc::downgrade(&rooms);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval((seat / 10).clamp(Duration::from_millis(100), Duration::from_secs(5)));
        loop {
            tick.tick().await;
            let Some(rooms) = swept.upgrade() else { return };
            lock(&rooms).sweep(seat);
        }
    });
    loop {
        let Ok((socket, address)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await; // such as too many open sockets
            continue;
        };
        if cloudflare && !web::is_cloudflare(address.ip()) { continue }
        let Ok(door) = doors.clone().try_acquire_owned() else { continue };
        let mut seat = None;
        if !cloudflare {
            seat = Seat::take(&rooms, address.ip());
            if seat.is_none() { continue }
        }
        let (outside, inside, rooms) = (outside.clone(), inside.clone(), rooms.clone());
        tokio::spawn(async move {
            let _ = socket.set_nodelay(true);
            let connected = timeout(HURRY, async {
                let (stream, visitor) = web::accept(socket, &outside, cloudflare).await?;
                let seat = match visitor {
                    Some(visitor) => Seat::take(&rooms, visitor),
                    None => seat,
                };
                let seat = seat.ok_or(std::io::ErrorKind::ConnectionRefused)?;
                match inside.accept(stream).into_fallible().await {
                    // Somebody who does not speak our protocol asks why.
                    Ok(mut tls) if tls.get_ref().1.alpn_protocol() == Some(fit::ASK) => {
                        tls.write_all(&frame(kind::ABOUT, &[&about.write()])).await?;
                        tls.shutdown().await?;
                        Err(std::io::ErrorKind::ConnectionAborted.into())
                    }
                    Ok(mut tls) => {
                        let challenge = random();
                        let ticket = receive(&mut tls, &rooms, &fingerprint, &challenge, pass.as_ref(), seat.address, &about).await?;
                        Ok::<_, std::io::Error>((tls, seat, ticket, challenge))
                    }
                    Err((why, mut stream)) => {
                        // Why it was refused has to arrive: a client of another version tells its player.
                        let _ = stream.flush().await;
                        let _ = stream.shutdown().await;
                        Err(why)
                    }
                }
            });
            let connected = connected.await;
            drop(door);
            if let Ok(Ok((tls, seat, ticket, challenge))) = connected {
                let _ = client(tls, &ticket, &fingerprint, &challenge, seat.address, &about).await;
            }
        });
    }
}

/// Says hello to a new connection, or why it cannot stay. A private server asks for the pass first, so that
/// nobody without it takes a place.
async fn receive(tls: &mut (impl AsyncRead + AsyncWrite + Unpin), rooms: &Shared, fingerprint: &Key, challenge: &Key, pass: Option<&Pass>, address: IpAddr, about: &About) -> std::io::Result<Ticket> {
    if let Some(pass) = pass {
        tls.write_all(&frame(kind::CHALLENGE, &[challenge, &[PRIVATE], &about.write()])).await?;
        tls.flush().await?;
        let (kind, shows) = read_frame(tls).await?;
        if kind != kind::PASS || shown(pass, fingerprint, challenge).verify_slice(&shows).is_err() {
            return refuse(tls, kind::PRIVATE).await;
        }
    }
    let Some((number, go, trial)) = lock(rooms).admit(address) else { return refuse(tls, kind::FULL).await };
    let ticket = Ticket { rooms: rooms.clone(), number, go };
    let welcome = if pass.is_some() { frame(kind::PASS, &[&[trial.into()]]) } else { frame(kind::CHALLENGE, &[challenge, &[u8::from(trial) * ONLY_BACK], &about.write()]) };
    tls.write_all(&welcome).await?;
    tls.flush().await?;
    Ok(ticket)
}

async fn refuse(tls: &mut (impl AsyncWrite + Unpin), why: u8) -> std::io::Result<Ticket> {
    tls.write_all(&frame(why, &[])).await?;
    tls.shutdown().await?;
    Err(std::io::ErrorKind::PermissionDenied.into())
}

/// One connection. The client enters a room, leaves it, and may enter again.
async fn client(tls: impl AsyncRead + AsyncWrite, ticket: &Ticket, fingerprint: &Key, challenge: &Key, address: IpAddr, about: &About) -> std::io::Result<()> {
    let refused = || std::io::Error::from(std::io::ErrorKind::PermissionDenied);
    let rooms = &ticket.rooms;
    let (mut from, mut to) = tokio::io::split(Box::pin(tls));
    let mut budget = Bucket::new(MESSAGES);
    let everything = lock(rooms).waiting.clone();
    let mut introduced = false;
    loop {
        let trial = lock(rooms).places.get(&ticket.number).map(|place| place.trial).ok_or_else(refused)?;
        let (kind, enter) = tokio::select! {
            frame = timeout(if trial { IDLE } else { SILENCE }, read_frame(&mut from)) => frame??,
            () = ticket.go.notified() => {
                // So that it does not hurry back and take the place of the next one.
                to.write_all(&frame(kind::FULL, &[])).await?;
                return to.shutdown().await;
            }
        };
        if !budget.take(1.0) {
            return Err(refused());
        }
        // Our own client compares the versions itself and goes. This is for one that does not. Nothing of it is kept.
        if kind == kind::ABOUT && !std::mem::replace(&mut introduced, true) {
            let client = About::read(&enter).filter(|client| client.part != Part::Server).ok_or_else(refused)?;
            if about.fits(&client) == Fit::Good { continue }
            to.write_all(&frame(kind::ABOUT, &[&about.write()])).await?;
            return to.shutdown().await;
        }
        if trial && kind != kind::RESUME {
            to.write_all(&frame(kind::FULL, &[])).await?;
            return to.shutdown().await;
        }
        if kind == kind::WAIT && enter.is_empty() {
            continue;
        }
        let (room, rest) = enter.split_first_chunk::<32>().ok_or_else(refused)?;
        let (id, rest) = rest.split_first_chunk::<32>().ok_or_else(refused)?;
        let (signature, more) = rest.split_first_chunk::<64>().ok_or_else(refused)?;
        if !may_join(id, fingerprint, challenge, room, signature) {
            return Err(refused());
        }
        let (line, mut waiting) = Line::new(&everything);
        let backlog = line.backlog.clone();
        let entered = {
            let mut rooms = lock(rooms);
            // It can have lost its place in this moment.
            if !rooms.places.contains_key(&ticket.number) { return Err(refused()) }
            let entered = match kind {
                kind::JOIN | kind::TUNE if more.is_empty() => rooms.join(kind, *room, *id, address, line).map(|connection| (*room, connection)),
                kind::FOUND if more.is_empty() => rooms.found(*id, address, line),
                kind::KNOCK if more.len() <= 64 => rooms.knock(room, *id, address, more, line).map(|connection| (*room, connection)),
                kind::RESUME => {
                    let (epoch, paper) = more.split_first_chunk::<8>().ok_or_else(refused)?;
                    rooms.resume(room, *id, u64::from_be_bytes(*epoch), paper, address, line).map(|connection| (*room, connection))
                }
                _ => return Err(refused()),
            };
            if let (Ok(_), Some(place)) = (&entered, rooms.places.get_mut(&ticket.number)) { (place.idle, place.trial) = (None, false) }
            entered
        };
        let (room, connection) = match entered {
            Ok(entered) => entered,
            Err(why) => {
                backlog.give_up();
                if why == LATER { return Err(refused()) }
                to.write_all(&frame(why, &[])).await?;
                return to.shutdown().await;
            }
        };
        let mut write = std::pin::pin!(async {
            // Ends when the member is taken out of the room, and everything before that is written.
            let all = async {
                while let Some(frame) = waiting.recv().await {
                    timeout(HURRY, async { to.write_all(&frame).await?; to.flush().await }).await??;
                    backlog.written(frame.len());
                }
                Ok::<_, std::io::Error>(())
            };
            tokio::select! { end = all => end, () = backlog.here.end.notified() => Err(refused()) }
        });
        let read = async {
            loop {
                let (kind, body) = timeout(SILENCE, read_frame(&mut from)).await??;
                if kind == kind::LEAVE && body.is_empty() {
                    return Ok::<_, std::io::Error>(());
                }
                let mut rooms = lock(rooms);
                let free = rooms.is_answer(&room, id, kind, &body);
                if !free && !budget.take(1.0) || rooms.pass(&room, connection, id, address, kind, &body) == Passed::No {
                    return Err(refused());
                }
            }
        };
        let end = tokio::select! {
            end = &mut write => end.and(Err(refused())), // not in the room any more, but did not leave it
            end = read => end,
        };
        {
            let mut rooms = lock(rooms);
            rooms.leave(&room, id, connection, end.is_ok());
            if let Some(place) = rooms.places.get_mut(&ticket.number) { place.idle = Some(Instant::now()) }
        }
        // A frame that is half written would spoil all that follow.
        let rest = match end { Ok(()) => write.await, end => end };
        backlog.give_up(); // nobody can put anything in any more
        rest?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: IpAddr = IpAddr::V6(Ipv6Addr::LOCALHOST);

    fn from(n: u8) -> IpAddr {
        IpAddr::from([203, 0, 113, n])
    }

    fn rooms() -> (Rooms, impl Fn() -> (Line, mpsc::Receiver<Arc<[u8]>>)) {
        let rooms = Rooms::new([9; 32], MAX_CONNECTIONS, [5; 32]);
        let all = rooms.waiting.clone();
        (rooms, move || Line::new(&all))
    }

    fn kinds(waiting: &mut mpsc::Receiver<Arc<[u8]>>) -> Vec<u8> {
        std::iter::from_fn(|| waiting.try_recv().ok()).map(|frame| frame[4]).collect()
    }

    /// One of the networks of a customer with IPv6.
    fn ip6(customer: u16, net: u16) -> IpAddr {
        household(IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, customer, net, 0, 0, 0, 1)))
    }

    fn id(n: usize) -> Key {
        let mut id = [7; 32];
        id[..8].copy_from_slice(&n.to_be_bytes());
        id
    }

    type End = mpsc::Receiver<Arc<[u8]>>;

    /// A squad of ten connections that belong to one address.
    fn ten(rooms: &mut Rooms, address: IpAddr, first: usize) -> (Key, Vec<(Key, u64, End)>) {
        let (line, end) = Line::new(&rooms.waiting);
        let (key, connection) = rooms.found(id(first), address, line).unwrap();
        let mut all = vec![(id(first), connection, end)];
        for n in first + 1..first + 10 {
            let (mut line, end) = Line::new(&rooms.waiting);
            let connection = rooms.number(&mut line, address);
            rooms.rooms.get_mut(&key).unwrap().members.push(Member::new(id(n), address, line));
            all.push((id(n), connection, end));
        }
        (key, all)
    }

    fn change(epoch: u64, size: usize) -> Vec<u8> {
        [&epoch.to_be_bytes()[..], &[0; 32], &(size as u32).to_be_bytes(), &vec![1; size]].concat()
    }

    /// What the connection does in the server: it takes everything.
    fn take(rooms: &Rooms, room: &Key, id: &Key, end: &mut End) -> usize {
        let backlog = rooms.rooms[room].members.iter().find(|m| m.id == *id).and_then(|m| m.line.as_ref()).map(|line| line.backlog.clone());
        std::iter::from_fn(|| end.try_recv().ok()).map(|frame| { if let Some(backlog) = &backlog { backlog.written(frame.len()) } frame.len() }).sum()
    }

    /// Up to 0.9.0, 14 addresses were enough for that, and then nobody could come in either.
    #[tokio::test(start_paused = true)]
    async fn who_takes_nothing_throws_out_nobody_else() {
        let (mut rooms, line) = rooms();
        let (one, mut ada) = line();
        let (key, _) = rooms.found(id(999_999), from(200), one).unwrap();
        let (mut held, mut most) = (Vec::new(), 0);
        for address in 0..60 {
            for s in 0..MAX_FOUNDED {
                let (room, all) = ten(&mut rooms, from(address), 1000 * usize::from(address) + 10 * s);
                for epoch in 0..10 { rooms.pass(&room, all[epoch % 10].1, &all[epoch % 10].0, from(address), kind::CHANGE, &change(epoch as u64, MAX_CHANGE)); }
                held.push(all);
            }
            most = most.max(rooms.waiting.bytes.load(Ordering::SeqCst));
            rooms.rooms.get_mut(&key).unwrap().tell(None, vec![0; 2000]);
            assert!(rooms.rooms[&key].members[0].line.is_some(), "with {address} addresses");
            assert!(take(&rooms, &key, &id(999_999), &mut ada) >= 2000);
        }
        assert!((MAX_WAITING_ALL / 2..=MAX_WAITING_ALL).contains(&most), "{most}");
        let (one, _end) = line();
        assert!(rooms.join(kind::JOIN, [9; 32], id(5), from(201), one).is_ok());
        // They are really cut off, and not only out of the room. And what they still took does not count twice.
        let cut = rooms.waiting.each.lock().unwrap().iter().filter_map(|(_, load)| load.upgrade()).filter(|load| load.cut.load(Ordering::SeqCst)).count();
        assert!(cut > 0 || held.len() * 10 > rooms.rooms.values().flat_map(|room| &room.members).filter(|m| m.line.is_some()).count());
        let sum: usize = rooms.waiting.each.lock().unwrap().iter().filter_map(|(_, load)| load.upgrade()).map(|load| load.bytes.load(Ordering::SeqCst)).sum();
        assert!(sum <= rooms.waiting.bytes.load(Ordering::SeqCst));
    }

    /// A connection that is cut ends at once, also in the middle of a frame that nobody takes.
    #[tokio::test]
    async fn who_is_cut_off_is_gone_at_once() {
        let all: Shared = Arc::new(Mutex::new(rooms().0));
        let (number, go, _) = lock(&all).admit(from(1)).unwrap();
        let ticket = Ticket { rooms: all.clone(), number, go };
        let (mut client_end, server_end) = tokio::io::duplex(256);
        let about = Rules::default().about;
        let served = tokio::spawn(async move { client(server_end, &ticket, &[1; 32], &[2; 32], from(1), &about).await });
        let me = crate::crypto::Session::new();
        client_end.write_all(&frame(kind::JOIN, &[&[9; 32], &me.id(), &me.join(&[1; 32], &[2; 32], &[9; 32])])).await.unwrap();
        assert_eq!(read_frame(&mut client_end).await.unwrap().0, kind::JOINED);
        lock(&all).rooms.get_mut(&[9; 32]).unwrap().tell(None, vec![0; 100_000]);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(lock(&all).waiting.bytes.load(Ordering::SeqCst), 100_000);
        lock(&all).waiting.make_room(MAX_WAITING_ALL);
        assert!(timeout(Duration::from_secs(1), served).await.unwrap().unwrap().is_err());
        let rooms = lock(&all);
        assert_eq!((rooms.waiting.bytes.load(Ordering::SeqCst), rooms.rooms.len()), (0, 0));
    }

    /// 256 networks belong to one customer, and often more.
    #[tokio::test(start_paused = true)]
    async fn one_customer_with_ipv6_cannot_take_all_places() {
        let (mut rooms, line) = rooms();
        let mut keep = Vec::new();
        let mut join = |rooms: &mut Rooms, n: usize, address| { let (one, end) = line(); keep.push(end); rooms.join(kind::JOIN, [9; 32], id(n), address, one).is_ok() };
        assert_eq!((0..1000).filter(|n| join(&mut rooms, *n, ip6(1, (*n / 4) as u16))).count(), 2 * MAX_PLACES, "one /56");
        assert_eq!((1000..3000).filter(|n| join(&mut rooms, *n, ip6(1, (*n * 32) as u16))).count(), 2 * MAX_PLACES, "and all of its /48");
        assert!(join(&mut rooms, 5000, ip6(2, 0)) && join(&mut rooms, 5001, from(1)));
        let mut found = |rooms: &mut Rooms, n: usize, address| { let (one, end) = line(); keep.push(end); rooms.found(id(n), address, one).is_ok() };
        assert_eq!((6000..8000).filter(|n| found(&mut rooms, *n, ip6(1, (*n * 32) as u16))).count(), 4 * MAX_FOUNDED);
        assert!(found(&mut rooms, 9000, ip6(2, 0)) && found(&mut rooms, 9001, from(1)));
        // Connections, and how fast they come.
        let mut visitors = Visitors::default();
        assert_eq!((0..5000).filter(|n| visitors.arrive(ip6(1, *n))).count(), 4 * MAX_PER_ADDRESS);
        assert_eq!((0..100).filter(|_| visitors.arrive(ip6(2, 0))).count(), MAX_PER_ADDRESS);
        assert_eq!((0..100).filter(|_| visitors.arrive(HERE)).count(), MAX_PER_ADDRESS);
        for _ in 0..MAX_PER_ADDRESS { visitors.go(ip6(2, 0)) }
        assert!(visitors.0[&(ip6(2, 0), 0)].connections == 0 && visitors.0[&(ip6(2, 0), 48)].connections == 0);
        // The first network of a wider one is not the same as all of it.
        assert_eq!(circles(ip6(2, 0)).map(|((_, length), times)| (length, times)).collect::<Vec<_>>(), [(0, 1), (56, 2), (48, 4)]);
        assert_eq!((circles(from(1)).count(), circles(HERE).count()), (1, 1));
    }

    /// One squad got 284 MB in 15 seconds with these.
    #[tokio::test(start_paused = true)]
    async fn changes_have_an_upload_limit_too() {
        let (mut rooms, _) = rooms();
        let (room, mut all) = ten(&mut rooms, from(1), 0);
        let (mut sent, mut stale) = (0, 0);
        for n in 0..600 {
            tokio::time::advance(Duration::from_millis(25)).await;
            let (who, connection, _) = &all[n % 10];
            let (who, connection, epoch) = (*who, *connection, rooms.rooms[&room].squad.as_ref().unwrap().epoch);
            assert_eq!(rooms.pass(&room, connection, &who, from(1), kind::CHANGE, &change(epoch, MAX_CHANGE)), Passed::Yes);
            stale += usize::from(rooms.rooms[&room].squad.as_ref().unwrap().epoch == epoch);
            for (who, _, end) in &mut all { sent += take(&rooms, &room, who, end) }
        }
        let most = 2.0 * UPLOAD.1 + 15.0 * UPLOAD.0;
        assert!(stale > 500 && sent as f64 <= 1.02 * most && sent as f64 > 0.8 * most, "{sent} bytes, {stale} refused, of {most}");
        // Later it goes on as before.
        tokio::time::advance(Duration::from_secs(30)).await;
        let epoch = rooms.rooms[&room].squad.as_ref().unwrap().epoch;
        rooms.pass(&room, all[0].1, &all[0].0, from(1), kind::CHANGE, &change(epoch, 5000));
        assert_eq!(rooms.rooms[&room].squad.as_ref().unwrap().epoch, epoch + 1);
    }

    /// Our own client goes by itself. This is one that does not.
    #[tokio::test]
    async fn a_client_that_is_too_old_is_sent_away() {
        let about = Rules::default().about.needing([0, 9, 0]);
        for (version, stays) in [("0.9.0", true), ("0.10.0", true), ("0.8.9", false)] {
            let all: Shared = Arc::new(Mutex::new(rooms().0));
            let (number, go, _) = lock(&all).admit(HERE).unwrap();
            let ticket = Ticket { rooms: all, number, go };
            let (mut client_end, server_end) = tokio::io::duplex(4096);
            let served = tokio::spawn(async move { client(server_end, &ticket, &[1; 32], &[2; 32], HERE, &about).await });
            client_end.write_all(&frame(kind::ABOUT, &[&About::new(Part::Client, version).write()])).await.unwrap();
            if stays {
                client_end.write_all(&frame(kind::WAIT, &[])).await.unwrap();
                assert!(timeout(Duration::from_millis(200), read_frame(&mut client_end)).await.is_err(), "{version}");
                // Once is enough. Else a connection without a place could stay for ever.
                client_end.write_all(&frame(kind::ABOUT, &[&about.write()])).await.unwrap();
                assert!(served.await.unwrap().is_err());
            } else {
                let (kind, said) = read_frame(&mut client_end).await.unwrap();
                assert_eq!((kind, About::read(&said)), (kind::ABOUT, Some(about)));
                assert!(served.await.unwrap().is_ok());
            }
        }
    }

    #[tokio::test]
    async fn one_address_cannot_take_all_places() {
        let (mut rooms, line) = rooms();
        let mut keep = Vec::new();
        let mut join = |rooms: &mut Rooms, room: Key, id: u8, address| { let (line, end) = line(); keep.push(end); rooms.join(if room == [9; 32] { kind::JOIN } else { kind::TUNE }, room, [id; 32], address, line) };
        let entered = (0..10).filter(|id| join(&mut rooms, [9; 32], *id, from(1)).is_ok()).count();
        assert_eq!(entered, MAX_PLACES);
        assert!(join(&mut rooms, [9; 32], 20, from(2)).is_ok());
        assert_eq!((0..60).filter(|id| join(&mut rooms, [9; 32], 100 + *id, HERE).is_ok()).count(), 60, "this computer is its owner's");
        // Rooms that anybody can make up do not keep IFF from having its place.
        let made = (0..300u16).filter(|n| join(&mut rooms, [&n.to_be_bytes()[..], &[1; 30]].concat().try_into().unwrap(), *n as u8, from(*n as u8)).is_ok()).count();
        assert!(rooms.rooms.len() == MAX_SHARDS + 1 && made == MAX_SHARDS);
        assert!(join(&mut rooms, [9; 32], 21, from(3)).is_ok());
        // Neither net can be entered as the other, and no squad as a net.
        let (one, _end) = line();
        assert_eq!(rooms.join(kind::TUNE, [9; 32], [1; 32], from(4), one), Err(kind::FULL));
        let (one, _end) = line();
        assert_eq!(rooms.join(kind::TUNE, room_of(b"K7M2Q"), [1; 32], from(4), one), Err(kind::FULL));
    }

    #[tokio::test(start_paused = true)]
    async fn squads_that_somebody_drops_do_not_fill_the_server() {
        let (mut rooms, line) = rooms();
        let start = |rooms: &mut Rooms, id: u8, address| {
            let (line, _) = line();
            let (room, connection) = rooms.found([id; 32], address, line)?;
            rooms.leave(&room, &[id; 32], connection, false);
            Ok::<_, u8>(())
        };
        assert_eq!((0..100).filter(|id| start(&mut rooms, *id, from(1)).is_ok()).count(), MAX_FOUNDED);
        assert!(start(&mut rooms, 200, from(2)).is_ok());
        tokio::time::advance(AT_DOOR).await;
        rooms.sweep(SEAT);
        assert!(rooms.rooms.is_empty() && start(&mut rooms, 201, from(1)).is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn a_paper_is_good_for_a_while_and_the_newest_one_counts() {
        let (mut rooms, line) = rooms();
        let (room, ids) = (room_of(b"K7M2Q"), [[1; 32], [2; 32], [3; 32]]);
        // As the server before the restart has written them.
        let before = Office::new([5; 32]);
        let mut squad = Squad { epoch: 7, ..Squad::new(HERE) };
        let mut write = |number, epoch, ids: &[Key]| { (squad.papers, squad.epoch) = (number, epoch); before.write(&room, &squad, ids.iter().copied()) };
        let (first, second, third, fork) = (write(1, 7, &ids), write(2, 7, &ids[..2]), write(3, 8, &ids[..2]), write(4, 9, &[]));
        let mut keep = Vec::new();
        let mut resume = |rooms: &mut Rooms, room: &Key, id: usize, epoch, paper: &[u8], address| { let (line, end) = line(); keep.push(end); (rooms.resume(room, ids[id], epoch, paper, address, line).is_ok(), keep.len() - 1) };
        let there = |rooms: &Rooms| rooms.rooms[&room].members.iter().map(|m| (m.id[0], m.line.is_some())).collect::<Vec<_>>();
        assert!(!resume(&mut rooms, &room, 0, 8, &first, HERE).0, "not the number that we have");
        assert!(!resume(&mut rooms, &room, 0, 9, &fork, HERE).0 && !resume(&mut rooms, &[7; 32], 0, 7, &first, HERE).0 && rooms.rooms.is_empty());
        assert!(resume(&mut rooms, &room, 0, 7, &first, HERE).0);
        assert_eq!(rooms.rooms[&room].squad.as_ref().unwrap().papers, 1, "one of three is not enough for new papers");
        assert!(resume(&mut rooms, &room, 2, 7, &first, HERE).0);
        assert_eq!(rooms.rooms[&room].squad.as_ref().unwrap().papers, 2);
        // Somebody is at the door, and has to go when a newer paper comes.
        let (guest, mut door) = line();
        rooms.rooms.get_mut(&room).unwrap().squad.as_mut().unwrap().guests.push(Guest { id: [9; 32], host: [1; 32], address: from(9), line: guest, since: Instant::now(), answers: 0, shown: false });
        assert_eq!(there(&rooms), [(1, true), (2, false), (3, true)]);
        // A newer one, from the time before the next key: only who is not in it has to go.
        assert!(resume(&mut rooms, &room, 1, 7, &second, HERE).0);
        assert_eq!(there(&rooms), [(1, true), (2, true)]);
        assert!(matches!(door.try_recv(), Err(mpsc::error::TryRecvError::Disconnected)));
        assert!(!resume(&mut rooms, &room, 2, 7, &first, HERE).0);
        // With another key, who has the old one has to go as well. They can come with their own newest paper.
        assert!(resume(&mut rooms, &room, 1, 8, &third, HERE).0);
        assert_eq!(there(&rooms), [(1, false), (2, true)]);
        assert!(!resume(&mut rooms, &room, 0, 7, &second, HERE).0 && resume(&mut rooms, &room, 0, 8, &third, HERE).0);
        assert_eq!(there(&rooms), [(1, true), (2, true)]);
        // An address cannot have more squads by it, and later there is no way back at all.
        let mut squads = 0;
        for name in 0..10u8 {
            let (room, squad) = (room_of(&[b'A' + name; 5]), Squad::new(HERE));
            squads += usize::from(resume(&mut rooms, &room, 0, 0, &before.write(&room, &squad, ids[..1].iter().copied()), from(1)).0);
        }
        assert_eq!(squads, MAX_FOUNDED);
        tokio::time::advance(REBUILD).await;
        assert!(!resume(&mut rooms, &room_of(b"ZZZZZ"), 0, 0, &before.write(&room_of(b"ZZZZZ"), &Squad::new(HERE), ids[..1].iter().copied()), from(2)).0);
    }

    #[tokio::test(start_paused = true)]
    async fn the_door_cannot_be_blocked() {
        let (mut rooms, line) = rooms();
        let (one, mut host) = line();
        let (room, connection) = rooms.found([1; 32], from(1), one).unwrap();
        let mut keep = Vec::new();
        let mut knock = |rooms: &mut Rooms, id: u8, address| { let (line, end) = line(); keep.push(end); rooms.knock(&room, [id; 32], address, &[0], line) };
        // One stands there, and the same address does not get a second place.
        assert!(knock(&mut rooms, 10, from(9)).is_ok() && knock(&mut rooms, 11, from(9)).is_err());
        for id in 12..15 { assert!(knock(&mut rooms, id, from(id)).is_ok()) }
        assert_eq!(knock(&mut rooms, 20, from(20)), Err(kind::FULL), "four are there");
        // Two answers for each are free, and no more.
        let answer = [&[10; 32][..], &[0]].concat();
        for free in [true, true, false] {
            assert_eq!(rooms.is_answer(&room, &[1; 32], kind::ANSWER, &answer), free);
            assert_eq!(rooms.pass(&room, connection, &[1; 32], from(1), kind::ANSWER, &answer), Passed::Yes);
        }
        assert_eq!(kinds(&mut host), [kind::FOUND, kind::LEAD, kind::PAPER, kind::KNOCK, kind::KNOCK, kind::KNOCK, kind::KNOCK]);
        // Once inside, one more message is all that it takes.
        let guest = rooms.rooms[&room].squad.as_ref().unwrap().guests[0].line.connection;
        for passed in [Passed::Yes, Passed::No, Passed::No] { assert_eq!(rooms.pass(&room, guest, &[10; 32], from(9), kind::KNOCK, &[0]), passed) }
        assert_eq!(kinds(&mut host), [kind::KNOCK]);
        tokio::time::advance(AT_DOOR).await;
        rooms.sweep(SEAT);
        assert_eq!(kinds(&mut host), [kind::GONE; 4]);
        assert!(keep[0].try_recv().is_ok() && keep[0].try_recv().is_ok() && keep[0].try_recv().is_ok());
        assert_eq!(keep[0].try_recv(), Err(mpsc::error::TryRecvError::Disconnected), "the connection ends");
        // Knocking again and again: a few at once, then one every three seconds.
        let mut through = 0;
        for id in 0..60 {
            let (line, _end) = line();
            if let Ok(connection) = rooms.knock(&room, [100 + id; 32], from(9), &[0], line) {
                through += 1;
                rooms.leave(&room, &[100 + id; 32], connection, true);
            }
            tokio::time::advance(Duration::from_millis(200)).await;
        }
        assert!((5..=8).contains(&through), "{through} in 12 seconds");
    }

    #[tokio::test(start_paused = true)]
    async fn who_comes_later_hears_what_was_said_last() {
        let (mut rooms, line) = rooms();
        let (one, _end) = line();
        let ada = rooms.join(kind::JOIN, [9; 32], [1; 32], from(1), one).unwrap();
        for length in [SEALED_MARKS, SEALED_STATE, SEALED_STATE, SEALED_DRAWER] {
            assert_eq!(rooms.pass(&[9; 32], ada, &[1; 32], from(1), kind::MESSAGE, &vec![0; length]), Passed::Yes);
        }
        assert_eq!(rooms.pass(&[9; 32], ada, &[1; 32], from(1), kind::MESSAGE, &[0; 100]), Passed::No);
        let (two, mut end) = line();
        rooms.join(kind::JOIN, [9; 32], [2; 32], from(2), two).unwrap();
        assert_eq!(kinds(&mut end), [kind::JOINED, kind::HERE, kind::MESSAGE, kind::MESSAGE], "marks and state, and no drawer");
        rooms.leave(&[9; 32], &[1; 32], ada, true);
        let (three, mut end) = line();
        rooms.join(kind::JOIN, [9; 32], [3; 32], from(3), three).unwrap();
        assert_eq!(kinds(&mut end), [kind::JOINED, kind::HERE], "with the player goes what they said");
    }

    #[tokio::test(start_paused = true)]
    async fn too_many_bytes_are_left_out_and_nothing_piles_up() {
        let (mut rooms, line) = rooms();
        let mut ends = Vec::new();
        let mut ada = 0;
        for id in 0..80 {
            let (line, end) = line();
            let connection = rooms.join(kind::JOIN, [9; 32], [id; 32], if id == 0 { from(1) } else { HERE }, line).unwrap();
            if id == 0 { ada = connection }
            ends.push(end);
        }
        for _ in 0..1000 {
            assert_eq!(rooms.pass(&[9; 32], ada, &[0; 32], from(1), kind::MESSAGE, &[0; SEALED_MARKS]), Passed::Yes);
        }
        let got = kinds(&mut ends[1]).iter().filter(|kind| **kind == kind::MESSAGE).count();
        let most = UPLOAD.1 as usize / (80 * SEALED_MARKS);
        assert!((most - 1..=most).contains(&got), "{got} of {most}");
        // Somebody who takes nothing loses the connection, and nothing is left waiting for them.
        let (slow, end) = line();
        let backlog = slow.backlog.clone();
        let mut fits = 0;
        while slow.put(vec![0; 40_000]) { fits += 1 }
        assert_eq!(fits, MAX_WAITING / 40_000);
        let before = rooms.waiting.bytes.load(Ordering::SeqCst);
        drop((slow, end));
        backlog.give_up();
        assert_eq!(before - rooms.waiting.bytes.load(Ordering::SeqCst), fits * 40_000);
    }

    /// A hundred people come in one after the other, and everybody transmits. The key changes are as large as real ones,
    /// see `squad`.
    #[tokio::test(start_paused = true)]
    async fn a_full_squad_stays_within_the_limits() {
        let (mut rooms, line) = rooms();
        let address = |at: usize| from((at / 2) as u8); // two in each household
        let id = |at: usize| [at as u8 + 1; 32];
        struct One { connection: u64, end: mpsc::Receiver<Arc<[u8]>>, backlog: Backlog, bytes: usize, messages: usize }
        let (one, end) = line();
        let backlog = one.backlog.clone();
        let (room, connection) = rooms.found(id(0), address(0), one).unwrap();
        let mut all = vec![One { connection, end, backlog, bytes: 0, messages: 0 }];
        let read = |all: &mut [One]| for one in all.iter_mut() {
            loop {
                match one.end.try_recv() {
                    Ok(frame) => { one.backlog.written(frame.len()); one.bytes += frame.len(); one.messages += usize::from(frame[4] == kind::MESSAGE) }
                    Err(why) => { assert_eq!(why, mpsc::error::TryRecvError::Empty, "nobody is thrown out"); break }
                }
            }
        };
        let speak = |rooms: &mut Rooms, all: &mut [One], marks: bool| {
            for at in 0..all.len() {
                for length in [SEALED_MARKS, SEALED_STATE].into_iter().skip(usize::from(!marks)) {
                    assert_eq!(rooms.pass(&room, all[at].connection, &id(at), address(at), kind::MESSAGE, &vec![0; length]), Passed::Yes);
                }
            }
            read(all);
        };
        for new in 1..MAX_MEMBERS {
            let (line, end) = line();
            let backlog = line.backlog.clone();
            let connection = rooms.knock(&room, id(new), address(new), &[0], line).unwrap();
            let host = rooms.rooms[&room].squad.as_ref().unwrap().guests[0].host;
            let at = usize::from(host[0] - 1);
            let (change, way_in) = (vec![0; 9000], vec![0; 29_000 * new / MAX_MEMBERS]);
            let body = [&(new as u64 - 1).to_be_bytes()[..], &id(new), &(change.len() as u32).to_be_bytes(), &change, &way_in].concat();
            assert_eq!(rooms.pass(&room, all[at].connection, &host, address(at), kind::CHANGE, &body), Passed::Yes);
            all.push(One { connection, end, backlog, bytes: 0, messages: 0 });
            assert_eq!(rooms.rooms[&room].members.len(), new + 1);
            speak(&mut rooms, &mut all, new % 3 == 0);
            tokio::time::advance(Duration::from_secs(3)).await;
        }
        let (more, _end) = line();
        assert_eq!(rooms.knock(&room, [200; 32], from(200), &[0], more), Err(kind::FULL));
        // Who was away since the middle still finds all changes.
        assert!(rooms.rooms[&room].squad.as_ref().unwrap().changes.len() > MAX_MEMBERS / 2);
        assert!(rooms.rooms[&room].members.iter().all(|member| member.asked <= 20), "they take turns");
        // A long fight: everybody twice a second, for two minutes. Nothing is left out.
        tokio::time::advance(Duration::from_secs(10)).await;
        all.iter_mut().for_each(|one| (one.bytes, one.messages) = (0, 0));
        for _ in 0..240 {
            speak(&mut rooms, &mut all, false);
            tokio::time::advance(Duration::from_millis(500)).await;
        }
        println!("a second for one member: {} bytes", all[0].bytes / 120);
        assert!(all.iter().all(|one| one.messages == 240 * (MAX_MEMBERS - 1)), "{:?}", all.iter().map(|one| one.messages).collect::<Vec<_>>());
    }

    /// The room of a shard with everybody in it who fits. Everybody transmits, and somebody comes or goes.
    #[tokio::test(start_paused = true)]
    async fn a_full_shard_stays_within_the_limits() {
        use crate::crypto::{Message, Session, State};
        use crate::stations::{Call, Visit};
        struct Player { session: Session, visit: Visit, connection: u64, address: IpAddr, end: mpsc::Receiver<Arc<[u8]>>, bytes: usize, heard: HashMap<Key, u64>, sent: usize, number: u64, listens: bool, backlog: Backlog }
        let group = Group::new(random());
        let room = *group.room();
        let (mut rooms, line) = rooms();
        let mut all: Vec<Player> = Vec::new();
        let enter = |rooms: &mut Rooms, at: usize| {
            let (session, address) = (Session::new(), from((at / MAX_PLACES) as u8));
            let (line, end) = line();
            let backlog = line.backlog.clone();
            let connection = rooms.join(kind::TUNE, room, session.id(), address, line).unwrap();
            let mut visit = Visit::new(session.id(), std::time::Instant::now());
            let hello = visit.enter(&group, &session, std::time::Instant::now()).unwrap();
            assert_eq!(rooms.pass(&room, connection, &session.id(), address, kind::MESSAGE, &hello), Passed::Yes);
            Player { session, visit, connection, address, end, bytes: 0, heard: HashMap::new(), sent: 0, number: 0, listens: at % 10 == 0, backlog }
        };
        let start = std::time::Instant::now();
        let turn = |rooms: &mut Rooms, all: &mut Vec<Player>, second: u64, speaks: bool| {
            let now = start + Duration::from_secs(second);
            for player in all.iter_mut() {
                while let Ok(frame) = player.end.try_recv() {
                    player.bytes += frame.len();
                    player.backlog.written(frame.len());
                    let (kind, id, rest): (u8, Key, &[u8]) = (frame[4], frame.get(5..37).and_then(|id| id.try_into().ok()).unwrap_or_default(), frame.get(37..).unwrap_or_default());
                    let call = match kind {
                        kind::GONE | kind::AWAY => { player.visit.left(&id); player.heard.remove(&id); continue }
                        kind::MESSAGE if rest.len() == SEALED_HELLO => { assert!(player.visit.meet(&group, &id, rest)); continue }
                        _ if !player.listens => continue, // opening it all would take minutes
                        kind::MESSAGE => player.visit.hear(&group, &id, rest),
                        kind::KEYS => player.visit.take(&group, &id, rest),
                        _ => continue,
                    };
                    match call {
                        Call::Message(Message::State(state)) => { player.heard.insert(id, state.number); }
                        Call::Early => {}
                        _ => panic!("cannot be opened"),
                    }
                }
            }
            for player in all.iter_mut() {
                let mut send = |kind, body: &[u8]| {
                    player.sent += 1;
                    assert_eq!(rooms.pass(&room, player.connection, &player.session.id(), player.address, kind, body), Passed::Yes);
                };
                if let Some(keys) = player.visit.serve(speaks, now) { send(kind::KEYS, &keys) }
                if speaks {
                    player.number += 1;
                    let state = State { signs: Default::default(), number: player.number, time_ms: 1, mark: random(), for_friends: vec![], beacon: Default::default(), also: None };
                    send(kind::MESSAGE, &player.visit.seal(&group, &player.session, &Message::State(state)).unwrap());
                }
            }
        };
        for at in 0..MAX_OPEN { all.push(enter(&mut rooms, at)) }
        for second in 0..4 {
            turn(&mut rooms, &mut all, second, second % 2 == 1);
            tokio::time::advance(Duration::from_secs(1)).await;
        }
        turn(&mut rooms, &mut all, 4, false);
        assert!(all.iter().filter(|player| player.listens).all(|player| player.heard.len() == MAX_OPEN - 1), "everybody hears everybody");
        // For 20 seconds one goes every second and another comes, and everybody speaks every two seconds.
        all.iter_mut().for_each(|player| (player.bytes, player.sent) = (0, 0));
        for second in 5..25 {
            let gone = all.remove(0);
            rooms.leave(&room, &gone.session.id(), gone.connection, true);
            all.push(enter(&mut rooms, second as usize - 5));
            tokio::time::advance(Duration::from_secs(1)).await;
            turn(&mut rooms, &mut all, second, second % 2 == 1);
        }
        let (bytes, sent) = (all[0].bytes / 20, all[0].sent as f64 / 20.0);
        println!("a second for one listener: {bytes} bytes, and {sent} messages from them");
        assert!(bytes < 60_000 && sent < MESSAGES.0, "{bytes} {sent}");
        turn(&mut rooms, &mut all, 25, false);
        turn(&mut rooms, &mut all, 26, true);
        turn(&mut rooms, &mut all, 27, false);
        assert!(all.iter().filter(|player| player.listens).all(|player| player.heard.len() == MAX_OPEN - 1), "{:?}", all.iter().map(|p| p.heard.len()).collect::<Vec<_>>());
    }

    #[tokio::test(start_paused = true)]
    async fn who_is_in_no_room_makes_way_only_if_the_server_is_full() {
        let (mut rooms, line) = rooms();
        rooms.most = 3;
        let (one, first, _) = rooms.admit(from(1)).unwrap();
        tokio::time::advance(Duration::from_secs(3600)).await;
        let (two, ..) = rooms.admit(from(2)).unwrap();
        rooms.places.get_mut(&two).unwrap().idle = None; // on air
        let (three, ..) = rooms.admit(from(3)).unwrap();
        assert!(rooms.places.contains_key(&one), "an hour of silence does no harm while there is room");
        let (four, ..) = rooms.admit(from(4)).unwrap();
        assert!(timeout(Duration::from_millis(1), first.notified()).await.is_ok());
        assert_eq!((rooms.places.contains_key(&one), rooms.places.contains_key(&two), rooms.places[&four].trial), (false, true, false));
        // Who has only just come has a few seconds to say what they want. Until then nobody else gets a place.
        let (five, ..) = rooms.admit(from(5)).unwrap();
        assert!(rooms.places[&five].trial && rooms.places.contains_key(&three));
        let trials = (0..100).filter(|n| rooms.admit(from(100 + n)).is_some()).count();
        assert_eq!(trials, MAX_TRIALS - 1);
        // But a squad's member who has lost the connection gets one.
        let (seat, _end) = line();
        let (room, connection) = rooms.found([1; 32], from(50), seat).unwrap();
        assert!(rooms.admit(from(50)).is_none(), "nobody is missing there");
        rooms.leave(&room, &[1; 32], connection, false);
        assert!(rooms.admit(from(50)).is_some() && rooms.admit(from(51)).is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn an_address_comes_back_as_a_whole_but_not_again_and_again() {
        let rooms: Shared = Arc::new(Mutex::new(rooms().0));
        let arrive = |address| Seat::take(&rooms, address);
        // Eight players with three nets each, twice in a row.
        let house: Vec<Seat> = (0..24).filter_map(|_| arrive(from(1))).collect();
        assert_eq!(house.len(), 24);
        drop(house);
        tokio::time::advance(Duration::from_secs(10)).await;
        assert_eq!((0..24).filter_map(|_| arrive(from(1))).collect::<Vec<_>>().len(), 24);
        // Somebody who opens one after the other gets one a second.
        let quick = (0..1000).filter(|_| arrive(from(2)).is_some()).count();
        assert_eq!(quick, ARRIVALS.1 as usize);
        lock(&rooms).sweep(SEAT);
        assert!(arrive(from(2)).is_none(), "it is not forgotten");
        tokio::time::advance(Duration::from_secs(5)).await;
        assert_eq!((0..100).filter(|_| arrive(from(2)).is_some()).count(), 5);
        assert!(arrive(from(3)).is_some() && (0..100).all(|_| arrive(HERE).is_some()));
        tokio::time::advance(Duration::from_secs(60)).await;
        lock(&rooms).sweep(SEAT);
        assert!(lock(&rooms).addresses.0.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn who_does_not_get_in_again_is_still_there() {
        let (mut rooms, line) = rooms();
        let room = [7; 32];
        let enter = |rooms: &mut Rooms, id: u8, address| { let (line, end) = line(); rooms.join(kind::TUNE, room, [id; 32], address, line).map(|connection| (connection, end)) };
        let (_, mut ada) = enter(&mut rooms, 1, from(1)).unwrap();
        let (old, _end) = enter(&mut rooms, 2, from(2)).unwrap();
        let _full: Vec<_> = (10..14).map(|id| enter(&mut rooms, id, from(3)).unwrap()).collect();
        // The same id from an address that has all its places already.
        assert_eq!(enter(&mut rooms, 2, from(3)).err(), Some(kind::FULL));
        assert!(rooms.rooms[&room].is_member(old));
        // And if it does get in, it takes over.
        let (new, _end) = enter(&mut rooms, 2, from(4)).unwrap();
        assert!(!rooms.rooms[&room].is_member(old) && rooms.rooms[&room].is_member(new) && rooms.rooms[&room].members.len() == 6);
        rooms.leave(&room, &[2; 32], new, true);
        let mut heard = Vec::new();
        while let Ok(frame) = ada.try_recv() { heard.push(frame[4]) }
        assert_eq!(heard.last(), Some(&kind::GONE));
    }

    #[tokio::test(start_paused = true)]
    async fn nobody_floods_a_listener_with_keys() {
        let (mut rooms, line) = rooms();
        let room = [7; 32];
        let (own, _end) = line();
        let eve = rooms.join(kind::TUNE, room, [1; 32], from(1), own).unwrap();
        let (own, mut ada) = line();
        rooms.join(kind::TUNE, room, [2; 32], from(2), own).unwrap();
        while ada.try_recv().is_ok() {}
        let slot = [[2; 32].as_slice(), &[0; SLOT]].concat();
        let mut send = |slots: &[&[u8]]| rooms.pass(&room, eve, &[1; 32], from(1), kind::KEYS, &[&[0; 24], slots.concat().as_slice()].concat());
        assert_eq!((send(&[&slot, &slot]), ada.try_recv().is_err()), (Passed::No, true));
        assert_eq!((send(&[&slot]), ada.try_recv().is_ok(), ada.try_recv().is_err()), (Passed::Yes, true, true));
    }

    #[tokio::test(start_paused = true)]
    async fn one_address_cannot_take_all_shards() {
        let (mut rooms, line) = rooms();
        let mut tune = |shard: u8, id: u8, address| { let (line, end) = line(); std::mem::forget(end); rooms.join(kind::TUNE, [shard; 32], [id; 32], address, line).is_ok() };
        assert_eq!((1..40).filter(|n| tune(*n, *n, from(1))).count(), MAX_ALONE);
        // Where others are as well, it does not count.
        assert!(tune(1, 100, from(2)) && tune(50, 50, from(1)) && !tune(51, 51, from(1)));
    }
}

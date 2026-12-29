//! Who is there on all nets, for other programs on this computer. Read only. Somebody who is heard on
//! more than one net is still one entry.
//!
//!   GET http://127.0.0.1:8480/v1/contacts    who is there, in short
//!   GET http://127.0.0.1:8480/v1/telemetry   the same people in the shape of the game's own telemetry
//!   Authorization: Bearer <VerseSquawk's own passphrase>
//!
//! The address is in the file api.json in the client's folder while this is open, and the passphrase is not. It keeps
//! out websites, and other users of this computer. Without one, the API does not open. See `control::passphrase`.
use crate::codes::Key;
use crate::control;
use crate::crypto::Session;
use crate::demo::{Cast, Demo};
use crate::friends::Friend;
use crate::model::{Beacon, Condition, Net, Status};
use crate::names::{Likeness, Look, Taken};
use crate::official::{self, About};
use crate::roster::{Gift, Member, Roster};
use crate::vault::Address;
use crate::wire::Also;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderName, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{routing::get, Json, Router};
use data_encoding::BASE64URL_NOPAD;
use serde::{Serialize, Serializer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;

pub const PORT: u16 = 8480;
pub const NO_NAME: &str = "No name";

/// Everything that the client knows about one net.
pub struct Group {
    pub net: Net,
    pub roster: Roster,
    /// The temporary id and the last message. None while the player does not transmit.
    pub me: Option<(Key, Beacon)>,
    pub server: String,
    pub connected: bool,
    /// Members of the squad who have its key but show nothing: connected, and away. On All stations those
    /// who are tuned in and say nothing.
    pub silent: usize,
    pub away: usize,
    /// On All stations, to sign on another net that it is us.
    pub session: Option<Session>,
    /// Who leads the squad, by the temporary id.
    pub lead: Option<Key>,
}

pub type Shared = Arc<Mutex<Group>>;

pub fn lock(group: &Shared) -> MutexGuard<'_, Group> {
    group.lock().unwrap_or_else(PoisonError::into_inner)
}

/// All nets that run. Each has its own connection, and this is where they come together.
#[derive(Clone, Default)]
pub struct Board {
    nets: Arc<Mutex<Vec<Shared>>>,
    /// While it is on, the API answers with its made-up players instead, and the window shows them.
    demo: Arc<Mutex<Option<Demo>>>,
    /// What the player calls their friends. Whoever copies one of these names gets a note.
    friends: Arc<Mutex<Vec<String>>>,
    /// How everybody was called on the screen the last time, by every temporary id that they have.
    called: Arc<Mutex<HashMap<Key, String>>>,
    /// Which strangers the player does not want to see or to read. Only here, nobody is told.
    shut: Arc<Mutex<Shut>>,
}

#[derive(Default)]
struct Shut {
    /// By the temporary id on All stations. Under a new one they are back.
    muted: HashSet<Key>,
    callsigns: bool,
}

/// The place of one net on the board, for as long as it runs.
pub struct Seat {
    board: Board,
    pub group: Shared,
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.board.nets().retain(|group| !Arc::ptr_eq(group, &self.group));
    }
}

/// One way in which somebody is heard.
struct Signal {
    net: Net,
    id: Key,
    beacon: Beacon,
    friend: Option<String>,
    age: Duration,
    since: Option<Instant>,
    lost: bool,
}

/// Somebody, as the API shows them. The player looks the same.
#[derive(Serialize)]
struct Contact {
    /// The temporary id. On the Tacnet it is a new one for every squad, on the other nets for every
    /// transmission. Of somebody on more than one net it is the first of Tacnet, IFF, All stations.
    #[serde(serialize_with = "write_id")]
    id: Key,
    /// What to show for them. The callsign, with a number if somebody closer to the player or somebody
    /// before them has it already. No two contacts have the same. For a friend without a callsign, or
    /// with that of somebody else, it is the name from the friends list.
    name: String,
    #[serde(flatten, serialize_with = "with_nulls")]
    beacon: Beacon,
    friend: bool,
    /// The name that the player gave this friend.
    friend_name: Option<String>,
    /// In the player's squad.
    group: bool,
    /// Leads it, as the one who has been in it the longest. Only they can take others out.
    lead: bool,
    nets: Vec<Net>,
    /// Since the last message. One comes with every change, and at least every 15 seconds.
    age_s: u64,
    /// No message for 35 seconds, or the server says that the connection is lost. What it says is what
    /// was last known. It goes after 5 minutes.
    lost: bool,
    /// Such as "Same callsign as your friend Rook", about somebody who is not shown to be that friend.
    note: Option<String>,
    #[serde(skip)]
    ids: Vec<Key>,
    #[serde(skip)]
    since: Option<Instant>,
}

#[derive(Serialize)]
struct NetState {
    server: String,
    connected: bool,
    /// Whether the player transmits. Without that they see nobody there.
    on_air: bool,
    /// Members of the squad who are connected and can read along, but do not say who they are. The
    /// number comes from the squad's own key, so the server cannot hide anybody. On All stations: those who
    /// are tuned in and can hear you, but say nothing. 0 on IFF, where nobody but friends can read you.
    silent: usize,
    /// The same, but they have lost the connection. After 5 minutes they are out.
    away: usize,
    /// On All stations: those whom the player has muted. They are not among the contacts, but can still
    /// read the player.
    muted: usize,
    /// Whether it is the player who leads the squad.
    lead: bool,
}

#[derive(Serialize)]
struct Answer {
    version: u8,
    /// Everybody in this answer is made up, see `demo`.
    demo: bool,
    /// Null for a net that is off.
    nets: BTreeMap<Net, Option<NetState>>,
    me: Option<Contact>,
    contacts: Vec<Contact>,
}

pub(crate) fn id_text(id: &Key) -> String {
    BASE64URL_NOPAD.encode(id)
}

fn write_id<S: Serializer>(id: &Key, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&id_text(id))
}

/// Every field, also those that were not sent, so that programs need not ask whether one is there.
fn with_nulls<S: Serializer>(beacon: &Beacon, to: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct All<'a> {
        callsign: &'a str,
        handle: &'a Option<String>,
        ship: &'a Option<String>,
        place: &'a Option<String>,
        status: &'a Option<Status>,
        condition: &'a Option<Condition>,
    }
    let Beacon { callsign, handle, ship, place, status, condition } = beacon;
    All { callsign, handle, ship, place, status, condition }.serialize(to)
}

impl Contact {
    /// Heard on All stations only, so nothing is known about who it is.
    fn is_stranger(&self) -> bool {
        self.nets == [Net::Stations] && !self.friend
    }
}

/// Makes one contact of all signals of one person.
fn contact(mut signals: Vec<Signal>) -> Option<Contact> {
    // First who is still heard, then the squad, which knows the most. The rest fills the gaps.
    signals.sort_by_key(|s| (s.lost, s.net, s.age));
    let group = signals.iter().any(|s| s.net == Net::Tacnet);
    let age_s = signals.iter().map(|s| s.age).min()?.as_secs();
    let lost = signals.first()?.lost;
    let (ids, since) = (signals.iter().map(|s| s.id).collect(), signals.iter().filter_map(|s| s.since).min());
    signals.retain(|s| s.lost == lost); // what is only last known does not mix with what is known
    let mut nets: Vec<Net> = signals.iter().map(|s| s.net).collect();
    nets.sort();
    nets.dedup();
    let mut all = signals.into_iter();
    let Signal { id, mut beacon, friend, .. } = all.next()?;
    for Signal { beacon: more, .. } in all {
        if beacon.callsign.is_empty() { beacon.callsign = more.callsign }
        beacon.handle = beacon.handle.or(more.handle);
        beacon.ship = beacon.ship.or(more.ship);
        beacon.place = beacon.place.or(more.place);
        beacon.status = beacon.status.or(more.status);
        beacon.condition = beacon.condition.or(more.condition);
    }
    Some(Contact { id, name: String::new(), beacon, friend: friend.is_some(), friend_name: friend, group, lead: false, nets, age_s, lost, note: None, ids, since })
}

/// Gives everybody the name that is shown. The closest choose first, and of equals who came first.
/// With `hide`, strangers on All stations have only a number.
fn call(contacts: &mut [Contact], me: Option<&mut Contact>, friends: &[String], called: &mut HashMap<Key, String>, hide: bool) {
    let mut taken = Taken::default();
    if let Some(me) = me {
        me.name = if me.beacon.callsign.is_empty() { NO_NAME.into() } else { me.beacon.callsign.clone() };
        taken.take(&Look::new(&me.beacon.callsign), None);
    }
    friends.iter().for_each(|name| taken.take(&Look::new(name), Some(name)));
    let mut order: Vec<&mut Contact> = contacts.iter_mut().collect();
    order.sort_by_key(|c| (!c.friend, !c.group, c.since, c.id));
    let before = std::mem::take(called);
    for contact in order {
        let hidden = hide && contact.is_stranger();
        if hidden { contact.beacon.callsign.clear() }
        let callsign = if hidden { "Stranger" } else { &contact.beacon.callsign };
        let look = Look::new(callsign);
        contact.name = match &contact.friend_name {
            Some(friend) if callsign.is_empty() || !taken.is_free(&look, Some(friend)) => friend.clone(),
            Some(friend) => {
                taken.take(&look, Some(friend));
                callsign.into()
            }
            None if callsign.is_empty() => NO_NAME.into(),
            None => taken.name(callsign, &look, contact.ids.iter().find_map(|id| before.get(id)).map(String::as_str)),
        };
        called.extend(contact.ids.iter().map(|id| (*id, contact.name.clone())));
    }
}

/// Puts a note on everybody whose callsign looks like that of somebody closer to the player. Nothing is
/// sent for it, and nobody is hidden: they may well be two people with one taste.
fn note(contacts: &mut [Contact], me: Option<&Contact>, friends: &[String]) {
    // From the closest to the most distant: what it is, whose name, and whether the signal is lost.
    let mut names: Vec<(u8, Look, String, Option<Key>, bool)> = me.iter().map(|me| (0, Look::new(&me.beacon.callsign), "callsign as yours".to_string(), None, false)).collect();
    names.extend(friends.iter().map(|name| (0, Look::new(name), format!("name as your friend {name}"), None, false)));
    for c in contacts.iter() {
        let (rank, what) = match (&c.friend_name, c.group) {
            (Some(name), _) => (0, format!("callsign as your friend {name}")),
            (_, true) => (1, "callsign as somebody in your squad".to_string()),
            _ => (2, "callsign as somebody else here".to_string()),
        };
        names.push((rank, Look::new(&c.beacon.callsign), what, Some(c.id), c.lost));
    }
    names.sort_by_key(|(rank, .., id, _)| (*rank, id.is_none())); // a friend who is here goes before their name in the list
    for contact in contacts.iter_mut().filter(|c| !c.friend) {
        let mine = if contact.group { 1 } else { 2 };
        let own = Look::new(&contact.beacon.callsign);
        // Somebody who lost the connection and came back as a stranger is no copy of themselves.
        let near = names.iter().filter(|(rank, .., id, lost)| *rank <= mine && *id != Some(contact.id) && !(*rank == mine && (*lost || contact.lost)));
        contact.note = near.filter_map(|(_, name, what, ..)| Some((own.alike(name)?, what))).next().map(|(likeness, what)| match likeness {
            Likeness::Same => format!("Same {what}"),
            Likeness::Similar => format!("Almost the same {what}"),
        });
    }
}

impl Board {
    /// The friends list, whenever it changes.
    pub fn know(&self, friends: &[Friend]) {
        *self.friends.lock().unwrap_or_else(PoisonError::into_inner) = friends.iter().map(|friend| friend.name.clone()).collect();
    }

    pub fn seat(&self, group: Group) -> Seat {
        let group = Arc::new(Mutex::new(group));
        self.nets().push(group.clone());
        Seat { board: self.clone(), group }
    }

    fn nets(&self) -> MutexGuard<'_, Vec<Shared>> {
        self.nets.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn answer(&self, now: Instant) -> Answer {
        let mut nets: BTreeMap<Net, Option<NetState>> = Net::ALL.map(|net| (net, None)).into();
        let mut mine: Vec<Signal> = Vec::new();
        // Somebody's signals, and which contact on All stations they say to be.
        let mut people: Vec<(Vec<Signal>, Option<Key>)> = Vec::new();
        let mut strangers: Vec<Signal> = Vec::new();
        let mut lead = None;
        for group in self.nets().iter() {
            let mut group = lock(group);
            group.roster.sweep(now);
            let net = group.net;
            nets.insert(net, Some(NetState { server: group.server.clone(), connected: group.connected, on_air: group.me.is_some(), silent: group.silent, away: group.away, muted: 0, lead: group.lead.is_some() && group.lead == group.me.as_ref().map(|(id, _)| *id) }));
            lead = lead.or(group.lead);
            mine.extend(group.me.iter().map(|(id, beacon)| Signal { net, id: *id, beacon: beacon.clone(), friend: None, age: Duration::ZERO, since: None, lost: false }));
            for (id, m) in &group.roster.members {
                let age = now.saturating_duration_since(m.heard);
                let mut beacon = m.beacon.clone();
                // It was the time when the message was sent.
                if let Some(eta) = beacon.condition.as_mut().and_then(|c| c.craft.as_mut()).and_then(|craft| craft.eta_s.as_mut()) {
                    *eta = eta.saturating_sub(age.as_secs() as u32);
                }
                let signal = Signal { net, id: *id, beacon, friend: m.friend.clone(), age, since: Some(m.since), lost: m.is_lost(now) };
                if net == Net::Stations {
                    strangers.push(signal);
                    continue;
                }
                // Only friends can be recognised on another net. Nobody else shows that it is them.
                match people.iter_mut().find(|(known, _)| signal.friend.is_some() && known[0].friend == signal.friend) {
                    Some((known, also)) => {
                        known.push(signal);
                        *also = also.or(m.also);
                    }
                    None => people.push((vec![signal], m.also)),
                }
            }
        }
        for signal in strangers {
            // If two say that it is them, one of them lies, and we do not know which.
            let mut same = people.iter_mut().filter(|(_, also)| *also == Some(signal.id));
            match (same.next(), same.next()) {
                (Some((known, _)), None) => known.push(signal),
                _ => people.push((vec![signal], None)),
            }
        }
        let mut contacts: Vec<Contact> = people.into_iter().filter_map(|(signals, _)| contact(signals)).collect();
        contacts.sort_by(|a, b| (&a.beacon.callsign, &a.id).cmp(&(&b.beacon.callsign, &b.id)));
        let mut me = contact(mine);
        for contact in contacts.iter_mut().chain(&mut me) { contact.lead = lead.is_some_and(|lead| contact.ids.contains(&lead)) }
        let friends = self.friends.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let shut = self.shut();
        call(&mut contacts, me.as_mut(), &friends, &mut self.called.lock().unwrap_or_else(PoisonError::into_inner), shut.callsigns);
        note(&mut contacts, me.as_ref(), &friends);
        let all = contacts.len();
        contacts.retain(|c| !c.is_stranger() || !shut.muted.contains(&c.id));
        if let Some(Some(net)) = nets.get_mut(&Net::Stations) { net.muted = all - contacts.len() }
        Answer { version: 5, demo: false, nets, me, contacts }
    }

    /// What friends give the player on IFF, by the names in the friends list. Those who are lost keep it until
    /// they are dropped. It is for the window only: the API has just what the contacts say.
    pub fn gifts(&self) -> Vec<(String, Gift)> {
        let now = Instant::now();
        let mut all: Vec<(String, bool, Gift)> = self.nets().iter().flat_map(|group| {
            let group = lock(group);
            let of = |member: &Member| Some((member.friend.clone()?, member.is_lost(now), member.gift.clone()?));
            group.roster.members.values().filter(|_| group.net == Net::Iff).filter_map(of).collect::<Vec<_>>()
        }).collect();
        // Somebody who came back can still be there from before as well, as lost.
        all.sort_by(|(a, lost, gift), (b, gone, other)| a.cmp(b).then(lost.cmp(gone)).then(other.at.cmp(&gift.at)));
        all.dedup_by(|(name, ..), (before, ..)| name == before);
        all.into_iter().map(|(name, _, gift)| (name, gift)).collect()
    }

    /// The player's own temporary id on All stations, while they transmit there, signed for `id` in `room`.
    pub fn vouch(&self, room: &Key, id: &Key) -> Option<Also> {
        self.nets().iter().find_map(|group| Some(lock(group).session.as_ref()?.vouch(room, id)))
    }

    fn shut(&self) -> MutexGuard<'_, Shut> {
        self.shut.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The player does not want to see this stranger any more.
    pub fn mute(&self, id: Key) {
        self.shut().muted.insert(id);
    }

    pub fn unmute(&self) {
        self.shut().muted.clear();
    }

    pub fn is_muted(&self, id: &Key) -> bool {
        self.shut().muted.contains(id)
    }

    /// Whether to read what strangers call themselves.
    pub fn hide_callsigns(&self, hide: bool) {
        self.shut().callsigns = hide;
    }

    /// The name that the screen shows for this temporary id. None if there is nobody or no name.
    pub fn called(&self, id: &Key) -> Option<String> {
        self.called.lock().unwrap_or_else(PoisonError::into_inner).get(id).filter(|name| *name != NO_NAME).cloned()
    }

    /// Who is really there, as the API says it without the demo.
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::to_value(self.answer(Instant::now())).unwrap_or_default()
    }

    /// The same for the window while the demo is on.
    pub fn shown(&self) -> serde_json::Value {
        serde_json::to_value(self.public(Instant::now())).unwrap_or_default()
    }

    /// How many can read the player on this net now. Never made-up ones.
    pub fn heard_by(&self, net: Net) -> usize {
        let all = self.answer(Instant::now());
        let quiet = all.nets.get(&net).and_then(Option::as_ref).map_or(0, |state| state.silent + state.muted);
        quiet + all.contacts.iter().filter(|contact| !contact.lost && contact.nets.contains(&net)).count()
    }

    fn stage(&self) -> MutexGuard<'_, Option<Demo>> {
        self.demo.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Made-up players for whoever asks the API, or the real ones again.
    pub fn demo(&self, cast: Option<Cast>, now: Instant) {
        *self.stage() = cast.map(|cast| Demo::new(cast, now));
    }

    pub fn has_demo(&self) -> bool {
        self.stage().is_some()
    }

    /// What the API says: either the demo or what is real, never both.
    fn public(&self, now: Instant) -> Answer {
        let Some(demo) = &*self.stage() else { return self.answer(now) };
        demo.play(now);
        Answer { demo: true, ..demo.board.answer(now) }
    }

    #[cfg(test)]
    pub fn contacts_json(&self, now: Instant) -> serde_json::Value {
        serde_json::to_value(self.public(now)).unwrap()
    }

    /// Everybody by their temporary id, the player as well while they transmit.
    pub(crate) fn frames(&self, now: Instant) -> serde_json::Value {
        let Answer { me, contacts, demo, .. } = self.public(now);
        let all: Vec<(bool, Contact)> = contacts.into_iter().map(|c| (false, c)).chain(me.map(|c| (true, c))).collect();
        official::frames(all.iter().map(|(me, c)| (&c.id, &c.beacon, About { name: &c.name, me: *me, demo, friend: c.friend_name.as_deref(), group: c.group, nets: &c.nets, age_s: c.age_s, lost: c.lost })))
    }
}

/// The right to say where the API is. The window and the terminal client can run at the same time with one folder, and
/// only one of them can have it. Windows gives the lock back even after a crash.
pub struct Place {
    file: PathBuf,
    _held: File,
}

impl Place {
    /// Also takes away the address that a crashed program has left: somebody else may listen there now.
    pub fn take(home: &Path) -> Result<Place, String> {
        let failed = |e: std::io::Error| format!("{}: {e}", home.display());
        std::fs::create_dir_all(home).map_err(failed)?;
        let held = File::create(home.join("api.lock")).map_err(failed)?;
        if held.try_lock().is_err() { return Err("Another VerseSquawk that runs has the API.".into()) }
        let file = home.join("api.json");
        let _ = std::fs::remove_file(&file);
        Ok(Place { file, _held: held })
    }
}

/// The page and API while at least one net runs, see `open`.
pub struct Local {
    pub url: String,
    address: Option<Address>,
    hash: watch::Sender<Key>,
    runtime: Option<tokio::runtime::Runtime>,
    _place: Place,
}

/// The port for the page and API, already open, so that a taken port is noticed before the player agrees.
pub type Door = (u16, TcpListener);

pub fn open_door(port: Option<u16>) -> Result<Door, String> {
    let port = port.unwrap_or(PORT);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port));
    Ok((port, listener.map_err(|e| format!("Port {port} cannot be used: {e}\nTry another one: for the window in its settings, under For developers, for the terminal with --api-port."))?))
}

/// `hash` is that of the passphrase.
pub fn open(place: Place, (port, listener): Door, hash: Key, board: Board) -> Result<Local, String> {
    let failed = |e: std::io::Error| format!("The page on this computer cannot be opened: {e}");
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().map_err(failed)?;
    listener.set_nonblocking(true).map_err(failed)?;
    let listener = { let _inside = runtime.enter(); tokio::net::TcpListener::from_std(listener).map_err(failed)? };
    let hash = watch::channel(hash).0;
    let router = router(board, hash.subscribe(), port);
    let address = Some(Address::write(&place.file, &format!("http://127.0.0.1:{port}/v1/contacts")).map_err(failed)?);
    runtime.spawn(async move { axum::serve(listener, router).await });
    Ok(Local { url: format!("http://127.0.0.1:{port}/"), address, hash, runtime: Some(runtime), _place: place })
}

impl Local {
    /// Another passphrase. The old one opens nothing any more.
    pub fn renew(&self, hash: Key) {
        self.hash.send_replace(hash);
    }
}

impl Drop for Local {
    fn drop(&mut self) {
        self.address = None; // before the port is free for others
        if let Some(runtime) = self.runtime.take() { runtime.shutdown_timeout(Duration::from_secs(1)) }
    }
}

#[derive(Clone)]
struct Api {
    board: Board,
    hash: watch::Receiver<Key>,
    port: u16,
}

pub fn router(board: Board, hash: watch::Receiver<Key>, port: u16) -> Router {
    let file = |kind: &'static str, text: &'static str| get(move || async move { ([(header::CONTENT_TYPE, kind)], text) });
    let api = Api { board, hash, port };
    Router::new()
        .route("/", file("text/html; charset=utf-8", include_str!("viewer/index.html")))
        .route("/viewer.js", file("text/javascript; charset=utf-8", include_str!("viewer/viewer.js")))
        .route("/viewer.css", file("text/css; charset=utf-8", include_str!("viewer/viewer.css")))
        .route("/v1/contacts", get(show))
        .route("/v1/telemetry", get(telemetry))
        .layer(middleware::from_fn_with_state(api.clone(), guard))
        .with_state(api)
}

async fn show(State(api): State<Api>, headers: HeaderMap) -> Response {
    api.allowed(&headers, |board| Json(board.public(Instant::now())).into_response())
}

async fn telemetry(State(api): State<Api>, headers: HeaderMap) -> Response {
    api.allowed(&headers, |board| Json(board.frames(Instant::now())).into_response())
}

impl Api {
    fn allowed(&self, headers: &HeaderMap, answer: impl FnOnce(&Board) -> Response) -> Response {
        if control::brings(headers, &self.hash.borrow()) { answer(&self.board) } else { StatusCode::UNAUTHORIZED.into_response() }
    }
}

/// A website can point its own name at 127.0.0.1. Then the browser still sends that name here.
async fn guard(State(api): State<Api>, request: Request, next: Next) -> Response {
    let host = request.headers().get(header::HOST).and_then(|host| host.to_str().ok()).unwrap_or_default();
    if ![format!("127.0.0.1:{}", api.port), format!("localhost:{}", api.port)].contains(&host.to_string()) {
        return StatusCode::MISDIRECTED_REQUEST.into_response();
    }
    let mut response = next.run(request).await;
    for (name, value) in [
        ("content-security-policy", "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cache-control", "no-store"),
        ("cross-origin-resource-policy", "same-origin"),
    ] {
        response.headers_mut().insert(HeaderName::from_static(name), header::HeaderValue::from_static(value));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(net: Net, members: Vec<(u8, Beacon, Option<&str>, u64)>) -> Group {
        let mut roster = Roster::default();
        for (id, beacon, friend, age) in members {
            let since = Instant::now(); // in the order of the list
            roster.members.insert([id; 32], Member { beacon, friend: friend.map(str::to_string), heard: since - Duration::from_secs(age), since, away: false, also: None, gift: None });
        }
        Group { net, roster, me: None, server: "x:1".into(), connected: true, silent: 0, away: 0, session: None, lead: None }
    }

    fn beacon(callsign: &str, handle: Option<&str>, ship: Option<&str>, status: Option<Status>) -> Beacon {
        Beacon { callsign: callsign.into(), handle: handle.map(Into::into), ship: ship.map(Into::into), status, ..Beacon::default() }
    }

    #[test]
    fn the_address_is_there_only_while_the_api_is_open() {
        let home = std::env::temp_dir().join(format!("versesquawk-api-{}", std::process::id()));
        let file = home.join("api.json");
        std::fs::create_dir_all(&home).unwrap();
        // One that a crashed program has left. Whoever comes next takes it away, also without opening anything.
        std::fs::write(&file, "old").unwrap();
        drop(Place::take(&home).unwrap());
        assert!(!file.exists());
        let ((secret, hash), door) = (control::passphrase(), (0, TcpListener::bind("127.0.0.1:0").unwrap()));
        let local = open(Place::take(&home).unwrap(), door, hash, Board::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text == r#"{"url":"http://127.0.0.1:0/v1/contacts"}"# && !text.contains(&*secret) && !local.url.contains(&*secret), "{text}");
        // Another program with this folder neither gets the place nor touches the file.
        assert!(Place::take(&home).is_err() && file.exists());
        drop(local);
        assert!(!file.exists() && Place::take(&home).is_ok());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn somebody_on_two_nets_is_one_contact() {
        let board = Board::default();
        let _tacnet = board.seat(group(Net::Tacnet, vec![(1, beacon("Bob", None, None, Some(Status::Flying)), Some("Bobby"), 1), (2, beacon("Cleo", None, None, None), None, 1)]));
        let iff = board.seat(group(Net::Iff, vec![(3, beacon("", Some("Bob_L"), Some("Cutlass"), None), Some("Bobby"), 3), (4, beacon("", Some("Dee_L"), None, None), Some("Dee"), 1)]));
        let say = |board: &Board| board.answer(Instant::now()).contacts.iter().map(|c| (c.id[0], c.friend, c.group, c.nets.clone(), c.lost)).collect::<Vec<_>>();
        let (tac, off) = (Net::Tacnet, Net::Iff);
        assert_eq!(say(&board), [(4, true, false, vec![off], false), (1, true, true, vec![tac, off], false), (2, false, true, vec![tac], false)]);
        let all = board.snapshot();
        assert_eq!((&all["contacts"][1]["ship"], &all["contacts"][1]["handle"], &all["contacts"][1]["friend_name"]), (&"Cutlass".into(), &"Bob_L".into(), &"Bobby".into()));
        let frame = &board.frames(Instant::now())[BASE64URL_NOPAD.encode(&[1; 32])];
        assert_eq!((&frame["transponder"]["friend"], &frame["transponder"]["group"], &frame["vehicle"]["state"]["name"]), (&true.into(), &true.into(), &"Cutlass".into()));
        drop(iff);
        assert_eq!(say(&board), [(1, true, true, vec![tac], false), (2, false, true, vec![tac], false)]);
        assert!(board.snapshot()["nets"]["iff"].is_null() && board.snapshot()["nets"]["tacnet"]["connected"] == true);
    }

    #[test]
    fn somebody_on_all_stations_is_one_contact_if_only_one_says_so() {
        let board = Board::default();
        let tacnet = board.seat(group(Net::Tacnet, vec![(1, beacon("Bob", None, Some("Aurora"), None), None, 1), (2, beacon("Cleo", None, None, None), None, 1)]));
        let _all = board.seat(group(Net::Stations, vec![(8, beacon("Bob", None, None, None), None, 1), (9, beacon("Zed", None, None, None), None, 1)]));
        let say = |board: &Board| board.answer(Instant::now()).contacts.iter().map(|c| (c.id[0], c.group, c.nets.len())).collect::<Vec<_>>();
        assert_eq!(say(&board), [(1, true, 1), (8, false, 1), (2, true, 1), (9, false, 1)]);
        lock(&tacnet.group).roster.members.get_mut(&[1; 32]).unwrap().also = Some([8; 32]);
        assert_eq!(say(&board), [(1, true, 2), (2, true, 1), (9, false, 1)]);
        lock(&tacnet.group).roster.members.get_mut(&[2; 32]).unwrap().also = Some([8; 32]);
        assert_eq!(say(&board).len(), 4, "one of them lies");
        assert_eq!(board.vouch(&[0; 32], &[0; 32]), None);
    }

    #[test]
    fn no_two_contacts_have_the_same_name() {
        let board = Board::default();
        let named = |callsign: &str| beacon(callsign, None, None, None);
        board.know(&[Friend { name: "Rook".into(), id: [1; 32], gives: None, lets: Default::default() }, Friend { name: "Dee".into(), id: [2; 32], gives: None, lets: Default::default() }]);
        let strangers = [(40, "Bob"), (12, "Bob"), (13, "Zed"), (14, ""), (15, "Rook"), (16, "Ada"), (17, "dee"), (18, "Castle")];
        let all = board.seat(group(Net::Stations, strangers.iter().map(|(id, name)| (*id, named(name), None, 1)).collect()));
        let names = |ids: &[u8]| {
            let contacts = board.answer(Instant::now()).contacts;
            ids.iter().map(|id| contacts.iter().find(|c| c.ids.contains(&[*id; 32])).map(|c| c.name.clone()).unwrap_or_default()).collect::<Vec<_>>()
        };
        assert_eq!(names(&[40, 12, 13, 14, 15, 17, 18]), ["Bob", "Bob 2", "Zed", NO_NAME, "Rook 2", "dee 2", "Castle"]);
        // The first Bob leaves, and the second is not suddenly the first.
        lock(&all.group).roster.members.remove(&[40; 32]);
        assert_eq!(names(&[12]), ["Bob 2"]);
        // Who is closer to the player goes first, whenever they came. And a friend never gets a number.
        let mut squad = group(Net::Tacnet, vec![(1, named("Castle"), Some("Rook"), 1), (2, named("Rook"), Some("Dee"), 1), (3, named("Zed"), None, 1), (4, named("Ada"), None, 1)]);
        squad.me = Some(([9; 32], named("Ada")));
        let squad = board.seat(squad);
        assert_eq!(names(&[1, 2, 3, 4, 13, 16, 18]), ["Castle", "Dee", "Zed", "Ada 2", "Zed 2", "Ada 3", "Castle 2"]);
        assert_eq!((board.called(&[3; 32]), board.called(&[14; 32])), (Some("Zed".into()), None));
        // The stranger is the one from the squad.
        lock(&squad.group).roster.members.get_mut(&[3; 32]).unwrap().also = Some([13; 32]);
        assert_eq!(names(&[3, 13]), ["Zed", "Zed"]);
    }

    #[test]
    fn strangers_can_be_shut_out_and_nobody_else() {
        let board = Board::default();
        let named = |callsign: &str| beacon(callsign, None, None, None);
        let tacnet = board.seat(group(Net::Tacnet, vec![(1, named("Bob"), None, 1)]));
        let _all = board.seat(group(Net::Stations, vec![(7, named("Loud"), None, 1), (8, named("Bob"), None, 1), (9, named("Zed"), None, 1)]));
        let say = || {
            let all = board.snapshot();
            let names = all["contacts"].as_array().unwrap().iter().map(|c| format!("{}/{}", c["name"].as_str().unwrap(), c["callsign"].as_str().unwrap())).collect::<Vec<_>>().join(" ");
            (names, all["nets"]["stations"]["muted"].as_u64().unwrap())
        };
        assert_eq!(say(), ("Bob/Bob Bob 2/Bob Loud/Loud Zed/Zed".into(), 0));
        for id in [1, 7, 8] { board.mute([id; 32]) }
        assert_eq!(say(), ("Bob/Bob Zed/Zed".into(), 2));
        assert_eq!(board.frames(Instant::now()).as_object().unwrap().len(), 2, "programs do not get them either");
        // The stranger is somebody from the squad.
        lock(&tacnet.group).roster.members.get_mut(&[1; 32]).unwrap().also = Some([8; 32]);
        assert_eq!(say(), ("Bob/Bob Zed/Zed".into(), 1));
        board.unmute();
        board.hide_callsigns(true);
        assert_eq!(say(), ("Bob/Bob Stranger/ Stranger 2/".into(), 0));
        assert_eq!(board.called(&[9; 32]), Some("Stranger 2".into()), "nor does the log");
        board.hide_callsigns(false);
        assert_eq!(say(), ("Bob/Bob Loud/Loud Zed/Zed".into(), 0));
    }

    #[test]
    fn who_copies_a_callsign_gets_a_note() {
        let board = Board::default();
        let named = |callsign: &str| beacon(callsign, None, None, None);
        board.know(&[Friend { name: "Rook".into(), id: [1; 32], gives: None, lets: Default::default() }, Friend { name: "Dee".into(), id: [2; 32], gives: None, lets: Default::default() }]);
        let tacnet = board.seat(group(Net::Tacnet, vec![(1, named("Castle"), Some("Rook"), 1), (2, named("Bob"), None, 1), (3, named("R00k"), None, 1)]));
        lock(&tacnet.group).me = Some(([9; 32], named("Ada")));
        let strangers = [(11, "castle"), (12, "B0b"), (13, "Dee"), (14, "Zed"), (15, "Zed"), (16, "Ada"), (17, "Yann"), (18, "Brook"), (19, "")];
        let _all = board.seat(group(Net::Stations, strangers.iter().map(|(id, name)| (*id, named(name), None, 1)).chain([(20, named("Yann"), None, 100)]).collect()));
        let notes: BTreeMap<u8, Option<String>> = board.answer(Instant::now()).contacts.into_iter().map(|c| (c.id[0], c.note)).collect();
        for (id, note) in [(1, ""), (2, ""), (3, "Almost the same name as your friend Rook"), (11, "Same callsign as your friend Rook"), (12, "Almost the same callsign as somebody in your squad"),
            (13, "Same name as your friend Dee"), (14, "Same callsign as somebody else here"), (15, "Same callsign as somebody else here"), (16, "Same callsign as yours"), (17, ""), (18, ""), (19, ""), (20, "")] {
            assert_eq!(notes[&id].as_deref().unwrap_or_default(), note, "{id}");
        }
    }

    #[test]
    fn what_is_only_last_known_does_not_mix_with_what_is_heard() {
        let board = Board::default();
        let _tacnet = board.seat(group(Net::Tacnet, vec![(1, beacon("Bob", None, Some("Aurora"), None), Some("Bobby"), 60)]));
        let _iff = board.seat(group(Net::Iff, vec![(3, beacon("", Some("Bob_L"), None, None), Some("Bobby"), 2)]));
        let all = board.answer(Instant::now()).contacts;
        assert_eq!((all.len(), all[0].id[0], &all[0].beacon.ship, all[0].lost, all[0].group, all[0].age_s, all[0].nets.len()), (1, 3, &None, false, true, 2, 1));
    }
}

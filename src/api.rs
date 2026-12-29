//! Who is there on all nets, for other programs on this computer. Read only. Somebody who is heard on
//! more than one net is still one entry.
//!
//!   GET http://127.0.0.1:8480/v1/contacts    who is there, in short
//!   GET http://127.0.0.1:8480/v1/telemetry   the same people in the shape of the game's own telemetry
//!   Authorization: Bearer <token>
//!
//! The address and the token are in the file api.json in the client's folder while it runs. The
//! token keeps out websites, and other users of this computer.
use crate::codes::Key;
use crate::crypto::random;
use crate::demo::{Cast, Demo};
use crate::model::{Beacon, Condition, Net, Status};
use crate::official::{self, About};
use crate::roster::Roster;
use crate::vault;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderName, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{routing::get, Json, Router};
use data_encoding::BASE64URL_NOPAD;
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

pub const PORT: u16 = 8480;

/// Everything that the client knows about one net.
pub struct Group {
    pub net: Net,
    pub roster: Roster,
    /// The temporary id and the last message. None while the player does not transmit.
    pub me: Option<(Key, Beacon)>,
    pub server: String,
    pub connected: bool,
    /// Members of the squad who have its key but show nothing: connected, and away.
    pub silent: usize,
    pub away: usize,
}

pub type Shared = Arc<Mutex<Group>>;

pub fn lock(group: &Shared) -> MutexGuard<'_, Group> {
    group.lock().unwrap_or_else(PoisonError::into_inner)
}

/// All nets that run. Each has its own connection, and this is where they come together.
#[derive(Clone, Default)]
pub struct Board {
    nets: Arc<Mutex<Vec<Shared>>>,
    /// While it is on, the API answers with its made-up players instead. The window never does.
    demo: Arc<Mutex<Option<Demo>>>,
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
    lost: bool,
}

/// Somebody, as the API shows them. The player looks the same.
#[derive(Serialize)]
struct Contact {
    /// The temporary id. On the Tacnet it is a new one for every squad, on the other nets for every
    /// transmission. Of somebody on more than one net it is the first of Tacnet, IFF, All stations.
    #[serde(serialize_with = "id_text")]
    id: Key,
    #[serde(flatten, serialize_with = "with_nulls")]
    beacon: Beacon,
    friend: bool,
    /// The name that the player gave this friend.
    friend_name: Option<String>,
    /// In the player's squad.
    group: bool,
    nets: Vec<Net>,
    /// Since the last message. One comes with every change, and at least every 15 seconds.
    age_s: u64,
    /// No message for 35 seconds, or the server says that the connection is lost. What it says is what
    /// was last known. It goes after 5 minutes.
    lost: bool,
}

#[derive(Serialize)]
struct NetState {
    server: String,
    connected: bool,
    /// Whether the player transmits. Without that they see nobody there.
    on_air: bool,
    /// Members of the squad who are connected and can read along, but do not say who they are. The
    /// number comes from the squad's own key, so the server cannot hide anybody. 0 on the other nets.
    silent: usize,
    /// The same, but they have lost the connection. After 5 minutes they are out.
    away: usize,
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

fn id_text<S: Serializer>(id: &Key, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&BASE64URL_NOPAD.encode(id))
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

/// Makes one contact of all signals of one person.
fn contact(mut signals: Vec<Signal>) -> Option<Contact> {
    // First who is still heard, then the squad, which knows the most. The rest fills the gaps.
    signals.sort_by_key(|s| (s.lost, s.net, s.age));
    let group = signals.iter().any(|s| s.net == Net::Tacnet);
    let age_s = signals.iter().map(|s| s.age).min()?.as_secs();
    let lost = signals.first()?.lost;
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
    Some(Contact { id, beacon, friend: friend.is_some(), friend_name: friend, group, nets, age_s, lost })
}

impl Board {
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
        for group in self.nets().iter() {
            let mut group = lock(group);
            group.roster.sweep(now);
            let net = group.net;
            nets.insert(net, Some(NetState { server: group.server.clone(), connected: group.connected, on_air: group.me.is_some(), silent: group.silent, away: group.away }));
            mine.extend(group.me.iter().map(|(id, beacon)| Signal { net, id: *id, beacon: beacon.clone(), friend: None, age: Duration::ZERO, lost: false }));
            for (id, m) in &group.roster.members {
                let age = now.saturating_duration_since(m.heard);
                let mut beacon = m.beacon.clone();
                // It was the time when the message was sent.
                if let Some(eta) = beacon.condition.as_mut().and_then(|c| c.craft.as_mut()).and_then(|craft| craft.eta_s.as_mut()) {
                    *eta = eta.saturating_sub(age.as_secs() as u32);
                }
                let signal = Signal { net, id: *id, beacon, friend: m.friend.clone(), age, lost: m.is_lost(now) };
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
        Answer { version: 5, demo: false, nets, me: contact(mine), contacts }
    }

    /// The player's own temporary id on All stations, while they transmit there.
    pub fn on_stations(&self) -> Option<Key> {
        self.nets().iter().find_map(|group| {
            let group = lock(group);
            group.me.as_ref().filter(|_| group.net == Net::Stations).map(|(id, _)| *id)
        })
    }

    /// The same as the API answers, for the window.
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::to_value(self.answer(Instant::now())).unwrap_or_default()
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
        official::frames(all.iter().map(|(me, c)| (&c.id, &c.beacon, About { me: *me, demo, friend: c.friend_name.as_deref(), group: c.group, nets: &c.nets, age_s: c.age_s, lost: c.lost })))
    }
}

/// The page and API while at least one net runs, see `open`.
pub struct Local {
    pub url: String,
    file: PathBuf,
    runtime: Option<tokio::runtime::Runtime>,
}

/// The port for the page and API, already open, so that a taken port is noticed before the player agrees.
pub type Door = (u16, TcpListener);

pub fn open_door(port: Option<u16>) -> Result<Door, String> {
    let port = port.unwrap_or(PORT);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port));
    Ok((port, listener.map_err(|e| format!("Port {port} cannot be used: {e}\nTry another one: for the window in its settings, under For developers, for the terminal with --api-port."))?))
}

pub fn open(file: &Path, (port, listener): Door, board: Board) -> Result<Local, String> {
    let failed = |e: std::io::Error| format!("The page on this computer cannot be opened: {e}");
    let token = BASE64URL_NOPAD.encode(&random::<24>());
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().map_err(failed)?;
    listener.set_nonblocking(true).map_err(failed)?;
    let listener = { let _inside = runtime.enter(); tokio::net::TcpListener::from_std(listener).map_err(failed)? };
    let about = serde_json::json!({ "url": format!("http://127.0.0.1:{port}/v1/contacts"), "token": token });
    vault::write_private(file, about.to_string().as_bytes()).map_err(failed)?;
    let router = router(board, &token, port);
    runtime.spawn(async move { axum::serve(listener, router).await });
    Ok(Local { url: format!("http://127.0.0.1:{port}/#token={token}"), file: file.into(), runtime: Some(runtime) })
}

impl Drop for Local {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() { runtime.shutdown_timeout(Duration::from_secs(1)) }
        let _ = std::fs::remove_file(&self.file);
    }
}

#[derive(Clone)]
struct Api {
    board: Board,
    token: Arc<str>,
    port: u16,
}

pub fn router(board: Board, token: &str, port: u16) -> Router {
    let file = |kind: &'static str, text: &'static str| get(move || async move { ([(header::CONTENT_TYPE, kind)], text) });
    let api = Api { board, token: token.into(), port };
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
        let given = headers.get(header::AUTHORIZATION).and_then(|v| v.as_bytes().strip_prefix(b"Bearer ")).unwrap_or_default();
        if bool::from(given.ct_eq(self.token.as_bytes())) { answer(&self.board) } else { StatusCode::UNAUTHORIZED.into_response() }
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
    use crate::roster::Member;

    fn group(net: Net, members: Vec<(u8, Beacon, Option<&str>, u64)>) -> Group {
        let mut roster = Roster::default();
        for (id, beacon, friend, age) in members {
            roster.members.insert([id; 32], Member { beacon, friend: friend.map(str::to_string), heard: Instant::now() - Duration::from_secs(age), away: false, also: None });
        }
        Group { net, roster, me: None, server: "x:1".into(), connected: true, silent: 0, away: 0 }
    }

    fn beacon(callsign: &str, handle: Option<&str>, ship: Option<&str>, status: Option<Status>) -> Beacon {
        Beacon { callsign: callsign.into(), handle: handle.map(Into::into), ship: ship.map(Into::into), status, ..Beacon::default() }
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
        assert_eq!(board.on_stations(), None);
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

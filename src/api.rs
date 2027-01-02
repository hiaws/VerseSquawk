//! Who is there on all nets, for other programs on this computer. Read only. Somebody who is heard on
//! more than one net is still one entry.
//!
//!   GET http://127.0.0.1:2952/v1/contacts    who is there, in short
//!   GET http://127.0.0.1:2952/v1/telemetry   the same people in the shape of the game's own telemetry
//!   POST http://127.0.0.1:2952/mcp           the same for an AI program, see `mcp`
//!   Authorization: Bearer <API key>
//!
//! The player's own telemetry is at the same address, as the game's own service, see `mirror`. For that the game's
//! passphrase is enough. It opens nothing else here.
//!
//! The address is in the file api.json in the client's folder while this is open, and the key is not. It keeps
//! out websites, and other users of this computer. Without one, the API answers nobody. See `control::passphrase`.
use crate::codes::Key;
use crate::control;
use crate::crypto::Session;
use crate::demo::{Cast, Demo};
use crate::friends::Friend;
use crate::mcp;
use crate::mirror::Mirror;
use crate::drawers::{Set, ITEMS};
use crate::model::{Beacon, Condition, Craft, Intent, Needs, Net, Status, Team};
use crate::wing::{Kind, Rally, Signs};
use crate::names::{Likeness, Look, Taken};
use crate::official::{self, About};
use crate::places;
use crate::roster::{Gift, Member, Roster};
use crate::shard::Shard;
use crate::switch::Switch;
use crate::vault::Address;
use crate::wire::Also;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderMap, HeaderName, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::serve::ListenerExt;
use axum::{routing::{get, post}, Json, Router};
use data_encoding::BASE64URL_NOPAD;
use serde::{Serialize, Serializer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;

pub const PORT: u16 = crate::game::DEFAULT_PORT + 10;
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
    /// The player's own shard. With it, the marks of the others say whether they are on the same one.
    pub shard: Option<Shard>,
    /// Where the player is, whether or not they share it. It stays on this computer, for the distances.
    pub place: Option<String>,
    /// The icons of the squads in the wing.
    pub signs: Signs,
    /// The officers, who may put others into squads apart from who leads, by the temporary ids.
    pub movers: Vec<Key>,
    /// Where everybody is to meet.
    pub rally: Rally,
    /// What every member has to share, from the squad's own key.
    pub needs: Needs,
}

pub type Shared = Arc<Mutex<Group>>;

pub fn lock(group: &Shared) -> MutexGuard<'_, Group> {
    group.lock().unwrap_or_else(PoisonError::into_inner)
}

/// All nets that run on one server. Each has its own connection, and this is where they come together.
#[derive(Clone, Default)]
pub struct Board {
    nets: Arc<Mutex<Vec<Shared>>>,
    /// What the player calls their friends. Whoever copies one of these names gets a note.
    friends: Arc<Mutex<Vec<String>>>,
    /// How everybody was called on the screen the last time, by every temporary id that they have.
    called: Arc<Mutex<HashMap<Key, String>>>,
    /// Which strangers the player does not want to see or to read. Only here, nobody is told.
    shut: Arc<Mutex<Shut>>,
}

/// All servers of the player, for the API and for other programs that switch the nets. They know nothing of each
/// other. Only here, on this computer, a friend who is heard on two of them is one contact.
#[derive(Clone)]
pub struct World {
    places: Arc<Mutex<Vec<Site>>>,
    /// The one that the window shows, by its place in the list.
    shown: Arc<AtomicUsize>,
    /// While it is on, the API answers with its made-up players instead, and the window shows them.
    demo: Arc<Mutex<Option<Demo>>>,
    /// The status that the player has set, the same on all servers. It ends with the program.
    intent: Arc<Mutex<Option<Intent>>>,
    /// The hashes of the keys of apps that were started from here, see `apps`. Such a key only reads the API, and opens
    /// neither the mirror nor the control.
    guests: Arc<Mutex<Vec<Key>>>,
    /// Something that programs can read about the switches has changed.
    pub changed: watch::Sender<u64>,
}

/// One server. Its place in the list stays the same until the program ends.
#[derive(Clone)]
pub struct Site {
    /// What the player calls it. No two have the same.
    pub name: String,
    pub address: String,
    pub board: Board,
    /// None in the terminal client.
    pub switch: Option<Switch>,
    /// The player has removed it.
    pub gone: bool,
}

/// To so many servers the player can have an uplink at once.
pub const UPLINKS: usize = 5;

impl Default for World {
    fn default() -> World {
        World { places: Arc::default(), shown: Arc::default(), demo: Arc::default(), intent: Arc::default(), guests: Arc::default(), changed: watch::channel(0).0 }
    }
}

impl World {
    pub fn of(board: Board, address: &str) -> World {
        let world = World::default();
        world.add(Site { name: plain(address).into(), address: address.into(), board, switch: None, gone: false });
        world
    }

    #[cfg(test)]
    pub fn one(switch: Switch) -> World {
        let world = World { changed: switch.counter(), ..World::of(Board::default(), "http://127.0.0.1:1") };
        world.places()[0].switch = Some(switch);
        world
    }

    fn places(&self) -> MutexGuard<'_, Vec<Site>> {
        self.places.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn add(&self, site: Site) -> usize {
        let mut places = self.places();
        places.push(site);
        places.len() - 1
    }

    pub fn change(&self, at: usize, change: impl FnOnce(&mut Site)) {
        if let Some(site) = self.places().get_mut(at) { change(site) }
        self.changed.send_modify(|count| *count += 1);
    }

    fn guests(&self) -> MutexGuard<'_, Vec<Key>> {
        self.guests.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets in whoever has the key with this hash, until `dismiss`. Not longer than this program runs.
    pub fn admit(&self, hash: Key) {
        self.guests().push(hash);
    }

    pub fn dismiss(&self, hash: &Key) {
        self.guests().retain(|guest| guest != hash);
    }

    pub fn has_guests(&self) -> bool {
        !self.guests().is_empty()
    }

    pub fn intent(&self) -> Option<Intent> {
        *self.intent.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whoever gets the status gets this one at once.
    pub fn intend(&self, intent: Intent) {
        *self.intent.lock().unwrap_or_else(PoisonError::into_inner) = intent.some();
        self.switches().iter().for_each(|switch| switch.intend(intent.some()));
        self.changed.send_modify(|count| *count += 1);
    }

    pub fn show(&self, at: usize) {
        self.shown.store(at, Ordering::SeqCst);
        self.changed.send_modify(|count| *count += 1);
    }

    /// With their places in the list, without those that the player has removed.
    pub fn sites(&self) -> Vec<(usize, Site)> {
        self.places().iter().cloned().enumerate().filter(|(_, site)| !site.gone).collect()
    }

    /// By name or address, or the one that the window shows.
    pub fn site(&self, name: Option<&str>) -> Option<Site> {
        self.find(name).map(|(_, site)| site)
    }

    /// The same with its place in the list.
    pub fn find(&self, name: Option<&str>) -> Option<(usize, Site)> {
        let shown = self.shown.load(Ordering::SeqCst);
        self.sites().into_iter().find(|(at, site)| name.map_or(*at == shown, |name| site.name == name || site.address == name))
    }

    /// The one that the window shows, also before the player has any server.
    pub fn here(&self) -> Option<Site> {
        self.places().get(self.shown.load(Ordering::SeqCst)).cloned()
    }

    /// Of all servers, also of one that was just removed: what still ends there has to hear that.
    pub fn switches(&self) -> Vec<Switch> {
        self.places().iter().filter_map(|site| site.switch.clone()).collect()
    }

    pub fn switch(&self, at: usize) -> Option<Switch> {
        self.places().get(at).and_then(|site| site.switch.clone())
    }

    /// Whether one more uplink may start, or this one runs already.
    pub fn has_room(&self, switch: &Switch) -> bool {
        switch.is_on() || self.switches().iter().filter(|switch| switch.is_on()).count() < UPLINKS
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
    fn public(&self, now: Instant) -> Everything {
        if let Some(demo) = &*self.stage() {
            demo.play(now);
            return together(vec![("Demo".into(), String::new(), demo.board.answer(now))], true);
        }
        together(self.sites().into_iter().map(|(_, site)| (site.name, site.address, site.board.answer(now))).collect(), false)
    }

    /// The same for the window while the demo is on.
    pub fn shown(&self) -> serde_json::Value {
        serde_json::to_value(self.public(Instant::now())).unwrap_or_default()
    }

    #[cfg(test)]
    pub fn contacts_json(&self, now: Instant) -> serde_json::Value {
        serde_json::to_value(self.public(now)).unwrap()
    }

    /// Everybody by their temporary id, the player as well while they transmit.
    pub(crate) fn frames(&self, now: Instant) -> serde_json::Value {
        let Everything { me, contacts, demo, .. } = self.public(now);
        let all: Vec<(bool, Contact)> = contacts.into_iter().map(|c| (false, c)).chain(me.map(|c| (true, c))).collect();
        official::frames(all.iter().map(|(me, c)| (&c.id, &c.beacon, About { name: &c.name, me: *me, demo, friend: c.friend_name.as_deref(), group: c.group, nets: &c.nets, age_s: c.age_s, late_s: c.late_s, lost: c.lost })))
    }

    /// Which values go to whom, and which ones the friends who are there give. It says nothing of what is in them.
    fn access(&self) -> serde_json::Value {
        let demo = self.has_demo();
        let one = |set: &Set| ITEMS.iter().enumerate().map(|(at, item)| (item.path.to_string(), serde_json::json!(set.access(at)))).collect::<serde_json::Map<_, _>>();
        let sites = if demo { Vec::new() } else { self.sites() };
        let servers: Vec<_> = sites.iter().map(|(_, site)| {
            let given = |net| site.switch.as_ref().and_then(|switch| switch.given(net));
            let friends: Vec<_> = given(Net::Iff).map(|(_, own)| own).unwrap_or_default().iter().map(|(name, set)| serde_json::json!({ "friend_name": name, "values": one(set) })).collect();
            let nets: BTreeMap<Net, _> = Net::ALL.map(|net| (net, given(net).map(|(choice, _)| choice.access(net)))).into();
            serde_json::json!({ "name": site.name, "address": site.address, "nets": nets, "friends": friends })
        }).collect();
        let gifts = if demo { Vec::new() } else { self.gifts() };
        let from: Vec<_> = gifts.iter().map(|(name, gift)| serde_json::json!({ "friend_name": name, "values": one(&gift.given.set) })).collect();
        serde_json::json!({ "version": 1, "demo": demo, "to_others": servers, "from_friends": from })
    }

    /// What friends give the player, by the names in the friends list. Who is on two servers gives the same on both.
    pub fn gifts(&self) -> Vec<(String, Gift)> {
        let mut all: Vec<(String, Gift)> = self.sites().iter().flat_map(|(_, site)| site.board.gifts()).collect();
        all.sort_by(|(a, gift), (b, other)| a.cmp(b).then(other.at.cmp(&gift.at)));
        all.dedup_by(|(name, _), (before, _)| name == before);
        all
    }
}

/// An address without what everybody knows.
pub fn plain(address: &str) -> &str {
    address.strip_prefix("https://").or(address.strip_prefix("http://")).unwrap_or(address)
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
    behind: Duration,
    since: Option<Instant>,
    lost: bool,
    shard: Option<Which>,
}

/// Somebody's shard, seen from the player's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Which {
    Same,
    Different,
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
    /// Whether they are on the player's shard. Null if one of the two is on none, or does not say it.
    shard: Option<Which>,
    /// Whether the place that they share is less than 1 Gm from the player's. Null if that cannot be said: without
    /// both places, on another shard or in another system, during a quantum jump, or after the signal is lost.
    near: Option<bool>,
    /// From place to place in Gm, which is a million km, if they are not near. 0.069 is 69 Mm.
    distance_gm: Option<f64>,
    friend: bool,
    /// The name that the player gave this friend.
    friend_name: Option<String>,
    /// Came in with the same squad code as the player. If they are split up into squads, `squad` says which one.
    group: bool,
    /// Leads it, as the one who has been in it the longest. Only they can take others out.
    lead: bool,
    /// Can put others into another squad of the wing: who leads, and whom they let do it.
    assigns: bool,
    nets: Vec<Net>,
    /// On which servers, by the names that the player gave them.
    servers: Vec<String>,
    /// Since the last message. One comes with every change, and at least every 15 seconds.
    age_s: u64,
    /// How much later than usual their messages come, from 10 seconds on, else 0. What they say is that much older
    /// than it looks. From 35 on, they count as lost.
    late_s: u64,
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

#[derive(Clone, Serialize)]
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
    /// Whether the player can put others into another squad of the wing.
    assigns: bool,
    /// The icons that the squads of the wing have, by their names. Empty on the other nets.
    icons: BTreeMap<Team, Kind>,
    /// Where the squad or the wing is to meet, such as {"system": "stanton", "name": "Seraphim Station"}, or null. Who
    /// leads sets it, or an officer.
    rally: Rally,
    /// What every member of the squad has to share, such as ["ship", "place"].
    requires: Needs,
}

/// What the API says about one server.
#[derive(Serialize)]
struct OneServer {
    name: String,
    address: String,
    nets: BTreeMap<Net, Option<NetState>>,
}

/// And about all of them together.
#[derive(Serialize)]
struct Everything {
    version: u8,
    /// Everybody in this answer is made up, see `demo`.
    demo: bool,
    /// Of all servers: whether it is so on one of them, and how many on all of them. Null for a net that is off.
    nets: BTreeMap<Net, Option<NetState>>,
    servers: Vec<OneServer>,
    me: Option<Contact>,
    contacts: Vec<Contact>,
}

#[derive(Serialize)]
struct Answer {
    /// Null for a net that is off.
    nets: BTreeMap<Net, Option<NetState>>,
    me: Option<Contact>,
    contacts: Vec<Contact>,
    #[serde(skip)]
    place: Option<String>,
}

pub(crate) fn id_text(id: &Key) -> String {
    BASE64URL_NOPAD.encode(id)
}

fn write_id<S: Serializer>(id: &Key, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&id_text(id))
}

/// Two that are one person, or the player on two servers.
fn join(known: &mut Contact, more: Contact) {
    known.servers.extend(more.servers);
    known.group |= more.group;
    known.lead |= more.lead;
    known.assigns |= more.assigns;
    known.ids.extend(more.ids);
    if known.lost != more.lost {
        // What is only last known does not mix with what is known.
        if more.lost { return }
        (known.id, known.beacon, known.nets, known.name, known.lost, known.age_s, known.late_s, known.shard) = (more.id, more.beacon, more.nets, more.name, false, more.age_s, more.late_s, more.shard);
        return;
    }
    let (mut first, mut second) = (std::mem::take(&mut known.beacon), more.beacon);
    if more.age_s < known.age_s { std::mem::swap(&mut first, &mut second) }
    fill(&mut first, second);
    known.beacon = first;
    known.shard = if more.age_s < known.age_s { more.shard.or(known.shard) } else { known.shard.or(more.shard) };
    known.age_s = known.age_s.min(more.age_s);
    known.late_s = known.late_s.max(more.late_s);
    known.nets.extend(more.nets);
    known.nets.sort();
    known.nets.dedup();
}

/// Only friends are recognised on another server. A stranger here and there may be the same person, and nobody knows.
fn together(all: Vec<(String, String, Answer)>, demo: bool) -> Everything {
    let mut sum = Everything { version: 5, demo, nets: Net::ALL.map(|net| (net, None)).into(), servers: Vec::new(), me: None, contacts: Vec::new() };
    let several = all.len() > 1;
    let mut here = None;
    for (name, address, Answer { nets, me, contacts, place }) in all {
        here = here.or(place);
        for (net, state) in &nets {
            let Some(state) = state else { continue };
            match sum.nets.get_mut(net).and_then(Option::as_mut) {
                None => drop(sum.nets.insert(*net, Some(state.clone()))),
                Some(known) => {
                    if state.on_air && !known.on_air { known.server = state.server.clone() }
                    if known.icons.is_empty() { known.icons = state.icons.clone() }
                    (known.connected, known.on_air, known.lead, known.assigns) = (known.connected || state.connected, known.on_air || state.on_air, known.lead || state.lead, known.assigns || state.assigns);
                    (known.silent, known.away, known.muted) = (known.silent + state.silent, known.away + state.away, known.muted + state.muted);
                }
            }
        }
        if let Some(mut me) = me {
            me.servers = vec![name.clone()];
            match &mut sum.me { Some(known) => join(known, me), None => sum.me = Some(me) }
        }
        for mut contact in contacts {
            contact.servers = vec![name.clone()];
            match sum.contacts.iter_mut().find(|known| known.friend && known.friend_name == contact.friend_name) {
                Some(known) => join(known, contact),
                None => sum.contacts.push(contact),
            }
        }
        sum.servers.push(OneServer { name, address, nets });
    }
    if several {
        // What was filled in from another server may be a place.
        sum.contacts.iter_mut().for_each(|contact| contact.measure(here.as_deref()));
        // No two may have the same name, also if both are the only one with it on their server.
        let mut taken: HashSet<String> = sum.contacts.iter().filter(|c| c.friend).map(|c| c.name.clone()).collect();
        for contact in sum.contacts.iter_mut().filter(|c| !c.friend && c.name != NO_NAME) {
            if !taken.insert(contact.name.clone()) {
                contact.name = format!("{} ({})", contact.name, contact.servers[0]);
                taken.insert(contact.name.clone());
            }
        }
        sum.contacts.sort_by(|a, b| (&a.beacon.callsign, &a.id).cmp(&(&b.beacon.callsign, &b.id)));
    }
    sum
}

/// What `more` says fills the gaps, value by value: somebody can give a friend what they do not give the squad.
fn fill(beacon: &mut Beacon, more: Beacon) {
    // Who has just left a ship may still have one there.
    let no_ship = matches!(beacon.status, Some(Status::OnFoot | Status::Eva | Status::Seated));
    // Without the condition, the first one does not say that somebody is down.
    let down = more.status.filter(|status| beacon.condition.is_none() && matches!(status, Status::Downed | Status::Dead));
    if beacon.callsign.is_empty() { beacon.callsign = more.callsign }
    beacon.handle = beacon.handle.take().or(more.handle);
    beacon.ship = beacon.ship.take().or(more.ship.filter(|_| !no_ship));
    beacon.place = beacon.place.take().or(more.place);
    beacon.status = down.or(beacon.status).or(more.status);
    beacon.condition = match (beacon.condition.take(), more.condition) {
        (Some(first), Some(more)) => Some(Condition {
            hp: first.hp.or(more.hp),
            role: first.role.or(more.role),
            alert: first.alert.or(more.alert),
            craft: match (first.craft, more.craft.filter(|_| !no_ship)) {
                (Some(first), Some(more)) => Some(Craft {
                    hull: first.hull.or(more.hull),
                    shields: if first.shields.is_empty() { more.shields } else { first.shields },
                    hydrogen: first.hydrogen.or(more.hydrogen),
                    quantum: first.quantum.or(more.quantum),
                    mode: first.mode.or(more.mode),
                    decoys: first.decoys.or(more.decoys),
                    noise: first.noise.or(more.noise),
                    warnings: if first.warnings.is_empty() { more.warnings } else { first.warnings },
                    destination: first.destination.or(more.destination),
                    eta_s: first.eta_s.or(more.eta_s),
                }),
                (first, more) => first.or(more),
            },
        }),
        (first, more) => first.or(more),
    };
    beacon.intent = beacon.intent.or(more.intent);
    beacon.squad = beacon.squad.or(more.squad);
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
        intent: &'a Option<Intent>,
        squad: &'a Option<Team>,
    }
    let Beacon { callsign, handle, ship, place, status, condition, intent, squad, .. } = beacon;
    All { callsign, handle, ship, place, status, condition, intent, squad }.serialize(to)
}

impl Contact {
    /// Heard on All stations only, so nothing is known about who it is.
    fn is_stranger(&self) -> bool {
        self.nets == [Net::Stations] && !self.friend
    }

    fn measure(&mut self, here: Option<&str>) {
        let there = self.beacon.place.as_deref().filter(|_| self.shard == Some(Which::Same) && !self.lost && self.beacon.status != Some(Status::Quantum));
        let gm = here.zip(there).and_then(|(here, there)| places::apart(here, there));
        self.near = gm.map(|gm| gm < places::NEAR);
        self.distance_gm = gm.filter(|gm| *gm >= places::NEAR).map(places::round);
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
    let shard = signals.iter().find_map(|s| s.shard);
    // What comes from several nets is put together, so it is as old as the oldest of it can be.
    let late_s = signals.iter().map(|s| s.behind).max()?.as_secs();
    let mut all = signals.into_iter();
    let Signal { id, mut beacon, friend, .. } = all.next()?;
    for Signal { beacon: more, .. } in all { fill(&mut beacon, more) }
    Some(Contact { id, name: String::new(), beacon, shard, near: None, distance_gm: None, friend: friend.is_some(), friend_name: friend, group, lead: false, assigns: false, nets, servers: Vec::new(), age_s, late_s, lost, note: None, ids, since })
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
        let (mut lead, mut place, mut movers) = (None, None, Vec::new());
        for group in self.nets().iter() {
            let mut group = lock(group);
            group.roster.sweep(now);
            let net = group.net;
            nets.insert(net, Some(NetState { server: group.server.clone(), connected: group.connected, on_air: group.me.is_some(), silent: group.silent, away: group.away, muted: 0, lead: group.lead.is_some() && group.lead == group.me.as_ref().map(|(id, _)| *id), icons: group.signs.all(), rally: group.rally, requires: group.needs, assigns: group.me.as_ref().is_some_and(|(id, _)| group.lead == Some(*id) || group.movers.contains(id)) }));
            movers.extend(group.movers.iter().copied().chain(group.lead));
            lead = lead.or(group.lead);
            place = place.or_else(|| group.place.clone());
            mine.extend(group.me.iter().map(|(id, beacon)| Signal { net, id: *id, beacon: beacon.clone(), friend: None, age: Duration::ZERO, behind: Duration::ZERO, since: None, lost: false, shard: None }));
            for (id, m) in &group.roster.members {
                let age = m.age(now);
                let mut beacon = m.beacon.clone();
                // It was the time when the message was sent.
                if let Some(eta) = beacon.condition.as_mut().and_then(|c| c.craft.as_mut()).and_then(|craft| craft.eta_s.as_mut()) {
                    *eta = eta.saturating_sub(age.as_secs() as u32);
                }
                let shard = group.shard.as_ref().zip(beacon.shard).map(|(ours, mark)| if ours.mark(id) == mark { Which::Same } else { Which::Different });
                let signal = Signal { net, id: *id, beacon, friend: m.friend.clone(), age, behind: m.behind(now), since: Some(m.since), lost: m.is_lost(now), shard };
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
        contacts.iter_mut().for_each(|contact| contact.measure(place.as_deref()));
        let mut me = contact(mine);
        for contact in contacts.iter_mut().chain(&mut me) {
            contact.lead = lead.is_some_and(|lead| contact.ids.contains(&lead));
            contact.assigns = contact.ids.iter().any(|id| movers.contains(id));
        }
        let friends = self.friends.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let shut = self.shut();
        call(&mut contacts, me.as_mut(), &friends, &mut self.called.lock().unwrap_or_else(PoisonError::into_inner), shut.callsigns);
        note(&mut contacts, me.as_ref(), &friends);
        let all = contacts.len();
        contacts.retain(|c| !c.is_stranger() || !shut.muted.contains(&c.id));
        if let Some(Some(net)) = nets.get_mut(&Net::Stations) { net.muted = all - contacts.len() }
        Answer { nets, me, contacts, place }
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

    pub fn hides(&self) -> bool {
        self.shut().callsigns
    }

    /// The name that the screen shows for this temporary id. None if there is nobody or no name.
    pub fn called(&self, id: &Key) -> Option<String> {
        self.called.lock().unwrap_or_else(PoisonError::into_inner).get(id).filter(|name| *name != NO_NAME).cloned()
    }

    /// Whether the player may bring strangers into the squad that they are in: who leads, and who may assign others. Without
    /// a squad they start one and lead it. It says nothing about the squad's code, which every member has.
    pub fn may_invite(&self) -> bool {
        self.nets().iter().all(|group| {
            let group = lock(group);
            let Some((me, _)) = group.me.as_ref().filter(|_| group.net == Net::Tacnet && group.lead.is_some()) else { return true };
            group.lead == Some(*me) || group.movers.contains(me)
        })
    }

    /// The person behind this temporary id as the screen shows them: the id of their contact, and the name.
    pub fn person(&self, id: &Key) -> Option<(Key, String)> {
        self.answer(Instant::now()).contacts.into_iter().find(|contact| contact.ids.contains(id)).map(|contact| (contact.id, contact.name))
    }

    /// Who is really there on this server.
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::to_value(self.answer(Instant::now())).unwrap_or_default()
    }

    /// How many can read the player on this net now. Never made-up ones.
    pub fn heard_by(&self, net: Net) -> usize {
        let all = self.answer(Instant::now());
        let quiet = all.nets.get(&net).and_then(Option::as_ref).map_or(0, |state| state.silent + state.muted);
        quiet + all.contacts.iter().filter(|contact| !contact.lost && contact.nets.contains(&net)).count()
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
        if held.try_lock().is_err() { return Err("Another Verseband that runs has the API.".into()) }
        let file = home.join("api.json");
        let _ = std::fs::remove_file(&file);
        Ok(Place { file, _held: held })
    }
}

/// The page and API, see `open`.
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
    Ok((port, listener.map_err(|e| format!("{}\nTry another one, in the window under Settings > API, or with --api-port.", crate::mirror::taken(port, &e)))?))
}

/// `hash` is that of the API key. Without one, only the mirror answers, if there is one.
pub fn open(place: Place, (port, listener): Door, hash: Option<Key>, world: World, mirror: Option<&Mirror>) -> Result<Local, String> {
    let failed = |e: std::io::Error| format!("The page on this computer cannot be opened: {e}");
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().map_err(failed)?;
    listener.set_nonblocking(true).map_err(failed)?;
    let listener = { let _inside = runtime.enter(); tokio::net::TcpListener::from_std(listener).map_err(failed)? };
    let listener = listener.tap_io(|socket| drop(socket.set_nodelay(true)));
    // Without a key of the player, there is one that nobody knows.
    let hash = watch::channel(hash.unwrap_or_else(|| control::passphrase().1)).0;
    let router = router(world, hash.subscribe(), port).merge(mirror.map(Mirror::router).unwrap_or_default());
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
    world: World,
    hash: watch::Receiver<Key>,
    port: u16,
}

pub fn router(world: World, hash: watch::Receiver<Key>, port: u16) -> Router {
    let file = |kind: &'static str, text: &'static str| get(move || async move { ([(header::CONTENT_TYPE, kind)], text) });
    let api = Api { world, hash, port };
    Router::new()
        .route("/", file("text/html; charset=utf-8", include_str!("viewer/index.html")))
        .route("/viewer.js", file("text/javascript; charset=utf-8", include_str!("viewer/viewer.js")))
        .route("/viewer.css", file("text/css; charset=utf-8", include_str!("viewer/viewer.css")))
        .route("/v1/contacts", get(show))
        .route("/v1/telemetry", get(telemetry))
        .route("/v1/access", get(access))
        .route("/mcp", post(ai).layer(DefaultBodyLimit::max(64 << 10)))
        .layer(middleware::from_fn_with_state(api.clone(), guard))
        .with_state(api)
}

async fn show(State(api): State<Api>, headers: HeaderMap) -> Response {
    api.allowed(&headers, |world| Json(world.public(Instant::now())).into_response())
}

async fn access(State(api): State<Api>, headers: HeaderMap) -> Response {
    api.allowed(&headers, |world| Json(world.access()).into_response())
}

async fn telemetry(State(api): State<Api>, headers: HeaderMap) -> Response {
    api.allowed(&headers, |world| Json(world.frames(Instant::now())).into_response())
}

/// One request, one answer, and nothing in between. A website may not ask, whatever key it has.
async fn ai(State(api): State<Api>, headers: HeaderMap, body: Bytes) -> Response {
    if headers.contains_key(header::ORIGIN) { return StatusCode::FORBIDDEN.into_response() }
    api.allowed(&headers, |world| {
        let Ok(message) = serde_json::from_slice(&body) else {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Not JSON" } }))).into_response();
        };
        let head = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
        let heads = mcp::Heads { version: head("mcp-protocol-version"), method: head("mcp-method"), name: head("mcp-name") };
        let reply = mcp::answer(&message, Some(heads), || serde_json::to_value(world.public(Instant::now())).map_err(|why| why.to_string()));
        let status = StatusCode::from_u16(reply.status).unwrap_or(StatusCode::OK);
        match reply.body { Some(body) => (status, Json(body)).into_response(), None => status.into_response() }
    })
}

impl Api {
    fn allowed(&self, headers: &HeaderMap, answer: impl FnOnce(&World) -> Response) -> Response {
        let known = control::brings(headers, &self.hash.borrow()) || self.world.guests().iter().any(|guest| control::brings(headers, guest));
        if known { answer(&self.world) } else { StatusCode::UNAUTHORIZED.into_response() }
    }
}

/// A website can point its own name at 127.0.0.1. Then the browser still sends that name here.
async fn guard(State(api): State<Api>, request: Request, next: Next) -> Response {
    // HTTP/2 has it in the address.
    let host = request.headers().get(header::HOST).and_then(|host| host.to_str().ok()).or(request.uri().authority().map(|host| host.as_str())).unwrap_or_default();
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
            roster.members.insert([id; 32], Member { beacon, friend: friend.map(str::to_string), heard: since - Duration::from_secs(age), late: Duration::ZERO, since, away: false, also: None, gift: None });
        }
        Group { signs: Default::default(), movers: Vec::new(), rally: Default::default(), needs: Default::default(), net, roster, me: None, server: "x:1".into(), connected: true, silent: 0, away: 0, session: None, lead: None, shard: None, place: None }
    }

    fn beacon(callsign: &str, handle: Option<&str>, ship: Option<&str>, status: Option<Status>) -> Beacon {
        Beacon { callsign: callsign.into(), handle: handle.map(Into::into), ship: ship.map(Into::into), status, ..Beacon::default() }
    }

    /// What the squad does not get takes nothing away from what the same person gives as a friend.
    #[test]
    fn what_one_way_leaves_out_the_other_one_fills() {
        let craft = |hull, shields: Vec<u8>, mode| Some(Craft { hull, shields, mode, ..Craft::default() });
        let with = |callsign: &str, ship: Option<&str>, status, condition: Option<Condition>| Beacon { condition, ..beacon(callsign, None, ship, status) };
        let seen = |squad: Beacon, friend: Beacon| {
            let board = Board::default();
            let _seats = [board.seat(group(Net::Tacnet, vec![(1, squad, Some("Bobby"), 0)])), board.seat(group(Net::Iff, vec![(2, friend, Some("Bobby"), 3)]))];
            let all = board.snapshot();
            assert_eq!((all["contacts"].as_array().unwrap().len(), &all["contacts"][0]["nets"]), (1, &serde_json::json!(["tacnet", "iff"])));
            all["contacts"][0].clone()
        };
        let full = Condition { hp: Some(80), craft: craft(Some(90), vec![70, 60], Some(crate::model::Mode::Scm)), ..Condition::default() };
        // The squad gets only the health, and not that somebody flies.
        let one = seen(with("Bob", None, None, Some(Condition { hp: Some(81), ..Condition::default() })), with("Bob", Some("Cutlass"), Some(Status::Flying), Some(full.clone())));
        assert_eq!((&one["condition"]["hp"], &one["condition"]["craft"]["hull"], &one["condition"]["craft"]["shields"][1], &one["ship"], &one["status"]), (&81.into(), &90.into(), &60.into(), &"Cutlass".into(), &"flying".into()));
        // The squad knows the ship, but not that Bob is dead.
        let one = seen(with("Bob", Some("Cutlass"), Some(Status::Flying), None), with("Bob", None, Some(Status::Dead), Some(Condition { hp: Some(0), ..Condition::default() })));
        assert_eq!((&one["status"], &one["condition"]["hp"], &one["ship"]), (&"dead".into(), &0.into(), &"Cutlass".into()));
        // Bob has just left the ship, and the slower message still has it.
        let one = seen(with("Bob", None, Some(Status::OnFoot), Some(Condition { hp: Some(80), ..Condition::default() })), with("Bob", Some("Cutlass"), Some(Status::Flying), Some(full)));
        assert!(one["ship"].is_null() && one["condition"]["craft"].is_null() && one["status"] == "on foot", "{one}");
    }

    #[test]
    fn the_api_says_which_values_go_to_whom() {
        let world = World::default();
        let board = Board::default();
        let mut iff = group(Net::Iff, vec![(2, beacon("Bob", None, None, None), Some("Bobby"), 0)]);
        let set = Set::of([crate::drawers::HANDLE, crate::drawers::SHIP]);
        let given = crate::drawers::Given::new(set, &Beacon::default(), vec![]);
        iff.roster.members.get_mut(&[2; 32]).unwrap().gift = Some(Gift { given: Arc::new(given), at: Instant::now(), late: Duration::ZERO, own: true, lets: Default::default(), number: 1 });
        let _seat = board.seat(iff);
        world.add(Site { name: "Org".into(), address: "x:1".into(), board, switch: None, gone: false });
        let all = world.access();
        let values = &all["from_friends"][0]["values"];
        assert_eq!((&all["from_friends"][0]["friend_name"], values.as_object().unwrap().len()), (&"Bobby".into(), ITEMS.len()));
        assert_eq!((&values[ITEMS[crate::drawers::SHIP].path], &values[ITEMS[crate::drawers::PLACE].path]), (&"allow".into(), &"not_set".into()));
        assert!(all["to_others"][0]["name"] == "Org" && all["to_others"][0]["nets"]["iff"].is_null(), "no uplink is on");
        let rows = serde_json::to_value(crate::model::Choice { ship: true, money: true, ..Default::default() }.access(Net::Tacnet)).unwrap();
        assert_eq!(["callsign", "handle", "ship", "place", "money"].map(|row| rows[row].as_str().unwrap()), ["allow", "allow", "allow", "not_set", "not_set"]);
    }

    /// Both are at one address. Whoever has only the game's passphrase gets nothing of the API.
    #[test]
    fn the_games_passphrase_opens_only_the_mirror() {
        use crate::http2::{Status, Stream};
        use std::io::{Read, Write};
        let home = std::env::temp_dir().join(format!("verseband-one-port-{}", std::process::id()));
        let source = || crate::sighting::Source { port: TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port(), passphrase: zeroize::Zeroizing::new("made up".into()), guard: crate::sighting::Guard::None, log: None };
        let mirror = Mirror::new(true, None, Box::new(move || Some(source())));
        let door = || { let listener = TcpListener::bind("127.0.0.1:0").unwrap(); (listener.local_addr().unwrap().port(), listener) };
        let asked = |port: u16, path: &str, word: &str| {
            let mut socket = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(socket, "{path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 0\r\nConnection: close\r\nAuthorization: Bearer {word}\r\n\r\n").unwrap();
            let mut answer = String::new();
            socket.read_to_string(&mut answer).unwrap();
            answer[9..12].to_string()
        };
        // UNAVAILABLE: the passphrase is right, but no game runs here.
        let told = |port: u16, word: &str| Stream::open(port, Some(word)).unwrap().next(Duration::from_secs(5)).unwrap_err();
        let (secret, hash) = control::passphrase();
        let (door_, port) = { let door = door(); let port = door.0; (door, port) };
        let local = open(Place::take(&home).unwrap(), door_, Some(hash), World::default(), Some(&mirror)).unwrap();
        mirror.renew(Some(hash));
        assert_eq!((told(port, "made up"), told(port, &secret), told(port, "wrong")), (Status::UNAVAILABLE, Status::UNAVAILABLE, Status::UNAUTHENTICATED));
        for path in ["GET /v1/contacts", "GET /v1/telemetry", "GET /v1/access", "POST /mcp"] { assert_eq!(asked(port, path, "made up"), "401", "{path}") }
        assert_eq!(asked(port, "GET /v1/contacts", &secret), "200");
        drop(local);
        // Without a key, only the mirror answers.
        let (door_, port) = { let door = door(); let port = door.0; (door, port) };
        let local = open(Place::take(&home).unwrap(), door_, None, World::default(), Some(&mirror)).unwrap();
        assert_eq!((told(port, "made up"), asked(port, "GET /v1/contacts", &secret).as_str()), (Status::UNAVAILABLE, "401"));
        drop(local);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_address_is_there_only_while_the_api_is_open() {
        let home = std::env::temp_dir().join(format!("verseband-api-{}", std::process::id()));
        let file = home.join("api.json");
        std::fs::create_dir_all(&home).unwrap();
        // One that a crashed program has left. Whoever comes next takes it away, also without opening anything.
        std::fs::write(&file, "old").unwrap();
        drop(Place::take(&home).unwrap());
        assert!(!file.exists());
        let ((secret, hash), door) = (control::passphrase(), (0, TcpListener::bind("127.0.0.1:0").unwrap()));
        let local = open(Place::take(&home).unwrap(), door, Some(hash), World::default(), None).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text == r#"{"url":"http://127.0.0.1:0/v1/contacts"}"# && !text.contains(&*secret) && !local.url.contains(&*secret), "{text}");
        // Another program with this folder neither gets the place nor touches the file.
        assert!(Place::take(&home).is_err() && file.exists());
        drop(local);
        assert!(!file.exists() && Place::take(&home).is_ok());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn an_app_that_was_started_here_gets_in_until_it_ends() {
        let ((own, hash), (secret, guest), world) = (control::passphrase(), control::passphrase(), World::default());
        let api = Api { world: world.clone(), hash: watch::channel(hash).1, port: 1 };
        let asks = |key: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::AUTHORIZATION, format!("Bearer {key}").parse().unwrap());
            (api.allowed(&headers, |_| StatusCode::OK.into_response()).status(), control::brings(&headers, &hash))
        };
        assert_eq!((asks(&own), asks(&secret)), ((StatusCode::OK, true), (StatusCode::UNAUTHORIZED, false)));
        world.admit(guest);
        // It is not the player's key, which opens the mirror and the control, too.
        assert_eq!((asks(&own), asks(&secret)), ((StatusCode::OK, true), (StatusCode::OK, false)));
        assert_eq!(asks("").0, StatusCode::UNAUTHORIZED);
        world.dismiss(&guest);
        assert_eq!((asks(&own).0, asks(&secret).0, world.has_guests()), (StatusCode::OK, StatusCode::UNAUTHORIZED, false));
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
        let frame = &World::of(board.clone(), "x").frames(Instant::now())[BASE64URL_NOPAD.encode(&[1; 32])];
        assert_eq!((&frame["transponder"]["friend"], &frame["transponder"]["group"], &frame["vehicle"]["state"]["name"]), (&true.into(), &true.into(), &"Cutlass".into()));
        drop(iff);
        assert_eq!(say(&board), [(1, true, true, vec![tac], false), (2, false, true, vec![tac], false)]);
        assert!(board.snapshot()["nets"]["iff"].is_null() && board.snapshot()["nets"]["tacnet"]["connected"] == true);
    }

    #[test]
    fn the_distance_is_there_only_for_who_could_be_met() {
        let (board, shard) = (Board::default(), Shard::random());
        let at = |id: u8, place: Option<&str>, here: bool, age| {
            let mark = shard.mark(&[if here { id } else { 99 }; 32]);
            (id, Beacon { place: place.map(Into::into), shard: Some(mark), ..beacon("", None, None, Some(Status::Flying)) }, None, age)
        };
        let (orison, lorville) = (Some("Stanton System > Stanton > Crusader > Orison"), "Stanton System > Stanton > Hurston > Lorville");
        let mut all = vec![at(1, orison, true, 1), at(2, Some("Stanton System > Stanton > Hurston > Everus Harbor"), true, 1), at(3, orison, false, 1), at(4, None, true, 1), at(5, orison, true, 60), at(6, orison, true, 1), at(7, Some("Pyro System > Pyro > Bloom"), true, 1)];
        all[5].1.status = Some(Status::Quantum);
        let seat = board.seat(Group { shard: Some(shard), place: Some(lorville.into()), ..group(Net::Tacnet, all) });
        let far = |board: &Board| board.answer(Instant::now()).contacts.iter().map(|c| (c.near, c.distance_gm)).collect::<Vec<_>>();
        let none = (None, None);
        assert_eq!(far(&board), [(Some(false), Some(31.9)), (Some(true), None), none, none, none, none, none]);
        // The player's own place decides as well, and is not told.
        assert!(!World::of(board.clone(), "x").contacts_json(Instant::now()).to_string().contains("Lorville"));
        lock(&seat.group).place = None;
        assert_eq!(far(&board), [none; 7]);
        // A friend whose place comes from one server and the shard from another.
        let (world, other) = (World::of(board.clone(), "x"), Board::default());
        lock(&seat.group).roster.members.retain(|id, _| *id == [4; 32]);
        lock(&seat.group).roster.members.get_mut(&[4; 32]).unwrap().friend = Some("Dee".into());
        lock(&seat.group).place = Some(lorville.into());
        world.add(Site { name: "two".into(), address: "y".into(), board: other.clone(), switch: None, gone: false });
        let _two = other.seat(group(Net::Iff, vec![(8, Beacon { place: orison.map(Into::into), ..beacon("", None, None, None) }, Some("Dee"), 2)]));
        assert_eq!(world.public(Instant::now()).contacts.iter().map(|c| c.distance_gm).collect::<Vec<_>>(), [Some(31.9)]);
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
    fn a_friend_on_two_servers_is_one_contact_and_nobody_else_is() {
        let (world, one, two) = (World::default(), Board::default(), Board::default());
        for (name, board) in [("Org", &one), ("Public", &two)] {
            world.add(Site { name: name.into(), address: format!("https://{name}.invalid"), board: board.clone(), switch: None, gone: false });
        }
        let _seats = [
            one.seat(group(Net::Iff, vec![(1, beacon("Bob", Some("Bob_L"), None, None), Some("Bobby"), 9)])),
            one.seat(group(Net::Tacnet, vec![(2, beacon("Zed", None, Some("Aurora"), None), None, 1)])),
            two.seat(group(Net::Iff, vec![(3, beacon("Bob", None, Some("Cutlass"), None), Some("Bobby"), 2)])),
            two.seat(group(Net::Stations, vec![(4, beacon("Zed", None, None, None), None, 1)])),
        ];
        let all = world.contacts_json(Instant::now());
        let say = |c: &serde_json::Value| format!("{} {} {}", c["name"].as_str().unwrap(), c["servers"], c["nets"]);
        let contacts = all["contacts"].as_array().unwrap();
        // The squad here and the stranger there may be one person, but nobody knows.
        assert_eq!(contacts.iter().map(say).collect::<Vec<_>>(), ["Bob [\"Org\",\"Public\"] [\"iff\"]", "Zed [\"Org\"] [\"tacnet\"]", "Zed (Public) [\"Public\"] [\"stations\"]"]);
        let bob = &contacts[0];
        assert_eq!((&bob["handle"], &bob["ship"], &bob["age_s"], &bob["friend_name"]), (&"Bob_L".into(), &"Cutlass".into(), &2.into(), &"Bobby".into()));
        assert_eq!(all["servers"].as_array().unwrap().iter().map(|s| (s["name"].as_str().unwrap(), s["nets"]["tacnet"].is_null())).collect::<Vec<_>>(), [("Org", false), ("Public", true)]);
        assert!(all["version"] == 5 && all["nets"]["tacnet"]["connected"] == true);
        // One that the player has removed is gone from here, too.
        world.change(1, |site| site.gone = true);
        assert_eq!(world.contacts_json(Instant::now())["contacts"].as_array().unwrap().len(), 2);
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
        assert_eq!(World::of(board.clone(), "x").frames(Instant::now()).as_object().unwrap().len(), 2, "programs do not get them either");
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

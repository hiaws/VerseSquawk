//! The comms module: what runs after the player agreed, until they disconnect.
//!
//! On the Tacnet it is in the squad all that time, and lets others in who know the code. Nothing
//! about the player is sent before there is an order to transmit. On the other nets it is in no room
//! until then. What is sent when is in `pace`.
use data_encoding::BASE64URL_NOPAD;
use std::sync::atomic::{AtomicBool, Ordering};
use crate::ally::{Ally, Sight, Step};
use crate::bond::{self, Bond};
use crate::api::{self, lock, Board};
use crate::codes::{letters, short_text, Code, Key, Name, Server};
use crate::crypto::{mark, nothing_for_friends, random, Drawer, FriendKey, Group, Marks, Message, Session, State, MAX_FRIENDS, SEALED_HELLO, SLOTS};
use crate::drawers::{self, Given, Set};
use crate::fit;
use crate::friends::{self, Circle, Friend, Identity};
use crate::hands::{Lets, Outcome, Press, Right, Rights, Sent, Slip};
use crate::knock::{self, Entrance, Knocking, Opening, Place, Secret, TRIES};
use crate::link::{Failure, Link};
use crate::model::{Beacon, Choice, Needs, Net, News, Team, Words};
use crate::wing::{Kind, Rally, Signs};
use crate::pace::{Due, Pace, LOOK};
use crate::relay::kind;
use crate::overture::{self, Overtures, Wish};
use crate::roster::{Ear, Member, Pressed, Refused, Roster};
use crate::shard::Follow;
use crate::share::{self, now_all, now_words, Entry, Orders, Plan};
use crate::sighting::Game;
use crate::squad::{self, room_of, About, Change, Closed, Heard, Newcomer, Secrets, Squad, Talk, Tally};
use crate::stations::{Call, Visit};
use crate::vault::Profile;
use crate::FRIENDS;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;
use zeroize::Zeroizing;

/// How long one step at the door may take.
const DOOR: Duration = Duration::from_secs(15);
/// How often one member repeats the code, for those who missed a new one.
const REPEAT: Duration = Duration::from_secs(20);
/// How often the module looks after the squad and a lost connection, and how often it says who is there.
const HOUSE: Duration = Duration::from_secs(2);
const SHOW: Duration = Duration::from_secs(1);
/// The server hangs up on who says nothing for 20 seconds.
const QUIET: Duration = Duration::from_secs(10);
/// How often a member who does not transmit shows that they still have the key.
const ALIVE: Duration = Duration::from_secs(60);
/// Who shows nothing for so long loses it. A member whose connection is lost has five minutes to come
/// back, so this is longer. It is our own clock that counts, not what the server says. But the server has to
/// take them out. If it does not, we say so.
const DEAD: Duration = Duration::from_secs(390);
const DOUBT: Duration = Duration::from_secs(60);
/// But not before the others had the time to show themselves to us.
const GRACE: Duration = Duration::from_secs(90);
/// After a change, messages with the key before may still be on the way.
const PAST: Duration = Duration::from_secs(10);
/// How often we ask again for a change that the server seems to hide from us.
const BEHIND: Duration = Duration::from_secs(10);
/// For so long somebody has just come into the squad. And so long their name may take.
const ARRIVED: Duration = Duration::from_secs(300);
const NAMELESS: Duration = Duration::from_secs(15);
/// How long two nets may take to show that they belong to one player.
const SETTLED: Duration = Duration::from_secs(5);
/// How long the server has to close a squad before it is asked again.
const CLOSES: Duration = Duration::from_secs(3);
/// How it ends for whoever has closed the squad, and for the others.
pub const CLOSED: &str = "You closed the squad for everybody.";
pub const CLOSED_BY: &str = " closed the squad for everybody.";
const OUT: &str = "You were removed from the squad: disconnected for too long, or a key change was missed. Join again with the code.";
/// After so long without a connection we do not ask to be let back in, whatever happened to the server.
const TOO_LATE: Duration = Duration::from_secs(900);
/// For so long we ask again if our paper is not the newest one.
const AGAIN: Duration = Duration::from_secs(30);
const FULL: &str = "The server is full, or there are too many connections from your address.";
const PRIVATE: &str = "This server is private and did not accept your code. Ask its owner for the newest one.";
const NOTHING_SENT: &str = "Nothing was sent.";

/// What all friends get besides the state goes out with it, and when only its own values are new, this often.
const MORE: Duration = Duration::from_secs(4);

/// A click that has waited for so long, because the network was slow, is not meant any more.
pub const STALE: Duration = Duration::from_secs(2);

/// What happens while the module runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// What the server says about itself, each time before we are connected, or if one of us is too old for
    /// the other. None from a server that does not say it.
    Met(Option<fit::About>),
    /// The squad requires something that the player has not agreed to. So we did not go in, and said nothing about them.
    Needs(Needs),
    /// Connected to the server, whose certificate is the right one, and on the Tacnet in the squad.
    Ready,
    /// How others get into the squad now.
    Door { code: String, invite: String, closed: bool },
    /// Somebody came in with the code.
    Entered,
    /// The same as soon as it is known who it is, and once more if somebody in the squad says that they have invited them.
    Joined { who: Who, by: Option<Who> },
    /// Somebody tried a wrong code.
    Wrong,
    /// `id` is the temporary one, which the others and the server see.
    Sent { id: Key, number: u64, time_ms: u64, words: Words, changed: bool, bytes: usize },
    /// The others have this choice now: every message from here on follows it.
    Gives(Choice),
    /// The transmission is over. The module stays connected.
    Cut,
    /// An order to transmit came while there was no connection. It will not be done later.
    NotSent,
    /// The same, but the game does not run.
    NoGame,
    /// The game has gone (true) or is back (false) while friends stay connected.
    Away(bool),
    /// The game's telemetry has stopped, so nothing is sent. If it is back in time, see `share::RETURN`, the
    /// transmission goes on by itself.
    Paused,
    /// It is back, and the next message goes out.
    Resumed,
    /// It did not come back in time, so the transmission is over. The module stays connected.
    GameOver,
    /// Something about the squad that the player should know.
    Note(String),
    /// Who leads has put the player into this squad of the wing. Whoever gave the orders has to follow.
    Moved { squad: Option<Team>, by: String },
    Lost,
    Back,
    ClocksDiffer,
    Here(String),
    /// Nothing was heard of them for a while.
    Faded(String),
    Gone { name: String, dropped: bool },
    /// Everybody on all nets, as the API shows them.
    Group(serde_json::Value),
    /// How many others are in the squad, while the player does not transmit and so does not see them.
    Crew(usize),
    /// Becoming friends with a member or a stranger: the temporary id, the callsign, the in-game handle as they say
    /// it, and how far it is.
    Ally { id: Key, name: String, handle: Option<String>, sight: Sight },
    /// Forming a squad with a stranger: their temporary id on All stations, the callsign, and how far it is.
    Overture { id: Key, name: String, step: overture::Step },
    /// A new friend, to be kept.
    Friend(Friend),
    /// A friend has pressed at our controls, just now and for this transmission. Whoever hears this decides.
    Hand { friend: Key, press: Press, number: u64, at: Instant },
    /// Our own press for a friend went out, under this number. None if it could not.
    Pressed { name: String, press: Press, number: Option<u64> },
}

/// Somebody in the squad, for the log in the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Who {
    You,
    /// They do not transmit, or their name has not come.
    Somebody,
    /// The id of their contact, and the name that the screen shows.
    One(Key, String),
}

/// What the player wants in between. Unlike `Orders`, it is lost if there is no connection.
#[derive(Clone, Debug)]
pub enum Act {
    NewCode,
    Ally(Key),
    /// To the question, or to the number. Then it has to be the number that the player saw.
    Answer(Key, bool, Option<String>),
    /// Takes this member out, or all who are connected and do not transmit. Only who leads can do it.
    Remove(Key),
    RemoveSilent,
    /// Puts this member into another squad of the wing. Only who leads can do it.
    Move(Vec<Key>, Option<Team>),
    /// Who leads lets this member move others, or no longer.
    Allow(Key, bool),
    /// Who leads hands that over to this member.
    Lead(Key),
    /// Where everybody is to meet, by who leads or an officer: one of the known places, see `places::spot`.
    Rally(Option<&'static str>),
    /// Who leads closes the squad for everybody, and leaves it.
    Close,
    /// The icon of a squad in the wing. Who leads can set all, and the others that of their own squad.
    Sign(Team, Option<Kind>),
    /// Press at the controls of this friend. Only the player's own click in the window makes one.
    Press { name: String, press: Press, at: Instant },
    /// To a stranger on All stations. The player has held a button for whatever tells them something.
    Overture(Key, Wish),
    /// This stranger gets the squad's code, because the player has asked them. The id is the one on All stations.
    Brings(Key),
    /// What became of a friend's press, for them to know.
    Handled { friend: Key, number: u64, outcome: Outcome },
}

pub type Tell = Box<dyn Fn(Event) + Send>;
/// What the player gives the module, besides the plan.
pub struct Controls {
    pub orders: watch::Receiver<Orders>,
    pub acts: mpsc::UnboundedReceiver<Act>,
    /// The friends list, whenever it changes.
    pub friends: watch::Receiver<Vec<Friend>>,
    pub terms: u64,
    /// Whether friends may press anything at all, here or there, see `hands`. Without it, nothing of that kind
    /// goes out, and what comes in is dropped.
    pub hands: bool,
    /// For `Entry::Back`: what the last module gave back.
    pub den: Option<Den>,
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())
}

/// Connects and follows the orders for these terms, until they say to disconnect or something else
/// ends it. Call it only after the player agreed. If the place in the squad is still there, it comes
/// back as well: for the next module, or for `give_up`.
pub fn run(plan: Plan, profile: &Profile, game: watch::Receiver<Game>, board: &Board, controls: Controls, tell: Tell) -> (Result<String, String>, Option<Den>) {
    let Controls { orders, acts, friends, terms, hands, den } = controls;
    let runtime = match runtime() { Ok(runtime) => runtime, Err(why) => return (Err(why), den) };
    let state = api::Group { signs: Default::default(), movers: Vec::new(), rally: Rally::default(), needs: Needs::default(), net: plan.net, roster: Roster::default(), me: None, server: plan.server.address.clone(), connected: false, silent: 0, away: 0, session: None, lead: None, shard: None, place: None };
    let seat = board.seat(state);
    let mut off = orders.clone();
    let end = runtime.block_on(async {
        let me = profile.secret.filter(|_| FRIENDS).map(Identity::new);
        let list = settle(profile.friends.clone(), &plan, hands);
        let circle = me.as_ref().filter(|_| plan.net != Net::Stations).map(|me| Circle::new(me, &list));
        let room = match plan.net {
            Net::Tacnet => None,
            Net::Iff => Some(Group::iff(&plan.server.fingerprint)),
            Net::Stations => Some(Group::stations(&plan.server.fingerprint)),
        };
        let now = Instant::now();
        let mut module = Module {
            hands_over: AtomicBool::new(false), room, den, ear: Ear { net: plan.net, circle }, me, friends: list, hands, plan, game, state: seat.group.clone(), board: board.clone(), tell, orders, acts, news: friends, terms,
            shard: Follow::default(), keep: false, done: 0, on_air: None, waits: None, away: false, pending: Vec::new(), present: Vec::new(), fresh: Vec::new(), crew: None, warned_about_clock: false, tries: 0, full: false, opened: now, kept: now, shown: now,
        };
        module.board.know(&module.friends);
        let mut link = None;
        let end = tokio::select! {
            _ = off.wait_for(|orders| orders.is_off(terms)) => Ok("Disconnected.".to_string()),
            end = module.run(&mut link) => Err(end),
        };
        if end.is_ok() { module.keep = off.borrow().keeps() }
        module.no_bond();
        module.no_overtures();
        if module.keep && module.den.is_some() {
            // The place stays ours for a while, but we say nothing more about the player.
            if let Some(den) = &mut module.den { den.left.get_or_insert(Instant::now()); }
            if module.on_air.is_some() { module.talk(&mut link, Talk::Cut).await }
        } else {
            module.den = None;
            // Leaving gives up the place at once. A closed connection alone would keep it for a while.
            if let Some(link) = &mut link {
                link.part(Duration::from_millis(500)).await;
            }
        }
        (end, module.den.take())
    });
    runtime.shutdown_timeout(Duration::from_secs(1));
    end
}

/// Gives up a place in a squad that a module has left for the next one.
pub fn give_up(server: &Server, den: Den) {
    let Ok(runtime) = runtime() else { return };
    runtime.block_on(async {
        let _ = timeout(Duration::from_secs(5), async {
            let Ok(mut link) = Link::open(server).await else { return };
            if den.resume(&mut link).await.is_ok() { link.part(Duration::from_secs(2)).await }
        })
        .await;
    });
    runtime.shutdown_timeout(Duration::from_secs(1));
}

/// One transmission. On IFF and All stations its temporary id is its own, so nobody can connect it
/// with the one before. In a squad the id is the member's, and stays until they leave.
struct OnAir {
    session: Session,
    key: FriendKey,
    salt: Key,
    slots: [u8; SLOTS],
    number: u64,
    shown: Words,
    /// The choice of the last state. A new one does not wait for its turn.
    choice: Option<Choice>,
    /// A state has just gone out. And what all friends got besides the last one, and when.
    stated: bool,
    more: Option<(Instant, Given)>,
    pace: Pace,
    /// Whether the server has let us in.
    joined: bool,
    /// The keys on All stations, and what goes on there with single strangers.
    visit: Option<Visit>,
    overtures: Overtures,
    bond: Bond,
    /// Questions of those of whom nothing else has come yet.
    early: Vec<(Key, overture::Slip, Instant)>,
    since: Instant,
    drawers: Turns,
    /// Which drawers went out, for the presses that come back.
    told: Sent,
    /// What became of each friend's last press.
    answers: HashMap<Key, (u64, Outcome)>,
    /// From which transmission each friend has pressed last. The answer is for that one: the numbers begin anew.
    pressers: HashMap<Key, Key>,
}

/// What makes a drawer a new one: the choice, what the friend may do, and what became of their press.
type Inside = (Set, Lets);

/// The friends as this module needs them. Who may do something on IFF gets a drawer in any case, because it
/// says so. If they have no choice of their own, the standard is in it.
/// A state comes at least every 15 seconds.
const EARLY: Duration = Duration::from_secs(20);
const NO_ROOM: &str = "Your friends list is full.";

fn settle(mut friends: Vec<Friend>, plan: &Plan, hands: bool) -> Vec<Friend> {
    for friend in &mut friends {
        friend.gives = friend.gets();
        if !hands || plan.net != Net::Iff { friend.lets = Rights::default() }
        if friend.lets.any() { friend.gives.get_or_insert(Set::standard(plan.choice)); }
    }
    friends
}

/// Whose drawer is next. Only one goes out at a time, always at the same pace.
#[derive(Default)]
struct Turns {
    next: Option<Instant>,
    turn: u64,
    /// When each friend got theirs the last time, what was in it, and on which visit of theirs.
    sent: HashMap<Key, (Instant, Inside, Option<Key>)>,
}

impl Turns {
    /// Mostly friends who are heard take turns. Every fourth one is for the others, because they may listen
    /// without a word. Whose choice has changed or who has just come is first. `heard` has their name and
    /// temporary id.
    fn next(&mut self, friends: &[Friend], heard: &[(String, Key)], answers: &HashMap<Key, (u64, Outcome)>, now: Instant) -> Option<(Friend, Inside)> {
        let own: Vec<(&Friend, Inside)> = friends.iter().filter_map(|friend| Some((friend, (friend.gives?, Lets { rights: friend.lets, answer: answers.get(&friend.id).copied() })))).collect();
        if own.is_empty() || self.next.is_some_and(|next| now < next) { return None }
        self.next = Some(now + drawers::EVERY);
        self.turn += 1;
        let visit = |friend: &Friend| heard.iter().find(|(name, _)| *name == friend.name).map(|(_, id)| *id);
        let (here, silent): (Vec<_>, Vec<_>) = own.into_iter().partition(|(friend, _)| visit(friend).is_some());
        let from = if here.is_empty() || self.turn % 4 == 0 && !silent.is_empty() { silent } else { here };
        let (friend, inside) = from.into_iter().min_by_key(|(friend, inside)| {
            let has = |of: &Option<Key>| visit(friend).is_none_or(|id| *of == Some(id));
            self.sent.get(&friend.id).filter(|(_, sent, of)| sent == inside && has(of)).map(|(at, ..)| *at)
        })?;
        self.sent.insert(friend.id, (now, inside, visit(friend)));
        Some((friend.clone(), inside))
    }
}

/// Our own change of the key, until the server has put it in order.
struct Pending {
    number: u64,
    newcomer: Option<Shown>,
}

/// Somebody who has shown that they know the code, with their key package.
struct Shown {
    id: Key,
    opening: Opening,
    package: Vec<u8>,
}

/// Somebody who has just come into the squad, until the log has all about it.
struct Arrival {
    id: Key,
    at: Instant,
    /// Who says that they have invited them.
    by: Option<Key>,
    told: bool,
    told_by: bool,
}

impl Arrival {
    fn new(id: Key) -> Arrival {
        Arrival { id, at: Instant::now(), by: None, told: false, told_by: false }
    }
}

/// Somebody at the door, whom we answer.
struct Guest {
    opening: Opening,
    since: Instant,
}

/// The squad that we are in, and the way into it.
pub struct Den {
    squad: Squad,
    name: Name,
    place: Place,
    secrets: Secrets,
    /// Wrong tries of the short code, and those that still go on.
    tried: u8,
    /// What the others do not know of it yet, and when we told them last.
    tally: Tally,
    tallied: Instant,
    repeated: Instant,
    /// Somebody has an older code than we. Then we say ours.
    correct: Option<Instant>,
    /// The server's number of the next change. A change that does not fit has a number too.
    count: u64,
    /// The last message that we sent about ourselves. It goes on, because the id stays the same.
    number: u64,
    /// Whether we are connected, and have all changes. Before that nothing may be sent.
    inside: bool,
    since: Instant,
    /// The members that the server knows, and whether they are connected.
    seats: HashMap<Key, bool>,
    /// When a member last showed that they have the key, and when we did.
    heard: HashMap<Key, Instant>,
    said: Instant,
    guests: HashMap<Key, Guest>,
    /// How often each of them has knocked. Up to 0.9.0 the server lets them go on for ever, and each answer is one of ours.
    knocks: HashMap<Key, u8>,
    welcome: VecDeque<Shown>,
    pending: Option<Pending>,
    /// Members who have the key but no place any more, and when we take it from them.
    strays: HashMap<Key, Instant>,
    /// Who has been in the squad the longest, and may take others out. The server says it, as it also decides
    /// who has a place. Everybody else would only be believed by some.
    lead: Option<Key>,
    /// The icons of the squads in the wing, and whether the player has just changed one.
    signs: Signs,
    signed: bool,
    /// The officers: who may invite, move others into squads and set the rally point, apart from who leads.
    movers: Vec<Key>,
    rally: Rally,
    /// When who leads says both again for those who came.
    movers_due: Option<Instant>,
    /// Who leads has said that they close the squad, or the player does.
    closing: bool,
    /// If it is the player: when the server is asked the next time.
    closes: Option<Instant>,
    /// What the server wants to see if it was restarted. It says who is in the squad, and lets us back in.
    paper: Vec<u8>,
    /// Our own number when it came.
    paper_count: u64,
    /// Since when the connection is lost.
    left: Option<Instant>,
    /// Members who say nothing, of whom we have told the player.
    doubts: HashSet<Key>,
    /// When the key changed last, if older ones are still kept. And when we make a new one of our own.
    changed: Option<Instant>,
    renew: Instant,
    /// How often the server seemed to hide a change, and when last.
    behind: (u8, Option<Instant>),
    ally: Ally,
    /// Somebody asks to be friends, but nothing they send has come yet, so the player could not see who it is.
    early: Option<(Key, Step, Instant)>,
    /// Who came in the last minutes, also we ourselves, and the strangers whom we have given the code.
    arrivals: Vec<Arrival>,
    brings: Vec<(Key, Instant)>,
}

/// In three quarters of an hour to five quarters, so that not all do it at once.
fn next_renewal() -> Instant {
    Instant::now() + Duration::from_secs(2700 + u64::from(u16::from_be_bytes(random())) % 1800)
}

impl Den {
    fn new(squad: Squad, place: Place, secrets: Secrets, tried: u8, count: u64) -> Den {
        let now = Instant::now();
        Den {
            squad, name: place.squad, place, secrets, tried, tally: Tally::default(), tallied: now, repeated: now, correct: None, count, number: 0, inside: true, since: now, seats: HashMap::new(), heard: HashMap::new(), said: now,
            guests: HashMap::new(), knocks: HashMap::new(), welcome: VecDeque::new(), pending: None, strays: HashMap::new(), lead: None, signs: Signs::default(), signed: false, movers: Vec::new(), rally: Rally::default(), movers_due: None, closing: false, closes: None, paper: Vec::new(), paper_count: 0, left: None, doubts: HashSet::new(), changed: None, renew: next_renewal(), behind: (0, None), ally: Ally::default(), early: None, arrivals: Vec::new(), brings: Vec::new(),
        }
    }

    pub fn name(&self) -> Name {
        self.name
    }

    async fn resume(&self, link: &mut Link) -> std::io::Result<()> {
        let paper = if self.left.is_some_and(|at| at.elapsed() >= TOO_LATE) { &[] } else { &self.paper[..] };
        link.enter(kind::RESUME, &self.squad.me, &room_of(&self.name), &[&self.count.to_be_bytes(), paper].concat()).await
    }

    fn is_mine(&self) -> bool {
        self.lead == Some(self.squad.me.id())
    }

    /// What whoever leads has to say to those who come. Without it there is nothing to repeat.
    fn has_news(&self) -> bool {
        self.is_mine() && (!self.movers.is_empty() || self.rally != Rally::default())
    }

    /// Whether this member may put others into another squad, and set the rally point.
    fn may_move(&self, id: &Key) -> bool {
        self.lead == Some(*id) || self.movers.contains(id)
    }

    /// Our turn among those who are connected. What one member has to do, the first one does, and if
    /// they do not, the next one some seconds later.
    fn rank(&self) -> u32 {
        let me = self.squad.me.id();
        self.squad.members().iter().filter(|id| **id == me || self.seats.get(*id) == Some(&true)).position(|id| *id == me).unwrap_or(0) as u32
    }

    /// Connected, but not among `known`.
    fn quiet(&self, known: impl Fn(&Key) -> bool) -> (Vec<Key>, usize) {
        let me = self.squad.me.id();
        let (here, away): (Vec<Key>, Vec<Key>) = self.squad.members().into_iter().filter(|id| *id != me && !known(id)).partition(|id| self.seats.get(id) == Some(&true));
        (here, away.len())
    }
}

struct Module {
    plan: Plan,
    /// The room for everybody on IFF or for all strangers. None on the Tacnet, and then there is a den.
    room: Option<Group>,
    den: Option<Den>,
    /// Which shard we are on, for the mark that goes along.
    shard: Follow,
    /// Whether the place in the squad is worth keeping when this ends.
    keep: bool,
    /// The server knows how to hand over who leads.
    hands_over: AtomicBool,
    ear: Ear,
    me: Option<Identity>,
    friends: Vec<Friend>,
    hands: bool,
    game: watch::Receiver<Game>,
    state: api::Shared,
    board: Board,
    tell: Tell,
    orders: watch::Receiver<Orders>,
    acts: mpsc::UnboundedReceiver<Act>,
    news: watch::Receiver<Vec<Friend>>,
    terms: u64,
    /// The last transmission that was begun or refused.
    done: u64,
    on_air: Option<OnAir>,
    /// Until when a transmission that lost the game waits for it.
    waits: Option<Instant>,
    /// On air without the game, which only friends can be told, see `Net::needs_game`.
    away: bool,
    /// With whom a squad is being formed. Kept here, as an end can come while the transmission itself is lent out.
    pending: Vec<Key>,
    /// Whom the player was told about, and whether their signal is lost.
    present: Vec<(Key, String, bool)>,
    /// Who is new, and since when. If their callsign still looks copied after a while, the player is told.
    /// Before that, it can be somebody whose two nets are not known to belong together yet.
    fresh: Vec<(Key, Instant)>,
    /// How many others the player was told about.
    crew: Option<usize>,
    warned_about_clock: bool,
    /// How often we have tried to connect again.
    tries: u32,
    /// The last time there was no room for us. Then there is no hurry.
    full: bool,
    /// When we last tried to connect, looked after the squad, and said who is there.
    opened: Instant,
    kept: Instant,
    shown: Instant,
}

type Line = Option<Link>;

impl Module {
    /// Runs until something ends it. Returns what that was.
    async fn run(&mut self, link: &mut Line) -> String {
        *link = match self.open().await {
            Ok(link) => Some(link),
            Err(Failure::NotTrusted) => return self.not_trusted(),
            Err(Failure::OtherVersion(server)) => return format!("{} {NOTHING_SENT}", fit::explain(server.as_ref())),
            Err(Failure::Private) => return format!("{PRIVATE} {NOTHING_SENT}"),
            Err(why) => {
                self.keep = true;
                return format!("{} {NOTHING_SENT}", if matches!(why, Failure::Full) { FULL } else { "The server cannot be reached." });
            }
        };
        if self.plan.net == Net::Tacnet {
            if let Err(why) = self.enter(link).await {
                *link = None;
                return format!("{why} {NOTHING_SENT}");
            }
        }
        {
            let mut state = lock(&self.state);
            state.connected = true;
            // Also of a squad that the last module was in already.
            if let Some(den) = &self.den { (state.signs, state.movers, state.rally, state.needs) = (den.signs, den.movers.clone(), den.rally, den.squad.needs().unwrap_or_default()) }
        }
        (self.tell)(Event::Ready);
        self.show_door();
        self.tune().await;
        let mut tick = tokio::time::interval(LOOK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            self.obey(link).await;
            self.choose();
            let frame = async {
                match link.as_mut() {
                    Some(link) => link.from.recv().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                changed = self.orders.changed() => if changed.is_err() { return "Disconnected.".into() },
                Ok(()) = self.news.changed() => self.know(),
                Some(act) = self.acts.recv() => self.act(link, act).await,
                frame = frame => match frame {
                    // We had to make way for somebody, because we were in no room.
                    Some((kind::FULL, _)) if self.on_air.is_none() && self.den.is_none() => {
                        self.lost(link);
                        (self.full, self.tries) = (true, 3);
                    }
                    Some((kind::FULL, _)) => return FULL.into(),
                    // The server ended between a change and its paper. Somebody else may have the right one.
                    Some((kind::NOBODY, _)) if self.den.as_ref().is_some_and(|den| !den.inside && den.paper_count != den.count && den.left.is_some_and(|at| at.elapsed() < AGAIN)) => self.lost(link),
                    Some((kind::NOBODY, _)) => return OUT.into(),
                    Some((kind::JOINED, again)) => if let Err(why) = self.joined(link, again == [1]).await { return why },
                    Some((kind, body)) => if let Err(why) = self.take(link, kind, &body).await { return why },
                    None => self.lost(link),
                },
                _ = tick.tick() => if let Err(why) = self.look(link).await { return why },
            }
        }
    }

    /// What has to be done again and again.
    async fn look(&mut self, link: &mut Line) -> Result<(), String> {
        if self.on_air.is_some() {
            let away = !share::has_game(&self.game);
            if away && self.plan.net.needs_game() {
                self.pause(link).await;
            } else if std::mem::replace(&mut self.away, away) != away {
                (self.tell)(Event::Away(away));
            }
        }
        self.tune().await;
        self.resume(link).await;
        self.close(link).await?;
        // If it does not work, we try less often, so that a server that has just started is not overrun.
        if link.is_none() && self.opened.elapsed() >= HOUSE * (1 << self.tries.min(if self.full && self.on_air.is_none() { 4 } else { 2 })) {
            self.opened = Instant::now();
            self.tries += 1;
            // Orders are not left waiting for a server that does not answer.
            let mut orders = self.orders.clone();
            let opened = tokio::select! {
                _ = orders.changed() => return Ok(()),
                opened = self.open() => opened,
            };
            match opened {
                Ok(mut new) => {
                    if self.come_back(&mut new).await.is_err() { return Ok(()) }
                    *link = Some(new);
                    self.tries = 0;
                    lock(&self.state).connected = true;
                    (self.tell)(Event::Back);
                }
                Err(Failure::NotTrusted) => return Err(self.not_trusted()),
                Err(Failure::OtherVersion(server)) => return Err(fit::explain(server.as_ref())),
                Err(Failure::Private) => return Err(PRIVATE.into()),
                Err(why) => self.full = matches!(why, Failure::Full),
            }
        }
        if self.kept.elapsed() >= HOUSE {
            self.keep_house(link).await;
            self.kept = Instant::now();
        }
        self.tell_tally(link).await;
        for (id, done) in self.on_air.as_mut().map(|on_air| on_air.overtures.sweep(Instant::now())).unwrap_or_default() { self.overtured(link, id, done).await }
        let there: Vec<Key> = self.on_air.iter().flat_map(|on_air| &on_air.early).map(|(from, ..)| *from).filter(|from| lock(&self.state).roster.members.contains_key(from)).collect();
        let slips: Vec<(Key, overture::Slip, Instant)> = self.on_air.as_mut().map(|on_air| on_air.early.extract_if(.., |(from, _, at)| at.elapsed() > EARLY || there.contains(from)).collect()).unwrap_or_default();
        for (from, slip, at) in slips { if at.elapsed() <= EARLY { self.slipped(link, &from, slip, true).await } }
        let early = self.den.as_mut().and_then(|den| den.early.take_if(|(from, _, at)| at.elapsed() > EARLY || lock(&self.state).roster.members.contains_key(from)));
        match early {
            Some((from, _, at)) if at.elapsed() > EARLY || self.on_air.is_none() => self.talk(link, Talk::Ally { to: from, step: Step::No }).await,
            Some((from, step, _)) => self.hear(link, &from, Talk::Ally { to: self.den.as_ref().map_or([0; 32], |den| den.squad.me.id()), step }, true).await,
            None => {}
        }
        let late = self.me.as_ref().and_then(|me| self.on_air.as_mut()?.bond.sweep(me));
        if let Some((id, said)) = late { self.bonded(link, id, said).await }
        self.send(link).await?;
        if self.shown.elapsed() >= SHOW {
            self.shown = Instant::now();
            self.welcome(link).await;
            self.announce();
        }
        Ok(())
    }

    /// A frame from the server. An error ends the module.
    async fn take(&mut self, link: &mut Line, kind: u8, body: &[u8]) -> Result<(), String> {
        match self.receive(link, kind, body).await {
            Err(Trouble::End(why)) => return Err(why),
            Err(Trouble::Behind) => {
                // Maybe a change got lost. Then the server has it, and gives it to us if we come back.
                let Some(den) = &mut self.den else { return Ok(()) };
                if den.behind.1.is_some_and(|at| at.elapsed() < BEHIND) { return Ok(()) }
                den.behind = (den.behind.0 + 1, Some(Instant::now()));
                if den.behind.0 > 3 {
                    return Err("The squad has a newer key that the server did not send. Join again with the code.".into());
                }
                self.lost(link);
            }
            Err(Trouble::Refused(Refused::Clock)) if !self.warned_about_clock => {
                self.warned_about_clock = true;
                (self.tell)(Event::ClocksDiffer);
            }
            _ => {}
        }
        Ok(())
    }

    async fn open(&self) -> Result<Link, Failure> {
        let link = Link::open(&self.plan.server).await;
        match &link {
            Ok(Link { about, .. }) | Err(Failure::OtherVersion(about @ Some(_))) => {
                self.hands_over.store(about.is_some_and(|about| about.can(fit::HAND_OVER)), Ordering::Relaxed);
                (self.tell)(Event::Met(*about));
            }
            Err(_) => {}
        }
        let link = link?;
        // Such a place would be gone again in a moment.
        if link.only_back && self.den.is_none() { return Err(Failure::Full) }
        Ok(link)
    }

    fn not_trusted(&self) -> String {
        format!("STOP. {} does not have the certificate that you trust. Nothing was sent. Ask its owner.", self.plan.server.address)
    }

    // ---- into the squad

    async fn enter(&mut self, link: &mut Line) -> Result<(), String> {
        let Some(open) = link else { return Err("The connection was lost.".into()) };
        let den = match &self.plan.entry {
            Entry::New => self.found(open, Session::new()).await?,
            Entry::Code { squad, secret } => self.knock(open, Session::new(), *squad, secret).await?,
            Entry::Back(_) => return self.back_in(link).await,
        };
        self.den = Some(den);
        Ok(())
    }

    /// Into the squad where the last module was.
    async fn back_in(&mut self, link: &mut Line) -> Result<(), String> {
        let (Some(open), Some(den)) = (link.as_mut(), &mut self.den) else { return Err("The squad is gone.".into()) };
        den.inside = false;
        den.resume(open).await.map_err(|_| "The connection was lost.")?;
        loop {
            let Some(open) = link.as_mut() else { return Err("The connection was lost.".into()) };
            match next(open).await? {
                (kind::JOINED, again) => return self.joined(link, again == [1]).await,
                (kind::NOBODY | kind::FULL, _) => return Err(OUT.into()),
                (kind, body) => self.take(link, kind, &body).await?,
            }
        }
    }

    fn place(&self, squad: Name) -> Place {
        Place { server: self.plan.server.fingerprint, squad }
    }

    async fn found(&self, link: &mut Link, me: Session) -> Result<Den, String> {
        let gone = |_| "The connection was lost.".to_string();
        link.enter(kind::FOUND, &me, &[0; 32], &[]).await.map_err(gone)?;
        match next(link).await? {
            (kind::FOUND, name) => {
                let name: Name = name.try_into().map_err(|_| "The server made no sense.")?;
                let squad = Squad::requiring(me, self.plan.needs).ok_or("The squad's key could not be made.")?;
                Ok(Den::new(squad, self.place(name), Secrets { version: 1, short: letters(), long: random() }, 0, 0))
            }
            (kind::FULL, _) => Err("The server is full.".into()),
            _ => Err("The server made no sense.".into()),
        }
    }

    async fn knock(&self, link: &mut Link, me: Session, name: Name, secret: &Secret) -> Result<Den, String> {
        let gone = |_| "The connection was lost.".to_string();
        let (knocking, first) = Knocking::start(self.place(name), me.id(), secret);
        link.enter(kind::KNOCK, &me, &room_of(&name), &first).await.map_err(gone)?;
        let new = Newcomer::new(me).ok_or("The squad's key could not be made.")?;
        let mut knocking = Some(knocking);
        let mut awaiting = None;
        loop {
            let (kind, body) = next(link).await?;
            let split = body.split_first_chunk::<32>();
            match (kind, split) {
                (kind::NOBODY, _) => return Err(format!("Squad {} was not found on this server, or nobody in it is connected.", String::from_utf8_lossy(&name))),
                (kind::FULL, _) => return Err("The squad is full, or too many people are joining. Try again in a moment.".into()),
                (kind::ANSWER, Some((member, [knock::COME, point @ ..]))) if knocking.is_some() => {
                    let (point, needs) = knock::needs(point);
                    self.agreed_to(needs)?;
                    let shown = knocking.take().and_then(|knocking| knocking.show(member, point, &new.package));
                    let (keys, second) = shown.ok_or("Invalid answer from the squad.")?;
                    link.write(kind::KNOCK, &[&second]).await.map_err(gone)?;
                    awaiting = Some((*member, keys));
                }
                (kind::ANSWER, Some((_, [knock::CLOSED]))) => return Err("This code is locked after too many wrong tries. Ask the squad for a new one.".into()),
                (kind::ANSWER, Some((_, [knock::BUSY]))) => return Err("Too many people are joining the squad. Try again in a moment.".into()),
                (kind::ANSWER, _) => return Err("Wrong or outdated code. Ask the squad for the newest one.".into()),
                (kind::WELCOME, Some((member, sealed))) => {
                    let Some((host, keys)) = &awaiting else { continue };
                    let entrance = keys.enter(sealed).filter(|_| host == member);
                    let entered = entrance.and_then(|Entrance { welcome, secrets, tried, count }| Some((new.enter(&welcome, member)?, secrets, tried, count)));
                    let (squad, secrets, tried, count) = entered.ok_or("The squad's key did not fit. Try again.")?;
                    // The server could have changed what was said at the door. This comes from the squad's own key.
                    self.agreed_to(squad.needs())?;
                    let mut den = Den::new(squad, self.place(name), secrets, tried, count);
                    den.arrivals.push(Arrival::new(den.squad.me.id()));
                    return Ok(den);
                }
                _ => {}
            }
        }
    }

    /// Nobody gets into a squad that requires more than they have agreed to. They are asked first, and then come again.
    fn agreed_to(&self, needs: Option<Needs>) -> Result<(), String> {
        let needs = needs.ok_or("This squad requires something that this version of Verseband does not know. Update it first.")?;
        if needs.within(self.plan.needs) { return Ok(()) }
        (self.tell)(Event::Needs(needs));
        Err(format!("This squad requires every member to share: {}.", needs.text()))
    }

    /// Which room the others on a net for everybody are in, and with which word it is entered.
    fn way(&self) -> u8 {
        if self.plan.net == Net::Stations { kind::TUNE } else { kind::JOIN }
    }

    /// Takes up what was before the connection was lost.
    async fn come_back(&self, link: &mut Link) -> std::io::Result<()> {
        match (&self.room, &self.den, &self.on_air) {
            (_, Some(den), _) => den.resume(link).await,
            (Some(room), _, Some(on_air)) => link.enter(self.way(), &on_air.session, room.room(), &[]).await,
            _ => Ok(()),
        }
    }

    /// Follows the shard and the place that the game says. They only decide what is shown: who is on another one stays.
    async fn tune(&mut self) {
        self.shard.look(&self.plan.server.fingerprint, &self.game).await;
        let mut state = lock(&self.state);
        (state.shard, state.place) = (self.shard.now().cloned(), share::place(&self.game));
    }

    // ---- orders

    /// Ends the transmission. The connection stays.
    async fn hush(&mut self, link: &mut Line) {
        self.no_bond();
        self.on_air = None;
        self.no_overtures();
        self.present.clear();
        self.fresh.clear();
        {
            let mut state = lock(&self.state);
            (state.me, state.session, state.roster) = (None, None, Roster::default());
        }
        if let Some(id) = self.den.as_mut().and_then(|den| den.ally.end(None)) {
            self.talk(link, Talk::Ally { to: id, step: Step::No }).await;
            self.sight(id, Sight::Over("You stopped transmitting."));
        }
        if self.den.is_some() {
            self.talk(link, Talk::Cut).await;
        } else if let Some(open) = link {
            if open.leave().await.is_err() { self.lost(link) }
        }
    }

    /// Off the air, because the game says nothing. The player agreed that this goes on if the game is back soon.
    async fn pause(&mut self, link: &mut Line) {
        self.hush(link).await;
        self.waits = Some(Instant::now() + share::RETURN);
        (self.tell)(Event::Paused);
        (self.tell)(Event::Group(self.board.snapshot()));
    }

    /// Goes on with a paused transmission as soon as that is possible, or ends it.
    async fn resume(&mut self, link: &mut Line) {
        let Some(until) = self.waits else { return };
        if self.orders.borrow().on_air(self.terms) != Some(self.done) { return } // `obey` comes next
        if Instant::now() >= until {
            self.waits = None;
            return (self.tell)(Event::GameOver);
        }
        if !share::has_signal(&self.game) || link.is_none() || self.den.as_ref().is_some_and(|den| !den.inside) { return }
        self.waits = None;
        (self.tell)(Event::Resumed);
        if let Err(why) = self.begin(link).await { (self.tell)(why) }
    }

    /// Begins or ends a transmission, if that is what the newest orders say.
    async fn obey(&mut self, link: &mut Line) {
        let wanted = self.orders.borrow_and_update().on_air(self.terms);
        if self.on_air.is_some() && wanted != Some(self.done) {
            self.hush(link).await;
            (self.tell)(Event::Cut);
            (self.tell)(Event::Group(self.board.snapshot()));
        }
        if self.waits.is_some() && wanted != Some(self.done) {
            self.waits = None;
            (self.tell)(Event::Cut);
        }
        let Some(number) = wanted.filter(|number| *number != self.done) else { return };
        if self.shard.is_busy() { return } // in a moment
        self.done = number;
        if let Err(why) = self.begin(link).await { (self.tell)(why) }
    }

    /// An error is what the player gets to know. Then nothing was sent.
    async fn begin(&mut self, link: &mut Line) -> Result<(), Event> {
        self.away = !share::has_game(&self.game);
        if self.away && self.plan.net.needs_game() { return Err(Event::NoGame) }
        let Some(open) = link else { return Err(Event::NotSent) };
        let session = match (&self.den, &self.room) {
            (Some(den), _) if den.inside => den.squad.me.clone(),
            (Some(_), _) => return Err(Event::NotSent),
            (_, Some(_)) => Session::new(),
            _ => return Err(Event::NotSent),
        };
        let way = self.way();
        if let Some(room) = &self.room {
            if open.enter(way, &session, room.room(), &[]).await.is_err() {
                self.lost(link);
                return Err(Event::NotSent);
            }
        }
        let number = self.den.as_ref().map_or(0, |den| den.number);
        let visit = (self.plan.net == Net::Stations).then(|| Visit::new(session.id(), Instant::now()));
        self.on_air = Some(OnAir { visit, overtures: Overtures::default(), bond: Bond::default(), early: Vec::new(), session, key: FriendKey::new(), salt: random(), slots: random(), number, shown: Words::default(), choice: None, stated: false, more: None, pace: Pace::default(), joined: self.den.is_some(), since: Instant::now(), drawers: Turns::default(), told: Sent::default(), answers: HashMap::new(), pressers: HashMap::new() });
        self.talk(link, Talk::Hello).await;
        if self.den.is_some() {
            let _ = self.send(link).await; // the next look would say the same trouble
        }
        Ok(())
    }

    /// What signatures and the friends' places belong to: the squad, or the net's room.
    fn here(&self) -> Option<Key> {
        self.den.as_ref().map(|den| den.squad.room()).or(self.room.as_ref().map(|room| *room.room()))
    }

    /// New places for the friends, and a new key to what is for them.
    fn mark(&self, on_air: &mut OnAir) {
        (on_air.key, on_air.salt, on_air.slots) = (FriendKey::new(), random(), random());
        if let (Some(circle), Some(room)) = (&self.ear.circle, self.here()) {
            on_air.slots = circle.slots(&on_air.key, &room, &on_air.session.id(), &on_air.salt, self.plan.net == Net::Iff);
        }
    }

    /// The server let us in. What it says from now on is about this visit. With `again` it was restarted, and
    /// puts the squad together from what its members have. The key is the same as before.
    async fn joined(&mut self, link: &mut Line, again: bool) -> Result<(), String> {
        let now = Instant::now();
        if again { (self.tell)(Event::Note("The server was restarted. The squad goes on, with the same code.".into())) }
        if let Some(on_air) = &mut self.on_air {
            on_air.joined = true;
            on_air.pace.greet(now);
            if let (Some(visit), Some(room), Some(open)) = (&mut on_air.visit, &self.room, link.as_mut()) {
                let hello = visit.enter(room, &on_air.session, now)?;
                if open.send(&hello).await.is_err() {
                    self.lost(link);
                    return Ok(());
                }
            }
        }
        if let Some(den) = &mut self.den {
            (den.inside, den.since, den.left) = (true, now, None);
            // All changes that we missed are here. If our own is not among them, it never will be.
            let mut left: Vec<Opening> = Vec::new();
            if let Some(pending) = den.pending.take() {
                den.squad.withdraw();
                left.extend(pending.newcomer.map(|shown| shown.opening));
            }
            left.extend(den.guests.drain().map(|(_, guest)| guest.opening));
            left.extend(den.welcome.drain(..).map(|shown| shown.opening));
            // Who was at our door has waited in vain. That was no wrong try.
            for _ in left.iter().filter(|opening| opening.short) { self.passed(link).await }
            // The others may have missed that we stopped.
            let talk = if self.on_air.is_some() { Talk::Hello } else { Talk::Cut };
            self.talk(link, talk).await;
        }
        self.send(link).await
    }

    /// Whether the player still wants this transmission.
    fn wanted(&self) -> bool {
        self.orders.borrow().on_air(self.terms) == Some(self.done)
    }

    fn catch_up(&mut self) {
        self.choose();
        if self.news.has_changed().unwrap_or(false) { self.know() }
    }

    /// What the player gives now. It can change while the module runs, see `Switch::adjust`.
    fn choice(&self) -> Choice {
        self.orders.borrow().choice(self.terms).map_or(self.plan.choice, |choice| choice.on(self.plan.net))
    }

    fn choose(&mut self) {
        let new = self.choice();
        if new == self.plan.choice { return }
        self.plan.choice = new;
        self.know(); // the standard is in some drawers
        if self.on_air.is_none() { (self.tell)(Event::Gives(new)) } // else it is true only after the next message
    }

    /// Sends what is due now. If nothing is, then at times only a sign that we are still here.
    async fn send(&mut self, link: &mut Line) -> Result<(), String> {
        // While `on_air` is in its place: a friend who is none any more needs a new key and new marks.
        self.catch_up();
        let wanted = self.wanted();
        let Some(mut on_air) = self.on_air.take_if(|on_air| on_air.joined && wanted) else { // if it was cut in this moment, `obey` comes next
            self.stay(link).await;
            return Ok(());
        };
        let mut done = self.transmit(link, &mut on_air).await;
        self.on_air = Some(on_air);
        if let Ok(true) = done {
            // That can take a while. A cut or another choice in the meantime counts already.
            self.catch_up();
            if let Some(mut on_air) = self.on_air.take_if(|_| self.orders.borrow().on_air(self.terms) == Some(self.done)) {
                done = self.give_more(link, &mut on_air).await;
                self.on_air = Some(on_air);
            }
        }
        if let Ok(true) = done {
            self.catch_up();
            if let Some(mut on_air) = self.on_air.take_if(|_| self.orders.borrow().on_air(self.terms) == Some(self.done)) {
                done = self.give(link, &mut on_air).await;
                self.on_air = Some(on_air);
            }
        }
        if !done? { self.lost(link) }
        self.stay(link).await;
        Ok(())
    }

    /// False if the connection is lost.
    async fn transmit(&mut self, link: &mut Line, on_air: &mut OnAir) -> Result<bool, String> {
        let Some(open) = link else { return Ok(true) };
        let (net, choice) = (self.plan.net, self.plan.choice);
        let words = now_words(&self.game, &self.plan, self.orders.borrow().intent);
        let mut words = words.steady(Some(&on_air.shown));
        let id = on_air.session.id();
        // On IFF the server can read what is not for friends, so there it goes with their part.
        let part = if net == Net::Iff { words.friends.as_mut() } else { Some(&mut words.all) };
        // The shard is still known for a while after the game has gone. The friends do not get it then.
        let there = share::has_game(&self.game);
        if let Some(part) = part { part.shard = self.shard.now().filter(|_| there).map(|shard| shard.mark(&id)) }
        let also = self.here().filter(|_| net != Net::Stations).and_then(|room| self.board.vouch(&room, &id));
        words.also = also.as_ref().map(|also| also.id);
        if net == Net::Tacnet { words.all.squad = self.orders.borrow().squad }
        let now = Instant::now();
        let news = if on_air.choice == Some(choice) { words.news(&on_air.shown, on_air.pace.ago(now).as_secs() as u32) } else { News::Urgent };
        let news = if self.den.as_ref().is_some_and(|den| den.signed) { News::Urgent } else { news };
        let due = on_air.pace.due(now, news);
        // Who has just tuned in needs our key, and before a message there may be a new one for all.
        if let Some(keys) = on_air.visit.as_mut().and_then(|visit| visit.serve(due != Due::Nothing, now)) {
            if open.write(kind::KEYS, &[&keys]).await.is_err() { return Ok(false) }
            if !self.wanted() || self.choice() != choice { return Ok(true) } // the words are from before
        }
        if due == Due::Nothing || self.den.as_ref().is_some_and(|den| !den.inside) {
            return Ok(true);
        }
        if due == Due::All && net != Net::Stations {
            self.mark(on_air);
            on_air.number += 1;
            let marks = Marks { number: on_air.number, time_ms: time_ms(), salt: on_air.salt, slots: on_air.slots };
            let sealed = self.seal(on_air, &Message::Marks(Box::new(marks)))?;
            if open.send(&sealed).await.is_err() { return Ok(false) }
            // Cut in the meantime, or for other friends: then it is not for these marks any more. With another
            // choice, these words are not what the player wants to say.
            if !self.wanted() || self.news.has_changed().unwrap_or(false) || self.choice() != choice { return Ok(true) }
        }
        on_air.number += 1;
        // On IFF the friends' part has it all, on the Tacnet only the handle.
        let (inside, outside) = if net == Net::Iff { (also, None) } else { (None, also) };
        let for_friends = match &words.friends {
            // How they are has no room here. It comes right after this. Without the game there is little else, and
            // it is for all friends, also those who get no more than this.
            Some(words) => on_air.key.seal(net, &id, on_air.number, &Beacon { status: words.status.filter(|_| !there), condition: None, ..words.clone() }, inside.as_ref(), choice)?,
            None => nothing_for_friends(net),
        };
        let time_ms = time_ms();
        let state = State { number: on_air.number, time_ms, mark: mark(&on_air.salt), for_friends, beacon: words.all.clone(), also: outside, signs: self.den.as_mut().map(|den| { den.signed = false; den.signs }).unwrap_or_default() };
        let sealed = self.seal(on_air, &Message::State(state))?;
        if open.send(&sealed).await.is_err() { return Ok(false) }
        on_air.pace.sent(now, due);
        let changed = words != on_air.shown;
        on_air.shown = words.clone();
        on_air.stated = true;
        if on_air.choice.replace(choice) != Some(choice) { (self.tell)(Event::Gives(choice)) }
        {
            let mut state = lock(&self.state);
            (state.me, state.session) = (Some((id, mine(&words))), Some(on_air.session.clone()).filter(|_| net == Net::Stations));
        }
        (self.tell)(Event::Sent { id, number: on_air.number, time_ms, words, changed, bytes: sealed.len() });
        Ok(true)
    }

    /// What all friends get who have no choice of their own, and what has no room in the state. False if the
    /// connection is lost.
    async fn give_more(&mut self, link: &mut Line, on_air: &mut OnAir) -> Result<bool, String> {
        let (Some(open), choice, stated) = (link, self.plan.choice, std::mem::take(&mut on_air.stated)) else { return Ok(true) };
        let Some(beacon) = on_air.shown.friends.as_ref().filter(|_| self.plan.net == Net::Iff && on_air.choice == Some(choice)) else { return Ok(true) };
        if !choice.has_more() || self.friends.iter().all(|friend| friend.gives.is_some()) { return Ok(true) }
        let (now, given) = (Instant::now(), Given::new(Set::standard(choice), beacon, now_all(&self.game).1));
        let due = stated || on_air.more.as_ref().is_some_and(|(at, before)| now.saturating_duration_since(*at) >= MORE && *before != given);
        if !due { return Ok(true) }
        let body = Zeroizing::new(drawers::write(&given, &beacon.callsign, None, &Lets::default())?);
        on_air.number += 1;
        let sealed = on_air.key.seal_drawer(&on_air.session.id(), on_air.number, &body)?;
        on_air.more = Some((now, given));
        let sealed = self.seal(on_air, &Message::Drawer(Drawer { number: on_air.number, time_ms: time_ms(), sealed }))?;
        Ok(open.send(&sealed).await.is_ok())
    }

    /// One friend with a choice of their own gets what is in their drawer. False if the connection is lost.
    async fn give(&mut self, link: &mut Line, on_air: &mut OnAir) -> Result<bool, String> {
        let (Some(open), Some(room), Net::Iff) = (link, self.here(), self.plan.net) else { return Ok(true) };
        let now = Instant::now();
        let mut heard: Vec<(Instant, (String, Key))> = lock(&self.state).roster.members.iter().filter(|(_, member)| !member.is_lost(now)).filter_map(|(id, member)| Some((member.since, (member.friend.clone()?, *id)))).collect();
        heard.sort_by_key(|(since, _)| std::cmp::Reverse(*since)); // only their newest visit counts
        let heard: Vec<(String, Key)> = heard.into_iter().map(|(_, who)| who).collect();
        let pressers = &on_air.pressers;
        on_air.answers.retain(|friend, _| pressers.get(friend).is_some_and(|from| heard.iter().any(|(_, id)| id == from)));
        let Some((friend, (set, lets))) = on_air.drawers.next(&self.friends, &heard, &on_air.answers, now) else { return Ok(true) };
        let id = on_air.session.id();
        let Some(key) = self.ear.circle.as_ref().and_then(|circle| circle.drawer_to(&friend.id, &room, &id)) else { return Ok(true) };
        let (beacon, values) = now_all(&self.game);
        // The player sets the status for all friends, so it is no part of what one of them gets.
        let shown = on_air.shown.friends.as_ref();
        let mut beacon = Beacon { intent: shown.and_then(|words| words.intent), shard: shown.and_then(|words| words.shard), ..set.only(beacon) };
        // Without the game nobody can press anything, and all friends are told that the player is not there.
        let lets = if share::has_game(&self.game) { lets } else {
            beacon.status = shown.and_then(|words| words.status);
            Lets { rights: Rights::default(), ..lets }
        };
        let also = self.board.vouch(&room, &id);
        let body = Zeroizing::new(drawers::write(&Given::new(set, &beacon, values), &self.plan.callsign, also.as_ref(), &lets)?);
        on_air.number += 1;
        if lets.rights.any() { on_air.told.add(friend.id, on_air.number, now) }
        let sealed = key.seal_drawer(&id, on_air.number, &body)?;
        let sealed = self.seal(on_air, &Message::Drawer(Drawer { number: on_air.number, time_ms: time_ms(), sealed }))?;
        Ok(open.send(&sealed).await.is_ok())
    }

    fn seal(&mut self, on_air: &mut OnAir, message: &Message) -> Result<Vec<u8>, String> {
        match (&mut self.den, &self.room) {
            (Some(den), _) => {
                (den.number, den.said) = (on_air.number, Instant::now());
                den.squad.seal(message)
            }
            (_, Some(room)) => match &mut on_air.visit {
                Some(visit) => visit.seal(room, &on_air.session, message),
                None => room.seal(&on_air.session, message),
            },
            _ => Err("There is no key.".into()),
        }
    }

    /// Who says nothing has to show at times that they are there: to the server, and in the squad with
    /// the key, because the server could claim it of anybody.
    async fn stay(&mut self, link: &mut Line) {
        if self.on_air.is_none() && self.den.as_ref().is_some_and(|den| den.said.elapsed() >= ALIVE) {
            self.talk(link, Talk::Alive).await;
        }
        let Some(open) = link else { return };
        if open.wrote.elapsed() >= QUIET && open.wait().await.is_err() { self.lost(link) }
    }

    fn lost(&mut self, link: &mut Line) {
        if link.take().is_none() { return }
        if let Some(on_air) = &mut self.on_air {
            on_air.joined = false;
        }
        if let Some(den) = &mut self.den {
            den.inside = false;
            den.left.get_or_insert(Instant::now());
            den.seats.clear();
        }
        self.opened = Instant::now();
        lock(&self.state).connected = false;
        (self.tell)(Event::Lost);
    }

    // ---- what comes from the server

    async fn receive(&mut self, link: &mut Line, kind: u8, body: &[u8]) -> Result<(), Trouble> {
        if let (kind::PAPER, Some(den)) = (kind, &mut self.den) {
            (den.paper, den.paper_count) = (body.to_vec(), den.count);
            return Ok(());
        }
        let Some((id, rest)) = body.split_first_chunk::<32>() else {
            // The only one without an id: our change does not count.
            if let (kind::STALE, Some(den), Ok(number)) = (kind, &mut self.den, body.try_into().map(u64::from_be_bytes)) {
                // `keep_house` tries it again, so that nobody can keep us busy with this.
                if let Some(pending) = den.pending.take_if(|pending| pending.number == number) {
                    den.squad.withdraw();
                    den.welcome.extend(pending.newcomer);
                }
            }
            return Ok(());
        };
        if self.den.is_some() {
            return self.receive_in_den(link, kind, id, rest).await;
        }
        // On a net for everybody. What still comes from the visit before belongs to nothing any more.
        let Some(on_air) = self.on_air.as_mut().filter(|on_air| on_air.joined) else { return Ok(()) };
        if *id == on_air.session.id() {
            return Ok(());
        }
        if let (Some(visit), kind::GONE | kind::AWAY) = (&mut on_air.visit, kind) {
            visit.left(id);
            on_air.early.retain(|(from, ..)| from != id);
            let bond = on_air.bond.end(Some(id));
            if let Some(step) = on_air.overtures.left(id) { self.overture(*id, step) }
            if bond.is_some() { self.sight(*id, Sight::Over("They are gone.")) }
        }
        let (Some(on_air), Some(group)) = (&mut self.on_air, &self.room) else { return Ok(()) };
        if let Some(slip) = on_air.visit.as_ref().filter(|_| kind == kind::KEYS).and_then(|visit| visit.read_slip(id, rest)) {
            let there = lock(&self.state).roster.members.contains_key(id);
            on_air.early.retain(|(from, ..)| from != id || !matches!(slip.note, overture::Note::Over));
            // They have only just come, and the player could not see who asks. The question waits for them.
            if !there && on_air.early.len() < 16 && matches!(slip.note, overture::Note::Ask(_) | overture::Note::Promise(..) | overture::Note::Old(_) | overture::Note::Befriend(_) | overture::Note::Part(0, _)) {
                on_air.early.push((*id, slip, Instant::now()));
                return Ok(());
            }
            self.slipped(link, id, slip, there).await;
            return Ok(());
        }
        match kind {
            kind::GONE => lock(&self.state).roster.left(id),
            kind::AWAY => lock(&self.state).roster.away(id),
            kind::MESSAGE | kind::KEYS => {
                let message = match &mut on_air.visit {
                    Some(visit) => {
                        if kind == kind::MESSAGE && rest.len() == SEALED_HELLO {
                            return if visit.meet(group, id, rest) { Ok(()) } else { Err(Refused::NotForUs.into()) };
                        }
                        match if kind == kind::KEYS { visit.take(group, id, rest) } else { visit.hear(group, id, rest) } {
                            Call::Message(message) => message,
                            Call::Early => return Ok(()),
                            Call::Bad => return Err(Refused::NotForUs.into()),
                        }
                    }
                    None => group.open(id, rest).ok_or(Refused::NotForUs)?,
                };
                let (added, pressed) = {
                    let mut state = lock(&self.state);
                    (state.roster.receive(message, group.room(), &self.ear, id, time_ms(), Instant::now())?, std::mem::take(&mut state.roster.pressed))
                };
                if added { on_air.pace.greet(soon(0)) }
                for pressed in pressed { self.at_our_controls(pressed) }
            }
            _ => {}
        }
        Ok(())
    }

    async fn receive_in_den(&mut self, link: &mut Line, kind: u8, id: &Key, rest: &[u8]) -> Result<(), Trouble> {
        let Some(den) = &mut self.den else { return Ok(()) };
        match kind {
            kind::HERE => { den.seats.insert(*id, true); }
            kind::AWAY => {
                den.seats.insert(*id, false);
                lock(&self.state).roster.away(id);
            }
            kind::GONE => {
                den.seats.remove(id);
                // They were at the door and went. They learned nothing from us, so it was no try.
                den.knocks.remove(id);
                let mut left = den.guests.remove(id).map(|guest| guest.opening);
                if let Some(at) = den.welcome.iter().position(|shown| shown.id == *id) {
                    left = den.welcome.remove(at).map(|shown| shown.opening);
                }
                if let Some(pending) = &mut den.pending {
                    left = pending.newcomer.take_if(|shown| shown.id == *id).map(|shown| shown.opening).or(left);
                }
                if left.is_some_and(|opening| opening.short) { self.passed(link).await }
                lock(&self.state).roster.left(id);
                self.ally_gone(id);
            }
            kind::MESSAGE => {
                let heard = den.squad.open(id, rest).map_err(|closed| if closed == Closed::Newer { Trouble::Behind } else { Refused::NotForUs.into() })?;
                den.behind.0 = 0;
                den.heard.insert(*id, Instant::now());
                match heard {
                    // Who does not transmit does not get to see the others.
                    Heard::Message(message) => if let Some(on_air) = &mut self.on_air {
                        // The next state of ours has it as well. Nobody sends one only for that.
                        if let Message::State(state) = &*message {
                            if den.signs.hear(state.signs) { lock(&self.state).signs = den.signs }
                        }
                        let added = lock(&self.state).roster.receive(*message, &den.squad.room(), &self.ear, id, time_ms(), Instant::now())?;
                        if added { on_air.pace.greet(soon(den.seats.len())) }
                    },
                    Heard::Talk(talk, newest) => self.hear(link, id, talk, newest).await,
                }
            }
            kind::CHANGE => {
                let read = || {
                    let (number, rest) = rest.split_first_chunk::<8>()?;
                    let (comes, rest) = rest.split_first_chunk::<32>()?;
                    let (count, rest) = rest.split_first()?;
                    let (gone, change) = rest.split_at_checked(usize::from(*count) * 32)?;
                    Some((u64::from_be_bytes(*number), About { comes: Some(comes).filter(|id| **id != [0; 32]), gone: gone.as_chunks::<32>().0 }, change))
                };
                let (number, about, change) = read().ok_or(Refused::NotForUs)?;
                self.changed(link, id, number, about, change).await?;
            }
            kind::LEAD => {
                let before = den.lead.replace(*id);
                // The server may have been restarted, or somebody has come. If nothing is new to it, it says nothing.
                if den.has_news() { den.movers_due.get_or_insert(Instant::now() + Duration::from_secs(1)); }
                lock(&self.state).lead = Some(*id);
                if before.is_some_and(|before| before != *id) {
                    let mine = den.is_mine();
                    (self.tell)(Event::Note(if mine { "You are the squad leader now and can remove others.".into() } else { format!("{} leads the squad now.", self.name(id).unwrap_or_else(|| "Another member".into())) }));
                }
            }
            kind::TAKE => self.taken_out(link, id, rest.as_chunks::<32>().0).await?,
            kind::KNOCK => self.answer_door(link, id, rest).await,
            _ => {}
        }
        Ok(())
    }

    /// Who leads has taken these out. They have no place any more, and with the next change no key.
    async fn taken_out(&mut self, link: &mut Line, who: &Key, whom: &[Key]) -> Result<(), Trouble> {
        let name = self.name(who).unwrap_or_else(|| "A member".into());
        let names: Vec<String> = whom.iter().map(|id| self.name(id).unwrap_or_else(|| "a member who did not transmit".into())).collect();
        let Some(den) = &mut self.den else { return Ok(()) };
        let me = den.squad.me.id();
        if whom.contains(&me) {
            // Only who leads can close it, so that much is known even of somebody who did not transmit.
            let closer = if name == "A member" { "The leader" } else { &name };
            return Err(Trouble::End(if den.closing { format!("{closer}{CLOSED_BY}") } else { format!("{name} removed you from the squad. The old code no longer works.") }));
        }
        let ours = *who == me;
        if ours && den.closing { return Err(Trouble::End(CLOSED.into())) }
        let who = if ours { "You".into() } else { name };
        for (id, whom) in whom.iter().zip(names) {
            if let Some(den) = &mut self.den {
                den.seats.remove(id);
                // Who did it also makes the new key. The others only do it if that does not happen.
                if ours { den.strays.insert(*id, Instant::now()); }
            }
            (self.tell)(Event::Note(format!("{who} removed {whom} from the squad.")));
            self.ally_gone(id);
            lock(&self.state).roster.left(id);
        }
        self.change(link).await;
        Ok(())
    }

    /// The next change of the squad's key.
    async fn changed(&mut self, link: &mut Line, from: &Key, number: u64, about: About<'_>, change: &[u8]) -> Result<(), Trouble> {
        let who = self.name(from);
        let Some(den) = &mut self.den else { return Ok(()) };
        if number < den.count { return Ok(()) } // we have it already
        if number > den.count { return Err(Trouble::Behind) }
        let mine = *from == den.squad.me.id();
        let ours = mine && den.pending.as_ref().is_some_and(|pending| pending.number == number);
        if mine && !ours {
            return Err(Trouble::End("The squad's key is no longer valid. Join again with the code.".into()));
        }
        let done = if ours { den.squad.accepted() } else { den.squad.follow(from, change, about) };
        den.count += 1;
        let mut newcomer = den.pending.take().and_then(|pending| pending.newcomer);
        let Some(Change { came, went, out }) = done else {
            den.welcome.extend(newcomer);
            let who = who.unwrap_or_else(|| "Somebody".into());
            (self.tell)(Event::Note(format!("{who} sent an invalid key change. It was ignored.")));
            return Ok(());
        };
        if out { return Err(Trouble::End(OUT.into())) }
        let now = Instant::now();
        den.changed = Some(now);
        if ours { den.renew = next_renewal() }
        den.heard.extend(came.iter().map(|id| (*id, now)));
        den.arrivals.retain(|known| !came.contains(&known.id) && !went.contains(&known.id));
        den.arrivals.extend(came.iter().map(|id| Arrival::new(*id)));
        den.movers.retain(|id| !went.contains(id));
        for id in &went {
            den.strays.remove(id);
            den.heard.remove(id);
        }
        if let Some(shown) = newcomer.take_if(|_| ours) {
            if shown.opening.short { self.passed(link).await }
        }
        for id in &went {
            self.ally_gone(id);
            lock(&self.state).roster.left(id);
        }
        came.iter().for_each(|_| (self.tell)(Event::Entered));
        if went.is_empty() {
            // Somebody else's change came first, so our newcomer still waits at the door.
            if let (Some(shown), Some(den)) = (newcomer, &mut self.den) { den.welcome.push_front(shown) }
        } else {
            self.new_door(link, newcomer).await;
        }
        self.change(link).await;
        Ok(())
    }

    // ---- the door of the squad

    /// Who has gone knows the old code. The new one follows from the new key, so all have the same.
    async fn new_door(&mut self, link: &mut Line, newcomer: Option<Shown>) {
        let Some(den) = &mut self.den else { return };
        let Some(secrets) = den.squad.door(den.secrets.version.saturating_add(1)) else { return };
        (den.secrets, den.tried, den.tally, den.correct) = (secrets, 0, Tally::default(), None);
        let mut waiting: Vec<Key> = newcomer.into_iter().chain(den.welcome.drain(..)).map(|shown| shown.id).collect();
        waiting.extend(den.guests.drain().map(|(id, _)| id));
        self.show_door();
        for id in waiting { self.reply(link, &id, knock::WRONG, &[]).await }
    }

    fn show_door(&self) {
        let Some(den) = &self.den else { return };
        let invite = Code::Invite(self.plan.server.clone(), den.name, den.secrets.long, None, den.squad.needs().unwrap_or_default()).write();
        (self.tell)(Event::Door { code: short_text(&den.name, &den.secrets.short), invite, closed: den.tried >= TRIES });
    }

    async fn talk(&mut self, link: &mut Line, talk: Talk) {
        let (Some(open), Some(den)) = (link.as_mut(), self.den.as_mut().filter(|den| den.inside)) else { return };
        let Ok(sealed) = den.squad.talk(&talk) else { return };
        den.said = Instant::now();
        if open.send(&sealed).await.is_err() { self.lost(link) }
    }

    fn count(&mut self, by: i8) {
        let Some(den) = &mut self.den else { return };
        let before = den.tried >= TRIES;
        den.tried = den.tried.saturating_add_signed(by);
        if before != (den.tried >= TRIES) { self.show_door() }
    }

    async fn passed(&mut self, link: &mut Line) {
        self.count(-1);
        self.tally(link, |tally| tally.passed = tally.passed.saturating_add(1)).await;
    }

    async fn tally(&mut self, link: &mut Line, add: impl FnOnce(&mut Tally)) {
        if let Some(den) = &mut self.den { add(&mut den.tally) }
        self.tell_tally(link).await;
    }

    async fn tell_tally(&mut self, link: &mut Line) {
        let Some(den) = self.den.as_mut().filter(|den| den.inside && den.tally != Tally::default() && den.tallied.elapsed() >= Duration::from_secs(1)) else { return };
        den.tallied = Instant::now();
        let tally = std::mem::take(&mut den.tally);
        self.talk(link, Talk::Tally(tally)).await;
    }

    async fn reply(&mut self, link: &mut Line, to: &Key, what: u8, more: &[u8]) {
        let Some(open) = link else { return };
        if open.write(kind::ANSWER, &[to, &[what], more]).await.is_err() { self.lost(link) }
    }

    /// Somebody wants to come in, and it is our turn.
    async fn answer_door(&mut self, link: &mut Line, id: &Key, body: &[u8]) {
        let Some(den) = &mut self.den else { return };
        if den.knocks.len() >= 4096 { den.knocks.clear() }
        let knocks = den.knocks.entry(*id).or_default();
        *knocks = knocks.saturating_add(1);
        if *knocks > 2 { return }
        let Some(guest) = den.guests.remove(id) else {
            let short = Opening::is_short(body);
            if short == Some(true) && den.tried >= TRIES {
                return self.reply(link, id, knock::CLOSED, &[]).await;
            }
            let me = den.squad.me.id();
            let Some((opening, point)) = Opening::answer(&den.place, &me, id, &den.secrets, body) else { return self.reply(link, id, knock::WRONG, &[]).await };
            den.guests.insert(*id, Guest { opening, since: Instant::now() });
            let point = knock::and_needs(point, den.squad.needs().unwrap_or_default());
            if short == Some(true) {
                // First it counts, so that nobody gets more guesses by trying at many members at once.
                self.count(1);
                self.tally(link, |tally| tally.tried = tally.tried.saturating_add(1)).await;
            }
            return self.reply(link, id, knock::COME, &point).await;
        };
        match guest.opening.check(body) {
            Some(package) => {
                den.welcome.push_back(Shown { id: *id, opening: guest.opening, package });
                self.change(link).await;
            }
            None => {
                (self.tell)(Event::Wrong);
                self.tally(link, |tally| tally.wrong = tally.wrong.saturating_add(1)).await;
                self.reply(link, id, knock::WRONG, &[]).await;
            }
        }
    }

    /// Makes the next change of the key, if there is one to make: takes it from those who are gone, lets
    /// somebody in, or only makes a new one, so that a stolen key is not good for ever.
    async fn change(&mut self, link: &mut Line) {
        let (Some(open), Some(den)) = (link.as_mut(), self.den.as_mut().filter(|den| den.inside && den.pending.is_none())) else { return };
        let (number, now, members) = (den.count, Instant::now(), den.squad.members());
        den.strays.retain(|id, _| members.contains(id) && !den.seats.contains_key(id));
        let gone: Vec<Key> = den.strays.iter().filter(|(_, due)| **due <= now).map(|(id, _)| *id).collect();
        // It is pending before it is on the way, as this can end at any moment.
        let sent = if !gone.is_empty() {
            let Some(change) = den.squad.remove(&gone) else { return den.strays.clear() };
            den.pending = Some(Pending { number, newcomer: None });
            open.change(number, None, &change, &gone.concat()).await
        } else if let Some(shown) = den.welcome.pop_front() {
            let Some((change, welcome)) = den.squad.add(&shown.id, &shown.package) else { return self.reply(link, &shown.id, knock::WRONG, &[]).await };
            let entrance = Entrance { welcome, secrets: den.secrets.clone(), tried: den.tried.saturating_sub(u8::from(shown.opening.short)), count: number + 1 };
            let (id, way_in) = (shown.id, shown.opening.let_in(&entrance));
            den.pending = Some(Pending { number, newcomer: Some(shown) });
            open.change(number, Some(&id), &change, &way_in).await
        } else if den.renew <= now && members.len() > 1 {
            let Some(change) = den.squad.renew() else { return den.renew = next_renewal() };
            den.pending = Some(Pending { number, newcomer: None });
            open.change(number, None, &change, &[]).await
        } else {
            return;
        };
        if sent.is_err() { self.lost(link) }
    }

    /// What has to be done from time to time.
    async fn keep_house(&mut self, link: &mut Line) {
        // After a pause of the whole computer, nobody has had the time to be heard.
        let paused = self.kept.elapsed() > Duration::from_secs(30);
        let (Some(den), true) = (self.den.as_mut().filter(|den| den.inside), link.is_some()) else { return };
        let (now, me) = (Instant::now(), den.squad.me.id());
        if paused { den.since = now }
        if den.changed.is_some_and(|at| at.elapsed() >= PAST) {
            den.changed = None;
            den.squad.forget_past();
        }
        let (members, rank) = (den.squad.members(), den.rank());
        for id in members.iter().filter(|id| **id != me && !den.seats.contains_key(*id)) {
            den.strays.entry(*id).or_insert(now + Duration::from_secs(1) + Duration::from_secs(4) * rank);
        }
        // The server says of these that they are here, but they do not show it.
        let since = den.since;
        let quiet = |id: &Key, time| *id != me && den.seats.contains_key(id) && since.elapsed() >= GRACE && den.heard.get(id).copied().unwrap_or(since).elapsed() >= time;
        // And these have a place, but whoever let them in did not give them the key.
        let ghosts = den.seats.keys().filter(|id| **id != me && !members.contains(id));
        let out: Vec<Key> = if den.is_mine() { members.iter().filter(|id| quiet(id, DEAD)).chain(ghosts).copied().collect() } else { Vec::new() };
        let doubts: HashSet<Key> = members.iter().filter(|id| quiet(id, DEAD + DOUBT)).copied().collect();
        let told = std::mem::replace(&mut den.doubts, doubts.clone());
        let old: Vec<Key> = den.guests.iter().filter(|(_, guest)| guest.since.elapsed() > 2 * DOOR).map(|(id, _)| *id).collect();
        let vain = old.iter().filter_map(|id| den.guests.remove(id)).filter(|guest| guest.opening.short).count();
        let repeat = members.len() > 1 && (rank == 0 && den.repeated.elapsed() >= REPEAT || den.correct.is_some_and(|at| at <= now));
        if repeat { (den.repeated, den.correct) = (now, None) }
        let movers = den.is_mine() && den.movers_due.is_some_and(|at| at <= now);
        let late = den.ally.late();
        let again = self.me.as_ref().and_then(|me| den.ally.again(me));
        for _ in 0..vain { self.passed(link).await }
        self.take_out(link, &out).await;
        for id in doubts.difference(&told) {
            let name = self.name(id).unwrap_or_else(|| "A member who does not transmit".into());
            (self.tell)(Event::Note(format!("{name} has not responded for minutes, but the server lists them as online. They may still be able to read messages. To be safe, start a new squad.")));
        }
        if let Some(id) = late {
            self.talk(link, Talk::Ally { to: id, step: Step::No }).await;
            self.sight(id, Sight::Over("There was no answer for two minutes."));
        }
        if let Some((to, steps)) = again {
            for step in steps { self.talk(link, Talk::Ally { to, step }).await }
        }
        if repeat { self.tell_door(link).await }
        if movers { self.tell_movers(link).await }
        self.change(link).await;
    }

    /// Says who came in, and who has invited them. The squad hears that from whoever did it. Who came with a code that
    /// somebody passed on has nobody, as no program knows that.
    async fn welcome(&mut self, link: &mut Line) {
        let Some(den) = self.den.as_mut().filter(|den| den.inside && link.is_some()) else { return };
        den.arrivals.retain(|one| one.at.elapsed() < ARRIVED);
        den.brings.retain(|(_, at)| at.elapsed() < ARRIVED);
        if self.on_air.is_none() || den.arrivals.iter().all(|one| one.told && (one.told_by || one.by.is_none() && den.brings.is_empty())) { return }
        let me = den.squad.me.id();
        let mut brought = Vec::new();
        {
            let state = lock(&self.state);
            for one in den.arrivals.iter_mut().filter(|one| one.by.is_none() && one.id != me) {
                // Their two ids are theirs for sure: they have signed for it.
                let also = state.roster.members.get(&one.id).and_then(|member| member.also);
                let Some(at) = den.brings.iter().position(|(id, _)| also == Some(*id)) else { continue };
                den.brings.remove(at);
                one.by = Some(me);
                brought.push(one.id);
            }
        }
        let person = |id: &Key, since: Instant| if *id == me { Some(Who::You) } else {
            self.board.person(id).map(|(id, name)| Who::One(id, name)).or_else(|| (since.elapsed() >= NAMELESS).then_some(Who::Somebody))
        };
        let mut news = Vec::new();
        for one in den.arrivals.iter_mut().filter(|one| !one.told || one.by.is_some() && !one.told_by) {
            let Some(who) = person(&one.id, one.at) else { continue };
            let by = one.by.and_then(|by| person(&by, one.at));
            if one.told && by.is_none() { continue }
            (one.told, one.told_by) = (true, by.is_some());
            news.push(Event::Joined { who, by });
        }
        news.into_iter().for_each(|event| (self.tell)(event));
        for who in brought { self.talk(link, Talk::Brought { who }).await }
    }

    /// Who may move others now. The player hears of it if it is about them.
    fn movers(&mut self, movers: Vec<Key>) {
        let Some(den) = &mut self.den else { return };
        if movers == den.movers { return }
        let me = den.squad.me.id();
        let (before, now, mine) = (den.movers.contains(&me), movers.contains(&me), den.is_mine());
        den.movers = movers.clone();
        lock(&self.state).movers = movers;
        if before != now && !mine { (self.tell)(Event::Note(if now { "You are an officer now. You can invite strangers, assign others to squads and set the rally point.".into() } else { "You are no longer an officer.".into() })) }
        (self.tell)(Event::Group(self.board.snapshot()));
    }

    async fn tell_movers(&mut self, link: &mut Line) {
        let Some(den) = &mut self.den else { return };
        den.movers_due = None;
        let of = den.movers.iter().map(|id| BASE64URL_NOPAD.encode(id)).collect();
        let me = den.squad.me.id();
        self.talk(link, Talk::Movers { of }).await;
        self.line_up(link, me).await;
        self.tell_rally(link).await;
    }

    async fn tell_rally(&mut self, link: &mut Line) {
        let Some(rally) = self.den.as_ref().map(|den| den.rally).filter(|rally| *rally != Rally::default()) else { return };
        self.talk(link, Talk::Rally { version: rally.version(), at: rally.at().map(str::to_string) }).await;
    }

    fn rally(&mut self, by: &str) {
        let Some(den) = &self.den else { return };
        lock(&self.state).rally = den.rally;
        let place = den.rally.at().and_then(|at| at.split_once(',')).map(|(_, name)| name);
        (self.tell)(Event::Note(match place { Some(place) => format!("{by} set the rally point: {place}."), None => format!("{by} removed the rally point.") }));
        (self.tell)(Event::Group(self.board.snapshot()));
    }

    /// Tells the server who leads from now on, and who comes next: those who may put others into squads.
    async fn line_up(&mut self, link: &mut Line, lead: Key) {
        let Some(den) = self.den.as_ref().filter(|den| den.inside && den.is_mine() && self.hands_over.load(Ordering::Relaxed)) else { return };
        let Some(open) = link else { return };
        if open.write(kind::LEAD, &[&lead, den.movers.as_flattened()]).await.is_err() { self.lost(link) }
    }

    async fn tell_door(&mut self, link: &mut Line) {
        let Some(den) = &self.den else { return };
        let talk = Talk::Door { secrets: den.secrets.clone(), tried: den.tried };
        self.talk(link, talk).await;
    }

    // ---- what members say to each other, and what the player wants

    async fn hear(&mut self, link: &mut Line, from: &Key, talk: Talk, newest: bool) {
        let Some(den) = &mut self.den else { return };
        match talk {
            Talk::Cut => {
                lock(&self.state).roster.left(from);
                self.ally_gone(from);
            }
            Talk::Alive => {}
            Talk::Hello => {
                if den.has_news() { den.movers_due.get_or_insert(Instant::now() + Duration::from_secs(1)); }
                if let Some(on_air) = &mut self.on_air { on_air.pace.greet(soon(den.seats.len())) }
            }
            // What was said before the last change is about the code before it.
            Talk::Door { .. } | Talk::Tally(_) if !newest => {}
            Talk::Door { secrets, tried } => {
                if secrets.replace(&den.secrets) {
                    (den.secrets, den.tried, den.correct, den.repeated) = (secrets, tried, None, Instant::now());
                    self.show_door();
                } else if secrets == den.secrets {
                    (den.correct, den.repeated) = (None, Instant::now());
                    let more = tried.saturating_sub(den.tried).min(i8::MAX as u8) as i8;
                    self.count(more);
                } else {
                    den.correct.get_or_insert(Instant::now() + Duration::from_secs(2) * den.rank());
                }
            }
            Talk::Tally(Tally { tried, passed, wrong }) => {
                self.count((i16::from(tried) - i16::from(passed)).clamp(-100, 100) as i8);
                (0..wrong.min(TRIES)).for_each(|_| (self.tell)(Event::Wrong));
            }
            // Those who do not lead cannot do it, whatever their program says.
            Talk::Movers { of } => if den.lead == Some(*from) {
                let of = of.iter().take(squad::MOVERS).filter_map(|id| BASE64URL_NOPAD.decode(id.as_bytes()).ok()?.try_into().ok()).collect();
                self.movers(of);
            },
            Talk::Rally { version, at } => if den.may_move(from) {
                let Some(rally) = Rally::read(version, at.as_deref()) else { return };
                let before = den.rally.at();
                if den.rally.hear(rally) && before != den.rally.at() {
                    let by = self.name(from).unwrap_or_else(|| "The leader".into());
                    self.rally(&by);
                }
            },
            Talk::Closing => if den.lead == Some(*from) { den.closing = true },
            Talk::Move { to, squad } => if den.may_move(from) && to.contains(&squad::short(&den.squad.me.id())) {
                let by = self.name(from).unwrap_or_else(|| "The leader".into());
                (self.tell)(Event::Moved { squad, by });
            },
            // Only about somebody who has just come, and the first one counts.
            Talk::Brought { who } => if who != *from {
                if let Some(one) = den.arrivals.iter_mut().find(|one| one.id == who && one.by.is_none()) { one.by = Some(*from) }
            },
            Talk::Ally { to, step } => {
                let me = den.squad.me.id();
                if to != me { return }
                let known = self.on_air.is_some() && lock(&self.state).roster.members.contains_key(from);
                let Some(mine) = self.me.as_ref().filter(|_| known) else {
                    if matches!(step, Step::No) { den.early.take_if(|(who, ..)| who == from); }
                    if matches!(step, Step::Ask { .. }) {
                        // They have only just come. The question waits for them.
                        if self.on_air.is_some() && self.me.is_some() && den.early.is_none() { den.early = Some((*from, step, Instant::now())) }
                        else { self.talk(link, Talk::Ally { to: *from, step: Step::No }).await }
                    }
                    return;
                };
                let said = den.ally.hear(mine, &me, from, step);
                self.said(link, *from, said).await;
            }
        }
    }

    /// A friend has pressed. What is late, meant for another transmission or not allowed goes no further. The
    /// server, which could keep a message or bring it twice, cannot make a press out of it.
    fn at_our_controls(&mut self, Pressed { friend, from, number, slip }: Pressed) {
        self.catch_up();
        if !self.hands || !self.wanted() || !share::has_signal(&self.game) { return }
        let rights = self.friends.iter().find(|known| known.id == friend).map_or_else(Rights::default, |known| known.lets);
        let Some(on_air) = self.on_air.as_mut().filter(|on_air| on_air.joined && slip.to == on_air.session.id()) else { return };
        let late = !on_air.told.is_new(&friend, &slip, Instant::now());
        let refused = rights.of(slip.press) == Right::Off;
        on_air.pressers.insert(friend, from);
        if late || refused {
            on_air.answers.insert(friend, (number, if refused { Outcome::Refused } else { Outcome::Late }));
        } else {
            (self.tell)(Event::Hand { friend, press: slip.press, number, at: Instant::now() });
        }
    }

    /// Our own press at the controls of a friend, if they have just said that we may. It goes out once.
    async fn press(&mut self, link: &mut Line, name: &str, press: Press) -> Option<u64> {
        if !self.hands || !self.wanted() { return None }
        let now = Instant::now();
        let (to, drawer, held) = {
            let state = lock(&self.state);
            let there = state.roster.members.iter().filter(|(_, member)| member.friend.as_deref() == Some(name) && !member.is_lost(now));
            let (id, member) = there.max_by_key(|(_, member)| member.since)?;
            let gift = member.gift.as_ref().filter(|gift| gift.own && gift.lets.rights.of(press) != Right::Off)?;
            (*id, gift.number, now.saturating_duration_since(gift.at))
        };
        let friend = self.friends.iter().find(|friend| friend.name == name)?.id;
        let (open, room) = (link.as_mut()?, self.here()?);
        let mut on_air = self.on_air.take_if(|on_air| on_air.joined)?;
        on_air.number += 1;
        let (id, number) = (on_air.session.id(), on_air.number);
        let sealed = self.ear.circle.as_ref().and_then(|circle| circle.drawer_to(&friend, &room, &id)).and_then(|key| key.seal_drawer(&id, number, &Slip { to, drawer, held, press }.write()).ok());
        let sealed = sealed.and_then(|sealed| self.seal(&mut on_air, &Message::Drawer(Drawer { number, time_ms: time_ms(), sealed })).ok());
        self.on_air = Some(on_air);
        if open.send(&sealed?).await.is_err() {
            self.lost(link);
            return None;
        }
        Some(number)
    }

    async fn act(&mut self, link: &mut Line, act: Act) {
        match act {
            Act::Press { name, press, at } => {
                let number = if at.elapsed() < STALE { self.press(link, &name, press).await } else { None };
                return (self.tell)(Event::Pressed { name, press, number });
            }
            Act::Handled { friend, number, outcome } => {
                if let Some(on_air) = &mut self.on_air { on_air.answers.insert(friend, (number, outcome)); }
                return;
            }
            Act::Overture(id, wish) => {
                if link.is_none() { return self.overture(id, overture::Step::Over("Server not reached. Nothing was sent.")) }
                let handle = now_all(&self.game).0.handle.as_deref().and_then(overture::tidy);
                let Some(on_air) = self.on_air.as_mut().filter(|on_air| on_air.joined && on_air.visit.is_some()) else { return self.overture(id, overture::Step::Over("Your uplink to strangers is not on.")) };
                let done = on_air.overtures.wish(&on_air.session.id(), id, wish, handle, time_ms(), Instant::now());
                return self.overtured(link, id, done).await;
            }
            Act::Ally(id) if self.plan.net == Net::Stations => {
                if let Some(why) = self.no_friend(&id, false) { return self.sight(id, Sight::Over(why)) }
                let Some(handle) = self.handle() else { return };
                let Some(on_air) = self.on_air.as_mut().filter(|on_air| on_air.joined && link.is_some()) else { return self.sight(id, Sight::Over("Server not reached. Nothing was sent.")) };
                let said = on_air.bond.ask(&mut on_air.overtures, &on_air.session.id(), id, handle, time_ms(), Instant::now());
                return self.bonded(link, id, said).await;
            }
            Act::Answer(id, yes, number) if self.plan.net == Net::Stations => {
                let handle = self.handle();
                let (Some(on_air), Some(mine)) = (&mut self.on_air, &self.me) else { return };
                let full = yes && number.is_none() && self.friends.len() >= MAX_FRIENDS;
                let said = on_air.bond.answer(&mut on_air.overtures, mine, &id, yes && !full, number.as_deref(), handle);
                self.bonded(link, id, said).await;
                if full { self.sight(id, Sight::Over(NO_ROOM)) }
                return;
            }
            _ => {}
        }
        let Some(den) = &mut self.den else { return };
        // `close` does it, as soon as there is a connection and the server has said who leads.
        if matches!(act, Act::Close) && (den.is_mine() || den.lead.is_none()) { (den.closing, den.closes) = (true, Some(Instant::now())) }
        if link.is_none() || !den.inside { return }
        match act {
            Act::NewCode => {
                den.secrets = Secrets { version: den.secrets.version.saturating_add(1), short: letters(), long: random() };
                den.tried = 0;
                self.show_door();
                self.tell_door(link).await;
            }
            Act::Ally(id) => {
                let there = lock(&self.state).roster.members.get(&id).is_some_and(|member| member.friend.is_none() && !member.is_lost(Instant::now()));
                if !there || self.on_air.is_none() || self.me.is_none() { return }
                if let Some(why) = self.no_friend(&id, true) { return self.sight(id, Sight::Over(why)) }
                let Some(den) = &mut self.den else { return };
                let said = den.ally.ask(&den.squad.me.id(), id);
                self.said(link, id, said).await;
            }
            Act::Remove(id) => self.take_out(link, &[id]).await,
            Act::Sign(squad, kind) => if den.is_mine() || self.orders.borrow().squad == Some(squad) {
                den.signs.set(squad, kind);
                den.signed = true;
                lock(&self.state).signs = den.signs;
                (self.tell)(Event::Group(self.board.snapshot()));
            },
            Act::Move(ids, squad) => {
                let me = den.squad.me.id();
                let ids: Vec<String> = den.squad.members().iter().filter(|id| **id != me && ids.contains(id)).map(squad::short).collect();
                if den.may_move(&me) {
                    for to in ids.chunks(squad::BATCH) { self.talk(link, Talk::Move { to: to.to_vec(), squad }).await }
                }
            }
            Act::Lead(id) => self.line_up(link, id).await,
            Act::Rally(at) => if den.may_move(&den.squad.me.id()) && den.rally.at() != at {
                den.rally.set(at);
                self.rally("You");
                self.tell_rally(link).await;
            },
            Act::Brings(id) => den.brings.push((id, Instant::now())),
            Act::Allow(id, yes) => if den.is_mine() && id != den.squad.me.id() && den.squad.members().contains(&id) {
                let mut movers: Vec<Key> = den.movers.iter().filter(|known| **known != id).copied().collect();
                if yes && movers.len() < squad::MOVERS { movers.push(id) }
                self.movers(movers);
                self.tell_movers(link).await;
            },
            Act::RemoveSilent => if self.on_air.is_some() {
                let quiet = den.quiet(|id| lock(&self.state).roster.members.contains_key(id)).0;
                self.take_out(link, &quiet).await;
            },
            Act::Answer(id, yes, number) => {
                let why = if yes && den.ally.with() == Some(id) && den.ally.is_question() { self.no_friend(&id, true) } else { None };
                let (Some(mine), Some(den)) = (&self.me, &mut self.den) else { return };
                let (steps, sight) = den.ally.answer(mine, &id, yes && why.is_none(), number.as_deref());
                self.said(link, id, (steps, why.map(Sight::Over).or(sight))).await;
            }
            Act::Press { .. } | Act::Handled { .. } | Act::Overture(..) | Act::Close => {} // see above
        }
    }

    /// Asks the server to take the places from these. It does so only for who leads, and then tells all.
    async fn take_out(&mut self, link: &mut Line, ids: &[Key]) {
        let Some(open) = link.as_mut().filter(|_| !ids.is_empty() && self.den.as_ref().is_some_and(|den| den.inside && den.is_mine())) else { return };
        if open.write(kind::TAKE, &[ids.as_flattened()]).await.is_err() { self.lost(link) }
    }

    /// Closes the squad if the player wants that. The connection can end at any moment, and the order with it. So it is
    /// said again until nobody else has a place any more.
    async fn close(&mut self, link: &mut Line) -> Result<(), String> {
        let now = Instant::now();
        let Some(den) = self.den.as_mut().filter(|den| den.inside && den.lead.is_some() && den.closes.is_some_and(|at| at <= now)) else { return Ok(()) };
        if !den.is_mine() {
            (den.closing, den.closes) = (false, None);
            return Ok(());
        }
        let me = den.squad.me.id();
        // Right after we came in, the server has not told us yet who else is there.
        if den.since.elapsed() >= Duration::from_secs(1) && den.seats.keys().all(|id| *id == me) { return Err(CLOSED.into()) }
        den.closes = Some(now + CLOSES);
        let others: Vec<Key> = den.squad.members().into_iter().chain(den.seats.keys().copied()).filter(|id| *id != me).collect::<HashSet<_>>().into_iter().collect();
        self.talk(link, Talk::Closing).await;
        self.take_out(link, &others).await;
        Ok(())
    }

    async fn said(&mut self, link: &mut Line, with: Key, (steps, sight): (Vec<Step>, Option<Sight>)) {
        for step in steps {
            self.talk(link, Talk::Ally { to: with, step }).await;
        }
        if let Some(sight) = sight { self.sighted(with, sight) }
    }

    /// A stranger said this to us, about a squad or about being friends.
    async fn slipped(&mut self, link: &mut Line, id: &Key, slip: overture::Slip, there: bool) {
        let (ears, now) = (there && !self.board.is_muted(id), Instant::now());
        let Some(on_air) = &mut self.on_air else { return };
        if let Some(me) = &self.me {
            let said = on_air.bond.hear(&mut on_air.overtures, me, &on_air.session.id(), id, slip.clone(), ears, now);
            if !said.0.is_empty() || said.1.is_some() { return self.bonded(link, *id, said).await }
        }
        let done = on_air.overtures.hear(&on_air.session.id(), *id, slip, ears, now);
        self.overtured(link, *id, done).await;
    }

    /// The same with a stranger.
    async fn bonded(&mut self, link: &mut Line, with: Key, (slips, sight): bond::Said) {
        for slip in slips {
            if !self.slip(link, &with, &slip).await {
                if self.on_air.as_mut().is_some_and(|on_air| on_air.bond.end(Some(&with)).is_some()) { self.sight(with, Sight::Over("They were not reached.")) }
                return;
            }
        }
        if let Some(sight) = sight { self.sighted(with, sight) }
    }

    async fn slip(&mut self, link: &mut Line, to: &Key, slip: &overture::Slip) -> bool {
        let sealed = self.on_air.as_ref().and_then(|on_air| on_air.visit.as_ref()).and_then(|visit| visit.slip(to, slip));
        match (sealed, link.as_mut()) { (Some(sealed), Some(open)) => open.write(kind::KEYS, &[&sealed]).await.is_ok(), _ => false }
    }

    /// The player's in-game handle, if the game says it.
    fn handle(&self) -> Option<String> {
        now_all(&self.game).0.handle.as_deref().and_then(overture::tidy)
    }

    /// Why nobody can become a friend now. Both handles have to be known, so that both see who it is. That of a
    /// stranger only comes with the answer.
    fn no_friend(&self, id: &Key, theirs: bool) -> Option<&'static str> {
        if self.handle().is_none() { return Some("The game has not said your in-game name yet, so nobody was added.") }
        if theirs && self.their_handle(id).is_none() { return Some("Their in-game name is not known yet, so nobody was added.") }
        (self.friends.len() >= MAX_FRIENDS).then_some(NO_ROOM)
    }

    fn their_handle(&self, id: &Key) -> Option<String> {
        match &self.on_air {
            Some(on_air) if self.plan.net == Net::Stations => on_air.bond.handle(id),
            _ => lock(&self.state).roster.members.get(id)?.beacon.handle.clone().filter(|handle| !handle.is_empty()),
        }
    }

    fn sighted(&mut self, with: Key, sight: Sight) {
        if let (Sight::Done(id), Some(me)) = (&sight, &self.me) {
            // A stranger whose callsign is hidden is just a number here.
            let own = lock(&self.state).roster.members.get(&with).map(|member| member.beacon.callsign.clone()).filter(|_| !self.board.hides());
            let name = own.filter(|name| !name.is_empty()).or_else(|| self.their_handle(&with)).unwrap_or_else(|| "Friend".into());
            let name = friends::free_name(&self.friends, &name, id);
            match friends::add(me, &mut self.friends, &name, *id) {
                Ok(name) => (self.tell)(Event::Friend(Friend { name, id: *id, gives: None, lets: Rights::default() })),
                Err(_) => return self.sight(with, Sight::Over(NO_ROOM)),
            }
            self.recognise();
        }
        self.sight(with, sight);
    }

    /// The player has changed the friends list, maybe while they were on the other net.
    fn know(&mut self) {
        let friends = settle(self.news.borrow_and_update().clone(), &self.plan, self.hands);
        // What is in a drawer changes nothing for the others, so the server sees nothing of it. Only who has one
        // and who has none makes a difference, and on the Tacnet there are none.
        let known = |all: &[Friend]| all.iter().map(|friend| (friend.id, friend.name.clone(), self.plan.net == Net::Iff && friend.gives.is_some())).collect::<Vec<_>>();
        let other = known(&friends) != known(&self.friends);
        self.friends = friends;
        if other { self.recognise() }
    }

    /// From now on it is these friends whom we recognise, and who can open what is for them.
    fn recognise(&mut self) {
        self.board.know(&self.friends);
        let Some(me) = &self.me else { return };
        if self.plan.net == Net::Stations { return }
        self.ear.circle = Some(Circle::new(me, &self.friends));
        // New marks go out with the next message to all. The old key is good for nothing from now on, so that
        // who gets less than before gets it at once.
        if let Some(mut on_air) = self.on_air.take() {
            self.mark(&mut on_air);
            on_air.pace.greet(Instant::now());
            self.on_air = Some(on_air);
        }
        let mut state = lock(&self.state);
        match (&self.den, &self.room) {
            (Some(den), _) => state.roster.recognise(&den.squad.room(), &self.ear),
            (_, Some(room)) => state.roster.recognise(room.room(), &self.ear),
            _ => {}
        }
        // Who is no friend any more is nobody on the IFF net. In the squad they stay, just not as a friend.
        let (names, squad): (Vec<&String>, _) = (self.friends.iter().map(|friend| &friend.name).collect(), self.den.is_some());
        state.roster.members.retain(|_, member| {
            let known = member.friend.as_ref().is_none_or(|name| names.contains(&name));
            if !known && squad { (member.friend, member.gift) = (None, None) }
            known || squad
        });
    }

    fn name(&self, id: &Key) -> Option<String> {
        self.board.called(id).or_else(|| {
            self.board.snapshot(); // they may have come just now
            self.board.called(id)
        })
    }

    fn callsign(&self, id: &Key) -> String {
        self.name(id).unwrap_or_else(|| "Friend".into())
    }

    fn sight(&self, id: Key, sight: Sight) {
        (self.tell)(Event::Ally { id, name: self.callsign(&id), handle: self.their_handle(&id), sight });
    }

    fn no_bond(&mut self) {
        if let Some(id) = self.on_air.as_mut().and_then(|on_air| on_air.bond.end(None)) { self.sight(id, Sight::Over("Your uplink to strangers has ended.")) }
    }

    fn no_overtures(&mut self) {
        for id in std::mem::take(&mut self.pending) { self.overture(id, overture::Step::Over("Your uplink to strangers has ended.")) }
    }

    fn overture(&mut self, id: Key, step: overture::Step) {
        use overture::Step::*;
        self.pending.retain(|one| *one != id);
        if matches!(step, Asked | Wants(..) | Invites(..) | Said | Compare(..) | Waiting | Agreed(_)) { self.pending.push(id) }
        (self.tell)(Event::Overture { id, name: self.name(&id).unwrap_or_default(), step });
    }

    async fn overtured(&mut self, link: &mut Line, id: Key, mut done: overture::Done) {
        loop {
            let (slips, step) = done;
            for slip in slips {
                if !self.slip(link, &id, &slip).await {
                    if let Some(on_air) = &mut self.on_air { on_air.overtures.left(&id); }
                    return self.overture(id, overture::Step::Over("They were not reached."));
                }
            }
            let Some(step) = step else { return };
            // Nobody has to compare it for a squad. 0.10.0 to 0.10.2 still ask for it, so the number is said for us.
            let number = if let overture::Step::Compare(_, number) = &step { Some(number.clone()) } else { None };
            self.overture(id, step);
            let (Some(number), Some(on_air)) = (number, &mut self.on_air) else { return };
            done = on_air.overtures.wish(&on_air.session.id(), id, overture::Wish::Same(number), None, time_ms(), Instant::now());
        }
    }

    fn ally_gone(&mut self, id: &Key) {
        if let Some(den) = &mut self.den { den.early.take_if(|(from, ..)| from == id); }
        if self.den.as_mut().and_then(|den| den.ally.end(Some(id))).is_some() {
            self.sight(*id, Sight::Over("They stopped transmitting."));
        }
    }

    /// Says who came and who went, and how the group is now.
    fn announce(&mut self) {
        let Some(on_air) = &self.on_air else {
            let others = self.den.as_ref().map(|den| den.squad.members().len() - 1);
            if others != self.crew {
                self.crew = others;
                others.into_iter().for_each(|others| (self.tell)(Event::Crew(others)));
            }
            return;
        };
        self.crew = None;
        let now = Instant::now();
        let mut state = lock(&self.state);
        state.roster.sweep(now);
        (state.silent, state.away) = (0, 0);
        if let Some(den) = self.den.as_ref().filter(|_| on_air.since.elapsed() >= Duration::from_secs(4)) {
            let (silent, away) = den.quiet(|id| state.roster.members.contains_key(id));
            (state.silent, state.away) = (silent.len(), away);
        }
        if let Some(visit) = on_air.visit.as_ref().filter(|_| on_air.since.elapsed() >= Duration::from_secs(4)) {
            state.silent = visit.listeners().filter(|id| !state.roster.members.contains_key(*id)).count();
        }
        drop(state);
        let everybody = self.board.snapshot(); // this locks all nets, also ours
        let state = lock(&self.state);
        let members = &state.roster.members;
        let (tell, board) = (&self.tell, &self.board);
        let named = |id: &Key, member: &Member| {
            let name = board.called(id).unwrap_or_default();
            match &member.friend {
                Some(friend) if name.is_empty() || name == *friend => format!("Your friend {friend}"),
                Some(friend) => format!("{name} (your friend {friend})"),
                None if name.is_empty() => "Somebody".into(),
                None => name,
            }
        };
        let muted = |id: &Key| self.plan.net == Net::Stations && board.is_muted(id);
        self.present.retain_mut(|(id, name, lost)| {
            if muted(id) { return false }
            let member = members.get(id);
            let is_lost = member.is_some_and(|member| member.is_lost(now));
            if let Some(member) = member { *name = named(id, member) }
            match (member, *lost, is_lost) {
                (None, dropped, _) => tell(Event::Gone { name: name.clone(), dropped }),
                (_, false, true) => tell(Event::Faded(name.clone())),
                (_, true, false) => tell(Event::Here(name.clone())),
                _ => {}
            }
            *lost = is_lost;
            member.is_some()
        });
        for (id, member) in members {
            if !self.present.iter().any(|(known, ..)| known == id) && !muted(id) {
                let name = named(id, member);
                tell(Event::Here(name.clone()));
                self.present.push((*id, name, false));
                self.fresh.retain(|(known, _)| known != id);
                self.fresh.push((*id, now));
            }
        }
        for (id, _) in self.fresh.extract_if(.., |(_, since)| now.saturating_duration_since(*since) >= SETTLED) {
            let note = everybody["contacts"].as_array().into_iter().flatten().find(|c| c["id"] == api::id_text(&id)).and_then(|c| c["note"].as_str());
            let name = self.present.iter().find(|(known, ..)| *known == id);
            if let (Some(note), Some((_, name, _))) = (note, name) { tell(Event::Note(format!("{name}: {note}."))) }
        }
        tell(Event::Group(everybody));
    }
}

enum Trouble {
    Refused(Refused),
    /// A change of the key is missing here.
    Behind,
    End(String),
}

impl From<Refused> for Trouble {
    fn from(refused: Refused) -> Trouble {
        Trouble::Refused(refused)
    }
}

async fn next(link: &mut Link) -> Result<(u8, Vec<u8>), String> {
    match timeout(DOOR, link.from.recv()).await {
        Ok(Some(frame)) => Ok(frame),
        Ok(None) => Err("The connection was lost.".into()),
        Err(_) => Err("There was no answer. Try again.".into()),
    }
}

/// All that the player sends, no matter to whom.
fn mine(words: &Words) -> Beacon {
    let friends = words.friends.clone().unwrap_or_default();
    let all = words.all.clone();
    Beacon {
        callsign: if all.callsign.is_empty() { friends.callsign } else { all.callsign },
        handle: all.handle.or(friends.handle),
        ship: all.ship.or(friends.ship),
        place: all.place.or(friends.place),
        status: all.status.or(friends.status),
        condition: all.condition.or(friends.condition),
        intent: all.intent.or(friends.intent),
        shard: None, // nobody has to tell the player
        squad: all.squad,
    }
}

/// Within a second, so that not all answer at once. In a large squad within three: there the marks for friends
/// go along, and a hundred of them are a lot at once.
fn soon(squad: usize) -> Instant {
    Instant::now() + Duration::from_millis(u64::from(u16::from_be_bytes(random())) % (1000 + 20 * squad.min(100) as u64))
}

fn time_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friends_take_turns_at_the_same_pace_whoever_is_there() {
        let friend = |n: u8, gives: Option<Set>| Friend { name: format!("F{n}"), id: [n; 32], gives, lets: Rights::default() };
        let (some, less) = (Some(Set::of([5, 9])), Some(Set::of([5])));
        let mut friends = vec![friend(1, some), friend(2, some), friend(3, some), friend(4, None)];
        let (mut turns, start) = (Turns::default(), Instant::now());
        // It looks four times a second.
        let run = |turns: &mut Turns, friends: &[Friend], heard: &[&str], from: u32, seconds: u32| -> Vec<String> {
            let heard: Vec<(String, Key)> = heard.iter().map(|name| { let (name, visit) = name.split_once('/').unwrap_or((name, "")); (name.to_string(), [visit.len() as u8; 32]) }).collect();
            (from * 4..(from + seconds) * 4).filter_map(|look| turns.next(friends, &heard, &HashMap::new(), start + LOOK * look)).map(|(friend, _)| friend.name).collect()
        };
        let all = run(&mut turns, &friends, &["F1", "F2", "F4"], 0, 16);
        assert_eq!(all, ["F1", "F2", "F1", "F3", "F2", "F1", "F2", "F3"], "F3 may listen without a word");
        let nobody = run(&mut turns, &friends, &[], 16, 12);
        assert_eq!(nobody.len(), 6, "the pace stays, so the server learns nothing");
        assert!(["F1", "F2", "F3"].iter().all(|name| nobody.iter().any(|other| other == name)));
        run(&mut turns, &friends, &["F1", "F2"], 28, 4);
        friends[1].gives = less;
        assert_eq!(run(&mut turns, &friends, &["F1", "F2"], 32, 1), ["F2"], "with a new choice first");
        let last = run(&mut turns, &friends, &["F1", "F2"], 34, 2).remove(0);
        assert_eq!(run(&mut turns, &friends, &[&*format!("{last}/x"), "F1", "F2"], 38, 1), [last], "who is back need not wait");
        let answers = HashMap::from([([1; 32], (7, Outcome::Done))]);
        // Every fourth turn is not theirs even then: who presses all the time would keep the silent ones waiting.
        let mut two = [170, 178].map(|look| turns.next(&friends, &[("F1".into(), [0; 32]), ("F2".into(), [0; 32])], &answers, start + LOOK * look).unwrap().0.name);
        two.sort();
        assert_eq!(two, ["F1", "F3"], "who waits for an answer is first");
        friends.iter_mut().for_each(|friend| friend.gives = None);
        assert!(run(&mut turns, &friends, &["F1"], 44, 10).is_empty());
    }
}

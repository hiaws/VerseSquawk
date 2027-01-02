//! What is switched on, and who may switch it. Every order to connect, transmit, cut or disconnect goes through
//! here, from the window as well as from other programs on this computer, see `control`.
//!
//! All of it is behind one lock, so a cut and an order to transmit are never done at the same time: whatever began
//! before the cut is void. Other programs may connect and transmit only where the player has allowed it in the
//! window since the start of this program, and never faster than a hold there.
use crate::fit::{About, Fit};
use crate::codes::Key;
use crate::comms::Event;
use crate::crypto::random;
use crate::drawers::Set;
use crate::hands::Rights;
use crate::model::{Choice, Intent, Needs, Net, Team};
use crate::share::{Entry, Orders, Plan};
use data_encoding::BASE64URL_NOPAD;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// How long another program has to hold. In the window it is less, because there the player sees what they do.
pub const HOLD: Duration = Duration::from_millis(2600);
pub const HOLD_OFF: Duration = Duration::from_secs(1);
/// A hold that is not finished by then never happened.
pub const TOO_LATE: Duration = Duration::from_secs(10);
/// How long a net that the player has started waits for the game. The terms say so.
pub const PATIENCE: Duration = Duration::from_secs(120);
/// How long the player stays where somebody else has put them.
pub const ASSIGNED: Duration = Duration::from_secs(3);
/// The window says when its hold is over. If that ever gets lost, this ends it.
const WINDOW_HOLD: Duration = Duration::from_secs(20);

/// Who wants something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Window,
    /// Another program on this computer.
    Other,
    /// This program, because something has changed.
    Itself,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Connect,
    Transmit,
    Disconnect,
}

/// What the window has to know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// A hold by another program begins.
    Held { net: Option<Net>, what: What },
    /// It is over, and with `done` it had its effect.
    LetGo { net: Option<Net>, what: What, done: bool },
    /// The player agreed to these terms before, and another program connects now.
    Agree { net: Net, terms: u64 },
    /// Another program has cut the net while the player holds the button in the window.
    Drop { net: Net },
    /// An order to transmit came too late, or a net that was started waits no longer.
    CalledOff { net: Net },
    /// A net that was started goes on air now.
    Going { net: Net },
    /// It could not within the time that the player agreed to.
    Expired { net: Net },
    /// What other programs may do has changed.
    Grants([Grant; 3]),
    /// For the log.
    Note(String),
}

/// Whether other programs may connect and transmit on a net. It is never written down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Grant {
    #[default]
    None,
    Given,
    /// The player has cut or disconnected in the window. They have to allow it again there.
    Paused,
}

/// Why a hold is refused: a word for programs, and a sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal(pub &'static str, pub &'static str);

const NOT_GRANTED: Refusal = Refusal("not_granted", "The player has to start this once with the mouse in the Verseband window, with \"Remote start and stop\" switched on.");
const BY_CODE: Refusal = Refusal("not_granted", "A squad whose code was typed in has to be joined in the window first.");
const SUSPENDED: Refusal = Refusal("suspended", "The player stopped the uplink in the window and has to restart it there.");
const TERMS_CHANGED: Refusal = Refusal("terms_changed", "The terms have changed in the meantime.");
const NOT_CONNECTED: Refusal = Refusal("not_connected", "This net is not connected.");
const ALREADY: Refusal = Refusal("already", "This net is already in that state, or on its way there.");
const TOO_EARLY: Refusal = Refusal("too_early", "The hold was too short. Nothing happened.");
pub const OVER: Refusal = Refusal("too_late", "This hold is over. Nothing happened.");
const CALLED_OFF: Refusal = Refusal("called_off", "The net was cut during the hold. Nothing happened.");
pub const FULL: Refusal = Refusal("too_many", "Uplinks to 5 servers are on already. One of them has to stop first.");
const BUSY: Refusal = Refusal("busy", "Another hold is going on, here or in the window.");
const NO_GAME: Refusal = Refusal("no_game", "The game does not run, or sends no telemetry.");

/// What the player agrees to with a net. Not its text: that has the place in it where they are right now.
#[derive(Clone, PartialEq, Eq)]
struct Deal {
    server: String,
    certificate: Key,
    callsign: String,
    choice: Choice,
    /// What the squad requires, so it cannot be switched off.
    needs: Needs,
    /// What friends get on IFF who have a choice of their own.
    drawers: Vec<(String, Set)>,
    /// And who of them may press something in the game.
    hands: Vec<(String, Rights)>,
}

struct Offer {
    terms: u64,
    deal: Deal,
    /// For a squad whose code was typed in and to which nobody has agreed yet.
    by_code: bool,
}

/// One hold in the window starts all nets. Each goes on air as soon as it can.
struct Wait {
    terms: u64,
    /// For the game.
    until: Instant,
}

#[derive(Default)]
struct Line {
    /// The terms in the window, until somebody agrees to them.
    offer: Option<Offer>,
    /// Those with which its module starts or runs.
    agreed: Option<(u64, Deal)>,
    /// What the player wants to send, if that is more than they have agreed to. It waits for a click.
    asked: Option<Choice>,
    up: bool,
    lost: bool,
    live: bool,
    paused: bool,
    /// How often it was cut. An order from before counts no more.
    cuts: u64,
    wait: Option<Wait>,
    grant: Option<Deal>,
    suspended: bool,
    /// Another program has finished its hold to connect with these terms, and the module does not start yet.
    coming: Option<u64>,
    /// The last order to transmit came from another program.
    other: bool,
}

impl Line {
    fn grant(&self) -> Grant {
        match (&self.grant, self.suspended) { (None, _) => Grant::None, (_, true) => Grant::Paused, _ => Grant::Given }
    }

    fn state(&self) -> &'static str {
        match self {
            Line { agreed: None, coming: None, .. } => "off",
            Line { up: false, .. } => "connecting",
            Line { lost: true, .. } => "link_lost",
            Line { paused: true, .. } => "paused",
            Line { live: true, .. } => "on_air",
            Line { wait: Some(_), .. } => "waiting",
            _ => "connected",
        }
    }
}

/// A hold by another program.
struct Hold {
    id: String,
    /// None is all nets, only to disconnect.
    net: Option<Net>,
    what: What,
    since: Instant,
    terms: u64,
    cuts: u64,
}

#[derive(Default)]
struct State {
    issued: u64,
    lines: [Line; 3],
    hold: Option<Hold>,
    /// The player holds a button in the window: since when, and the cuts of all nets at that time.
    window: Option<(Instant, [u64; 3])>,
    shown: [Grant; 3],
    seen: (serde_json::Value, bool),
    tending: bool,
    closed: bool,
    /// Other programs can reach this at all. Without that, nothing is granted.
    open: bool,
    /// What the server said about itself the last time. The inner one is missing if it says nothing.
    met: Option<Option<About>>,
}

struct Inner {
    orders: [watch::Sender<Orders>; 3],
    state: Mutex<State>,
    changed: watch::Sender<u64>,
    tell: Box<dyn Fn(Said) + Send + Sync>,
    game: Box<dyn Fn() -> bool + Send + Sync>,
    /// When somebody else put the player into a squad.
    assigned: Mutex<Option<Instant>>,
}

#[derive(Clone)]
pub struct Switch(Arc<Inner>);

impl Switch {
    /// `tell` must not wait for anything, and neither may call back into this. `game` says whether the game is there.
    pub fn new(tell: impl Fn(Said) + Send + Sync + 'static, game: impl Fn() -> bool + Send + Sync + 'static) -> Switch {
        Switch::beside(watch::channel(0).0, tell, game)
    }

    /// One of several, for each server one. `changed` counts the changes of all of them.
    pub fn beside(changed: watch::Sender<u64>, tell: impl Fn(Said) + Send + Sync + 'static, game: impl Fn() -> bool + Send + Sync + 'static) -> Switch {
        let orders = Net::ALL.map(|_| watch::channel(Orders::default()).0);
        Switch(Arc::new(Inner { orders, state: Mutex::default(), changed, tell: Box::new(tell), game: Box::new(game), assigned: Mutex::default() }))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn say(&self, said: Said) {
        (self.0.tell)(said);
    }

    /// Before the lock is given back: tells the window and those who listen what is new.
    fn done(&self, state: &mut State) {
        let grants = Net::ALL.map(|net| state.lines[net as usize].grant());
        if grants != state.shown {
            state.shown = grants;
            self.say(Said::Grants(grants));
        }
        let seen = (show(state), true);
        if seen != state.seen {
            state.seen = seen;
            self.touch();
        }
    }

    /// Something that programs can read has changed.
    #[cfg(test)]
    pub(crate) fn counter(&self) -> watch::Sender<u64> {
        self.0.changed.clone()
    }

    fn touch(&self) {
        self.0.changed.send_modify(|count| *count += 1);
    }

    pub fn changes(&self) -> watch::Receiver<u64> {
        self.0.changed.subscribe()
    }

    pub fn orders(&self, net: Net) -> watch::Receiver<Orders> {
        self.0.orders[net as usize].subscribe()
    }

    pub fn is_sending(&self, net: Net) -> bool {
        self.0.orders[net as usize].borrow().is_sending()
    }

    fn order(&self, net: Net, change: impl FnOnce(&mut Orders)) {
        self.0.orders[net as usize].send_modify(change);
    }

    /// Not a part of what the player agrees to: that is only whether it goes out at all.
    pub fn intend(&self, intent: Option<Intent>) {
        for net in Net::ALL { self.order(net, |orders| orders.intent = intent) }
    }

    /// The player's squad in the wing. It says nothing about what goes out, so it needs no agreement.
    pub fn join(&self, squad: Option<Team>) -> bool {
        let free = self.0.assigned.lock().unwrap_or_else(PoisonError::into_inner).is_none_or(|at| at.elapsed() >= ASSIGNED);
        if free { self.put(squad) }
        free
    }

    /// Somebody who may do that has put the player there. For a moment they cannot pick another one, so that nobody
    /// is gone again before they have seen it.
    pub fn assign(&self, squad: Option<Team>) {
        *self.0.assigned.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        self.put(squad);
    }

    /// Without a question, such as in a new wing.
    pub fn put(&self, squad: Option<Team>) {
        self.order(Net::Tacnet, |orders| orders.squad = squad);
        self.touch();
    }

    pub fn squad(&self) -> Option<Team> {
        self.0.orders[Net::Tacnet as usize].borrow().squad
    }

    /// For programs: how each net is, what they may do, and which hold goes on.
    pub fn show(&self) -> serde_json::Value {
        show(&self.lock())
    }

    /// What the player gives on this net, and which friends have a choice of their own. None while it is off.
    pub fn given(&self, net: Net) -> Option<(Choice, Vec<(String, Set)>)> {
        let state = self.lock();
        let (_, deal) = state.lines[net as usize].agreed.as_ref()?;
        Some((deal.choice, deal.drawers.clone()))
    }

    // ---- the terms, and the modules that run with them

    /// The window shows the terms for the next connection of this net. They get a number of their own.
    pub fn offer(&self, plan: &Plan) -> u64 {
        let mut state = self.lock();
        state.issued += 1;
        let terms = state.issued;
        let deal = Deal { server: plan.server.address.clone(), certificate: plan.server.fingerprint, callsign: plan.callsign.clone(), choice: plan.choice, needs: plan.needs, drawers: plan.drawers.clone(), hands: plan.hands.clone() };
        let line = &mut state.lines[plan.net as usize];
        // A grant belongs to what the player has read then, and does not come back with it.
        if line.grant.as_ref().is_some_and(|granted| *granted != deal) { (line.grant, line.suspended) = (None, false) }
        line.coming = None;
        line.offer = Some(Offer { terms, deal, by_code: matches!(plan.entry, Entry::Code { .. }) });
        self.done(&mut state);
        terms
    }

    /// What friends get has changed while the net is connected. The player agreed to that in the window, but
    /// what other programs may do was for the terms before, and so was whatever they have begun.
    pub fn renew(&self, plan: &Plan) {
        let mut state = self.lock();
        let line = &mut state.lines[plan.net as usize];
        if let Some((_, deal)) = &mut line.agreed { (deal.drawers, deal.hands) = (plan.drawers.clone(), plan.hands.clone()) }
        self.end_grant(&mut state, plan.net);
        self.done(&mut state);
    }

    /// Other programs may do nothing more on this net, and what they have begun is void.
    fn end_grant(&self, state: &mut State, net: Net) {
        let line = &mut state.lines[net as usize];
        (line.grant, line.suspended, line.coming) = (None, false, None);
        if state.hold.as_ref().is_some_and(|hold| hold.net == Some(net) && hold.what != What::Disconnect) { self.let_go(state) }
    }

    /// Another choice while the module starts or runs. What is less counts at once. What is more is only
    /// remembered, until the player confirms it, see `refresh`. The answer is what goes out now, and None if
    /// nothing runs.
    pub fn adjust(&self, net: Net, choice: Choice) -> Option<Choice> {
        let mut state = self.lock();
        let line = &mut state.lines[net as usize];
        let (terms, deal) = line.agreed.as_mut()?;
        let (terms, choice, before) = (*terms, choice.on(net).with(deal.needs), deal.choice);
        let now = before.and(choice);
        if now != before {
            // Who may put the net on air with more may do it with less.
            if let Some(grant) = line.grant.as_mut().filter(|grant| **grant == *deal) { grant.choice = now }
            deal.choice = now;
            self.order(net, |orders| orders.give(terms, now));
        }
        line.asked = Some(choice).filter(|choice| *choice != now);
        self.done(&mut state);
        Some(now)
    }

    /// The player has confirmed in the window that this goes out as well. False if it is not exactly what they
    /// asked for last: then the window showed something old. What other programs may do was for less.
    pub fn refresh(&self, net: Net, terms: u64, choice: Choice) -> bool {
        let mut state = self.lock();
        let line = &mut state.lines[net as usize];
        let Some((_, deal)) = line.agreed.as_mut().filter(|(agreed, deal)| *agreed == terms && line.asked == Some(choice.on(net).with(deal.needs))) else { return false };
        let choice = choice.on(net).with(deal.needs);
        deal.choice = choice;
        self.order(net, |orders| orders.give(terms, choice));
        line.asked = None;
        self.end_grant(&mut state, net);
        self.done(&mut state);
        true
    }

    /// What goes out while the module starts or runs, and what waits for the player's click. None if none does.
    pub fn gives(&self, net: Net) -> Option<(Choice, Option<Choice>)> {
        let state = self.lock();
        let line = &state.lines[net as usize];
        line.agreed.as_ref().map(|(_, deal)| (deal.choice, line.asked))
    }

    /// Nobody can agree to it any more.
    pub fn withdraw(&self, net: Net) {
        let mut state = self.lock();
        let line = &mut state.lines[net as usize];
        (line.offer, line.coming) = (None, None);
        self.done(&mut state);
    }

    /// The player has agreed. False if these terms are not the ones in the window, or were called off already.
    /// For another program, what allowed it must still be there: this comes a moment after its hold.
    pub fn agree(&self, net: Net, terms: u64, by: By) -> bool {
        let mut state = self.lock();
        let off = self.0.orders[net as usize].borrow().is_off(terms);
        let line = &mut state.lines[net as usize];
        let coming = line.coming.take() == Some(terms) && line.grant() == Grant::Given;
        let offer = line.offer.take().filter(|offer| offer.terms == terms && !off && line.agreed.is_none())
            .filter(|offer| by != By::Other || coming && line.grant.as_ref() == Some(&offer.deal));
        let good = offer.is_some();
        if let Some(offer) = offer { (line.agreed, line.asked) = (Some((terms, offer.deal)), None) }
        self.done(&mut state);
        good
    }

    /// What the module of this net says.
    pub fn hear(&self, net: Net, terms: u64, event: &Event) {
        let mut state = self.lock();
        let line = &mut state.lines[net as usize];
        if line.agreed.as_ref().is_none_or(|(agreed, _)| *agreed != terms) { return }
        match event {
            Event::Met(about) => state.met = Some(*about),
            Event::Ready => (line.up, line.lost) = (true, false),
            Event::Sent { .. } => (line.live, line.paused) = (true, false),
            Event::Cut | Event::GameOver | Event::NoGame | Event::NotSent => (line.live, line.paused) = (false, false),
            Event::Paused => (line.live, line.paused) = (false, true),
            Event::Lost => line.lost = true,
            Event::Back => line.lost = false,
            Event::Group(_) | Event::Crew(_) => self.touch(), // who hears the player
            _ => return,
        }
        self.done(&mut state);
    }

    pub fn ended(&self, net: Net) {
        let mut state = self.lock();
        let line = &mut state.lines[net as usize];
        (line.agreed, line.up, line.lost, line.live, line.paused, line.wait, line.coming, line.asked) = (None, false, false, false, false, None, None, None);
        self.done(&mut state);
    }

    // ---- off, which always works

    /// Ends the transmission, and whatever would begin one.
    pub fn cut(&self, net: Net, by: By) {
        let mut state = self.lock();
        // The window can press while the net still connects, and has not heard yet that it does.
        let connects = state.lines[net as usize].agreed.is_some() && !state.lines[net as usize].up;
        if by == By::Window && connects {
            self.off(&mut state, net, by);
        } else {
            self.stop(&mut state, net, by, "cut");
            self.order(net, Orders::cut);
        }
        self.done(&mut state);
    }

    /// Ends the connection, also one that somebody has agreed to and that has not begun yet.
    pub fn disconnect(&self, net: Net, by: By) {
        let mut state = self.lock();
        self.off(&mut state, net, by);
        self.done(&mut state);
    }

    fn off(&self, state: &mut State, net: Net, by: By) {
        self.stop(state, net, by, "disconnected");
        let issued = state.issued;
        self.order(net, |orders| orders.disconnect(issued));
    }

    /// Ends all nets. Whoever starts again soon finds their place in the squad.
    pub fn halt(&self, by: By) {
        let mut state = self.lock();
        for net in Net::ALL {
            let line = &state.lines[net as usize];
            let runs = line.agreed.is_some() || line.wait.is_some() || line.coming.is_some();
            // Another program may only begin to hold its key.
            if !runs && state.hold.as_ref().is_none_or(|hold| hold.net != Some(net)) { continue }
            self.stop(&mut state, net, by, "disconnected");
            if !runs { continue } // terms that nobody has agreed to stay good
            let issued = state.issued;
            self.order(net, |orders| orders.change(issued));
        }
        self.done(&mut state);
    }

    /// The game was not back in time. What needs it has ended, and as long as friends are told that the player is
    /// away, the connections stay. Otherwise nobody is left who could be told anything new.
    pub fn game_over(&self) {
        let friends = { let state = self.lock(); Net::ALL.into_iter().any(|net| !net.needs_game() && state.lines[net as usize].live) };
        if !friends { self.halt(By::Itself) }
    }

    fn stop(&self, state: &mut State, net: Net, by: By, how: &str) {
        let holds = state.hold.as_ref().is_some_and(|hold| hold.net == Some(net) && hold.what != What::Disconnect);
        let ordered = self.0.orders[net as usize].borrow().is_sending();
        let line = &mut state.lines[net as usize];
        line.cuts += 1;
        let came = line.coming.take().is_some();
        // Without this, a program in a loop would be on air again three seconds after every cut.
        if by == By::Window && line.grant.is_some() && (holds || came || line.agreed.is_some()) { line.suspended = true }
        let waited = line.wait.take().is_some();
        // The module may never get to see an order that is taken back at once, and then says nothing of it.
        let early = ordered && line.agreed.is_some() && !line.live && !line.paused;
        let busy = waited || early || came || line.live || line.paused || how == "disconnected" && line.agreed.is_some();
        if waited || early && by != By::Itself { self.say(Said::CalledOff { net }) }
        if by == By::Other && busy { self.say(Said::Note(format!("App: {} {how}.", match net { Net::Iff => "Friends", Net::Tacnet => "Squad", Net::Stations => "Strangers" }))) }
        if by == By::Other && state.window.is_some() { self.say(Said::Drop { net }) }
        if holds { self.let_go(state) }
    }

    /// The program closes.
    pub fn close(&self) {
        let mut state = self.lock();
        state.closed = true;
        self.let_go(&mut state);
        Net::ALL.into_iter().for_each(|net| self.order(net, |orders| orders.disconnect(u64::MAX)));
        self.done(&mut state);
    }

    // ---- on, from the window

    /// The player presses a button in the window that has to be held, or lets it go. They come first.
    pub fn window_holds(&self, on: bool) {
        let mut state = self.lock();
        state.window = on.then(|| (Instant::now(), Net::ALL.map(|net| state.lines[net as usize].cuts)));
        if on { self.let_go(&mut state) }
        self.done(&mut state);
    }

    /// The player held the button to the end.
    pub fn transmit(&self, net: Net, terms: u64) {
        let mut state = self.lock();
        let held = state.window.as_ref().map(|(_, cuts)| cuts[net as usize]);
        let line = &mut state.lines[net as usize];
        let runs = line.up && line.agreed.as_ref().is_some_and(|(agreed, _)| *agreed == terms);
        match runs && held == Some(line.cuts) {
            true => {
                line.other = false;
                self.order(net, |orders| orders.transmit(terms));
            }
            false => self.say(Said::CalledOff { net }),
        }
        self.done(&mut state);
    }

    /// The player held the button to the end, or clicked for one net more: this net goes on air by itself as
    /// soon as it can.
    pub fn start(&self, net: Net, terms: u64) {
        let mut state = self.lock();
        let held = state.window.as_ref().map(|(_, cuts)| cuts[net as usize]);
        let line = &mut state.lines[net as usize];
        if held != Some(line.cuts) { return self.say(Said::CalledOff { net }) }
        line.wait = Some(Wait { terms, until: Instant::now() + PATIENCE });
        if !std::mem::replace(&mut state.tending, true) {
            let switch = self.clone();
            std::thread::spawn(move || while switch.tend(Instant::now()) { std::thread::sleep(Duration::from_millis(50)) });
        }
        self.done(&mut state);
    }

    /// Looks after the nets that wait. False if none does any more.
    fn tend(&self, now: Instant) -> bool {
        let mut state = self.lock();
        let game = (self.0.game)();
        for net in Net::ALL {
            let line = &mut state.lines[net as usize];
            let Some(wait) = &line.wait else { continue };
            let runs = line.up && !line.lost && line.agreed.as_ref().is_some_and(|(agreed, _)| *agreed == wait.terms);
            if now >= wait.until {
                line.wait = None;
                self.say(Said::Expired { net });
            } else if runs && (game || !net.needs_game()) {
                let terms = wait.terms;
                (line.wait, line.other) = (None, false);
                self.order(net, |orders| orders.transmit(terms));
                self.say(Said::Going { net });
            }
        }
        state.tending = state.lines.iter().any(|line| line.wait.is_some());
        let more = state.tending;
        self.done(&mut state);
        more
    }

    // ---- what the player allows other programs

    /// Whether other programs can reach this. When their way in closes, a hold of theirs ends with it.
    pub fn open(&self, on: bool) {
        let mut state = self.lock();
        state.open = on;
        self.let_go(&mut state);
        self.done(&mut state);
    }

    /// Whether anything runs here, or is about to.
    pub fn is_on(&self) -> bool {
        self.lock().lines.iter().any(|line| line.state() != "off")
    }

    /// Whether another program has put this net on air.
    pub fn is_by_other(&self, net: Net) -> bool {
        self.lock().lines[net as usize].other
    }

    /// Until this program closes, for the terms that are in the window now or with which the net runs.
    pub fn grant(&self, net: Net, terms: u64) {
        let mut state = self.lock();
        if !state.open { return }
        let line = &mut state.lines[net as usize];
        let offer = line.offer.as_ref().filter(|offer| offer.terms == terms).map(|offer| &offer.deal);
        let runs = line.agreed.as_ref().filter(|(agreed, _)| *agreed == terms).map(|(_, deal)| deal);
        if let Some(deal) = offer.or(runs).cloned() { (line.grant, line.suspended) = (Some(deal), false) }
        self.done(&mut state);
    }

    /// Again, after a cut in the window.
    pub fn allow(&self, net: Net) {
        let mut state = self.lock();
        state.lines[net as usize].suspended = false;
        self.done(&mut state);
    }

    pub fn revoke(&self, net: Net) {
        let mut state = self.lock();
        self.end_grant(&mut state, net);
        self.done(&mut state);
    }

    /// Nothing is left for other programs, such as with a new passphrase for them.
    pub fn revoke_all(&self) {
        Net::ALL.into_iter().for_each(|net| self.revoke(net));
        let mut state = self.lock();
        self.let_go(&mut state);
        self.done(&mut state);
    }

    // ---- the hold of another program

    fn let_go(&self, state: &mut State) {
        if let Some(Hold { net, what, .. }) = state.hold.take() { self.say(Said::LetGo { net, what, done: false }) }
    }

    /// The hold ends by itself if nobody finishes it.
    pub fn expire(&self, id: &str) {
        let mut state = self.lock();
        if state.hold.as_ref().is_some_and(|hold| hold.id == id) { self.let_go(&mut state) }
        self.done(&mut state);
    }

    /// The number of the terms that it is about, if the player allows it and it is possible.
    fn may(&self, state: &State, net: Option<Net>, what: What) -> Result<u64, Refusal> {
        if state.closed { return Err(BUSY) }
        let Some(net) = net else {
            let any = what == What::Disconnect && state.lines.iter().any(|line| line.agreed.is_some());
            return any.then_some(0).ok_or(NOT_CONNECTED);
        };
        let line = &state.lines[net as usize];
        let agreed = line.agreed.as_ref();
        if what == What::Disconnect { return agreed.map(|(terms, _)| *terms).ok_or(NOT_CONNECTED) }
        let granted = line.grant.as_ref().ok_or(NOT_GRANTED)?;
        if line.suspended { return Err(SUSPENDED) }
        let (terms, deal) = match (what, agreed, &line.offer) {
            (What::Connect, Some(_), _) => return Err(ALREADY),
            (What::Connect, ..) if line.coming.is_some() => return Err(ALREADY),
            (What::Connect, _, Some(offer)) if offer.by_code => return Err(BY_CODE),
            (What::Connect, _, Some(offer)) => (offer.terms, &offer.deal),
            (What::Connect, ..) => return Err(TERMS_CHANGED), // the window still sets it up
            (_, Some((terms, deal)), _) if line.up && !line.lost => (*terms, deal),
            _ => return Err(NOT_CONNECTED),
        };
        if granted != deal { return Err(NOT_GRANTED) }
        if what == What::Transmit {
            if line.live || line.paused || line.wait.is_some() { return Err(ALREADY) }
            if net.needs_game() && !(self.0.game)() { return Err(NO_GAME) }
        }
        Ok(terms)
    }

    /// A key goes down on another device. The answer is the number of the hold, and how long it has to last.
    pub fn begin(&self, net: Option<Net>, what: What, now: Instant) -> Result<(String, Duration), Refusal> {
        let mut state = self.lock();
        if state.window.as_ref().is_some_and(|(since, _)| now.saturating_duration_since(*since) > WINDOW_HOLD) { state.window = None }
        if state.hold.as_ref().is_some_and(|hold| now.saturating_duration_since(hold.since) > TOO_LATE) { self.let_go(&mut state) }
        let terms = self.may(&state, net, what)?;
        if state.window.is_some() || state.hold.is_some() { return Err(BUSY) }
        let id = BASE64URL_NOPAD.encode(&random::<12>());
        let cuts = net.map_or(0, |net| state.lines[net as usize].cuts);
        state.hold = Some(Hold { id: id.clone(), net, what, since: now, terms, cuts });
        self.say(Said::Held { net, what });
        self.done(&mut state);
        Ok((id, needs(what)))
    }

    /// The key goes up again. Only a whole hold counts, only once, and only if nothing has changed since.
    pub fn finish(&self, id: &str, now: Instant) -> Result<(), Refusal> {
        let mut state = self.lock();
        let result = self.finished(&mut state, id, now);
        self.done(&mut state);
        result
    }

    fn finished(&self, state: &mut State, id: &str, now: Instant) -> Result<(), Refusal> {
        let hold = state.hold.take_if(|hold| hold.id == id).ok_or(OVER)?;
        let (net, what, held) = (hold.net, hold.what, now.saturating_duration_since(hold.since));
        let good = match held {
            _ if held < needs(what) => Err(TOO_EARLY),
            _ if held > TOO_LATE => Err(OVER),
            _ => self.may(state, net, what).and_then(|terms| match net {
                Some(_) if terms != hold.terms => Err(TERMS_CHANGED),
                Some(net) if what != What::Disconnect && state.lines[net as usize].cuts != hold.cuts => Err(CALLED_OFF),
                _ => Ok(terms),
            }),
        };
        self.say(Said::LetGo { net, what, done: good.is_ok() });
        let terms = good?;
        match (what, net) {
            (What::Connect, Some(net)) => {
                state.lines[net as usize].coming = Some(terms);
                self.say(Said::Agree { net, terms });
            }
            (What::Transmit, Some(net)) => {
                state.lines[net as usize].other = true;
                self.order(net, |orders| orders.transmit(terms));
            }
            (_, net) => for net in Net::ALL.into_iter().filter(|of| net.is_none_or(|net| net == *of)) {
                if state.lines[net as usize].agreed.is_some() { self.off(state, net, By::Other) }
            },
        }
        Ok(())
    }
}

fn needs(what: What) -> Duration {
    if what == What::Disconnect { HOLD_OFF } else { HOLD }
}

fn show(state: &State) -> serde_json::Value {
    let nets: serde_json::Map<_, _> = Net::ALL.into_iter().map(|net| {
        let line = &state.lines[net as usize];
        (net.key().to_string(), serde_json::json!({ "state": line.state(), "grant": line.grant() }))
    }).collect();
    let hold = state.hold.as_ref().map(|hold| serde_json::json!({ "net": hold.net.map_or("all", Net::key), "do": hold.what }));
    let about = state.met.flatten();
    let fits = about.map(|about| About::client().fits(&about) == Fit::Good);
    serde_json::json!({ "version": 1, "nets": nets, "hold": hold, "server_version": about.map(|about| about.number()), "fits": fits })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes::Server;
    use crate::vault::Profile;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct Bench {
        switch: Switch,
        said: Arc<Mutex<Vec<Said>>>,
        game: Arc<AtomicBool>,
        now: Instant,
    }

    const TAC: Net = Net::Tacnet;

    impl Bench {
        fn new() -> Bench {
            let (said, game) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(true)));
            let (to, runs) = (said.clone(), game.clone());
            let switch = Switch::new(move |what| to.lock().unwrap().push(what), move || runs.load(Ordering::SeqCst));
            switch.open(true);
            Bench { switch, said, game, now: Instant::now() }
        }

        fn plan(net: Net, callsign: &str, place: bool) -> Plan {
            let server = Server { address: "127.0.0.1:1".into(), fingerprint: [1; 32], pass: None };
            let friends = vec![crate::friends::Friend { name: "Dee".into(), id: [2; 32], gives: None, lets: Default::default() }];
            let mut profile = Profile::default();
            profile.friends = friends; // IFF needs one
            Plan::new(net, server, Entry::New, callsign.into(), Choice { callsign: true, place, ..Choice::default() }, &profile).unwrap()
        }

        fn offer(&self, net: Net) -> u64 { self.switch.offer(&Bench::plan(net, "Ada", false)) }

        fn up(&self, net: Net) -> u64 {
            let terms = self.offer(net);
            assert!(self.switch.agree(net, terms, By::Window));
            self.switch.hear(net, terms, &Event::Ready);
            terms
        }

        fn air(&self, net: Net) -> bool { self.switch.is_sending(net) }

        fn hold(&mut self, net: Option<Net>, what: What, for_ms: u64) -> Result<(), &'static str> {
            let (id, _) = self.switch.begin(net, what, self.now).map_err(|why| why.0)?;
            self.now += Duration::from_millis(for_ms);
            self.switch.finish(&id, self.now).map_err(|why| why.0)
        }

        fn sent(&self, terms: u64) {
            let words = crate::model::Words::default();
            self.switch.hear(TAC, terms, &Event::Sent { id: [0; 32], number: 1, time_ms: 1, words, changed: true, bytes: 1 });
        }

        fn said(&self) -> Vec<Said> { std::mem::take(&mut self.said.lock().unwrap()) }
    }

    #[test]
    fn only_a_whole_hold_counts_and_only_once() {
        let mut b = Bench::new();
        let terms = b.up(TAC);
        b.switch.grant(TAC, terms);
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2590), Err("too_early"));
        assert_eq!(b.hold(Some(TAC), What::Transmit, 10_001), Err("too_late"));
        assert!(!b.air(TAC));
        let (id, needs) = b.switch.begin(Some(TAC), What::Transmit, b.now).unwrap();
        assert_eq!(needs, HOLD);
        assert_eq!(b.switch.begin(Some(TAC), What::Transmit, b.now).unwrap_err(), BUSY);
        assert_eq!(b.switch.finish("other", b.now + HOLD), Err(OVER));
        assert_eq!(b.switch.finish(&id, b.now + HOLD), Ok(()));
        assert!(b.air(TAC));
        assert_eq!(b.switch.finish(&id, b.now + HOLD), Err(OVER), "each hold works once");
        // One that nobody finishes does not block the next.
        b.switch.cut(TAC, By::Other);
        b.switch.begin(Some(TAC), What::Transmit, b.now).unwrap();
        b.now += TOO_LATE + Duration::from_millis(1);
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Ok(()));
    }

    #[test]
    fn nothing_goes_without_a_grant_and_it_belongs_to_the_terms() {
        let mut b = Bench::new();
        let terms = b.offer(TAC);
        assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Err("not_granted"));
        b.switch.grant(TAC, terms + 1);
        assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Err("not_granted"), "these are not the terms in the window");
        b.switch.grant(TAC, terms);
        assert_eq!(b.hold(Some(Net::Iff), What::Connect, 2600), Err("not_granted"), "only for its own net");
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Err("not_connected"));
        b.said();
        assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Ok(()));
        assert!(b.said().contains(&Said::Agree { net: TAC, terms }));
        assert!(b.switch.agree(TAC, terms, By::Window) && !b.switch.agree(TAC, terms, By::Window));
        b.switch.hear(TAC, terms, &Event::Ready);
        assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Err("already"));
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Ok(()));
        // The same terms after a disconnect, such as with a new squad.
        assert_eq!(b.hold(Some(TAC), What::Disconnect, 1000), Ok(()));
        b.switch.ended(TAC);
        assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Err("terms_changed"), "the window has none yet");
        b.offer(TAC);
        assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Ok(()));
        // Others, and going back to the old ones does not bring it back.
        for (callsign, place) in [("Ada", true), ("Eve", false)] {
            let terms = b.offer(TAC);
            b.switch.grant(TAC, terms);
            b.switch.offer(&Bench::plan(TAC, callsign, place));
            assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Err("not_granted"));
            b.offer(TAC);
            assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Err("not_granted"));
        }
        let mut other = Bench::plan(TAC, "Ada", false);
        let terms = b.offer(TAC);
        b.switch.grant(TAC, terms);
        other.server.fingerprint = [2; 32];
        b.switch.offer(&other);
        assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Err("not_granted"), "another certificate");
        let terms = b.offer(TAC);
        b.switch.grant(TAC, terms);
        b.switch.revoke_all();
        assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Err("not_granted"));
    }

    #[test]
    fn another_choice_for_a_friend_ends_the_grant_of_a_connected_net() {
        let mut b = Bench::new();
        let terms = b.up(Net::Iff);
        let mut plan = Bench::plan(Net::Iff, "Ada", false);
        for before in [false, true] {
            b.switch.grant(Net::Iff, terms);
            let (id, _) = b.switch.begin(Some(Net::Iff), What::Transmit, b.now).unwrap();
            if before { b.switch.cut(Net::Iff, By::Window); b.switch.grant(Net::Iff, terms) }
            plan.drawers = vec![("Dee".into(), Set::of([5, usize::from(before) + 6]))];
            b.switch.renew(&plan);
            assert!(b.switch.finish(&id, b.now + HOLD).is_err() && !b.air(Net::Iff));
            assert_eq!(b.hold(Some(Net::Iff), What::Transmit, 2600), Err("not_granted"));
        }
        // It can be allowed again, for what it is now. And the same terms after a disconnect are still those.
        b.switch.grant(Net::Iff, terms);
        assert_eq!(b.hold(Some(Net::Iff), What::Transmit, 2600), Ok(()));
        b.switch.ended(Net::Iff);
        b.switch.offer(&plan);
        assert_eq!(b.hold(Some(Net::Iff), What::Connect, 2600), Ok(()));
    }

    #[test]
    fn less_counts_at_once_and_more_waits_for_the_player() {
        let mut b = Bench::new();
        let gives = |b: &Bench, terms| b.switch.orders(TAC).borrow().choice(terms);
        let (none, place, ship) = (Choice::default().on(TAC), Choice { place: true, ..Choice::default() }.on(TAC), Choice { ship: true, ..Choice::default() }.on(TAC));
        assert_eq!(b.switch.adjust(TAC, none), None, "nothing runs");
        let terms = b.switch.offer(&Bench::plan(TAC, "Ada", true));
        assert_eq!((b.switch.adjust(TAC, none), b.switch.agree(TAC, terms, By::Window)), (None, true));
        b.switch.hear(TAC, terms, &Event::Ready);
        assert!(!b.switch.refresh(TAC, terms, place), "nobody has asked for more");
        b.switch.grant(TAC, terms);
        // One thing less and another one more: the first is done, and the second is not.
        assert_eq!((b.switch.adjust(TAC, ship), gives(&b, terms)), (Some(none), Some(none)));
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Ok(()), "with less, others may still do it");
        assert!(!b.switch.refresh(TAC, terms, Choice { place: true, ..ship }) && !b.switch.refresh(TAC, terms + 1, ship) && !b.switch.refresh(Net::Iff, terms, ship));
        assert_eq!(gives(&b, terms), Some(none));
        assert!(b.switch.refresh(TAC, terms, ship) && !b.switch.refresh(TAC, terms, ship), "once");
        assert_eq!(gives(&b, terms), Some(ship));
        assert!(b.air(TAC), "it goes on");
        assert_eq!(b.switch.lock().lines[TAC as usize].grant(), Grant::None);
        // Taken back before the click.
        assert_eq!((b.switch.adjust(TAC, Choice { place: true, ..ship }), b.switch.adjust(TAC, ship)), (Some(ship), Some(ship)));
        assert!(!b.switch.refresh(TAC, terms, Choice { place: true, ..ship }));
        b.switch.adjust(TAC, Choice { place: true, ..ship });
        b.switch.ended(TAC);
        assert!(!b.switch.refresh(TAC, terms, Choice { place: true, ..ship }), "it is over");
        // Strangers never get more than belongs to them, whoever asks.
        let terms = b.up(Net::Stations);
        let all = Choice { handle: true, ship: true, condition: true, place: true, money: true, flight: true, ..Choice::default() };
        b.switch.adjust(Net::Stations, all);
        assert!(b.switch.refresh(Net::Stations, terms, all));
        assert_eq!(b.switch.orders(Net::Stations).borrow().choice(terms), Some(Choice { callsign: true, place: true, ..Choice::default() }));
    }

    #[test]
    fn a_typed_squad_code_is_only_for_the_window() {
        let mut b = Bench::new();
        let mut plan = Bench::plan(TAC, "Ada", false);
        plan.entry = Entry::Code { squad: *b"K7M2Q", secret: crate::knock::Secret::Short(*b"83TF") };
        let terms = b.switch.offer(&plan);
        b.switch.grant(TAC, terms);
        assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Err("not_granted"));
        assert!(b.switch.agree(TAC, terms, By::Window));
        b.switch.hear(TAC, terms, &Event::Ready);
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Ok(()), "the player is in it now");
    }

    #[test]
    fn terms_that_change_during_the_hold_end_it() {
        let b = Bench::new();
        let terms = b.offer(TAC);
        b.switch.grant(TAC, terms);
        let (id, _) = b.switch.begin(Some(TAC), What::Connect, b.now).unwrap();
        b.offer(TAC);
        assert_eq!(b.switch.finish(&id, b.now + HOLD), Err(TERMS_CHANGED));
    }

    #[test]
    fn a_cut_ends_whatever_is_on_its_way() {
        let mut b = Bench::new();
        let terms = b.up(TAC);
        b.switch.grant(TAC, terms);
        let (id, _) = b.switch.begin(Some(TAC), What::Transmit, b.now).unwrap();
        b.switch.cut(TAC, By::Other);
        assert_eq!(b.switch.finish(&id, b.now + HOLD), Err(OVER));
        assert!(!b.air(TAC));
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Ok(()), "a cut by the deck does not suspend it");
        // The hold in the window as well.
        b.switch.cut(TAC, By::Other);
        b.switch.window_holds(true);
        b.said();
        b.switch.cut(TAC, By::Other);
        b.switch.transmit(TAC, terms);
        assert!(!b.air(TAC));
        assert_eq!(b.said(), [Said::Drop { net: TAC }, Said::CalledOff { net: TAC }]);
        b.switch.window_holds(false);
        b.switch.transmit(TAC, terms);
        assert!(!b.air(TAC), "nobody holds anything");
        b.switch.window_holds(true);
        b.switch.transmit(TAC, terms);
        assert!(b.air(TAC));
    }

    #[test]
    fn a_cut_in_the_window_suspends_other_programs() {
        for how in [Switch::cut, Switch::disconnect] {
            let mut b = Bench::new();
            let terms = b.up(TAC);
            b.switch.grant(TAC, terms);
            assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Ok(()));
            b.said();
            how(&b.switch, TAC, By::Window);
            assert_eq!(b.said(), [Said::CalledOff { net: TAC }, Said::Grants([Grant::Paused, Grant::None, Grant::None])]);
            for _ in 0..3 { assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Err("suspended")) }
            assert!(!b.air(TAC));
        }
        let mut b = Bench::new();
        let terms = b.up(TAC);
        b.switch.grant(TAC, terms);
        b.switch.cut(TAC, By::Window);
        b.switch.allow(TAC);
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Ok(()));
        // Pressing the button in the window while the other program holds.
        b.switch.cut(TAC, By::Other);
        b.switch.begin(Some(TAC), What::Transmit, b.now).unwrap();
        b.switch.cut(TAC, By::Window);
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Err("suspended"));
    }

    #[test]
    fn the_player_at_the_window_comes_first() {
        let mut b = Bench::new();
        let terms = b.up(TAC);
        b.switch.grant(TAC, terms);
        let (id, _) = b.switch.begin(Some(TAC), What::Transmit, b.now).unwrap();
        b.switch.window_holds(true);
        assert_eq!(b.switch.finish(&id, b.now + HOLD), Err(OVER));
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Err("busy"));
        b.switch.window_holds(false);
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Ok(()));
    }

    #[test]
    fn a_cut_ends_the_wait_for_the_game() {
        for by in [By::Other, By::Window] {
            let b = Bench::new();
            b.game.store(false, Ordering::SeqCst);
            let terms = b.offer(TAC);
            b.switch.lock().tending = true; // the test does this itself
            b.switch.window_holds(true);
            b.switch.start(TAC, terms);
            b.switch.window_holds(false);
            assert!(b.switch.agree(TAC, terms, By::Window));
            b.switch.hear(TAC, terms, &Event::Ready);
            assert!(b.switch.tend(b.now) && !b.air(TAC));
            assert_eq!(b.switch.show()["nets"]["tacnet"]["state"], "waiting");
            b.said();
            b.switch.cut(TAC, by);
            assert!(b.said().contains(&Said::CalledOff { net: TAC }));
            b.game.store(true, Ordering::SeqCst);
            assert!(!b.switch.tend(Instant::now()) && !b.air(TAC));
        }
    }

    #[test]
    fn friends_do_not_wait_for_the_game_and_keep_the_rest_connected() {
        for with_friends in [true, false] {
            let b = Bench::new();
            b.game.store(false, Ordering::SeqCst);
            b.switch.lock().tending = true; // the test does this itself
            let nets: Vec<(Net, u64)> = [TAC, Net::Iff].into_iter().filter(|net| with_friends || *net == TAC).map(|net| (net, b.offer(net))).collect();
            b.switch.window_holds(true);
            for (net, terms) in &nets { b.switch.start(*net, *terms) }
            b.switch.window_holds(false);
            for (net, terms) in &nets {
                assert!(b.switch.agree(*net, *terms, By::Window));
                b.switch.hear(*net, *terms, &Event::Ready);
            }
            assert!(b.switch.tend(Instant::now()));
            assert_eq!((b.air(Net::Iff), b.air(TAC)), (with_friends, false));
            if with_friends { b.switch.lock().lines[Net::Iff as usize].live = true }
            b.switch.hear(TAC, nets[0].1, &Event::GameOver);
            b.switch.game_over();
            assert_eq!(b.switch.0.orders[TAC as usize].borrow().is_off(nets[0].1), !with_friends);
        }
    }

    #[test]
    fn one_hold_starts_all_nets_as_soon_as_the_game_is_there() {
        for late in [false, true] {
            let b = Bench::new();
            b.game.store(false, Ordering::SeqCst);
            b.switch.lock().tending = true; // the test does this itself
            let nets = [TAC, Net::Stations].map(|net| (net, b.offer(net)));
            b.switch.window_holds(true);
            for (net, terms) in nets { b.switch.start(net, terms) }
            b.switch.window_holds(false);
            for (net, terms) in nets {
                assert!(b.switch.agree(net, terms, By::Window));
                b.switch.hear(net, terms, &Event::Ready);
            }
            assert!(b.switch.tend(Instant::now()) && !b.air(TAC), "no game yet");
            if late {
                b.said();
                assert!(!b.switch.tend(Instant::now() + PATIENCE));
                b.game.store(true, Ordering::SeqCst);
                assert!(!b.switch.tend(Instant::now()) && !b.air(TAC) && !b.air(Net::Stations));
                let said = b.said();
                assert!([TAC, Net::Stations].into_iter().all(|net| said.contains(&Said::Expired { net })));
                continue;
            }
            b.game.store(true, Ordering::SeqCst);
            assert!(!b.switch.tend(Instant::now()) && b.air(TAC) && b.air(Net::Stations));
        }
    }

    #[test]
    fn one_click_ends_all_nets_also_those_that_only_begin() {
        let b = Bench::new();
        b.switch.lock().tending = true;
        let nets = Net::ALL.map(|net| (net, b.offer(net)));
        b.switch.window_holds(true);
        for (net, terms) in nets { b.switch.start(net, terms) }
        b.switch.window_holds(false);
        assert!(b.switch.agree(nets[0].0, nets[0].1, By::Window));
        b.switch.hear(nets[0].0, nets[0].1, &Event::Ready);
        b.switch.tend(Instant::now());
        assert!(b.air(nets[0].0));
        b.switch.halt(By::Window);
        assert!(!b.switch.tend(Instant::now()));
        for (net, terms) in nets {
            assert!(!b.air(net));
            assert!(!b.switch.agree(net, terms, By::Window), "it was called off");
        }
        let b = Bench::new();
        let terms = b.offer(TAC);
        b.switch.halt(By::Window);
        assert!(b.switch.agree(TAC, terms, By::Window), "nothing ran, so there was nothing to end");
    }

    #[test]
    fn programs_see_how_it_is() {
        let b = Bench::new();
        let state = |b: &Bench| b.switch.show()["nets"]["tacnet"]["state"].as_str().unwrap().to_string();
        let terms = b.offer(TAC);
        let mut changes = b.switch.changes();
        assert_eq!(state(&b), "off");
        b.switch.agree(TAC, terms, By::Window);
        assert_eq!(state(&b), "connecting");
        for (event, now) in [(Event::Ready, "connected"), (Event::Paused, "paused"), (Event::Lost, "link_lost"), (Event::Back, "paused"), (Event::GameOver, "connected")] {
            changes.borrow_and_update();
            b.switch.hear(TAC, terms, &event);
            assert_eq!((state(&b).as_str(), changes.has_changed().unwrap()), (now, true));
        }
        b.sent(terms);
        assert_eq!(state(&b), "on_air");
        changes.borrow_and_update();
        b.sent(terms);
        assert!(!changes.has_changed().unwrap(), "nothing is new");
        b.switch.hear(TAC, terms + 1, &Event::Cut);
        assert_eq!(state(&b), "on_air", "that was about another module");
        // A flood of cuts tells the window nothing.
        b.switch.cut(TAC, By::Other);
        b.switch.hear(TAC, terms, &Event::Cut);
        b.said();
        for _ in 0..100 { b.switch.cut(TAC, By::Other) }
        assert_eq!(b.said(), []);
    }

    #[test]
    fn disconnecting_takes_a_second_and_no_grant() {
        let mut b = Bench::new();
        assert_eq!(b.hold(None, What::Disconnect, 1000), Err("not_connected"));
        let (one, two) = (b.up(TAC), b.up(Net::Iff));
        assert_eq!(b.hold(Some(TAC), What::Disconnect, 900), Err("too_early"));
        let off = |net, terms| b.switch.orders(net).borrow().is_off(terms);
        assert!(!off(TAC, one));
        assert_eq!(b.switch.begin(None, What::Connect, b.now).unwrap_err().0, "not_connected");
        let (id, _) = b.switch.begin(None, What::Disconnect, b.now).unwrap();
        b.switch.finish(&id, b.now + HOLD_OFF).unwrap();
        assert!(off(TAC, one) && off(Net::Iff, two));
        assert!(!b.switch.agree(TAC, one, By::Window), "it stays off");
    }

    #[test]
    fn without_the_game_nothing_is_begun() {
        let mut b = Bench::new();
        let terms = b.up(Net::Stations);
        b.switch.grant(Net::Stations, terms);
        b.game.store(false, Ordering::SeqCst);
        assert_eq!(b.hold(Some(Net::Stations), What::Transmit, 2600), Err("no_game"));
        b.game.store(true, Ordering::SeqCst);
        let (id, _) = b.switch.begin(Some(Net::Stations), What::Transmit, b.now).unwrap();
        b.game.store(false, Ordering::SeqCst);
        assert_eq!(b.switch.finish(&id, b.now + HOLD), Err(NO_GAME));
        b.switch.hear(Net::Stations, terms, &Event::Lost);
        assert_eq!(b.hold(Some(Net::Stations), What::Transmit, 2600), Err("not_connected"));
        b.switch.close();
        assert_eq!(b.hold(None, What::Disconnect, 1000), Err("busy"));
    }

    #[test]
    fn a_connect_that_is_on_its_way_can_still_be_stopped() {
        type Stop = fn(&Switch);
        let stops: [(Stop, Grant); 5] = [
            (|s| s.cut(TAC, By::Window), Grant::Paused), (|s| s.disconnect(TAC, By::Window), Grant::Paused), (|s| s.cut(TAC, By::Other), Grant::Given),
            (|s| s.revoke(TAC), Grant::None), (|s| s.revoke_all(), Grant::None),
        ];
        for (stop, grant) in stops {
            let mut b = Bench::new();
            let terms = b.offer(TAC);
            b.switch.grant(TAC, terms);
            assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Ok(()));
            assert_eq!(b.switch.show()["nets"]["tacnet"]["state"], "connecting");
            assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Err("already"));
            stop(&b.switch);
            assert!(!b.switch.agree(TAC, terms, By::Other));
            assert_eq!(b.switch.lock().lines[TAC as usize].grant(), grant);
        }
        // Without a hold of theirs, nothing of theirs is agreed to.
        let b = Bench::new();
        let terms = b.offer(TAC);
        b.switch.grant(TAC, terms);
        assert!(!b.switch.agree(TAC, terms, By::Other));
    }

    #[test]
    fn a_cut_in_the_window_also_ends_what_only_connects() {
        let mut b = Bench::new();
        let terms = b.offer(TAC);
        b.switch.grant(TAC, terms);
        assert_eq!(b.hold(Some(TAC), What::Connect, 2600), Ok(()));
        assert!(b.switch.agree(TAC, terms, By::Other));
        b.switch.cut(TAC, By::Window);
        assert!(b.switch.orders(TAC).borrow().is_off(terms));
        assert_eq!(b.switch.lock().lines[TAC as usize].grant(), Grant::Paused);
    }

    #[test]
    fn the_window_hears_of_an_order_that_was_taken_back_at_once() {
        let mut b = Bench::new();
        let terms = b.up(TAC);
        b.switch.grant(TAC, terms);
        assert_eq!(b.hold(Some(TAC), What::Transmit, 2600), Ok(()));
        assert!(b.switch.is_by_other(TAC));
        b.said();
        b.switch.cut(TAC, By::Other);
        let said = b.said();
        assert!(said.contains(&Said::CalledOff { net: TAC }) && said.iter().any(|said| matches!(said, Said::Note(_))), "{said:?}");
        b.switch.window_holds(true);
        b.switch.transmit(TAC, terms);
        assert!(b.air(TAC) && !b.switch.is_by_other(TAC));
        b.sent(terms);
        b.said();
        b.switch.cut(TAC, By::Window);
        assert!(!b.said().contains(&Said::CalledOff { net: TAC }), "that was on air, and the module says so");
    }

    #[test]
    fn who_was_just_assigned_stays_for_a_moment() {
        let bench = Bench::new();
        assert!(bench.switch.join(Some(Team::Alpha)) && bench.switch.join(Some(Team::Bravo)));
        bench.switch.assign(Some(Team::Echo));
        assert!(!bench.switch.join(Some(Team::Alpha)) && !bench.switch.join(None) && bench.switch.squad() == Some(Team::Echo));
        bench.switch.assign(Some(Team::Golf)); // who may assign can do it again
        assert_eq!(bench.switch.squad(), Some(Team::Golf));
        bench.switch.put(None); // and a new wing begins without a squad
        assert_eq!(bench.switch.squad(), None);
        std::thread::sleep(ASSIGNED);
        assert!(bench.switch.join(Some(Team::Alpha)));
    }

    #[test]
    fn a_hold_ends_when_the_way_in_closes_and_nothing_is_granted_then() {
        let b = Bench::new();
        let terms = b.up(TAC);
        b.switch.grant(TAC, terms);
        b.switch.begin(Some(TAC), What::Transmit, b.now).unwrap();
        b.said();
        b.switch.open(false);
        assert!(b.said().contains(&Said::LetGo { net: Some(TAC), what: What::Transmit, done: false }));
        b.switch.revoke_all();
        b.switch.grant(TAC, terms);
        assert_eq!(b.switch.lock().lines[TAC as usize].grant(), Grant::None);
    }
}

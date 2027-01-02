//! What the player sets up and agrees to, before the comms module does it, see `comms`. The terminal
//! and the window both use this, so that they cannot differ in what is sent.
//!
//! The player agrees once for a connection to a server. Every transmission needs an order of its own.
use crate::codes::{fingerprint_text, Address, Name, Server};
use crate::knock::Secret;
use crate::drawers::{self, Set, GROUPS, ITEMS};
use crate::hands::{Right, Rights};
use crate::model::{Beacon, Choice, Intent, Needs, Net, Status, Team, Words};
use crate::sighting::{away, words, Ending, Game, Guard, Source};
use crate::vault::Profile;
use crate::{game, names, FRIENDS, REMOTE_SERVERS};
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use zeroize::Zeroizing;

pub const GAME_SILENT: Duration = Duration::from_secs(5);

/// How long a transmission waits for the game to come back. The terms say so.
pub const RETURN: Duration = Duration::from_secs(120);

/// How the player comes into a squad.
#[derive(Clone)]
pub enum Entry {
    New,
    Code { squad: Name, secret: Secret },
    /// The squad of the last connection, where our place still is. See `comms::Den`.
    Back(Name),
}

/// What the player has set up. Nothing is sent before they agree to its terms.
#[derive(Clone)]
pub struct Plan {
    pub net: Net,
    pub server: Server,
    /// Only the Tacnet uses it.
    pub entry: Entry,
    pub callsign: String,
    /// On the Tacnet: what a new squad requires of its members, or what the player has agreed to share with this one
    /// because it does. It is in the choice as well, for as long as the squad lasts.
    pub needs: Needs,
    /// Always with what belongs to the net, see `Plan::new`.
    pub choice: Choice,
    /// On IFF, the friends who get something else than the choice says, and what.
    pub drawers: Vec<(String, Set)>,
    /// The friends who may press something in the game, or ask for it. Only the window fills it, see `hands`.
    pub hands: Vec<(String, Rights)>,
    /// Whether the player's own program can press for friends.
    pub presses: bool,
}

/// Those friends for whom the player has made a choice of their own.
pub fn drawers(profile: &Profile) -> Vec<(String, Set)> {
    profile.friends.iter().filter(|_| FRIENDS).filter_map(|friend| Some((friend.name.clone(), friend.gets()?))).collect()
}

/// Whether a friend gets to know about the helmet. Otherwise nobody looks for it in the game's log.
pub fn gives_helmet(profile: &Profile) -> bool {
    drawers(profile).iter().any(|(_, set)| set.has(drawers::HELMET))
}

impl Plan {
    /// Fails if the net cannot work like this.
    pub fn new(net: Net, server: Server, entry: Entry, callsign: String, choice: Choice, profile: &Profile) -> Result<Plan, String> {
        let typed = !callsign.trim().is_empty();
        let callsign = names::callsign(&callsign);
        if typed && callsign.is_empty() {
            return Err(names::NO_CALLSIGN.into());
        }
        let mut plan = Plan { net, server, entry, callsign, needs: Needs::default(), choice, drawers: Vec::new(), hands: Vec::new(), presses: false };
        plan.choose(net, choice, profile)?;
        Ok(plan)
    }

    pub fn requiring(self, needs: Needs) -> Plan {
        Plan { needs, choice: self.choice.with(needs), ..self }
    }

    pub fn choose(&mut self, net: Net, choice: Choice, profile: &Profile) -> Result<(), String> {
        let friends = FRIENDS && !profile.friends.is_empty();
        if net == Net::Iff && !friends {
            return Err("IFF reaches only your friends, and you have none here yet. Add one first.".into());
        }
        if self.callsign.is_empty() {
            return Err("You need a callsign. It does not have to be your account name.".into());
        }
        self.choice = choice.on(net).with(self.needs);
        self.net = net;
        self.drawers = if net == Net::Iff { drawers(profile) } else { Vec::new() };
        Ok(())
    }
}

// ---- the server

pub enum Trust {
    Known,
    New,
}

/// Whether the player trusts this server already. Another certificate than before is an error.
pub fn trust(profile: &Profile, server: &Server) -> Result<Trust, String> {
    let address = &server.address;
    if !REMOTE_SERVERS && !Address::read(address)?.is_this_computer() {
        return Err(format!("This build works with a server on this computer only, not with {address}."));
    }
    match profile.servers.get(address) {
        Some(known) if *known == server.fingerprint => Ok(Trust::Known),
        Some(known) => Err(format!(
            "STOP. {address} has another certificate than before, so this may be somebody else's server.\n  before  {}\n  now     {}\n\
             Nothing was sent. If its owner confirms the new one: verseband-terminal servers forget {address}",
            fingerprint_text(known), fingerprint_text(&server.fingerprint))),
        None => Ok(Trust::New),
    }
}

// ---- the game

/// Where the telemetry is now, from the game's settings. They can change while the game runs.
pub fn source(port: Option<u16>, folder: Option<&Path>) -> Result<Source, Ending> {
    // Another port may be another program. It must not get the real passphrase by accident.
    if port.is_some() && folder.is_none() { return Err(Ending::NoPassphrase) }
    let s = game::settings(folder).map_err(|_| Ending::NoPassphrase)?;
    if !s.enabled { return Err(Ending::SwitchedOff) }
    let guard = if port.is_some() { Guard::None } else { Guard::Folder(s.folder.clone()) };
    Ok(Source { port: port.unwrap_or(s.port), passphrase: s.passphrase, log: Some(s.folder), guard })
}

/// The same with a passphrase that the player typed.
pub fn typed(port: Option<u16>, folder: Option<&Path>, passphrase: Zeroizing<String>) -> Source {
    let guard = if port.is_some() { Guard::None } else { Guard::Name };
    Source { port: port.unwrap_or(game::DEFAULT_PORT), passphrase, guard, log: folder.map(Path::to_path_buf) }
}

/// Waits until the game has said something. If it says nothing at all, that is no error: it may be loading.
pub fn first_words(game: &watch::Receiver<Game>) -> Result<(), Ending> {
    let start = Instant::now();
    while start.elapsed() < GAME_SILENT {
        match &*game.borrow() {
            Game::Starting => {}
            Game::Playing(..) => return Ok(()),
            Game::Ended(ending) => return Err(*ending),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// What a message would say now.
pub fn now_words(game: &watch::Receiver<Game>, plan: &Plan, intent: Option<Intent>) -> Words {
    let say = |seen| words(seen, plan.net, &plan.callsign, plan.choice, intent);
    match &*game.borrow() {
        Game::Playing(seen, at) if at.elapsed() < GAME_SILENT => say(Some(seen)),
        Game::Playing(..) => say(None),
        _ if plan.net.needs_game() => say(None),
        Game::Ended(Ending::NotRunning | Ending::Closed) => away(&plan.callsign, plan.choice, intent, Status::NotInGame),
        // It may run all the same, such as with its telemetry off.
        _ => away(&plan.callsign, plan.choice, intent, Status::NoSignal),
    }
}

/// All values as they are now, and the beacon with everything that a friend can be given. What of it goes to
/// whom is `Given::new`.
pub fn now_all(game: &watch::Receiver<Game>) -> (Beacon, Vec<Option<String>>) {
    let all = Choice { handle: true, ship: true, condition: true, place: true, ..Choice::default() };
    let (beacon, frame, helmet) = match &*game.borrow() {
        Game::Playing(seen, at) if at.elapsed() < GAME_SILENT => (words(Some(seen), Net::Iff, "", all, None).friends, Some(seen.frame()), seen.helmet()),
        _ => (None, None, None),
    };
    let mut values = drawers::read(frame.as_deref());
    values[drawers::HELMET] = helmet.map(str::to_string);
    (beacon.unwrap_or_default(), values)
}

/// Whether the game runs and has said something. Without it, only friends get to know anything, see `Net::needs_game`.
pub fn has_game(game: &watch::Receiver<Game>) -> bool {
    matches!(&*game.borrow(), Game::Playing(..))
}

/// Whether the game says something at the moment.
pub fn has_signal(game: &watch::Receiver<Game>) -> bool {
    matches!(&*game.borrow(), Game::Playing(_, at) if at.elapsed() < GAME_SILENT)
}

/// Whether the game's log says that the player has left their shard.
pub fn has_left_shard(game: &watch::Receiver<Game>) -> bool {
    matches!(&*game.borrow(), Game::Playing(seen, _) if seen.has_left_shard())
}

/// The shard that the player is on, if the game says it.
pub fn shard(game: &watch::Receiver<Game>) -> Option<String> {
    match &*game.borrow() {
        Game::Playing(seen, at) if at.elapsed() < GAME_SILENT => seen.shard().map(str::to_string),
        _ => None,
    }
}

/// Where the player is, if the game says it. For the distances on this computer, whether or not anybody gets it.
pub fn place(game: &watch::Receiver<Game>) -> Option<String> {
    match &*game.borrow() {
        Game::Playing(seen, at) if at.elapsed() < GAME_SILENT => seen.place().map(str::to_string),
        _ => None,
    }
}

/// The class of the vehicle that the player controls, such as DRAK_Cutlass_Black, and its name.
/// This is for the player's own window. The class is never sent.
pub fn own_vehicle(game: &watch::Receiver<Game>) -> Option<(String, String)> {
    match &*game.borrow() {
        Game::Playing(seen, at) if at.elapsed() < GAME_SILENT => seen.own_vehicle().map(|(class, name)| (class.into(), name.into())),
        _ => None,
    }
}

// ---- the terms

/// One heading of the terms, and its lines.
pub type Term = (&'static str, Vec<String>);

/// What goes out with the ship and the condition, on the Tacnet and to friends.
fn how(choice: &Choice) -> Vec<String> {
    let mark = |on: bool, what: &str| format!("{:<8}{what}", if on { "yes" } else { "no" });
    let mut lines = vec![mark(choice.ship, "the name of the ship or vehicle you control")];
    lines.push(mark(choice.condition, "your condition: health, downed or dead, and alerts for missiles,"));
    lines.push("        fire and damage. An alert can show that you are in a ship".into());
    lines.push(mark(choice.ship && choice.condition, "of your ship: hull, shields, fuel, mode, decoys, noise, warning"));
    lines.push("        lights, and your seat".into());
    lines.push(mark(choice.place, "your location, as the star map names it"));
    lines.push(mark(choice.place && choice.ship && choice.condition, "where a quantum jump goes, and when it arrives"));
    lines
}

const STATUS: [&str; 2] = ["the status that you set yourself, such as Looking for group: Mining.", "        While you set none, there is none"];
const SHARD: [&str; 2] = ["whether you are on the same shard as they are, but not which one.", "        Who tries out all shard ids could still find that out"];
const BRIDGE: &str = "        while you also use All stations: which contact there is you,";
const BRIDGE_MORE: &str = "        so that you are not shown twice";

/// The one case in which something is sent without a new hold.
const PAUSE: [&str; 3] = ["If the game's telemetry stops while you transmit, you are silent.", "If it is back within 2 minutes, the transmission goes on by", "itself, unless you cut it. After that it has ended."];

/// Friends stay connected without the game.
const AWAY: [&str; 3] = ["This also works without the game, and goes on when you close it.", "Then your friends get only your callsign, the status that you set,", "and that you are not in the game."];

/// What a friend gets who has a choice of their own. A short list has the names, a long one says how many.
fn drawer(name: &str, set: &Set) -> Vec<String> {
    let groups: Vec<String> = GROUPS.iter().filter_map(|(key, group)| {
        let (mut all, mut on) = (0, Vec::new());
        for (at, item) in ITEMS.iter().enumerate().filter(|(_, item)| item.group == *key) {
            all += 1;
            if set.has(at) { on.push(item.label) }
        }
        // These are the ones that nobody should overlook.
        let named = on.len() <= 4 || matches!(*key, "private" | "job");
        match on.len() {
            0 => None,
            n if named => Some(format!("{group}: {}{}", on.join(", "), if n == all { " (all)" } else { "" })),
            n if n == all => Some(format!("{group}: all {all}")),
            n => Some(format!("{group}: {n} of {all}")),
        }
    }).collect();
    let mut lines = vec![format!("{:<8}to {name}, instead of what is above: {} of {} values.", "own", set.count(), ITEMS.len())];
    lines.extend(groups.into_iter().map(|line| format!("        {line}.")));
    if set.has(drawers::HELMET) { lines.push("        With it whether your helmet is on. That comes from the game's log.".into()) }
    lines
}

/// Which friends control what.
fn hands(all: &[(String, Rights)]) -> Vec<String> {
    let mut lines = Vec::new();
    for (name, rights) in all {
        let (yes, ask) = (rights.names(Right::Yes).join(", "), rights.names(Right::Ask).join(", "));
        if !yes.is_empty() { lines.push(format!("{:<8}{name} presses, and it happens at once, without you: {yes}.", "yes")) }
        if !ask.is_empty() { lines.push(format!("{:<8}{name} may ask, and you press: {ask}.", "ask")) }
    }
    lines.push("Only while you transmit on this net. \"Yes\" is against CIG's terms, which say that the player controls each action. Your account is at risk.".into());
    lines
}

/// All that the player agrees to. `send` and `stop` say how in the terminal or the window.
pub fn terms(plan: &Plan, api: Option<u16>, now: &Words, more: &[Term], send: &str, stop: &str) -> Vec<Term> {
    let Plan { net, choice, .. } = plan;
    let mark = |on: bool, what: &str| format!("{:<8}{what}", if on { "yes" } else { "no" });
    let always = |what: &str| format!("{:<8}{what}", "always");
    let lines = |lines: &[&str]| lines.iter().map(|l| l.to_string()).collect::<Vec<_>>();
    let (sees, sent, never) = match net {
        Net::Tacnet => {
            let mut sent = vec![always(&format!("your callsign: {}", plan.callsign))];
            sent.extend(how(choice));
            sent.push(mark(choice.ship, "whether you are on foot, in EVA, seated, driving, landed, flying"));
            sent.push("        or in quantum travel".into());
            sent.push(mark(choice.intent, STATUS[0]));
            sent.push(STATUS[1].into());
            sent.push(always("your in-game handle, as soon as the game names it"));
            sent.push(always(SHARD[0]));
            sent.push(SHARD[1].into());
            sent.push(BRIDGE.into());
            sent.push(BRIDGE_MORE.into());
            if FRIENDS {
                sent.push(always("a sign by which only your friends recognise you, also those"));
                sent.push("        that you add while you are connected".into());
            }
            let mut sees = lines(&["The members of the squad: everybody who comes in with its code.", "Every member can pass the code on, or make a new one."]);
            if plan.needs.any() { sees.push(format!("Every member has to share: {}. That stays so for as long as you are in it.", plan.needs.text())) }
            (sees, sent, "")
        }
        Net::Iff => (
            lines(&["Only friends that you added and who added you, wherever they are", "on this server. No code is needed."]),
            [vec![
                always(&format!("your callsign: {}", plan.callsign)),
                always("a sign by which only your friends recognise you, also those"),
                "        that you add while you are connected".into(),
                always("your in-game handle, as soon as the game names it"),
            ], how(choice), vec![
                mark(choice.ship && choice.condition, "whether you are on foot, in EVA, seated, driving, landed, flying"),
                "        or in quantum travel".into(),
                mark(choice.flight, "everything in the groups Flight and Weapons, such as your speed,"),
                "        heading, guns and decoys".into(),
                mark(choice.money, "your money and your CrimeStat"),
                mark(choice.intent, STATUS[0]),
                STATUS[1].into(),
                always(SHARD[0]),
                SHARD[1].into(),
                BRIDGE.into(),
                BRIDGE_MORE.into(),
            ], plan.drawers.iter().flat_map(|(name, set)| drawer(name, set)).collect(), match plan.drawers.is_empty() {
                true => vec![],
                false => vec!["        The callsign and which contact there is you: as above, for all friends.".into()],
            }].concat(),
            "",
        ),
        Net::Stations => (
            lines(&["Every player who listens on this server, on any shard, so strangers.", "Treat it as public. You see how many listen, also those who say", "nothing."]),
            vec![
                always(&format!("your callsign: {}", plan.callsign)),
                mark(choice.place, "your location, as the star map names it. Strangers can"),
                "        use it to find and hunt you".into(),
                mark(choice.intent, STATUS[0]),
                STATUS[1].into(),
                always(SHARD[0]),
                SHARD[1].into(),
                always("a key that is good for this transmission only, so that others"),
                "        can seal what they say for you. It shows that you listen".into(),
            ],
            "Your in-game handle, your ship, what you do in it and your condition. ",
        ),
    };
    let server = match net {
        Net::Tacnet => lines(&["Cannot read it. It sees your IP address, when you are", "connected, and who is in the squad together."]),
        Net::Iff => lines(&["Cannot read it. It sees your IP address, when you are", "connected, and that you use IFF, but not who your friends are. If", "friends have a choice of their own, it sees that there are some."]),
        Net::Stations => lines(&["Its owner can listen like every other stranger. What was said before", "that stays closed to them. It sees your IP address."]),
    };
    let mut server = server;
    server.extend(lines(&["It also sees when something changes, and many messages in a short", "time look like a fight. A service in front of it, such as Cloudflare,", "sees your IP address and the times. If you use two nets", "there, it can tell that both are you."]));
    let connects = match (net, &plan.entry) {
        (Net::Iff, _) => lines(&["Connects to the server and stays connected until you disconnect.", "It shares data about you only while you transmit.", AWAY[0], AWAY[1], AWAY[2]]),
        (Net::Stations, _) => lines(&["Connects to the server and stays connected until you disconnect.", "It shares data about you only while you transmit.", PAUSE[0], PAUSE[1], PAUSE[2]]),
        (_, entry) => {
            let first = match entry {
                Entry::New => "Connects to the server and starts a new squad.".to_string(),
                Entry::Code { squad, .. } => format!("Connects to the server and joins the squad {}.", String::from_utf8_lossy(squad)),
                Entry::Back(squad) => format!("Connects to the server and goes back to your squad {}.", String::from_utf8_lossy(squad)),
            };
            let mut all: Vec<String> = first.lines().map(str::to_string).collect();
            all.extend(lines(&["You stay in it until you disconnect. The others see that somebody", "is there. Only while you transmit do they learn anything about you.", "The leader can remove others.", PAUSE[0], PAUSE[1], PAUSE[2]]));
            all
        }
    };
    let mut kept = lines(&["Nothing on a disk. The others forget you as soon as you stop. If only", "your signal is lost, they see your last message for 5 more minutes.", "They can still record their screens, and their apps can read what", "they see. AI apps usually send that to their provider."]);
    if *net == Net::Iff {
        kept.extend(lines(&["To notice another callsign, your friends keep a mark of yours. It does", "not say what the name is."]));
    }
    if *net == Net::Tacnet {
        kept.extend(lines(&["The server keeps your place in the squad for 5 minutes if the", "connection is lost, in memory only. Then you are out."]));
    }
    if *net != Net::Tacnet {
        kept.extend(lines(&["While you transmit, the server keeps your last message, sealed and in", "memory only, for those who come later."]));
    }
    let own = !plan.drawers.is_empty();
    let (iff, second) = (*net == Net::Iff, *net == Net::Iff && choice.has_more());
    let turns = own || !plan.hands.is_empty();
    let mut often = vec!["While you transmit: when something changes, at most twice a second,".to_string(), "and at least every 15 seconds. Right now it would be:".into(), now.text(*net)];
    if turns { often.push("Friends with a choice of their own take turns: one of them every 2 seconds.".into()) }
    if second { often.push("What your friends get besides callsign, handle, ship and location is in a second message. The server can tell that there is one. If only its values change, it comes every 4 seconds.".into()) }
    let nothing = if iff && choice.money {
        vec!["Your contracts, cargo, hunger or heart rate, unless a friend above has".to_string(), "a choice of their own, or your telemetry passphrase. Your permanent id".into(), "goes only to a friend you add, after both of you have compared the number.".into()]
    } else if own {
        vec![format!("Your telemetry passphrase. To all friends but {}:", plan.drawers.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ")), format!("{}your money, CrimeStat, contracts, hunger or", never.replace("Your", "your").replace(". ", ", ")), "heart rate. Your permanent id goes only to a friend you add, after both of".into(), "you have compared the number.".into()]
    } else {
        vec![format!("{never}Your money, CrimeStat, contracts, cargo, hunger"), "or heart rate, or your telemetry passphrase. Your permanent id goes only".into(), "to a friend you add, after both of you have compared the number.".into()]
    };
    if plan.presses { often.push("If you press something for a friend, that goes out at once, as one message more. The server can tell that it was a press, but not which or for whom.".into()) }
    let log = if plan.drawers.iter().any(|(_, set)| set.has(drawers::HELMET)) {
        ["game's log, Game.log, it looks up which shard you are on and, for the", "friends who get it, whether your helmet is on. Nothing else."]
    } else {
        ["game's log, Game.log, it only looks up which shard you are on.", ""]
    };
    let mut all = vec![
        (net.name(), lines(&net.meaning())),
        ("What it does", connects),
        ("Reads here", lines(&["The game's telemetry. Its passphrase comes from the game's settings,", "or from you, and goes back to the game only. It is not saved. In the", log[0], log[1], "The rest of it is for nobody but you, unless you gave it to a friend."])),
        ("Sent through", vec![plan.server.address.clone()]),
        ("Who sees it", sees),
        ("The server", server),
        ("What is sent", sent),
        ("How often", often),
        ("Never sent", nothing),
        ("Kept", kept),
    ];
    if !plan.hands.is_empty() { all.insert(4, ("High risk: friends at your controls", hands(&plan.hands))) }
    if let Some(port) = api {
        all.push(("On this PC", vec![format!("Your apps can see who is online at http://127.0.0.1:{port}"), "while this runs. They need the API key.".into()]));
    }
    all.extend(more.iter().cloned());
    all.push(("To transmit", vec![send.into()]));
    all.push(("To stop", vec![stop.into()]));
    all.push(("You agree", lines(&["To this, for this net only, until you disconnect. If you take something", "away meanwhile, that counts at once. More goes out only after you have", "confirmed it."])));
    let limit = if plan.hands.is_empty() { "Cloud Imperium. It never presses anything in the game by itself." } else { "Cloud Imperium. In the game it presses only what is under \"High risk\"." };
    all.push(("Limits", lines(&["Unofficial prototype for a demonstration. Not made or endorsed by", limit])));
    all
}

// ---- orders

/// What the player wants the module to do. The newest orders count, so an old one cannot act later.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Orders {
    /// Modules for terms up to this number have to disconnect.
    off: u64,
    /// Whether to keep the place in the squad for a new agreement.
    keep: bool,
    /// For which terms to transmit, and the number of the transmission.
    send: Option<(u64, u64)>,
    count: u64,
    /// What the modules for these terms send now, if it is something else than at their start.
    gives: Option<(u64, Choice)>,
    /// The status that the player has set, for all modules whose terms have it.
    pub intent: Option<Intent>,
    /// The squad of the wing that the player is in. Only the module of the Tacnet looks at it.
    pub squad: Option<Team>,
}

impl Orders {
    pub fn transmit(&mut self, terms: u64) {
        self.count += 1;
        self.send = Some((terms, self.count));
    }

    pub fn cut(&mut self) {
        self.send = None;
    }

    /// Whether the player has agreed to it is up to who calls this, see `Switch`.
    pub fn give(&mut self, terms: u64, choice: Choice) {
        self.gives = Some((terms, choice));
    }

    pub(crate) fn choice(&self, terms: u64) -> Option<Choice> {
        self.gives.filter(|(of, _)| *of == terms).map(|(_, choice)| choice)
    }

    pub fn is_sending(&self) -> bool {
        self.send.is_some()
    }

    pub fn disconnect(&mut self, up_to: u64) {
        self.off = self.off.max(up_to);
        self.keep = false;
        self.cut();
    }

    /// The same, but the player only wants to send something else, and stays in the squad.
    pub fn change(&mut self, up_to: u64) {
        let gone = self.off >= up_to && !self.keep;
        self.disconnect(up_to);
        self.keep = !gone;
    }

    pub fn keeps(&self) -> bool {
        self.keep
    }

    pub fn is_off(&self, terms: u64) -> bool {
        self.off >= terms
    }

    /// The number of the transmission that these terms are to make now.
    pub(crate) fn on_air(&self, terms: u64) -> Option<u64> {
        self.send.filter(|(of, _)| *of == terms && !self.is_off(terms)).map(|(_, number)| number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_orders_count_and_only_for_their_terms() {
        let mut orders = Orders::default();
        assert_eq!(orders.on_air(1), None);
        orders.transmit(1);
        assert_eq!((orders.on_air(1), orders.on_air(2)), (Some(1), None));
        orders.cut();
        assert_eq!(orders.on_air(1), None);
        orders.transmit(1);
        assert_eq!(orders.on_air(1), Some(2), "a new transmission, not the old one");
        orders.disconnect(1);
        orders.transmit(1);
        assert_eq!(orders.on_air(1), None, "disconnected stays disconnected");
        assert!(orders.is_off(1) && !orders.is_off(2));
        orders.change(1);
        assert!(!orders.keeps(), "it was a goodbye already");
        orders.change(2);
        assert!(orders.is_off(2) && orders.keeps());
        orders.disconnect(2);
        assert!(!orders.keeps());
    }

    #[test]
    fn a_net_that_cannot_work_is_refused() {
        let server = Server { address: "http://127.0.0.1:1".into(), fingerprint: [1; 32], pass: None };
        let mut profile = Profile::default();
        let plan = |net, callsign: &str, profile: &Profile| Plan::new(net, server.clone(), Entry::New, callsign.into(), Choice { friends: true, ..Choice::default() }, profile);
        assert!(plan(Net::Tacnet, "", &profile).is_err() && plan(Net::Stations, "", &profile).is_err());
        assert!(plan(Net::Iff, "Ada", &profile).is_err());
        let alone = plan(Net::Tacnet, "Ada", &profile).ok().unwrap();
        assert!(alone.choice.friends == FRIENDS && alone.choice.callsign && !alone.choice.ship && alone.choice.handle);
        let stations = Plan::new(Net::Stations, server.clone(), Entry::New, "Ada".into(), Choice { handle: true, ship: true, condition: true, place: true, flight: true, money: true, ..Choice::default() }, &profile).ok().unwrap();
        assert_eq!(stations.choice, Choice { callsign: true, place: true, ..Choice::default() });
        if FRIENDS {
            profile.friends.push(crate::friends::Friend { name: "Bob".into(), id: [9; 32], gives: None, lets: Default::default() });
            let iff = plan(Net::Iff, "Ada", &profile).ok().unwrap();
            assert!(iff.choice.friends && iff.choice.callsign && !iff.choice.ship && iff.choice.handle);
        }
    }

    #[test]
    fn the_terms_name_what_goes_out_and_never_deny_it() {
        let server = Server { address: "http://127.0.0.1:1".into(), fingerprint: [1; 32], pass: None };
        let mut profile = Profile::default();
        profile.friends.push(crate::friends::Friend { name: "Bob".into(), id: [9; 32], gives: None, lets: Default::default() });
        let text = |net, choice| {
            let plan = Plan::new(net, server.clone(), Entry::New, "Ada".into(), choice, &profile).ok().unwrap();
            terms(&plan, None, &Words::default(), &[], "send", "stop").into_iter().map(|(head, lines)| format!("{head}: {}", lines.join("\n"))).collect::<Vec<_>>().join("\n")
        };
        let (none, all) = (Choice::default(), Choice { handle: true, ship: true, condition: true, place: true, flight: true, money: true, ..Choice::default() });
        for net in Net::ALL { assert!(text(net, none).contains("always  your callsign: Ada") && text(net, none).contains("no      your location")) }
        for net in [Net::Tacnet, Net::Iff] { assert!(text(net, none).contains("always  your in-game handle")) }
        for part in ["your condition", "of your ship: hull", "everything in the groups Flight and Weapons", "your money and your CrimeStat"] {
            assert!(text(Net::Iff, none).contains(&format!("no      {part}")) && text(Net::Iff, all).contains(&format!("yes     {part}")), "{part}");
        }
        let never = |text: &str| text.split_once("Never sent: ").unwrap().1.split_once("Kept: ").unwrap().0.to_lowercase();
        assert!(never(&text(Net::Iff, none)).contains("money") && !never(&text(Net::Iff, all)).contains("money"));
        assert!(!never(&text(Net::Iff, all)).contains("health") && never(&text(Net::Tacnet, all)).contains("money"));
        assert!(text(Net::Tacnet, Choice { condition: true, ..none }).contains("no      of your ship: hull"));
    }

    #[test]
    fn the_terms_say_who_controls_what_and_else_not_a_word() {
        let server = Server { address: "http://127.0.0.1:1".into(), fingerprint: [1; 32], pass: None };
        let mut profile = Profile::default();
        profile.friends.push(crate::friends::Friend { name: "Bob".into(), id: [9; 32], gives: None, lets: Default::default() });
        let mut plan = Plan::new(Net::Iff, server, Entry::New, "Ada".into(), Choice::default(), &profile).ok().unwrap();
        let text = |plan: &Plan| format!("{:?}", terms(plan, None, &Words::default(), &[], "send", "stop"));
        let plain = text(&plan);
        assert!(plain.contains("never presses anything in the game by itself") && !plain.contains("High risk") && !plain.contains("press something for a friend"));
        plan.presses = true;
        assert!(text(&plan).contains("If you press something for a friend") && !text(&plan).contains("High risk"));
        let mut some = Rights::default();
        (some.0[1], some.0[6]) = (Right::Yes, Right::Ask);
        plan.hands.push(("Bob".into(), some));
        let all = text(&plan);
        for part in ["High risk", "Bob presses, and it happens at once, without you: Landing gear.", "Bob may ask, and you press: Self-destruct.", "against CIG's terms", "Your account is at risk", "take turns"] { assert!(all.contains(part), "{part}") }
        assert!(!all.contains("never presses"));
    }
}

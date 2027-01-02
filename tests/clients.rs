//! The real client against the real server. Only the game is played by the test.
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn, JoinHandle};
use std::time::{Duration, Instant};
use tokio::io::{copy_bidirectional, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch, Notify};
use verseband::api::Board;
use verseband::codes::{read_short, Code, Key, Name, Server};
use verseband::comms::{self, Act, Controls, Den, Event, Who};
use verseband::crypto::{nothing_for_friends, Message, Session, State};
use verseband::drawers::{self, Set, ITEMS, PLACE};
use verseband::fit::{About, Part};
use verseband::friends::{Friend, Identity};
use verseband::hands::{Right, Rights};
use verseband::knock::{Knocking, Place, Secret};
use verseband::link::{Failure, Link};
use verseband::wing::Kind;
use verseband::model::{Activity, Beacon, Call, Choice, Intent, Needs, Net, Team};
use verseband::overture::{Step, Wish};
use verseband::places;
use verseband::relay::{kind, serve, Certificate, Rules};
use verseband::share::{Entry, Orders, Plan};
use verseband::sighting::{Ending, Game, Sighting};
use verseband::squad::{room_of, Newcomer, Secrets, Squad, Talk};
use verseband::vault::Profile;
use verseband::wire::Also;

const PATIENCE: Duration = Duration::from_secs(12);

/// A server, and in front of it a line that the test can cut.
struct Place1 {
    server: Server,
    cut: Arc<Notify>,
    /// Where the server listens now, with which certificate and rules, and in which runtime.
    to: Arc<Mutex<SocketAddr>>,
    certificate: String,
    rules: Rules,
    runs: Option<tokio::runtime::Runtime>,
    _runtime: tokio::runtime::Runtime,
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

fn run(certificate: &str, rules: Rules) -> (SocketAddr, tokio::runtime::Runtime) {
    let runtime = runtime();
    let certificate: Certificate = serde_json::from_str(certificate).unwrap();
    let inner = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
    let to = inner.local_addr().unwrap();
    runtime.spawn(async move { serve(inner, &certificate, rules).await });
    (to, runtime)
}

impl Place1 {
    /// The server ends, forgets everything, and starts again.
    fn restart(&mut self) {
        self.runs.take().unwrap().shutdown_timeout(Duration::from_secs(1));
        self.cut.notify_waiters();
        let (to, runs) = run(&self.certificate, self.rules.clone());
        *self.to.lock().unwrap() = to;
        self.runs = Some(runs);
    }
}

fn server() -> Place1 {
    server_with(Rules::default())
}

fn server_with(rules: Rules) -> Place1 {
    let runtime = runtime();
    let cut = Arc::new(Notify::new());
    let made = Certificate::new().unwrap();
    let certificate = serde_json::to_string(&made).unwrap();
    let (to, runs) = run(&certificate, rules.clone());
    let to = Arc::new(Mutex::new(to));
    let server = runtime.block_on(async {
        let outer = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Server { address: format!("http://{}", outer.local_addr().unwrap()), fingerprint: made.fingerprint(), pass: rules.pass };
        let to = to.clone();
        let cut = cut.clone();
        tokio::spawn(async move {
            while let Ok((mut here, _)) = outer.accept().await {
                let (cut, to) = (cut.clone(), *to.lock().unwrap());
                tokio::spawn(async move {
                    let Ok(mut there) = TcpStream::connect(to).await else { return };
                    tokio::select! { _ = copy_bidirectional(&mut here, &mut there) => {}, () = cut.notified() => {} }
                });
            }
        });
        server
    });
    Place1 { server, cut, to, certificate, rules, runs: Some(runs), _runtime: runtime }
}

fn part(n: u8, body: &[u8]) -> Vec<u8> {
    [&[n << 3 | 2, body.len() as u8], body].concat()
}

/// What the game says: health, the money, and a shard if there is one.
fn frame(hp: f32, shard: &str) -> Vec<u8> {
    let float = |n: u8, value: f32| [&[n << 3 | 5], &value.to_le_bytes()[..]].concat();
    let vitals = part(1, &[float(1, hp), float(2, 100.0)].concat());
    let debug = if shard.is_empty() { vec![] } else { part(5, &part(10, shard.as_bytes())) };
    [part(6, &[part(1, &vitals), part(2, &[4 << 3, 99])].concat()), part(9, &[vec![1 << 3, 3], debug].concat())].concat()
}

/// One person with one program. Every net has its own module.
struct Player {
    name: &'static str,
    board: Board,
    profile: Profile,
    says: Arc<Mutex<Vec<u8>>>,
    game: watch::Receiver<Game>,
}

struct Module {
    orders: watch::Sender<Orders>,
    acts: mpsc::UnboundedSender<Act>,
    events: Receiver<Event>,
    seen: Vec<Event>,
    end: JoinHandle<(Result<String, String>, Option<Den>)>,
    friends: watch::Sender<Vec<Friend>>,
}

impl Player {
    fn new(name: &'static str) -> Player {
        let says = Arc::new(Mutex::new(frame(100.0, "")));
        let (tell, game) = watch::channel(Game::Starting);
        let from = says.clone();
        spawn(move || while !tell.is_closed() {
            let frame = from.lock().unwrap().clone();
            // Nothing at all: the game is gone.
            tell.send_replace(if frame.is_empty() { Game::Ended(Ending::Closed) } else { Game::Playing(Sighting::from_frame(&frame).unwrap(), Instant::now()) });
            sleep(Duration::from_millis(50));
        });
        // Without the game an order to transmit is refused, and on a busy computer it takes a moment to be there.
        while !matches!(*game.borrow(), Game::Playing(..)) { sleep(Duration::from_millis(5)) }
        Player { name, board: Board::default(), profile: Profile::default(), says, game }
    }

    fn game(&self, hp: f32, shard: &str) {
        *self.says.lock().unwrap() = frame(hp, shard);
    }

    fn quit(&self) {
        self.says.lock().unwrap().clear();
    }

    fn start(&self, net: Net, server: &Server, entry: Entry, den: Option<Den>) -> Module {
        self.start_with(net, server, entry, den, true)
    }

    /// Into a squad that requires this, or a new one that does.
    fn start_needing(&self, server: &Server, entry: Entry, needs: Needs) -> Module {
        self.start_all(Net::Tacnet, server, entry, None, true, needs)
    }

    /// `hands`: whether this program may have to do with presses at all.
    fn start_with(&self, net: Net, server: &Server, entry: Entry, den: Option<Den>, hands: bool) -> Module {
        self.start_all(net, server, entry, den, hands, Needs::default())
    }

    fn start_all(&self, net: Net, server: &Server, entry: Entry, den: Option<Den>, hands: bool, needs: Needs) -> Module {
        let choice = Choice { handle: net == Net::Iff, ship: net == Net::Tacnet, condition: net == Net::Tacnet, place: true, ..Choice::default() };
        let plan = Plan::new(net, server.clone(), entry, self.name.into(), choice, &self.profile).unwrap().requiring(needs);
        let (orders, hear) = watch::channel(Orders::default());
        let (acts, inbox) = mpsc::unbounded_channel();
        let (friends, news) = watch::channel(self.profile.friends.clone());
        let (tell, events) = channel();
        let (profile, game, board, name) = (self.profile.clone(), self.game.clone(), self.board.clone(), self.name);
        let end = spawn(move || {
            let done = comms::run(plan, &profile, game, &board, Controls { orders: hear, acts: inbox, friends: news, terms: 1, hands, den }, Box::new(move |event| drop(tell.send(event))));
            println!("{name} ends: {:?}", done.0);
            done
        });
        Module { orders, acts, events, seen: Vec::new(), end, friends }
    }

    /// Who is there, with the callsign, the nets and the health.
    fn sees(&self) -> Vec<(String, usize, Option<u64>)> {
        let all = self.board.snapshot();
        let contacts = all["contacts"].as_array().unwrap().iter().filter(|c| c["lost"] == false);
        contacts.map(|c| (c["callsign"].as_str().unwrap().to_string(), c["nets"].as_array().unwrap().len(), c["condition"]["hp"].as_u64())).collect()
    }

    fn names(&self) -> String {
        self.sees().iter().map(|(name, ..)| name.as_str()).collect::<Vec<_>>().join(" ")
    }
}

impl Module {
    fn wait<T>(&mut self, what: &str, pick: impl Fn(&Event) -> Option<T>) -> T {
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            if let Ok(event) = self.events.recv_timeout(Duration::from_millis(100)) {
                let picked = pick(&event);
                self.seen.push(event);
                if let Some(picked) = picked { return picked }
            }
            assert!(!self.end.is_finished() || start.elapsed() < PATIENCE / 2, "no {what}, the module has ended"); // its last events come first
        }
        panic!("no {what} in {:?}", self.seen.iter().filter(|e| !matches!(e, Event::Group(_) | Event::Sent { .. })).collect::<Vec<_>>());
    }

    fn door(&mut self) -> (String, String) {
        self.wait("door", |event| if let Event::Door { code, invite, .. } = event { Some((code.clone(), invite.clone())) } else { None })
    }

    fn transmit(&self) {
        self.orders.send_modify(|orders| orders.transmit(1));
    }

    fn note(&mut self) -> String {
        self.wait("note", |event| if let Event::Note(note) = event { Some(note.clone()) } else { None })
    }

    fn all<T>(&mut self, pick: impl Fn(&Event) -> Option<T>) -> Vec<T> {
        self.seen.extend(self.events.try_iter());
        self.seen.iter().filter_map(pick).collect()
    }

    fn count(&mut self, pick: impl Fn(&Event) -> bool) -> usize {
        self.seen.extend(self.events.try_iter());
        self.seen.iter().filter(|event| pick(event)).count()
    }

    /// Not for ever, or one that never ends would keep all tests waiting.
    fn ends(self) -> (Result<String, String>, Option<Den>) {
        let start = Instant::now();
        while !self.end.is_finished() {
            assert!(start.elapsed() < 3 * PATIENCE, "the module does not end: {:?}", self.events.try_iter().filter(|e| !matches!(e, Event::Group(_) | Event::Sent { .. })).collect::<Vec<_>>());
            sleep(Duration::from_millis(25));
        }
        self.end.join().unwrap()
    }

    fn disconnect(self) -> (Result<String, String>, Option<Den>) {
        self.orders.send_modify(|orders| orders.disconnect(1));
        self.ends()
    }
}

fn until(what: &str, mut is: impl FnMut() -> bool) -> Duration {
    let start = Instant::now();
    while !is() {
        assert!(start.elapsed() < PATIENCE, "never: {what}");
        sleep(Duration::from_millis(25));
    }
    start.elapsed()
}

fn by_code(code: &str) -> Entry {
    let (squad, secret) = read_short(code).unwrap();
    Entry::Code { squad, secret: Secret::Short(secret) }
}

#[test]
fn a_squad_hears_every_change_soon_and_nothing_twice() {
    let at = server();
    let (ada, bob, cleo) = (Player::new("Ada"), Player::new("Bob"), Player::new("Cleo"));
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    b.door();
    a.transmit();
    b.transmit();
    until("Ada and Bob", || ada.names() == "Bob" && bob.names() == "Ada");
    // Who comes later sees all at once, though nothing changes for them.
    let mut c = cleo.start(Net::Tacnet, &at.server, by_code(&code), None);
    c.door();
    sleep(Duration::from_secs(3));
    assert_eq!(cleo.names(), "", "who does not transmit sees nobody");
    c.transmit();
    let took = until("all three", || cleo.names() == "Ada Bob" && ada.names() == "Bob Cleo");
    assert!(took < Duration::from_millis(4500), "{took:?}"); // the marks rest for 3 s, and the answers are spread over 1 s
    // A changed health is there after two seconds at the latest.
    ada.game(40.0, "");
    let took = until("the new health", || bob.sees()[0].2 == Some(40));
    assert!(took < Duration::from_millis(2500), "{took:?}");
    // Then there is silence, but for the signs of life.
    sleep(Duration::from_secs(3));
    let sent = |module: &mut Module| module.count(|event| matches!(event, Event::Sent { .. }));
    let before = sent(&mut a);
    sleep(Duration::from_secs(20));
    let more = sent(&mut a) - before;
    assert!((1..=2).contains(&more), "{more} messages in 20 seconds");
    assert_eq!(bob.names(), "Ada Cleo");
    for module in [a, b, c] { assert_eq!(module.disconnect().0, Ok("Disconnected.".into())) }
}

#[test]
fn who_goes_or_is_taken_out_cannot_come_back_with_the_old_code() {
    let at = server();
    let (ada, bob, cleo) = (Player::new("Ada"), Player::new("Bob"), Player::new("Cleo"));
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (old, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&old), None);
    let mut c = cleo.start(Net::Tacnet, &at.server, by_code(&old), None);
    (b.door(), c.door());
    [&a, &b, &c].iter().for_each(|module| module.transmit());
    until("all three", || ada.names() == "Bob Cleo" && bob.names() == "Ada Cleo");
    // Ada takes Cleo out.
    let id = ada.board.snapshot()["contacts"][1]["id"].as_str().unwrap().to_string();
    let id: Key = data_encoding::BASE64URL_NOPAD.decode(id.as_bytes()).unwrap().try_into().unwrap();
    a.acts.send(Act::Remove(id)).unwrap();
    assert_eq!(b.note(), "Ada removed Cleo from the squad.");
    assert_eq!(a.note(), "You removed Cleo from the squad.");
    let (end, den) = c.ends();
    assert!(end.unwrap_err().starts_with("Ada removed you") && den.is_none());
    until("two", || ada.names() == "Bob" && bob.names() == "Ada");
    let (new, _) = a.door();
    assert!(new != old && b.door().0 == new, "both have the same new code, and nobody sent it");
    let late = cleo.start(Net::Tacnet, &at.server, by_code(&old), None);
    assert!(late.ends().0.unwrap_err().starts_with("Wrong or outdated code"));
    sleep(Duration::from_secs(4)); // the server lets only so many knock from one address
    // The new one works. When Bob goes by himself, there is another one again.
    let mut c = cleo.start(Net::Tacnet, &at.server, by_code(&new), None);
    c.door();
    b.disconnect().0.unwrap();
    let after = a.door().0;
    assert!(after != new && c.door().0 == after);
    assert_eq!(a.count(|event| matches!(event, Event::Note(_))), 1, "who goes by themselves was not taken out");
}

/// The choice of these players has no status.
#[test]
fn nobody_gets_into_a_squad_without_a_yes_to_what_it_requires() {
    let at = server();
    let (ada, bob, cleo) = (Player::new("Ada"), Player::new("Bob"), Player::new("Cleo"));
    let needs = Needs::of(Choice { place: true, intent: true, ..Choice::default() });
    let mut a = ada.start_needing(&at.server, Entry::New, needs);
    let (code, invite) = a.door();
    a.transmit();
    // With the code, the door says it. Bob stays out, and the squad hears nothing of him.
    for known in [Needs::default(), Needs::of(Choice { place: true, ship: true, ..Choice::default() })] {
        let b = bob.start_needing(&at.server, by_code(&code), known);
        let why = b.end.join().unwrap().0.unwrap_err();
        assert_eq!(why, "This squad requires every member to share: your location, your status. Nothing was sent.");
        let said: Vec<Event> = b.events.try_iter().collect();
        assert!(said.iter().any(|event| matches!(event, Event::Needs(all) if *all == needs)) && !said.iter().any(|event| matches!(event, Event::Ready | Event::Sent { .. })), "{said:?}");
    }
    assert_eq!(a.count(|event| matches!(event, Event::Entered | Event::Wrong)), 0);
    // The invite has it inside, so its player has read it before.
    let Ok(Code::Invite(server, squad, secret, None, inside)) = Code::read(&invite) else { panic!() };
    assert!(inside == needs && invite.starts_with("tpi7."));
    let mut b = bob.start_needing(&server, Entry::Code { squad, secret: Secret::Long(secret) }, inside);
    assert_eq!(b.door(), (code.clone(), invite), "his invite says the same");
    b.transmit();
    until("both", || ada.names() == "Bob" && bob.names() == "Ada");
    let requires = |of: &Player| of.board.snapshot()["nets"]["tacnet"]["requires"].clone();
    assert!([&ada, &bob].iter().all(|player| requires(player) == serde_json::json!(["place", "intent"])));
    // Also at somebody else's door, and whoever has agreed to more gets in as well.
    a.disconnect().0.unwrap();
    let code = b.door().0;
    sleep(Duration::from_secs(4)); // the server lets only so many knock from one address
    let mut c = cleo.start_needing(&at.server, by_code(&code), Needs::read(15).unwrap());
    c.door();
    assert_eq!(c.count(|event| matches!(event, Event::Needs(_))), 0);
}

#[test]
fn officers_set_the_rally_point_and_only_who_leads_closes_the_squad() {
    let at = server();
    let (ada, bob, cleo) = (Player::new("Ada"), Player::new("Bob"), Player::new("Cleo"));
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let (mut b, mut c) = (bob.start(Net::Tacnet, &at.server, by_code(&code), None), cleo.start(Net::Tacnet, &at.server, by_code(&code), None));
    (b.door(), c.door());
    [&a, &b].iter().for_each(|module| module.transmit());
    until("Ada and Bob", || ada.names() == "Bob" && bob.names() == "Ada");
    let rally = |of: &Player| of.board.snapshot()["nets"]["tacnet"]["rally"]["name"].as_str().unwrap_or_default().to_string();
    let (yela, orison) = (places::spot("stanton,Yela"), places::spot("stanton,Orison"));
    // Bob is no officer yet, and cannot close anything either.
    b.acts.send(Act::Rally(yela)).unwrap();
    b.acts.send(Act::Close).unwrap();
    sleep(Duration::from_secs(1));
    assert!([&ada, &bob, &cleo].iter().all(|player| rally(player).is_empty()));
    a.acts.send(Act::Allow(id_of(&ada, "Bob"), true)).unwrap();
    b.wait("officer", |event| matches!(event, Event::Note(note) if note.starts_with("You are an officer")).then_some(()));
    b.acts.send(Act::Rally(yela)).unwrap();
    until("Yela", || [&ada, &bob, &cleo].iter().all(|player| rally(player) == "Yela"));
    a.wait("note", |event| matches!(event, Event::Note(note) if note == "Bob set the rally point: Yela.").then_some(()));
    a.acts.send(Act::Rally(orison)).unwrap();
    until("Orison", || [&ada, &bob, &cleo].iter().all(|player| rally(player) == "Orison"));
    // Who comes later hears of it from Ada.
    let eve = Player::new("Eve");
    let mut e = eve.start(Net::Tacnet, &at.server, by_code(&code), None);
    e.door();
    e.transmit();
    until("Eve knows it", || rally(&eve) == "Orison");
    a.acts.send(Act::Rally(None)).unwrap();
    until("none", || [&ada, &bob, &cleo, &eve].iter().all(|player| rally(player).is_empty()));
    // Ada closes it. Cleo does not transmit, so she never learned who leads.
    until("Eve knows Ada", || eve.names().contains("Ada"));
    a.acts.send(Act::Close).unwrap();
    for (module, who) in [(b, "Ada"), (c, "The leader"), (e, "Ada")] { assert_eq!(module.ends().0, Err(format!("{who} closed the squad for everybody."))) }
    let (end, den) = a.ends();
    assert!(end == Err(comms::CLOSED.into()) && den.is_none());
    let late = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    assert!(late.ends().0.unwrap_err().contains("was not found"), "it is gone");
}

/// A connection can end at any moment, also between the order and the server.
#[test]
fn a_squad_closes_even_if_the_line_is_cut_or_nobody_else_is_there() {
    let at = server();
    let (ada, bob) = (Player::new("Ada"), Player::new("Bob"));
    // First before the order, then after it.
    for before in [true, false] {
        let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
        let (code, _) = a.door();
        let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
        b.door();
        (a.transmit(), b.transmit());
        until("both", || ada.names() == "Bob" && bob.names() == "Ada");
        if before {
            at.cut.notify_waiters();
            a.wait("lost", |event| (*event == Event::Lost).then_some(()));
        }
        a.acts.send(Act::Close).unwrap();
        if !before { at.cut.notify_waiters() }
        let (end, den) = a.ends();
        assert!(end == Err(comms::CLOSED.into()) && den.is_none());
        assert!(b.ends().0.is_err());
        let late = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
        assert!(late.ends().0.unwrap_err().contains("was not found"), "it is gone");
    }
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    a.door();
    a.acts.send(Act::Close).unwrap();
    assert_eq!(a.ends().0, Err(comms::CLOSED.into()));
}

#[test]
fn another_choice_keeps_the_place_in_the_squad() {
    let at = server();
    let (ada, bob) = (Player::new("Ada"), Player::new("Bob"));
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    b.door();
    (a.transmit(), b.transmit());
    until("both", || ada.names() == "Bob" && bob.names() == "Ada");
    b.orders.send_modify(|orders| orders.change(1));
    let (end, den) = b.ends();
    assert!(end.is_ok());
    until("Bob is silent", || ada.names().is_empty());
    let mut b = bob.start(Net::Tacnet, &at.server, Entry::Back(den.as_ref().unwrap().name()), den);
    assert_eq!(b.door().0, code, "the same squad, and the same code");
    b.transmit();
    until("both again", || ada.names() == "Bob" && bob.names() == "Ada");
    assert_eq!(a.count(|event| matches!(event, Event::Entered)), 1, "he never left");
    // A place that is kept and then not wanted is given up at once.
    b.orders.send_modify(|orders| orders.change(1));
    let den = b.ends().1.unwrap();
    comms::give_up(&at.server, den);
    assert_ne!(a.door().0, code);
}

/// Without another start. What is taken away is in no message after that.
#[test]
fn a_choice_changes_while_the_player_transmits() {
    let at = server();
    let (ada, bob) = (Player::new("Ada"), Player::new("Bob"));
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    b.door();
    (a.transmit(), b.transmit());
    until("Ada's health", || bob.sees().first().is_some_and(|one| one.2 == Some(100)));
    let with = Choice { ship: true, condition: true, place: true, ..Choice::default() };
    let without = Choice { condition: false, ..with };
    a.count(|_| true);
    a.seen.clear();
    a.orders.send_modify(|orders| orders.give(1, without));
    let told = a.wait("the new choice", |event| if let Event::Gives(choice) = event { Some(*choice) } else { None });
    assert!(told.ship && !told.condition && told.callsign);
    let took = until("no health", || bob.sees().first().is_some_and(|one| one.2.is_none()));
    assert!(took < Duration::from_millis(1500), "{took:?}");
    // Ada gets hurt, and nobody hears of it.
    a.seen.clear();
    ada.game(40.0, "");
    sleep(Duration::from_secs(3));
    b.count(|_| true);
    assert_eq!(a.count(|event| matches!(event, Event::Sent { words, .. } if words.all.condition.is_some() || words.text(Net::Tacnet).contains("downed"))), 0);
    assert_eq!((bob.names().as_str(), bob.sees()[0].2), ("Ada", None));
    // For other terms it means nothing.
    a.orders.send_modify(|orders| orders.give(2, with));
    sleep(Duration::from_secs(1));
    assert_eq!(bob.sees()[0].2, None);
    a.orders.send_modify(|orders| orders.give(1, with));
    until("it again", || bob.sees()[0].2 == Some(40));
    assert_eq!(a.count(|event| matches!(event, Event::Cut | Event::Lost | Event::Ready)), 0, "it was on air all the time");
}

/// It goes to everybody who gets it at once, needs no new agreement, and is gone as soon as the player takes it away.
#[test]
fn a_status_reaches_whom_the_player_gives_it() {
    let at = server();
    let (ada, bob) = (Player::new("Ada"), Player::new("Bob"));
    (ada.game(100.0, "made_up_1"), bob.game(100.0, "made_up_1"));
    let status = || bob.board.snapshot()["contacts"].as_array().unwrap().iter().find(|c| c["callsign"] == "Ada").map(|c| c["intent"].clone()).unwrap_or_default();
    let mining = Some(Intent { call: Some(Call::Lfg), activity: Some(Activity::Mining) });
    let try_out = |a: &mut Module, choice: Choice| {
        until("Ada", || bob.names() == "Ada");
        // Set, but this net does not get it.
        a.orders.send_modify(|orders| orders.intent = mining);
        sleep(Duration::from_millis(1500));
        assert!(status().is_null());
        a.orders.send_modify(|orders| orders.give(1, Choice { intent: true, ..choice }));
        until("the status", || status() == serde_json::json!({ "call": "lfg", "activity": "mining" }));
        a.orders.send_modify(|orders| orders.intent = Some(Intent { call: Some(Call::Busy), activity: None }));
        let took = until("another", || status() == serde_json::json!({ "call": "busy", "activity": null }));
        assert!(took < Duration::from_millis(2500), "{took:?}");
        a.orders.send_modify(|orders| orders.intent = None);
        until("none", || status().is_null() && bob.names() == "Ada");
        assert_eq!(a.count(|event| matches!(event, Event::Cut | Event::Lost)), 0);
    };
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    b.door();
    (a.transmit(), b.transmit());
    try_out(&mut a, Choice { place: true, ship: true, condition: true, ..Choice::default() });
    (a.disconnect().0.unwrap(), b.disconnect().0.unwrap());
    let (mut a, mut b) = (ada.start(Net::Stations, &at.server, Entry::New, None), bob.start(Net::Stations, &at.server, Entry::New, None));
    for module in [&mut a, &mut b] {
        module.wait("ready", |event| (*event == Event::Ready).then_some(()));
        module.transmit();
    }
    try_out(&mut a, Choice { place: true, ..Choice::default() });
}

/// What has no room in the state comes in a message for all friends.
#[test]
fn friends_get_condition_and_money_only_as_long_as_they_are_given() {
    let at = server();
    let (mut ada, mut bob) = (Player::new("Ada"), Player::new("Bob"));
    let id = |player: &Player| Identity::new(player.profile.secret.unwrap()).id();
    let (ada_id, bob_id) = (id(&ada), id(&bob));
    ada.profile.friends.push(Friend { name: "Bert".into(), id: bob_id, gives: None, lets: Default::default() });
    bob.profile.friends.push(Friend { name: "Adele".into(), id: ada_id, gives: None, lets: Default::default() });
    let mut a = ada.start(Net::Iff, &at.server, Entry::New, None);
    let mut b = bob.start(Net::Iff, &at.server, Entry::New, None);
    for module in [&mut a, &mut b] {
        module.wait("ready", |event| matches!(event, Event::Ready).then_some(()));
        module.transmit();
    }
    until("Ada", || bob.names() == "Ada");
    let gift = || bob.board.gifts().into_iter().find(|(name, _)| name == "Adele").map(|(_, gift)| gift.given.clone());
    let money: Vec<usize> = drawers::ITEMS.iter().enumerate().filter(|(_, item)| item.group == "private").map(|(at, _)| at).collect();
    let has_money = || gift().is_some_and(|given| money.iter().any(|at| given.values[*at].is_some()));
    assert!(bob.sees()[0].2.is_none() && !has_money());
    let choice = Choice { handle: true, ship: true, condition: true, place: true, money: true, ..Choice::default() };
    a.orders.send_modify(|orders| orders.give(1, choice));
    until("health and money", || bob.sees()[0].2 == Some(100) && has_money());
    // The states in between do not take it away, and a new health comes as soon as on the Tacnet.
    ada.game(40.0, "");
    let took = until("the new health", || bob.sees()[0].2 == Some(40));
    assert!(took < Duration::from_millis(2800), "{took:?}");
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        assert!(has_money() && bob.sees()[0].2 == Some(40));
        sleep(Duration::from_millis(20));
    }
    a.orders.send_modify(|orders| orders.give(1, Choice { money: false, condition: false, ..choice }));
    until("neither", || !has_money() && bob.sees()[0].2.is_none());
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        assert!(!has_money() && bob.sees()[0].2.is_none());
        sleep(Duration::from_millis(20));
    }
    assert_eq!(bob.names(), "Ada");
}

/// The server also hears it if we close the connection right after.
#[test]
fn a_place_is_given_up_every_time() {
    std::thread::scope(|all| (0..6).for_each(|_| drop(all.spawn(|| {
        let at = server();
        let (ada, bob) = (Player::new("Ada"), Player::new("Bob"));
        let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
        let mut code = a.door().0;
        for _ in 0..4 {
            let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
            b.door();
            b.orders.send_modify(|orders| orders.change(1));
            comms::give_up(&at.server, b.ends().1.unwrap());
            let new = a.door().0;
            assert_ne!(new, code);
            code = new;
        }
    }))));
}

#[test]
fn a_lost_line_comes_back_and_nothing_is_missing() {
    let at = server();
    let (ada, bob, cleo) = (Player::new("Ada"), Player::new("Bob"), Player::new("Cleo"));
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    b.door();
    (a.transmit(), b.transmit());
    until("both", || ada.names() == "Bob" && bob.names() == "Ada");
    for _ in 0..2 {
        at.cut.notify_waiters();
        a.wait("lost", |event| (*event == Event::Lost).then_some(()));
        b.wait("lost", |event| (*event == Event::Lost).then_some(()));
        ada.game(70.0, "");
        until("Ada again", || bob.sees().first().is_some_and(|(_, _, hp)| *hp == Some(70)));
        until("Bob again", || ada.names() == "Bob");
        ada.game(100.0, "");
        until("Ada is well", || bob.sees().first().is_some_and(|(_, _, hp)| *hp == Some(100)));
    }
    let mut c = cleo.start(Net::Tacnet, &at.server, by_code(&code), None);
    c.door();
    c.transmit();
    until("Cleo", || ada.names() == "Bob Cleo" && bob.names() == "Ada Cleo");
}

/// Everything from the server comes later from some moment on, as if it held it back.
#[test]
fn old_news_are_shown_as_old() {
    let at = server();
    let (ada, bob) = (Player::new("Ada"), Player::new("Bob"));
    let lag = Arc::new(AtomicU64::new(0));
    let (to, held) = (at.server.address.trim_start_matches("http://").to_string(), lag.clone());
    let slow = at._runtime.block_on(async {
        let outer = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let slow = Server { address: format!("http://{}", outer.local_addr().unwrap()), ..at.server.clone() };
        tokio::spawn(async move {
            while let Ok((here, _)) = outer.accept().await {
                let there = TcpStream::connect(&to).await.unwrap();
                let ((mut from_client, mut to_client), (mut from_server, mut to_server)) = (here.into_split(), there.into_split());
                tokio::spawn(async move { tokio::io::copy(&mut from_client, &mut to_server).await });
                let (put, mut take) = mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
                tokio::spawn(async move {
                    let mut some = vec![0; 1 << 16];
                    while let Ok(n @ 1..) = from_server.read(&mut some).await { if put.send((Instant::now(), some[..n].to_vec())).is_err() { return } }
                });
                let held = held.clone();
                tokio::spawn(async move {
                    while let Some((came, some)) = take.recv().await {
                        while came.elapsed() < Duration::from_millis(held.load(Ordering::SeqCst)) { tokio::time::sleep(Duration::from_millis(20)).await }
                        if to_client.write_all(&some).await.is_err() { return }
                    }
                });
            }
        });
        slow
    });
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &slow, by_code(&code), None);
    b.door();
    (a.transmit(), b.transmit());
    until("both", || ada.names() == "Bob" && bob.names() == "Ada");
    let late = |player: &Player| player.board.snapshot()["contacts"][0]["late_s"].as_u64().unwrap();
    ada.game(90.0, "");
    until("as usual", || bob.sees()[0].2 == Some(90));
    assert_eq!((late(&ada), late(&bob)), (0, 0));
    lag.store(12_000, Ordering::SeqCst);
    ada.game(10.0, "");
    let start = Instant::now();
    while late(&bob) == 0 { assert!(start.elapsed() < Duration::from_secs(40), "nobody noticed"); sleep(Duration::from_millis(100)) }
    assert!((10..=14).contains(&late(&bob)) && late(&ada) == 0);
    // As soon as it is over, nothing is left of it.
    lag.store(0, Ordering::SeqCst);
    ada.game(100.0, "");
    until("as before", || late(&bob) == 0 && bob.sees()[0].2 == Some(100));
}

#[test]
fn strangers_on_every_shard_are_there_and_who_is_on_another_one_is_marked() {
    let at = server();
    let (ada, bob, cleo) = (Player::new("Ada"), Player::new("Bob"), Player::new("Cleo"));
    ada.game(100.0, "made_up_1");
    bob.game(100.0, "made_up_1");
    cleo.game(100.0, "made_up_2");
    let shards = |player: &Player| {
        let all = player.board.snapshot();
        let mut all: Vec<String> = all["contacts"].as_array().unwrap().iter().map(|c| format!("{} {}", c["callsign"].as_str().unwrap(), c["shard"].as_str().unwrap_or("-"))).collect();
        all.sort();
        all.join(", ")
    };
    let mut all: Vec<Module> = [&ada, &bob, &cleo].map(|player| player.start(Net::Stations, &at.server, Entry::New, None)).into();
    for module in &mut all {
        module.wait("ready", |event| (*event == Event::Ready).then_some(()));
        module.transmit();
    }
    until("all three", || shards(&ada) == "Bob same, Cleo different" && shards(&bob) == "Ada same, Cleo different" && shards(&cleo) == "Ada different, Bob different");
    assert!(ada.sees().iter().all(|(_, nets, hp)| (*nets, *hp) == (1, None)), "no health for strangers");
    // Ada and Bob are in a squad as well. There they are one contact, not two.
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    b.door();
    (a.transmit(), b.transmit());
    let one = |player: &Player, name: &str| player.sees().into_iter().any(|who| who == (name.into(), 2, Some(100)));
    until("one contact on both nets", || one(&ada, "Bob") && one(&bob, "Ada"));
    // On another shard everything goes on, and only the mark is another one.
    bob.game(100.0, "made_up_2");
    until("Bob is with Cleo", || shards(&ada) == "Bob different, Cleo different" && shards(&bob) == "Ada different, Cleo same" && shards(&cleo) == "Ada different, Bob same");
    all[0].orders.send_modify(|orders| orders.disconnect(1));
    until("the squad says it too", || ada.sees() == [("Bob".into(), 1, Some(100))] && shards(&ada) == "Bob different");
    // Without the game's word there is no shard, and nobody claims one.
    let dee = Player::new("Dee");
    let mut d = dee.start(Net::Stations, &at.server, Entry::New, None);
    d.wait("ready", |event| (*event == Event::Ready).then_some(()));
    d.transmit();
    until("Dee is on no shard", || shards(&dee) == "Bob -, Cleo -" && shards(&cleo) == "Bob same, Dee -");
}

fn wish(from: &Module, id: Key, wish: Wish) {
    from.acts.send(Act::Overture(id, wish)).unwrap();
}

/// The next step of this kind, and with whom.
fn step(module: &mut Module, what: &str, is: fn(&Step) -> bool) -> (Key, Step) {
    module.wait(what, |event| if let Event::Overture { id, step, .. } = event { is(step).then(|| (*id, step.clone())) } else { None })
}

fn number(module: &mut Module) -> String {
    let (_, Step::Compare(_, number)) = step(module, "number", |step| matches!(step, Step::Compare(..))) else { panic!() };
    number
}

/// Who asks says their in-game name first, and only to the one they ask. The code comes last, and only after both
/// have said yes. Nobody has to confirm the number.
#[test]
fn two_strangers_form_a_squad_and_nobody_else_learns_their_names() {
    let at = server();
    let players = [("Ada", "Ada_L"), ("Bob", "Bob_B"), ("Cleo", "Cleo_C")].map(|(name, handle)| {
        let player = Player::new(name);
        *player.says.lock().unwrap() = [frame(100.0, "made_up_1"), part(6, &part(2, &part(9, handle.as_bytes())))].concat();
        player
    });
    let [ada, bob, cleo] = &players;
    let mut all: Vec<Module> = players.iter().map(|player| player.start(Net::Stations, &at.server, Entry::New, None)).collect();
    for module in &mut all {
        module.wait("ready", |event| (*event == Event::Ready).then_some(()));
        module.transmit();
    }
    until("all three", || players.iter().all(|player| player.sees().len() == 2));
    let (bobs, adas) = (id_of(ada, "Bob"), id_of(bob, "Ada"));
    // Nothing but a question gets an answer.
    wish(&all[1], adas, Wish::Yes);
    wish(&all[0], bobs, Wish::Ask(Needs::default()));
    assert_eq!(step(&mut all[1], "question", |step| matches!(step, Step::Wants(..))), (adas, Step::Wants("Ada_L".into(), Needs::default())));
    wish(&all[0], bobs, Wish::Code(*b"K7M2Q", *b"83TF")); // too early, so it goes nowhere
    wish(&all[1], adas, Wish::Yes);
    let (same, theirs) = (number(&mut all[0]), number(&mut all[1]));
    assert_eq!(same, theirs);
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (squad, secret) = read_short(&a.door().0).unwrap();
    assert_eq!(all[1].count(|event| matches!(event, Event::Overture { step: Step::Code(..), .. })), 0);
    assert_eq!(step(&mut all[0], "yes", |step| matches!(step, Step::Agreed(_))), (bobs, Step::Agreed("Bob_B".into())));
    wish(&all[0], bobs, Wish::Code(squad, secret));
    let (_, code) = step(&mut all[1], "code", |step| matches!(step, Step::Code(..)));
    assert_eq!(code, Step::Code(squad, secret));
    let mut b = bob.start(Net::Tacnet, &at.server, Entry::Code { squad, secret: Secret::Short(secret) }, None);
    b.door();
    (a.transmit(), b.transmit());
    let handle = |of: &Player, name: &str| of.board.snapshot()["contacts"].as_array().unwrap().iter().find(|c| c["callsign"] == name).map(|c| c["handle"].clone());
    until("both names in the squad", || handle(ada, "Bob") == Some("Bob_B".into()) && handle(bob, "Ada") == Some("Ada_L".into()));
    // Only Ada's program knows that she has given Bob the code. Both logs say it.
    let named = |who: &Who| match who { Who::You => "you".to_string(), Who::Somebody => "somebody".into(), Who::One(_, name) => name.clone() };
    let joins = |module: &mut Module| module.all(|event| if let Event::Joined { who, by } = event { Some((named(who), by.as_ref().map(&named))) } else { None });
    until("who came without anybody", || joins(&mut b).iter().any(|(who, by)| who == "you" && by.is_none()) && joins(&mut a).iter().any(|(who, _)| who == "Bob"));
    assert!(a.count(|event| matches!(event, Event::Joined { by: Some(_), .. })) == 0, "nobody has said that they brought him");
    a.acts.send(Act::Brings(bobs)).unwrap();
    until("who has invited him", || joins(&mut a).contains(&("Bob".into(), Some("you".into()))) && joins(&mut b).contains(&("you".into(), Some("Ada".into()))));
    // Cleo was there all the time.
    assert_eq!(all[2].count(|event| matches!(event, Event::Overture { .. })), 0);
    assert!(["Ada", "Bob"].iter().all(|name| handle(cleo, name) == Some(serde_json::Value::Null)));
    // Cleo asks Bob, who is in the squad and wants Cleo in it, too. Cleo has to say yes to that first.
    let (cleos, bobs) = (id_of(bob, "Cleo"), id_of(cleo, "Bob"));
    wish(&all[2], bobs, Wish::Ask(Needs::default()));
    step(&mut all[1], "question", |step| matches!(step, Step::Wants(..)));
    wish(&all[1], cleos, Wish::Bring(Needs::default()));
    assert_eq!(step(&mut all[2], "invitation", |step| matches!(step, Step::Invites(..))), (bobs, Step::Invites("Bob_B".into(), Needs::default())));
    wish(&all[1], cleos, Wish::Code(squad, secret)); // too early
    wish(&all[2], bobs, Wish::Yes);
    assert_eq!(number(&mut all[1]), number(&mut all[2]));
    step(&mut all[1], "yes", |step| matches!(step, Step::Agreed(_)));
    wish(&all[1], cleos, Wish::Code(squad, secret));
    assert_eq!(step(&mut all[2], "code", |step| matches!(step, Step::Code(..))).1, Step::Code(squad, secret));
    // Who is muted asks in vain. And the end of a transmission is the end of what was asked there.
    ada.board.mute(id_of(ada, "Cleo"));
    wish(&all[2], id_of(cleo, "Ada"), Wish::Ask(Needs::default()));
    wish(&all[2], id_of(cleo, "Bob"), Wish::Ask(Needs::default())); // one at a time
    step(&mut all[2], "asked", |step| *step == Step::Asked);
    sleep(Duration::from_millis(800));
    all[2].orders.send_modify(|orders| orders.disconnect(1));
    step(&mut all[2], "end", |step| matches!(step, Step::Over(_)));
    assert_eq!([0, 1].map(|at| all[at].count(|event| matches!(event, Event::Overture { step: Step::Wants(..), .. }))), [0, 2]);
}

/// If the game is back in time, everything goes on by itself. But nothing does that the player did not start.
#[test]
fn a_transmission_waits_for_the_game_and_goes_on() {
    let at = server();
    let (ada, bob) = (Player::new("Ada"), Player::new("Bob"));
    for player in [&ada, &bob] { player.game(100.0, "made_up_1") }
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    b.door();
    let mut wide: Vec<Module> = [&ada, &bob].map(|player| player.start(Net::Stations, &at.server, Entry::New, None)).into();
    for module in &mut wide { module.wait("ready", |event| (*event == Event::Ready).then_some(())) }
    let is = |module: &mut Module, wanted: Event| module.wait(&format!("{wanted:?}"), |event| (*event == wanted).then_some(()));
    // Connected without the game, and it comes later: nobody is on air by that.
    ada.quit();
    sleep(Duration::from_millis(600));
    a.transmit();
    is(&mut a, Event::NoGame);
    ada.game(90.0, "made_up_1");
    sleep(Duration::from_millis(900));
    assert_eq!((bob.names(), a.count(|event| matches!(event, Event::Sent { .. } | Event::Resumed))), (String::new(), 0));
    // On air on both nets. The game goes, and comes back.
    for module in [&a, &b, &wide[0], &wide[1]] { module.transmit() }
    until("both on both nets", || bob.sees() == [("Ada".into(), 2, Some(90))] && ada.sees() == [("Bob".into(), 2, Some(100))]);
    ada.quit();
    is(&mut a, Event::Paused);
    is(&mut wide[0], Event::Paused);
    until("nobody sees Ada", || bob.names().is_empty());
    ada.game(80.0, "made_up_1");
    is(&mut a, Event::Resumed);
    is(&mut wide[0], Event::Resumed);
    until("Ada is back on both nets", || bob.sees() == [("Ada".into(), 2, Some(80))]);
    // On another shard as well.
    ada.quit();
    is(&mut wide[0], Event::Paused);
    ada.game(70.0, "made_up_2");
    is(&mut wide[0], Event::Resumed);
    until("Ada on both nets, elsewhere", || bob.sees() == [("Ada".into(), 2, Some(70))] && bob.board.snapshot()["contacts"][0]["shard"] == "different");
    // A cut in between counts.
    let before = a.count(|event| *event == Event::Resumed);
    ada.quit();
    for module in [&mut a, &mut wide[0]] {
        is(module, Event::Paused);
        module.orders.send_modify(Orders::cut);
        is(module, Event::Cut);
    }
    ada.game(60.0, "made_up_2");
    sleep(Duration::from_secs(1));
    assert_eq!((bob.names(), a.count(|event| *event == Event::Resumed)), (String::new(), before));
}

/// Friends stay connected without the game, and get to know no more than that. The squad waits as before.
#[test]
fn friends_stay_connected_without_the_game() {
    let at = server();
    let (mut ada, mut bob) = (Player::new("Ada"), Player::new("Bob"));
    let id = |player: &Player| Identity::new(player.profile.secret.unwrap()).id();
    let (one, two) = (id(&ada), id(&bob));
    let all = Some(Set::of(0..ITEMS.len()));
    let lets = Rights([Right::Yes; verseband::hands::ACTIONS.len()]);
    ada.profile.friends.push(Friend { name: "Bobby".into(), id: two, gives: all, lets });
    bob.profile.friends.push(Friend { name: "Adele".into(), id: one, gives: None, lets: Default::default() });
    let ada_is = |bob: &Player| bob.board.snapshot()["contacts"].as_array().unwrap().iter().find(|c| c["callsign"] == "Ada" && c["lost"] == false).cloned().unwrap_or_default();
    let away = |bob: &Player| { let c = ada_is(bob); c["status"] == "not in game" && c["intent"].is_null() };
    // Neither of them has the game when they start.
    for player in [&ada, &bob] { player.quit() }
    sleep(Duration::from_millis(300));
    let (mut a, b) = (ada.start(Net::Iff, &at.server, Entry::New, None), bob.start(Net::Iff, &at.server, Entry::New, None));
    (a.transmit(), b.transmit());
    until("Bob sees that Ada is not there", || away(&bob));
    until("Ada sees Bob, who gives less", || ada.board.snapshot()["contacts"][0]["status"] == "not in game");
    // The game starts, on a shard. Then all that Bob was given is there, also what he may press.
    let gift = |bob: &Player| bob.board.gifts().into_iter().find(|(name, _)| name == "Adele").map(|(_, gift)| (gift.given.values.iter().flatten().count(), gift.lets.rights.any()));
    ada.game(90.0, "made_up_1");
    bob.game(100.0, "made_up_1");
    until("Ada is in the game", || { let c = ada_is(&bob); c["condition"]["hp"] == 90 && c["shard"] == "same" && gift(&bob).is_some_and(|(values, any)| values > 0 && any) });
    // It ends. Nothing of it stays, not even the shard, and nobody can press anything.
    ada.quit();
    a.wait("away", |event| (*event == Event::Away(true)).then_some(()));
    until("Bob sees that Ada has left it", || { let c = ada_is(&bob); away(&bob) && ["condition", "ship", "place", "handle"].iter().all(|key| c[key].is_null()) && c["shard"] != "same" && gift(&bob) == Some((0, false)) });
    // The others are on the same server all the time: no pause, no second visit.
    ada.game(80.0, "made_up_1");
    a.wait("back", |event| (*event == Event::Away(false)).then_some(()));
    until("Ada is back", || ada_is(&bob)["condition"]["hp"] == 80);
    assert_eq!(a.count(|event| matches!(event, Event::Paused | Event::Resumed | Event::NoGame | Event::GameOver | Event::Lost)), 0);
}

#[test]
fn friends_find_each_other_without_a_word_to_strangers() {
    let at = server();
    let (mut ada, mut bob, mut eve) = (Player::new("Ada"), Player::new("Bob"), Player::new("Eve"));
    let id = |player: &Player| Identity::new(player.profile.secret.unwrap()).id();
    let (one, two) = (id(&ada), id(&bob));
    ada.profile.friends.push(Friend { name: "Bobby".into(), id: two, gives: None, lets: Default::default() });
    bob.profile.friends.push(Friend { name: "Adele".into(), id: one, gives: None, lets: Default::default() });
    eve.profile.friends.push(Friend { name: "Adele".into(), id: one, gives: None, lets: Default::default() }); // but Ada has not added Eve
    let a = ada.start(Net::Iff, &at.server, Entry::New, None);
    a.transmit();
    sleep(Duration::from_secs(4));
    // Ada has nothing new to say. The server gives Bob her last message.
    let (mut b, e) = (bob.start(Net::Iff, &at.server, Entry::New, None), eve.start(Net::Iff, &at.server, Entry::New, None));
    b.wait("ready", |event| (*event == Event::Ready).then_some(()));
    (b.transmit(), e.transmit());
    let took = until("Ada and Bob", || ada.names() == "Bob" && bob.names() == "Ada");
    assert!(took < Duration::from_secs(2), "{took:?}");
    sleep(Duration::from_secs(1));
    assert_eq!((eve.names(), ada.names()), (String::new(), "Bob".into()));
    assert_eq!(bob.board.snapshot()["contacts"][0]["friend_name"], "Adele");
}

#[test]
fn each_friend_gets_what_was_chosen_for_them_and_loses_it_at_once() {
    let at = server();
    let (mut ada, mut bob, mut eve) = (Player::new("Ada"), Player::new("Bob"), Player::new("Eve"));
    let id = |player: &Player| Identity::new(player.profile.secret.unwrap()).id();
    let friend = |name: &str, id: Key, gives| Friend { name: name.into(), id, gives, lets: Default::default() };
    let place = |path: &str| drawers::item(path).unwrap();
    let (health, money, fps) = (place("actor.vitals.health"), place("actor.state.uec_balance"), place("game.debug.fps"));
    ada.profile.friends = vec![friend("Bobby", id(&bob), Some(Set::of([health, money]))), friend("Evie", id(&eve), None)];
    for player in [&mut bob, &mut eve] { player.profile.friends.push(friend("Adele", id(&ada), None)) }
    ada.game(80.0, "made_up_1");
    let modules: Vec<Module> = [&ada, &bob, &eve].map(|player| player.start(Net::Iff, &at.server, Entry::New, None)).into();
    modules.iter().for_each(Module::transmit);
    let gift = |of: &Player| of.board.gifts().into_iter().find(|(name, _)| name == "Adele").map(|(_, gift)| gift);
    until("Bob has his own", || gift(&bob).is_some_and(|gift| gift.own && gift.given.values[health].as_deref() == Some("80 / 100")));
    let got = gift(&bob).unwrap().given;
    assert_eq!((got.set, got.values[health].as_deref(), got.values[money].as_deref(), &got.values[fps]), (Set::of([drawers::HANDLE, health, money]), Some("80 / 100"), Some("99"), &None));
    // Eve still has the standard, which is the place here, and nothing of what Bob got.
    until("Eve has the standard", || gift(&eve).is_some());
    let got = gift(&eve).unwrap();
    assert_eq!((got.own, got.given.set), (false, Set::of([drawers::HANDLE, PLACE])));
    ada.game(55.0, "made_up_1");
    until("the new value", || gift(&bob).unwrap().given.values[health].as_deref() == Some("55 / 100"));
    // Less for Bob, and something for Eve, while all of them are on air.
    let less = vec![friend("Bobby", id(&bob), Some(Set::of([health]))), friend("Evie", id(&eve), Some(Set::of([fps])))];
    modules[0].friends.send_replace(less);
    until("less for Bob", || gift(&bob).is_some_and(|gift| gift.own && gift.given.set == Set::of([drawers::HANDLE, health]) && gift.given.values[money].is_none()));
    until("another one for Eve", || gift(&eve).is_some_and(|gift| gift.own && gift.given.set == Set::of([drawers::HANDLE, fps])));
    // And back to what all friends get.
    modules[0].friends.send_replace(vec![friend("Bobby", id(&bob), None), friend("Evie", id(&eve), None)]);
    until("the standard again", || [&bob, &eve].iter().all(|player| gift(player).is_some_and(|gift| !gift.own && gift.given.set == Set::of([drawers::HANDLE, PLACE]))));
}

#[test]
fn a_friend_presses_only_what_they_may_and_only_with_who_allows_it() {
    use verseband::hands::{Outcome, Press, Right, Rights};
    let at = server();
    let (mut ada, mut bob, mut eve) = (Player::new("Ada"), Player::new("Bob"), Player::new("Eve"));
    let id = |player: &Player| Identity::new(player.profile.secret.unwrap()).id();
    let mut some = Rights::default();
    (some.0[Press::GEAR.action()], some.0[Press::LIGHTS.action()]) = (Right::Yes, Right::Ask);
    let friend = |name: &str, id: Key, lets| Friend { name: name.into(), id, gives: None, lets };
    ada.profile.friends = vec![friend("Bobby", id(&bob), some), friend("Evie", id(&eve), some)];
    for player in [&mut bob, &mut eve] { player.profile.friends.push(friend("Adele", id(&ada), Rights::default())) }
    // Eve's program has nothing to do with it.
    let mut modules: Vec<Module> = [(&ada, true), (&bob, true), (&eve, false)].map(|(player, hands)| player.start_with(Net::Iff, &at.server, Entry::New, None, hands)).into();
    modules.iter().for_each(Module::transmit);
    let gift = |of: &Player| of.board.gifts().into_iter().find(|(name, _)| name == "Adele").map(|(_, gift)| gift);
    let lets = |of: &Player| gift(of).map(|gift| gift.lets).unwrap_or_default();
    until("Bob knows what he may", || lets(&bob).rights == some);
    until("Eve hears Ada", || gift(&eve).is_some());
    let press = |module: &mut Module, press: Press| {
        let _ = module.acts.send(Act::Press { name: "Adele".into(), press, at: Instant::now() });
        module.wait("word on the press", |event| if let Event::Pressed { press: of, number, .. } = event { (*of == press).then_some(*number) } else { None })
    };
    let hand = |module: &mut Module| module.wait("press", |event| if let Event::Hand { friend, press, number, .. } = event { Some((*friend, *press, *number)) } else { None });
    // It arrives once, with who it was.
    let number = press(&mut modules[1], Press::GEAR).expect("it goes out");
    assert_eq!(hand(&mut modules[0]), (id(&bob), Press::GEAR, number));
    let _ = modules[0].acts.send(Act::Handled { friend: id(&bob), number, outcome: Outcome::Done });
    until("the answer", || lets(&bob).answer == Some((number, Outcome::Done)));
    let next = press(&mut modules[1], Press::LIGHTS).expect("asking goes out as well");
    assert_eq!(hand(&mut modules[0]), (id(&bob), Press::LIGHTS, next));
    // The answer is for the transmission that has pressed. In the next one the numbers begin anew.
    let _ = modules[0].acts.send(Act::Handled { friend: id(&bob), number: next, outcome: Outcome::No });
    until("the other answer", || lets(&bob).answer == Some((next, Outcome::No)));
    modules[1].orders.send_modify(|orders| orders.cut());
    until("Bob is silent", || modules[1].count(|event| matches!(event, Event::Cut)) == 1);
    until("Ada has noticed", || !ada.names().contains("Bob"));
    modules[1].transmit();
    until("no old answer", || lets(&bob) == verseband::hands::Lets { rights: some, answer: None });
    // Not allowed, a click that has waited, and a program that has nothing to do with it: nothing is even sent.
    assert_eq!(press(&mut modules[1], Press::DESTRUCT), None);
    let _ = modules[1].acts.send(Act::Press { name: "Adele".into(), press: Press::GEAR, at: Instant::now() - Duration::from_secs(5) });
    assert_eq!(modules[1].wait("word on the old click", |event| if let Event::Pressed { number, .. } = event { Some(*number) } else { None }), None);
    assert_eq!(press(&mut modules[2], Press::GEAR), None);
    // Ada takes it back. Bob's program does not know that yet, and presses at once.
    modules[0].friends.send_replace(vec![friend("Bobby", id(&bob), Rights::default()), friend("Evie", id(&eve), some)]);
    if let Some(number) = press(&mut modules[1], Press::GEAR) {
        until("it is refused", || lets(&bob).answer == Some((number, Outcome::Refused)) || !lets(&bob).rights.any());
    }
    until("Bob knows that he may not", || !lets(&bob).rights.any());
    assert_eq!(press(&mut modules[1], Press::GEAR), None);
    // Off the air nobody presses.
    modules[0].friends.send_replace(vec![friend("Bobby", id(&bob), some), friend("Evie", id(&eve), some)]);
    until("he may again", || lets(&bob).rights == some);
    modules[0].orders.send_modify(|orders| orders.cut());
    until("Ada is silent", || modules[0].count(|event| matches!(event, Event::Cut)) == 1);
    let _ = press(&mut modules[1], Press::GEAR);
    sleep(Duration::from_millis(700));
    assert_eq!(modules[0].count(|event| matches!(event, Event::Hand { .. })), 2, "the two at the start and no more");
    for module in &mut modules[1..] { assert_eq!(module.count(|event| matches!(event, Event::Hand { .. })), 0) }
}

// ---- somebody with a program of their own

async fn next(link: &mut Link, wanted: u8) -> Vec<u8> {
    loop {
        let (kind, body) = tokio::time::timeout(PATIENCE, link.from.recv()).await.unwrap().unwrap();
        if kind == wanted { return body }
    }
}

/// Comes in with the invite, as a member who then does what they want.
async fn intruder(server: &Server, invite: &str) -> (Link, Squad, u64) {
    let Ok(Code::Invite(_, squad, long, None, _)) = Code::read(invite) else { panic!() };
    let me = Session::new();
    let mut link = Link::open(server).await.unwrap();
    let (knocking, first) = Knocking::start(Place { server: server.fingerprint, squad }, me.id(), &Secret::Long(long));
    link.enter(kind::KNOCK, &me, &room_of(&squad), &first).await.unwrap();
    let new = Newcomer::new(me).unwrap();
    let body = next(&mut link, kind::ANSWER).await;
    let host: Key = body[..32].try_into().unwrap();
    let (keys, second) = knocking.show(&host, &body[33..], &new.package).unwrap();
    link.write(kind::KNOCK, &[&second]).await.unwrap();
    let entrance = keys.enter(&next(&mut link, kind::WELCOME).await[32..]).unwrap();
    (link, new.enter(&entrance.welcome, &host).unwrap(), entrance.count)
}

#[test]
fn knocking_does_not_throw_a_member_out() {
    let at = server();
    let ada = Player::new("Ada");
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (name, _) = read_short(&a.door().0).unwrap();
    a.transmit();
    let knock = async |name: Name, n: usize| {
        let me = Session::new();
        let Ok(mut link) = Link::open(&at.server).await else { return };
        let (_, first) = Knocking::start(Place { server: at.server.fingerprint, squad: name }, me.id(), &Secret::Short(*b"0000"));
        let _ = link.enter(kind::KNOCK, &me, &room_of(&name), &first).await;
        tokio::time::sleep(Duration::from_millis(if n % 2 == 0 { 100 } else { 10 })).await;
    };
    at._runtime.block_on(async { for n in 0..120 { knock(name, n).await } });
    assert_eq!(a.count(|event| matches!(event, Event::Lost)), 0);
    // Who is inside the door and goes on knocking there has to go. Up to 0.9.0 the member did, three times in this time.
    at._runtime.block_on(async {
        let start = Instant::now();
        let mut thrown = 0;
        while start.elapsed() < Duration::from_secs(12) {
            let me = Session::new();
            let Ok(mut link) = Link::open(&at.server).await else { tokio::time::sleep(Duration::from_millis(500)).await; continue };
            let (_, first) = Knocking::start(Place { server: at.server.fingerprint, squad: name }, me.id(), &Secret::Short(*b"AAAA"));
            if link.enter(kind::KNOCK, &me, &room_of(&name), &first).await.is_err() { continue }
            for n in 0..40 {
                if link.write(kind::KNOCK, &[&first]).await.is_err() { thrown += 1; break }
                if n > 7 { tokio::time::sleep(Duration::from_millis(100)).await }
                while link.from.try_recv().is_ok() {}
                if link.from.is_closed() { thrown += 1; break }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        assert!(thrown > 0, "somebody was at the door");
    });
    assert_eq!(a.count(|event| matches!(event, Event::Lost)), 0);
    // And who knows the code still gets in, once the knocks have stopped.
    sleep(Duration::from_secs(6));
    let bob = Player::new("Bob");
    let code = a.seen.iter().rev().find_map(|event| if let Event::Door { code, .. } = event { Some(code.clone()) } else { None }).unwrap();
    bob.start(Net::Tacnet, &at.server, by_code(&code), None).door();
}

#[test]
fn one_member_cannot_end_the_squad_or_keep_the_code() {
    let at = server();
    let (ada, bob) = (Player::new("Ada"), Player::new("Bob"));
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, invite) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    b.door();
    (a.transmit(), b.transmit());
    until("both", || ada.names() == "Bob" && bob.names() == "Ada");
    let run = &at._runtime;
    let (mut link, mut eve, count) = run.block_on(intruder(&at.server, &invite));
    a.wait("Eve", |event| (*event == Event::Entered).then_some(()));
    // A code with the highest number that there is, so that no newer one could ever be made.
    let evil = Secrets { version: u32::MAX, short: *b"ZZZZ", long: [255; 32] };
    let sealed = eve.talk(&Talk::Door { secrets: evil, tried: 0 }).unwrap();
    run.block_on(link.send(&sealed)).unwrap();
    sleep(Duration::from_millis(500));
    a.acts.send(Act::NewCode).unwrap();
    let new = a.door().0;
    assert!(new != code && !new.ends_with("ZZZZ") && b.door().0 == new);
    // A change of the key that is none.
    run.block_on(link.change(count, None, b"nonsense", &[])).unwrap();
    assert!(a.note().contains("invalid key change") && b.note().contains("invalid key change"));
    ada.game(30.0, "");
    until("the squad goes on", || bob.sees()[0].2 == Some(30));
    // Eve shows nothing of herself. Whoever transmits can take out those who do not.
    until("Eve shows as silent", || ada.board.snapshot()["nets"]["tacnet"]["silent"] == 1);
    a.acts.send(Act::RemoveSilent).unwrap();
    assert_eq!(b.note(), "Ada removed a member who did not transmit from the squad.");
    run.block_on(async { while link.from.recv().await.is_some() {} });
    let cleo = Player::new("Cleo");
    let newest = b.door().0;
    cleo.start(Net::Tacnet, &at.server, by_code(&newest), None).door();
    until("two members more", || a.count(|event| *event == Event::Entered) >= 2);
}

#[test]
fn another_version_is_named_as_that() {
    let at = server();
    for _ in 0..5 {
        let end = at._runtime.block_on(Link::open_as(&at.server, b"transponder/3"));
        // The protocol does not fit, and still the server says what it is.
        assert!(matches!(&end, Err(Failure::OtherVersion(Some(about))) if about.part == Part::Server && about.number() == verseband::update::MINE), "{:?}", end.err());
    }
}

#[test]
fn client_and_server_tell_each_other_their_versions() {
    let at = server();
    let link = at._runtime.block_on(Link::open(&at.server)).unwrap();
    assert_eq!(link.about, Some(About::new(Part::Server, verseband::update::MINE)));
    let ada = Player::new("Ada");
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    assert_eq!(a.wait("the version", |event| match event { Event::Met(about) => Some(*about), _ => None }), link.about);
    a.door();
    // A private one says it as well, and what its pass opens stays the same.
    let at = server_with(Rules { pass: Some([7; 16]), ..Rules::default() });
    let link = at._runtime.block_on(Link::open(&at.server)).unwrap();
    assert!(link.about.is_some() && !link.only_back);
}

#[test]
fn a_server_that_needs_a_newer_client_says_so_and_nothing_is_sent() {
    let about = Rules::default().about.needing([99, 1, 0]);
    let at = server_with(Rules { about, ..Rules::default() });
    let ada = Player::new("Ada");
    ada.game(100.0, "made_up_1");
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    assert_eq!(a.wait("the version", |event| match event { Event::Met(about) => Some(*about), _ => None }), Some(about));
    let why = a.ends().0.unwrap_or_else(|why| why);
    assert!(why.contains("needs Verseband 99.1.0 or newer") && why.contains("Nothing was sent"), "{why}");
}

#[test]
fn who_is_connected_but_silent_makes_way_and_comes_back() {
    let at = server_with(Rules { places: 1, ..Rules::default() });
    let ada = Player::new("Ada");
    ada.game(100.0, "made_up_1");
    let mut a = ada.start(Net::Stations, &at.server, Entry::New, None);
    let is = |module: &mut Module, wanted: Event| module.wait(&format!("{wanted:?}"), |event| (*event == wanted).then_some(()));
    is(&mut a, Event::Ready);
    sleep(Duration::from_secs(5)); // connected for a moment only, she keeps the place
    let other = at._runtime.block_on(async { Link::open(&at.server).await.unwrap() });
    is(&mut a, Event::Lost);
    drop(other);
    sleep(Duration::from_secs(8)); // she does not hurry, or she would take the place of the next one
    is(&mut a, Event::Back);
    sleep(Duration::from_secs(1));
    assert_eq!(a.count(|event| matches!(event, Event::Sent { .. })), 0, "she has ordered nothing");
    // On air she keeps the place.
    a.transmit();
    a.wait("sent", |event| matches!(event, Event::Sent { .. }).then_some(()));
    sleep(Duration::from_secs(6));
    at._runtime.block_on(async {
        let mut late = Link::open(&at.server).await.unwrap();
        late.wait().await.unwrap();
        assert_eq!(late.from.recv().await.unwrap().0, kind::FULL);
    });
    assert_eq!(a.count(|event| *event == Event::Lost), 1);
}

#[test]
fn a_private_server_tells_the_player_what_is_missing() {
    let at = server_with(Rules { pass: Some([7; 16]), ..Rules::default() });
    let ada = Player::new("Ada");
    let old = ada.start(Net::Tacnet, &Server { pass: Some([8; 16]), ..at.server.clone() }, Entry::New, None);
    let end = old.ends().0.unwrap_err();
    assert!(end.starts_with("This server is private") && end.ends_with("Nothing was sent."), "{end}");
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (_, invite) = a.door();
    let Ok(Code::Invite(server, squad, secret, None, _)) = Code::read(&invite) else { panic!() };
    let mut b = Player::new("Bob").start(Net::Tacnet, &server, Entry::Code { squad, secret: Secret::Long(secret) }, None);
    b.door();
}

#[test]
fn a_false_claim_on_all_stations_does_not_join_two_people() {
    let at = server();
    let (ada, bob, eve) = (Player::new("Ada"), Player::new("Bob"), Player::new("Eve"));
    for player in [&ada, &bob, &eve] { player.game(100.0, "made_up_1") }
    // Ada hears Eve in the squad, and Bob as a stranger. Eve would like to be taken for him.
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (_, invite) = a.door();
    let mut wide: Vec<Module> = [&ada, &bob].map(|player| player.start(Net::Stations, &at.server, Entry::New, None)).into();
    for module in &mut wide {
        module.wait("ready", |event| (*event == Event::Ready).then_some(()));
        module.transmit();
    }
    a.transmit();
    let mut bobs = None;
    until("Bob", || { bobs = ada.board.snapshot()["contacts"][0]["id"].as_str().map(|id| data_encoding::BASE64URL_NOPAD.decode(id.as_bytes()).unwrap()); bobs.is_some() });
    let bobs: Key = bobs.unwrap().try_into().unwrap();
    at._runtime.block_on(async {
        let (mut link, mut squad, _) = intruder(&at.server, &invite).await;
        let mine = Session::new().vouch(&squad.room(), &squad.me.id());
        for (number, also) in [Also { id: bobs, ..mine }, Session::new().vouch(&squad.room(), &squad.me.id())].into_iter().enumerate() {
            let time_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
            let beacon = Beacon { callsign: "Bob".into(), ..Beacon::default() };
            let state = State { signs: Default::default(), number: number as u64 + 1, time_ms, mark: [0; 8], for_friends: nothing_for_friends(Net::Tacnet), beacon, also: Some(also) };
            link.send(&squad.seal(&Message::State(state)).unwrap()).await.unwrap();
            tokio::time::sleep(Duration::from_secs(1)).await;
            let all = ada.board.snapshot();
            let (all, note) = (all["contacts"].as_array().unwrap(), |net: &str| all["contacts"].as_array().unwrap().iter().find(|c| c["nets"] == serde_json::json!([net])).map(|c| c["note"].clone()));
            assert_eq!(all.len(), 2, "two people");
            // But both have one name, and the player gets to know that.
            assert_eq!((note("stations"), note("tacnet")), (Some("Same callsign as somebody in your squad".into()), Some(serde_json::Value::Null)));
        }
    });
}

/// Two friends who add each other while both are on air. Returns how long the first one waited for the
/// second, and how many messages both sent in the seconds after it.
fn add_each_other(net: Net) -> (Duration, usize) {
    let at = server();
    let (mut ada, mut bob) = (Player::new("Ada"), Player::new("Bob"));
    let keys: [Key; 3] = [[1; 32], [2; 32], [3; 32]];
    let friend = |name: &str, key: Key| Friend { name: name.into(), id: Identity::new(key).id(), gives: None, lets: Default::default() };
    for (player, key) in [(&mut ada, keys[0]), (&mut bob, keys[1])] {
        player.profile.secret = Some(key);
        player.profile.friends = vec![friend("Eve", keys[2])]; // without a friend there is no IFF
    }
    let mut a = ada.start(net, &at.server, Entry::New, None);
    let entry = if net == Net::Tacnet { by_code(&a.door().0) } else { Entry::New };
    let mut b = bob.start(net, &at.server, entry, None);
    until("both are ready", || a.count(|event| matches!(event, Event::Ready)) + b.count(|event| matches!(event, Event::Ready)) == 2);
    for module in [&mut a, &mut b] {
        module.transmit();
        module.wait("sent", |event| matches!(event, Event::Sent { .. }).then_some(()));
    }
    let knows = |player: &Player, name: &str| player.board.snapshot()["contacts"].as_array().unwrap().iter().any(|c| c["friend_name"] == name);
    a.friends.send(vec![friend("Eve", keys[2]), friend("Bob", keys[1])]).unwrap();
    sleep(Duration::from_secs(4)); // the first one's news is out, and nothing changes in the game
    assert!(!knows(&ada, "Bob") && !knows(&bob, "Ada"), "both have to add the other");
    let start = Instant::now();
    b.friends.send(vec![friend("Eve", keys[2]), friend("Ada", keys[0])]).unwrap();
    until("both know each other", || knows(&ada, "Bob") && knows(&bob, "Ada"));
    let took = start.elapsed();
    let sent = |module: &mut Module| module.count(|event| matches!(event, Event::Sent { .. }));
    sleep(Duration::from_millis(500));
    let before = sent(&mut a) + sent(&mut b);
    sleep(Duration::from_secs(8));
    (took, sent(&mut a) + sent(&mut b) - before)
}

#[test]
fn friends_who_add_each_other_in_the_squad_do_not_wait() {
    let (took, more) = add_each_other(Net::Tacnet);
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert!(more <= 2, "only signs of life, not an answer to every answer: {more}");
}

#[test]
fn friends_who_add_each_other_on_iff_do_not_wait() {
    let (took, more) = add_each_other(Net::Iff);
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert!(more <= 2, "only signs of life, not an answer to every answer: {more}");
}

fn id_of(player: &Player, name: &str) -> Key {
    let all = player.board.snapshot();
    let id = all["contacts"].as_array().unwrap().iter().find(|c| c["callsign"] == name).unwrap()["id"].as_str().unwrap().to_string();
    data_encoding::BASE64URL_NOPAD.decode(id.as_bytes()).unwrap().try_into().unwrap()
}

#[test]
fn a_squad_outlives_a_restart_of_the_server_and_only_who_leads_takes_others_out() {
    let mut at = server();
    let (ada, bob, cleo) = (Player::new("Ada"), Player::new("Bob"), Player::new("Cleo"));
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    b.door();
    let mut c = cleo.start(Net::Tacnet, &at.server, by_code(&code), None);
    c.door();
    [&a, &b, &c].iter().for_each(|module| module.transmit());
    let all_there = || ada.names() == "Bob Cleo" && bob.names() == "Ada Cleo" && cleo.names() == "Ada Bob";
    until("all three", all_there);
    let leads = |player: &Player| player.board.snapshot()["nets"]["tacnet"]["lead"] == true;
    assert!(leads(&ada) && !leads(&bob) && !leads(&cleo));
    // Two restarts, one right after the other.
    for _ in 0..2 {
        at.restart();
        for module in [&mut a, &mut b, &mut c] {
            module.wait("lost", |event| (*event == Event::Lost).then_some(()));
            assert_eq!(module.note(), "The server was restarted. The squad goes on, with the same code.");
        }
        ada.game(50.0, "");
        until("Ada's news", || bob.sees().first().is_some_and(|(name, _, hp)| name == "Ada" && *hp == Some(50)));
        until("all three again", all_there);
        ada.game(100.0, "");
        until("Ada is well", || bob.sees().first().is_some_and(|(_, _, hp)| *hp == Some(100)));
    }
    assert_eq!(a.count(|event| matches!(event, Event::Door { .. })), 1, "the code is the same");
    // Bob does not lead, so it changes nothing if he wants to take somebody out.
    b.acts.send(Act::Remove(id_of(&bob, "Ada"))).unwrap();
    sleep(Duration::from_secs(3));
    assert!(all_there());
    a.acts.send(Act::Remove(id_of(&ada, "Cleo"))).unwrap();
    assert_eq!(b.note(), "Ada removed Cleo from the squad.");
    assert!(c.ends().0.unwrap_err().starts_with("Ada removed you"));
    let new = a.door().0;
    assert!(new != code && b.door().0 == new);
    // The door still works, and when Ada goes, Bob leads.
    sleep(Duration::from_secs(4));
    let mut c = cleo.start(Net::Tacnet, &at.server, by_code(&new), None);
    c.door();
    a.disconnect().0.unwrap();
    assert!(b.note().starts_with("You are the squad leader now"));
    c.transmit();
    until("Bob and Cleo", || bob.names() == "Cleo" && leads(&bob));
    b.acts.send(Act::Remove(id_of(&bob, "Cleo"))).unwrap();
    assert!(c.ends().0.unwrap_err().starts_with("Bob removed you"));
}

#[test]
fn everybody_in_a_wing_picks_a_squad_and_only_who_leads_moves_others() {
    let mut at = server();
    let (ada, bob, cleo) = (Player::new("Ada"), Player::new("Bob"), Player::new("Cleo"));
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let (mut b, mut c) = (bob.start(Net::Tacnet, &at.server, by_code(&code), None), cleo.start(Net::Tacnet, &at.server, by_code(&code), None));
    (b.door(), c.door());
    [&a, &b, &c].iter().for_each(|module| module.transmit());
    until("all three", || ada.names() == "Bob Cleo" && bob.names() == "Ada Cleo" && cleo.names() == "Ada Bob");
    let squad = |of: &Player, name: &str| of.board.snapshot()["contacts"].as_array().unwrap().iter().find(|c| c["callsign"] == name).map(|c| c["squad"].clone()).unwrap_or_default();
    assert!(squad(&ada, "Bob").is_null() && ada.board.snapshot()["me"]["squad"].is_null());
    // Bob picks one, and everybody sees it soon.
    b.orders.send_modify(|orders| orders.squad = Some(Team::Bravo));
    let took = until("Bob in Bravo", || squad(&ada, "Bob") == "bravo" && squad(&cleo, "Bob") == "bravo" && bob.board.snapshot()["me"]["squad"] == "bravo");
    assert!(took < Duration::from_millis(1500), "{took:?}");
    // Bob does not lead. Nothing happens to Cleo.
    let moved = |event: &Event| matches!(event, Event::Moved { .. });
    b.acts.send(Act::Move(vec![id_of(&bob, "Cleo")], Some(Team::Delta))).unwrap();
    b.acts.send(Act::Allow(id_of(&bob, "Cleo"), true)).unwrap(); // and he cannot let anybody do it
    sleep(Duration::from_secs(1));
    assert_eq!(c.count(moved), 0);
    a.acts.send(Act::Move(vec![id_of(&ada, "Cleo")], Some(Team::Alpha))).unwrap();
    let (to, by) = c.wait("move", |event| if let Event::Moved { squad, by } = event { Some((*squad, by.clone())) } else { None });
    assert_eq!((to, by.as_str(), b.count(moved)), (Some(Team::Alpha), "Ada", 0));
    c.orders.send_modify(|orders| orders.squad = to); // what the program does then
    until("Cleo in Alpha", || squad(&bob, "Cleo") == "alpha");
    // Ada lets Bob do it, too. Then he can move several at once, also Ada.
    let assigns = |of: &Player, name: &str| of.board.snapshot()["contacts"].as_array().unwrap().iter().find(|c| c["callsign"] == name).map(|c| c["assigns"].clone()).unwrap_or_default();
    assert!(assigns(&cleo, "Ada") == true && assigns(&cleo, "Bob") == false && bob.board.snapshot()["nets"]["tacnet"]["assigns"] == false);
    assert!(ada.board.may_invite() && !bob.board.may_invite());
    a.acts.send(Act::Allow(id_of(&ada, "Bob"), true)).unwrap();
    until("Bob may", || assigns(&ada, "Bob") == true && assigns(&cleo, "Bob") == true && bob.board.snapshot()["nets"]["tacnet"]["assigns"] == true);
    assert_eq!(b.note(), "You are an officer now. You can invite strangers, assign others to squads and set the rally point.");
    assert!(bob.board.may_invite() && !cleo.board.may_invite()); // it goes with inviting
    b.acts.send(Act::Move(vec![id_of(&bob, "Ada"), id_of(&bob, "Cleo")], Some(Team::Echo))).unwrap();
    for module in [&mut a, &mut c] {
        let (to, by) = module.wait("move by Bob", |event| if let Event::Moved { squad, by } = event { Some((*squad, by.clone())) } else { None });
        assert_eq!((to, by.as_str()), (Some(Team::Echo), "Bob"));
    }
    // Who comes later hears of it from Ada, and believes only her.
    let eve = Player::new("Eve");
    let mut e = eve.start(Net::Tacnet, &at.server, by_code(&code), None);
    e.door();
    e.transmit();
    until("Eve knows who may", || assigns(&eve, "Bob") == true && assigns(&eve, "Ada") == true && assigns(&eve, "Cleo") == false);
    b.acts.send(Act::Move(vec![id_of(&bob, "Eve")], Some(Team::Golf))).unwrap();
    e.wait("move of Eve", |event| matches!(event, Event::Moved { squad: Some(Team::Golf), .. }).then_some(()));
    e.disconnect().0.unwrap();
    let code = a.door().0;
    assert!(b.door().0 == code && c.door().0 == code);
    // Ada hands the lead to Bob, and gets it back from him. Bob keeps what she let him do.
    a.acts.send(Act::Lead(id_of(&ada, "Bob"))).unwrap();
    let leads = |of: &Player| of.board.snapshot()["nets"]["tacnet"]["lead"] == true;
    until("Bob leads", || leads(&bob) && !leads(&ada) && ada.board.snapshot()["nets"]["tacnet"]["assigns"] == false);
    b.acts.send(Act::Lead(id_of(&bob, "Ada"))).unwrap();
    until("Ada leads", || leads(&ada) && !leads(&bob) && assigns(&cleo, "Bob") == true);
    // And no longer.
    a.acts.send(Act::Allow(id_of(&ada, "Bob"), false)).unwrap();
    until("Bob may not", || assigns(&cleo, "Bob") == false && bob.board.snapshot()["nets"]["tacnet"]["assigns"] == false);
    let before = c.count(moved);
    b.acts.send(Act::Move(vec![id_of(&bob, "Cleo")], None)).unwrap();
    sleep(Duration::from_secs(1));
    assert_eq!(c.count(moved), before);
    // Ada leads, so she can give every squad an icon. Bob can do it for his own.
    let icons = |of: &Player| of.board.snapshot()["nets"]["tacnet"]["icons"].clone();
    a.acts.send(Act::Sign(Team::Delta, Some(Kind::Capital))).unwrap();
    until("the icon of Delta", || icons(&bob) == serde_json::json!({ "delta": "capital" }) && icons(&cleo) == icons(&bob));
    b.acts.send(Act::Sign(Team::Alpha, Some(Kind::Mining))).unwrap();
    b.acts.send(Act::Sign(Team::Bravo, Some(Kind::OnFoot))).unwrap();
    let all = serde_json::json!({ "bravo": "on_foot", "delta": "capital" });
    until("both icons", || [&ada, &bob, &cleo].iter().all(|player| icons(player) == all));
    // Who comes later knows them as soon as they hear anybody.
    let dee = Player::new("Dee");
    let mut d = dee.start(Net::Tacnet, &at.server, by_code(&code), None);
    d.door();
    d.transmit();
    until("Dee knows them", || icons(&dee) == all);
    d.disconnect().0.unwrap();
    let code = a.door().0;
    assert!(b.door().0 == code && c.door().0 == code);
    // Bob has been there longer than Cleo, but she may assign.
    a.acts.send(Act::Allow(id_of(&ada, "Cleo"), true)).unwrap();
    until("Cleo may", || assigns(&bob, "Cleo") == true);
    // Nobody has to say it again after the server was away.
    at.restart();
    until("all three again", || squad(&ada, "Bob") == "bravo" && squad(&ada, "Cleo") == "alpha" && ada.names() == "Bob Cleo" && bob.names() == "Ada Cleo");
    b.orders.send_modify(|orders| orders.squad = None);
    until("Bob in none", || squad(&cleo, "Bob").is_null() && cleo.names() == "Ada Bob");
    until("Ada is back, too", || squad(&ada, "Bob").is_null() && ada.names() == "Bob Cleo");
    // If the server went before it heard who is next, Ada tells it again a second later, when her program looks around the next time.
    sleep(Duration::from_secs(4));
    // So Cleo leads once Ada is gone, and then it is Bob.
    a.disconnect().0.unwrap();
    until("Cleo leads", || leads(&cleo) && !leads(&bob));
    c.disconnect().0.unwrap();
    until("Bob leads at last", || leads(&bob));
}

#[test]
fn strangers_and_friends_never_learn_the_squad() {
    let at = server();
    let (ada, bob) = (Player::new("Ada"), Player::new("Bob"));
    let mut both = [&ada, &bob].map(|player| player.start(Net::Stations, &at.server, Entry::New, None));
    for module in &mut both {
        module.wait("ready", |event| (*event == Event::Ready).then_some(()));
        module.orders.send_modify(|orders| orders.squad = Some(Team::Alpha));
        module.transmit();
    }
    until("Ada", || bob.names() == "Ada");
    let words = both[0].wait("words", |event| if let Event::Sent { words, .. } = event { Some(words.clone()) } else { None });
    assert!(words.all.squad.is_none() && bob.board.snapshot()["contacts"][0]["squad"].is_null());
}

#[test]
fn a_place_without_a_key_does_not_last() {
    let at = server();
    let ada = Player::new("Ada");
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let (name, short): (Name, [u8; 4]) = (code.as_bytes()[..5].try_into().unwrap(), code.as_bytes()[code.len() - 4..].try_into().unwrap());
    runtime().block_on(async {
        let next = async |link: &mut Link, wanted: u8| loop {
            let (kind, body) = tokio::time::timeout(Duration::from_secs(8), link.from.recv()).await.ok()??;
            if kind == wanted { return Some(body) }
        };
        // Bob knows the code, but his program is another one.
        let me = Session::new();
        let mut b = Link::open(&at.server).await.unwrap();
        let (knocking, first) = Knocking::start(Place { server: at.server.fingerprint, squad: name }, me.id(), &Secret::Short(short));
        b.enter(kind::KNOCK, &me, &room_of(&name), &first).await.unwrap();
        let body = next(&mut b, kind::ANSWER).await.unwrap();
        let host: Key = body[..32].try_into().unwrap();
        let new = Newcomer::new(me).unwrap();
        let (awaiting, second) = knocking.show(&host, &body[33..], &new.package).unwrap();
        b.write(kind::KNOCK, &[&second]).await.unwrap();
        let body = next(&mut b, kind::WELCOME).await.unwrap();
        let mut bob = new.enter(&awaiting.enter(&body[32..]).unwrap().welcome, &host).unwrap();
        // He names Eve as the newcomer, and only makes a new key.
        let eve = Session::new();
        let mut e = loop {
            tokio::time::sleep(Duration::from_millis(3200)).await; // only so many may knock
            let mut e = Link::open(&at.server).await.unwrap();
            e.enter(kind::KNOCK, &eve, &room_of(&name), &[0; 34]).await.unwrap();
            if tokio::time::timeout(Duration::from_secs(1), next(&mut b, kind::KNOCK)).await.is_ok_and(|body| body.is_some()) { break e }
        };
        let change = bob.renew().unwrap();
        b.change(bob.epoch(), Some(&eve.id()), &change, &[]).await.unwrap();
        assert!(next(&mut e, kind::WELCOME).await.is_some());
        let body = next(&mut e, kind::TAKE).await.expect("Ada takes her out");
        assert_eq!((&body[..32], &body[32..]), (&host[..], &eve.id()[..]));
    });
    until("Ada has read it", || a.note() == "You removed a member who did not transmit from the squad.");
}

/// The version before asks for ours before it is replaced. Its settings only move once somebody really starts us.
#[test]
fn settings_from_before_the_new_name_move_at_the_first_real_start() {
    let base = std::env::temp_dir().join(format!("verseband-name-{}", std::process::id()));
    let place = if cfg!(windows) { base.clone() } else { base.join(".local/share") };
    let (old, new) = (place.join("VerseSquawk"), place.join("Verseband"));
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("mark"), "").unwrap();
    let run = |word| {
        let done = std::process::Command::new(env!("CARGO_BIN_EXE_verseband-terminal")).arg(word).env("LOCALAPPDATA", &base).env("HOME", &base).output().unwrap();
        assert!(done.status.success(), "{word}: {done:?}");
    };
    for word in ["--version", "licences"] { run(word) }
    assert!(old.join("mark").exists() && !new.exists());
    run("friends");
    assert!(new.join("mark").exists() && !old.exists());
    std::fs::remove_dir_all(&base).unwrap();
}

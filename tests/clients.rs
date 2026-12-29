//! The real client against the real server. Only the game is played by the test.
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn, JoinHandle};
use std::time::{Duration, Instant};
use tokio::io::copy_bidirectional;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch, Notify};
use versesquawk::api::Board;
use versesquawk::codes::{read_short, Code, Key, Name, Server};
use versesquawk::comms::{self, Act, Controls, Den, Event};
use versesquawk::crypto::Session;
use versesquawk::friends::{Friend, Identity};
use versesquawk::knock::{Knocking, Place, Secret};
use versesquawk::link::{Failure, Link};
use versesquawk::model::{Choice, Net};
use versesquawk::relay::{kind, serve, Certificate};
use versesquawk::share::{Entry, Orders, Plan};
use versesquawk::sighting::{Ending, Game, Sighting};
use versesquawk::squad::{room_of, Newcomer, Secrets, Squad, Talk};
use versesquawk::vault::Profile;

const PATIENCE: Duration = Duration::from_secs(12);

/// A server, and in front of it a line that the test can cut.
struct Place1 {
    server: Server,
    cut: Arc<Notify>,
    _runtime: tokio::runtime::Runtime,
}

fn server() -> Place1 {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let cut = Arc::new(Notify::new());
    let server = runtime.block_on(async {
        let certificate = Certificate::new().unwrap();
        let (inner, outer) = (TcpListener::bind("127.0.0.1:0").await.unwrap(), TcpListener::bind("127.0.0.1:0").await.unwrap());
        let to = inner.local_addr().unwrap();
        let server = Server { address: format!("http://{}", outer.local_addr().unwrap()), fingerprint: certificate.fingerprint() };
        tokio::spawn(async move { serve(inner, &certificate, false, Duration::from_secs(300)).await });
        let cut = cut.clone();
        tokio::spawn(async move {
            while let Ok((mut here, _)) = outer.accept().await {
                let cut = cut.clone();
                tokio::spawn(async move {
                    let mut there = TcpStream::connect(to).await.unwrap();
                    tokio::select! { _ = copy_bidirectional(&mut here, &mut there) => {}, () = cut.notified() => {} }
                });
            }
        });
        server
    });
    Place1 { server, cut, _runtime: runtime }
}

fn part(n: u8, body: &[u8]) -> Vec<u8> {
    [&[n << 3 | 2, body.len() as u8], body].concat()
}

/// What the game says: health, and a shard if there is one.
fn frame(hp: f32, shard: &str) -> Vec<u8> {
    let float = |n: u8, value: f32| [&[n << 3 | 5], &value.to_le_bytes()[..]].concat();
    let vitals = part(1, &[float(1, hp), float(2, 100.0)].concat());
    let debug = if shard.is_empty() { vec![] } else { part(5, &part(10, shard.as_bytes())) };
    [part(6, &part(1, &vitals)), part(9, &[vec![1 << 3, 3], debug].concat())].concat()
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
    _friends: watch::Sender<Vec<Friend>>,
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
        Player { name, board: Board::default(), profile: Profile::default(), says, game }
    }

    fn game(&self, hp: f32, shard: &str) {
        *self.says.lock().unwrap() = frame(hp, shard);
    }

    fn quit(&self) {
        self.says.lock().unwrap().clear();
    }

    fn start(&self, net: Net, server: &Server, entry: Entry, den: Option<Den>) -> Module {
        let choice = Choice { callsign: true, place: true, ..Choice::default() };
        let plan = Plan::new(net, server.clone(), entry, self.name.into(), choice, &self.profile).unwrap();
        let (orders, hear) = watch::channel(Orders::default());
        let (acts, inbox) = mpsc::unbounded_channel();
        let (friends, news) = watch::channel(self.profile.friends.clone());
        let (tell, events) = channel();
        let (profile, game, board, name) = (self.profile.clone(), self.game.clone(), self.board.clone(), self.name);
        let end = spawn(move || {
            let done = comms::run(plan, &profile, game, &board, Controls { orders: hear, acts: inbox, friends: news, terms: 1, den }, Box::new(move |event| drop(tell.send(event))));
            println!("{name} ends: {:?}", done.0);
            done
        });
        Module { orders, acts, events, seen: Vec::new(), end, _friends: friends }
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

    fn count(&mut self, pick: impl Fn(&Event) -> bool) -> usize {
        self.seen.extend(self.events.try_iter());
        self.seen.iter().filter(|event| pick(event)).count()
    }

    fn disconnect(self) -> (Result<String, String>, Option<Den>) {
        self.orders.send_modify(|orders| orders.disconnect(1));
        self.end.join().unwrap()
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
    assert_eq!(b.note(), "Ada took Cleo out of the squad.");
    assert_eq!(a.note(), "You took Cleo out of the squad.");
    let (end, den) = c.end.join().unwrap();
    assert!(end.unwrap_err().starts_with("Ada took you out") && den.is_none());
    until("two", || ada.names() == "Bob" && bob.names() == "Ada");
    let (new, _) = a.door();
    assert!(new != old && b.door().0 == new, "both have the same new code, and nobody sent it");
    let late = cleo.start(Net::Tacnet, &at.server, by_code(&old), None);
    assert!(late.end.join().unwrap().0.unwrap_err().starts_with("The code is wrong"));
    sleep(Duration::from_secs(4)); // the server lets only so many knock from one address
    // The new one works. When Bob goes by himself, there is another one again.
    let mut c = cleo.start(Net::Tacnet, &at.server, by_code(&new), None);
    c.door();
    b.disconnect().0.unwrap();
    let after = a.door().0;
    assert!(after != new && c.door().0 == after);
    assert_eq!(a.count(|event| matches!(event, Event::Note(_))), 1, "who goes by themselves was not taken out");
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
    let (end, den) = b.end.join().unwrap();
    assert!(end.is_ok());
    until("Bob is silent", || ada.names().is_empty());
    let mut b = bob.start(Net::Tacnet, &at.server, Entry::Back(den.as_ref().unwrap().name()), den);
    assert_eq!(b.door().0, code, "the same squad, and the same code");
    b.transmit();
    until("both again", || ada.names() == "Bob" && bob.names() == "Ada");
    assert_eq!(a.count(|event| matches!(event, Event::Entered)), 1, "he never left");
    // A place that is kept and then not wanted is given up at once.
    b.orders.send_modify(|orders| orders.change(1));
    let den = b.end.join().unwrap().1.unwrap();
    comms::give_up(&at.server, den);
    assert_ne!(a.door().0, code);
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

#[test]
fn all_stations_reach_the_shard_and_nobody_else() {
    let at = server();
    let (ada, bob, cleo) = (Player::new("Ada"), Player::new("Bob"), Player::new("Cleo"));
    ada.game(100.0, "made_up_1");
    bob.game(100.0, "made_up_1");
    cleo.game(100.0, "made_up_2");
    let mut all: Vec<Module> = [&ada, &bob, &cleo].map(|player| player.start(Net::Stations, &at.server, Entry::New, None)).into();
    let shard = |module: &mut Module, is: &'static str| module.wait(is, |event| (*event == Event::Shard(is)).then_some(()));
    for module in &mut all {
        shard(module, "ready");
        module.transmit();
    }
    until("Ada and Bob", || ada.names() == "Bob" && bob.names() == "Ada");
    assert_eq!(ada.sees(), [("Bob".into(), 1, None)], "no health for strangers");
    assert_eq!(cleo.names(), "");
    // Ada and Bob are in a squad as well. There they are one contact, not two.
    let mut a = ada.start(Net::Tacnet, &at.server, Entry::New, None);
    let (code, _) = a.door();
    let mut b = bob.start(Net::Tacnet, &at.server, by_code(&code), None);
    b.door();
    (a.transmit(), b.transmit());
    until("one contact on both nets", || ada.sees() == [("Bob".into(), 2, Some(100))] && bob.sees() == [("Ada".into(), 2, Some(100))]);
    // Another shard ends it. It does not go on there by itself.
    bob.game(100.0, "made_up_2");
    all[1].wait("retuned", |event| (*event == Event::Retuned).then_some(()));
    shard(&mut all[1], "ready");
    until("Bob only in the squad", || ada.sees() == [("Bob".into(), 1, Some(100))]);
    sleep(Duration::from_secs(1));
    assert_eq!(cleo.names(), "");
    all[1].transmit();
    until("Bob and Cleo", || cleo.names() == "Bob");
    // Without the game's word there is no shard.
    let dee = Player::new("Dee");
    let mut d = dee.start(Net::Stations, &at.server, Entry::New, None);
    shard(&mut d, "none");
    d.transmit();
    d.wait("no shard", |event| (*event == Event::NoShard).then_some(()));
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
    for module in &mut wide { module.wait("shard", |event| (*event == Event::Shard("ready")).then_some(())) }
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
    // On another shard there are other strangers. Only the squad goes on.
    ada.quit();
    is(&mut wide[0], Event::Paused);
    ada.game(70.0, "made_up_2");
    is(&mut wide[0], Event::Retuned);
    until("Ada only in the squad", || bob.sees() == [("Ada".into(), 1, Some(70))]);
    // A cut in between counts.
    ada.quit();
    is(&mut a, Event::Paused);
    a.orders.send_modify(Orders::cut);
    is(&mut a, Event::Cut);
    ada.game(60.0, "made_up_2");
    sleep(Duration::from_secs(1));
    assert_eq!((bob.names(), a.count(|event| *event == Event::Resumed)), (String::new(), 1));
}

#[test]
fn friends_find_each_other_without_a_word_to_strangers() {
    let at = server();
    let (mut ada, mut bob, mut eve) = (Player::new("Ada"), Player::new("Bob"), Player::new("Eve"));
    let id = |player: &Player| Identity::new(player.profile.secret.unwrap()).id();
    let (one, two) = (id(&ada), id(&bob));
    ada.profile.friends.push(Friend { name: "Bobby".into(), id: two });
    bob.profile.friends.push(Friend { name: "Adele".into(), id: one });
    eve.profile.friends.push(Friend { name: "Adele".into(), id: one }); // but Ada has not added Eve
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

// ---- somebody with a program of their own

async fn next(link: &mut Link, wanted: u8) -> Vec<u8> {
    loop {
        let (kind, body) = tokio::time::timeout(PATIENCE, link.from.recv()).await.unwrap().unwrap();
        if kind == wanted { return body }
    }
}

/// Comes in with the invite, as a member who then does what they want.
async fn intruder(server: &Server, invite: &str) -> (Link, Squad, u64) {
    let Ok(Code::Invite(_, squad, long)) = Code::read(invite) else { panic!() };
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
    assert!(a.note().contains("does not fit") && b.note().contains("does not fit"));
    ada.game(30.0, "");
    until("the squad goes on", || bob.sees()[0].2 == Some(30));
    // Eve shows nothing of herself. Whoever transmits can take out those who do not.
    until("Eve shows as silent", || ada.board.snapshot()["nets"]["tacnet"]["silent"] == 1);
    a.acts.send(Act::RemoveSilent).unwrap();
    assert_eq!(b.note(), "Ada took a member who did not transmit out of the squad.");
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
        assert!(matches!(end, Err(Failure::OtherVersion)), "{:?}", end.err());
    }
}

//! What a stranger, a member or a dishonest server could try, against the real server and client.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};
use verseband::codes::{Code, Key, Name, Server};
use verseband::crypto::{random, Group, Message, Session, State, SEALED_STATE};
use verseband::knock::{self, Entrance, Knocking, Opening, Place, Secret};
use verseband::link::{Failure, Link};
use verseband::stations::{Call, Visit, SEALED_CALL, SLOT};
use verseband::squad::{room_of, About, Change, Heard, Newcomer, Secrets, Squad};
use verseband::model::{Beacon, Net};
use verseband::relay::{kind, serve, Certificate, Rules, MAX_FRAME};
use verseband::overture::{Note, Slip};
use verseband::roster::{Ear, Roster};

async fn start(scheme: &str, cloudflare: bool) -> Server {
    start_with(scheme, Rules { cloudflare, seat: SEAT, ..Rules::default() }).await
}

async fn start_with(scheme: &str, rules: Rules) -> Server {
    let certificate = Certificate::new().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = Server { address: format!("{scheme}://{}", listener.local_addr().unwrap()), fingerprint: certificate.fingerprint(), pass: rules.pass };
    tokio::spawn(async move { serve(listener, &certificate, rules).await });
    server
}

/// How long a lost member keeps the place in these tests.
const SEAT: Duration = Duration::from_secs(2);

async fn server() -> Server {
    start("http", false).await
}

fn bare(server: &Server) -> String {
    server.address.split_once("://").unwrap().1.to_string()
}

/// Connects and joins, and waits until the server has let us in.
async fn enter(server: &Server, session: &Session, group: &Group) -> Link {
    let mut link = Link::open(server).await.unwrap();
    join(&mut link, session, group).await;
    link
}

async fn join(link: &mut Link, session: &Session, group: &Group) {
    link.enter(kind::TUNE, session, group.room(), &[]).await.unwrap();
    assert_eq!(next(link).await, Some((kind::JOINED, vec![])));
}

const EAR: Ear = Ear { net: Net::Tacnet, circle: None };

fn state(number: u64, beacon: Beacon) -> Message {
    Message::State(State { signs: Default::default(), number, time_ms: 1, mark: random(), for_friends: vec![], beacon, also: None })
}

/// As long as a message on All stations. The server cannot tell with which key it is sealed.
fn sealed(group: &Group, from: &Session, number: u64) -> Vec<u8> {
    let beacon = Beacon { callsign: "Ada".into(), ..Beacon::default() };
    [&number.to_be_bytes()[..], &group.seal(from, &state(number, beacon)).unwrap()].concat()
}

/// The next frame, but for what a squad's server says after every change of who is in it.
async fn next(link: &mut Link) -> Option<(u8, Vec<u8>)> {
    loop {
        let frame = timeout(Duration::from_secs(3), link.from.recv()).await.expect("nothing came");
        if !frame.as_ref().is_some_and(|(kind, _)| [kind::LEAD, kind::PAPER].contains(kind)) { return frame }
    }
}

async fn quiet(link: &mut Link) -> bool {
    while let Ok(frame) = timeout(Duration::from_millis(300), link.from.recv()).await {
        if !frame.is_some_and(|(kind, _)| [kind::LEAD, kind::PAPER].contains(&kind)) { return false }
    }
    true
}

/// Everything until it is quiet: who leads, and the newest paper.
async fn told(link: &mut Link) -> (Key, Vec<u8>) {
    let (mut lead, mut paper) = ([0; 32], Vec::new());
    while let Ok(Some((kind, body))) = timeout(Duration::from_millis(300), link.from.recv()).await {
        match kind { kind::LEAD => lead = body.try_into().unwrap(), kind::PAPER => paper = body, _ => {} }
    }
    (lead, paper)
}

/// Stands between the client and the real server, as Cloudflare does: it ends the HTTP request,
/// makes its own, names the visitor, and passes the rest on. It keeps a copy of all that it sees.
async fn middleman(to: String) -> (String, Arc<Mutex<Vec<u8>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let copy = Arc::new(Mutex::new(Vec::new()));
    let kept = copy.clone();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let (to, kept) = (to.clone(), kept.clone());
            tokio::spawn(async move {
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") { head.push(client.read_u8().await.unwrap()) }
                kept.lock().unwrap().extend(&head);
                head.truncate(head.len() - 2);
                head.extend(b"CF-Connecting-IP: 203.0.113.7\r\n\r\n");
                let mut server = TcpStream::connect(&to).await.unwrap();
                server.write_all(&head).await.unwrap();
                let mut buffers = ([0; 4096], [0; 4096]);
                loop {
                    let (count, up) = tokio::select! {
                        count = client.read(&mut buffers.0) => (count.unwrap_or(0), true),
                        count = server.read(&mut buffers.1) => (count.unwrap_or(0), false),
                    };
                    if count == 0 { return }
                    let (part, target) = if up { (&buffers.0[..count], &mut server) } else { (&buffers.1[..count], &mut client) };
                    kept.lock().unwrap().extend(part);
                    if target.write_all(part).await.is_err() { return }
                }
            });
        }
    });
    (address, copy)
}

#[tokio::test]
async fn members_hear_each_other_and_only_their_own_group() {
    let server = server().await;
    let (group, other) = (Group::new(random()), Group::new(random()));
    let (ada, bob, eve) = (Session::new(), Session::new(), Session::new());
    let mut waiting = Link::open(&server).await.unwrap(); // connected, but in no group
    let mut a = enter(&server, &ada, &group).await;
    let mut e = enter(&server, &eve, &other).await;
    let mut b = enter(&server, &bob, &group).await;
    assert_eq!(next(&mut a).await, Some((kind::HERE, bob.id().to_vec())));
    assert_eq!(next(&mut b).await, Some((kind::HERE, ada.id().to_vec())));
    a.send(&sealed(&group, &ada, 1)).await.unwrap();
    let (kind, body) = next(&mut b).await.unwrap();
    assert_eq!((kind, &body[..32]), (kind::MESSAGE, &ada.id()[..]));
    let mut roster = Roster::default();
    roster.receive(group.open(&ada.id(), &body[40..]).unwrap(), group.room(), &EAR, &ada.id(), 1, Instant::now()).unwrap();
    assert_eq!(roster.members[&ada.id()].beacon.callsign, "Ada");
    assert!(quiet(&mut a).await && quiet(&mut e).await && quiet(&mut waiting).await);
    drop(a);
    assert_eq!(next(&mut b).await, Some((kind::AWAY, ada.id().to_vec())), "without a goodbye it may be only the connection");
}

#[tokio::test]
async fn a_player_can_leave_and_come_back_as_somebody_else_on_one_connection() {
    let server = server().await;
    let (group, bob) = (Group::new(random()), Session::new());
    let mut b = enter(&server, &bob, &group).await;
    let mut a = Link::open(&server).await.unwrap();
    for round in 0..3 {
        a.wait().await.unwrap();
        let ada = Session::new(); // another temporary id for every transmission
        join(&mut a, &ada, &group).await;
        assert_eq!(next(&mut a).await, Some((kind::HERE, bob.id().to_vec())));
        if round > 0 { assert_eq!(next(&mut a).await.unwrap().0, kind::MESSAGE, "what Bob said last") }
        assert_eq!(next(&mut b).await, Some((kind::HERE, ada.id().to_vec())));
        a.send(&sealed(&group, &ada, 1)).await.unwrap();
        assert_eq!(next(&mut b).await.unwrap().0, kind::MESSAGE);
        a.leave().await.unwrap();
        assert_eq!(next(&mut b).await, Some((kind::GONE, ada.id().to_vec())));
        b.send(&sealed(&group, &bob, 1)).await.unwrap();
        assert!(quiet(&mut a).await, "who does not transmit hears nothing");
        sleep(Duration::from_millis(1500)).await; // the server allows only so much
    }
    // A message without a group ends the connection.
    a.send(&sealed(&group, &bob, 9)).await.unwrap();
    assert_eq!(next(&mut a).await, None);
}

#[tokio::test]
async fn a_service_in_between_learns_nothing_and_cannot_take_the_servers_place() {
    let (real, fake) = (start("http", true).await, start("http", true).await);
    let (group, ada, bob) = (Group::new(random()), Session::new(), Session::new());
    let (address, copy) = middleman(bare(&real)).await;
    let through = Server { address, fingerprint: real.fingerprint, pass: None };
    let mut a = enter(&through, &ada, &group).await;
    let mut b = enter(&through, &bob, &group).await;
    let message = sealed(&group, &ada, 1);
    a.send(&message).await.unwrap();
    assert_eq!(next(&mut b).await.unwrap().0, kind::HERE);
    assert_eq!(next(&mut b).await.unwrap().0, kind::MESSAGE);
    {
        let copy = copy.lock().unwrap();
        assert!(copy.len() > 2 * SEALED_STATE && copy.starts_with(b"GET /link"), "it did see the connection");
        for secret in [&group.room()[..], &ada.id()[..], &bob.id()[..], &message[..64]] {
            assert!(!copy.windows(secret.len()).any(|part| part == secret));
        }
    }
    // It leads the client to another server.
    let (address, copy) = middleman(bare(&fake)).await;
    assert!(matches!(Link::open(&Server { address, fingerprint: real.fingerprint, pass: None }).await, Err(Failure::NotTrusted)));
    assert!(!copy.lock().unwrap().is_empty());
    // Without the visitor's address in it, nobody gets in.
    assert!(matches!(Link::open(&real).await, Err(Failure::Unreachable)));
}

#[tokio::test]
async fn the_same_port_speaks_https_with_the_servers_own_certificate() {
    let server = start("https", false).await;
    let (group, ada, bob) = (Group::new(random()), Session::new(), Session::new());
    let mut a = enter(&server, &ada, &group).await;
    let plain = Server { address: server.address.replace("https", "http"), ..server.clone() };
    enter(&plain, &bob, &group).await;
    assert_eq!(next(&mut a).await, Some((kind::HERE, bob.id().to_vec())));
    for address in [server.address, plain.address] {
        assert!(matches!(Link::open(&Server { address, fingerprint: random(), pass: None }).await, Err(Failure::NotTrusted)));
    }
}

#[tokio::test]
async fn a_copied_certificate_without_its_key_is_refused() {
    use tokio_rustls::rustls::{self, sign::CertifiedKey, pki_types::PrivatePkcs8KeyDer};
    #[derive(Debug)]
    struct Always(Arc<CertifiedKey>);
    impl rustls::server::ResolvesServerCert for Always {
        fn resolve(&self, _: rustls::server::ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
            Some(self.0.clone())
        }
    }
    let real = rcgen::generate_simple_self_signed(vec!["a.invalid".into()]).unwrap();
    let thief = rcgen::KeyPair::generate().unwrap();
    let provider = verseband::relay::provider();
    let run = |key: Vec<u8>| {
        let provider = provider.clone();
        let certificate = real.cert.der().clone();
        async move {
            let fingerprint = verseband::relay::fingerprint(&certificate);
            let key = provider.key_provider.load_private_key(PrivatePkcs8KeyDer::from(key).into()).unwrap();
            let mut config = rustls::ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap()
                .with_no_client_auth().with_cert_resolver(Arc::new(Always(Arc::new(CertifiedKey::new(vec![certificate], key)))));
            config.alpn_protocols = vec![verseband::relay::ALPN.to_vec()];
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = format!("http://{}", listener.local_addr().unwrap());
            let accept = tokio::spawn(async move {
                let (socket, _) = listener.accept().await.unwrap();
                let tls = tokio_rustls::TlsAcceptor::from(Arc::new(config));
                let (inside, _) = verseband::web::accept(socket, &tls, false).await.ok()?;
                let mut tls = tls.accept(inside).await.ok()?;
                tls.write_all(&verseband::relay::frame(kind::CHALLENGE, &[&[0; 32]])).await.ok()?;
                tls.flush().await.ok()
            });
            let opened = Link::open(&Server { address, fingerprint, pass: None }).await.is_ok();
            (opened, accept.await.unwrap().is_some())
        }
    };
    assert_eq!(run(real.signing_key.serialize_der()).await, (true, true)); // the test itself works
    assert_eq!(run(thief.serialize_der()).await, (false, false));
}

#[tokio::test]
async fn an_old_connection_gives_way_to_a_new_one_of_the_same_player() {
    let server = server().await;
    let (group, ada, bob) = (Group::new(random()), Session::new(), Session::new());
    let mut b = enter(&server, &bob, &group).await;
    let mut old = enter(&server, &ada, &group).await;
    assert_eq!(next(&mut b).await.unwrap().0, kind::HERE);
    let mut new = enter(&server, &ada, &group).await;
    assert_eq!(next(&mut b).await.unwrap().0, kind::HERE);
    assert_eq!(next(&mut old).await.unwrap().0, kind::HERE); // Bob, from before
    assert_eq!(next(&mut old).await, None);
    assert!(quiet(&mut b).await); // no GONE: Ada is still there
    assert_eq!(next(&mut new).await.unwrap().0, kind::HERE);
    new.send(&sealed(&group, &ada, 1)).await.unwrap();
    assert_eq!(next(&mut b).await.unwrap().0, kind::MESSAGE);
}

#[tokio::test]
async fn who_floods_or_breaks_the_rules_is_thrown_out() {
    let server = server().await;
    let group = Group::new(random());
    for wrong in [vec![0; SEALED_CALL - 1], vec![0; SEALED_CALL + 1], vec![0; SEALED_STATE], vec![], vec![0; MAX_FRAME * 3]] {
        let mut link = enter(&server, &Session::new(), &group).await;
        let _ = link.send(&wrong).await;
        assert_eq!(next(&mut link).await, None);
    }
    let (ada, bob) = (Session::new(), Session::new());
    let mut b = enter(&server, &bob, &group).await;
    let mut a = enter(&server, &ada, &group).await;
    for number in 0..50 {
        if a.send(&sealed(&group, &ada, number)).await.is_err() { break }
    }
    let mut messages = 0;
    loop {
        match next(&mut b).await.unwrap() {
            (kind::AWAY, _) => break,
            (kind::MESSAGE, _) => messages += 1,
            _ => {}
        }
    }
    assert!((1..=13).contains(&messages), "{messages}");
    // Neither in a group nor out of one.
    let mut idle = Link::open(&server).await.unwrap();
    for _ in 0..50 {
        if idle.wait().await.is_err() { break }
    }
    assert_eq!(next(&mut idle).await, None);
}

#[tokio::test]
async fn an_address_has_a_limit_and_strangers_get_nothing() {
    let server = server().await;
    // The IFF net has a room of its own, and no other can be entered as that one.
    let iff = Group::iff(&server.fingerprint);
    for (kind, room, answer) in [(kind::JOIN, iff.room(), kind::JOINED), (kind::TUNE, iff.room(), kind::FULL), (kind::JOIN, Group::new(random()).room(), kind::FULL)] {
        let mut link = Link::open(&server).await.unwrap();
        link.enter(kind, &Session::new(), room, &[]).await.unwrap();
        assert_eq!(next(&mut link).await, Some((answer, vec![])));
    }
    let mut open = Vec::new();
    while let Ok(link) = Link::open(&server).await { open.push(link) }
    assert!((37..=40).contains(&open.len()), "{} from one address", open.len());
    drop(open);
    sleep(Duration::from_millis(300)).await;
    let ask = |what: &'static str| {
        let address = bare(&server);
        async move {
            let mut plain = TcpStream::connect(address).await.unwrap();
            plain.write_all(what.as_bytes()).await.unwrap();
            let mut answer = String::new();
            let _ = timeout(Duration::from_secs(3), plain.read_to_string(&mut answer)).await.unwrap();
            answer
        }
    };
    let page = ask("GET / HTTP/1.1\r\nHost: x\r\n\r\n").await;
    assert!(page.starts_with("HTTP/1.1 200 OK") && page.contains("Verseband server"));
    assert!(ask("GET /link HTTP/1.1\r\nHost: x\r\n\r\n").await.starts_with("HTTP/1.1 426"));
    assert!(ask("nonsense\r\n\r\n").await.starts_with("HTTP/1.1 400"));
}

#[tokio::test]
async fn the_api_answers_only_with_the_passphrase_and_only_to_this_computer() {
    use verseband::api;
    let group = api::Group { signs: Default::default(), movers: Vec::new(), rally: Default::default(), needs: Default::default(), net: Net::Tacnet, roster: Roster::default(), me: Some(([1; 32], Beacon { callsign: "Ada".into(), ..Beacon::default() })), server: "x:1".into(), connected: true, silent: 0, away: 0, session: None, lead: None, shard: None, place: None };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let board = api::Board::default();
    let _seat = board.seat(group);
    let ((secret, hash), (new, new_hash)) = (verseband::control::passphrase(), verseband::control::passphrase());
    let (renew, now) = tokio::sync::watch::channel(hash);
    let router = api::router(api::World::of(board.clone(), "x:1"), now, port);
    tokio::spawn(async move { axum::serve(listener, router).await });
    let ask = |method: &'static str, path: &'static str, host: String, more: String| async move {
        let mut socket = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        socket.write_all(format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{more}\r\n").as_bytes()).await.unwrap();
        let mut answer = String::new();
        socket.read_to_string(&mut answer).await.unwrap();
        answer
    };
    let here = format!("127.0.0.1:{port}");
    let bring = |secret: &str| format!("Authorization: Bearer {secret}\r\nOrigin: https://example.org\r\n");
    let good = bring(&secret);
    let answer = ask("GET", "/v1/contacts", here.clone(), good.clone()).await;
    assert!(answer.starts_with("HTTP/1.1 200") && answer.contains(r#""callsign":"Ada""#), "{answer}");
    assert!(!answer.to_lowercase().contains("access-control-allow"));
    let hashed: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    for wrong in [String::new(), bring(""), bring(&secret[..42]), bring(&format!("{}s", *secret)), bring(&new), bring(&hashed), format!("Authorization: {}\r\n", *secret)] {
        let answer = ask("GET", "/v1/contacts", here.clone(), wrong).await;
        assert!(answer.starts_with("HTTP/1.1 401") && !answer.contains("Ada"), "{answer}");
    }
    let answer = ask("GET", "/v1/contacts", format!("evil.example.org:{port}"), good.clone()).await;
    assert!(answer.starts_with("HTTP/1.1 421") && !answer.contains("Ada"), "{answer}");
    assert!(ask("POST", "/v1/contacts", here.clone(), good.clone()).await.starts_with("HTTP/1.1 405"));
    // A new passphrase counts at once.
    renew.send_replace(new_hash);
    assert!(ask("GET", "/v1/contacts", here.clone(), good).await.starts_with("HTTP/1.1 401"));
    assert!(ask("GET", "/v1/telemetry", here.clone(), bring(&new)).await.starts_with("HTTP/1.1 200"));
    let page = ask("GET", "/", here, String::new()).await;
    assert!(page.contains("content-security-policy: default-src 'none'") && !page.contains("Ada"));
}

// ---- squads

fn found_place(server: &Server, squad: Name) -> Place {
    Place { server: server.fingerprint, squad }
}

/// A squad with one member.
async fn found(server: &Server) -> (Link, Squad, Name) {
    let mut link = Link::open(server).await.unwrap();
    let me = Session::new();
    link.enter(kind::FOUND, &me, &[0; 32], &[]).await.unwrap();
    let Some((kind::FOUND, name)) = next(&mut link).await else { panic!() };
    (link, Squad::found(me).unwrap(), name.try_into().unwrap())
}

/// Somebody comes in, as the client does it. The host's program is ours, too.
async fn come_in(server: &Server, name: Name, host: (&mut Link, &mut Squad), secrets: &Secrets, secret: Secret) -> Option<(Link, Squad)> {
    let (host_link, host_squad) = host;
    let me = Session::new();
    let id = me.id();
    let mut link = Link::open(server).await.unwrap();
    let (knocking, first) = Knocking::start(found_place(server, name), id, &secret);
    link.enter(kind::KNOCK, &me, &room_of(&name), &first).await.unwrap();
    let Some((kind::KNOCK, body)) = next(host_link).await else { panic!() };
    assert_eq!(body[..32], id);
    let (opening, point) = Opening::answer(&found_place(server, name), &host_squad.me.id(), &id, secrets, &body[32..]).unwrap();
    host_link.write(kind::ANSWER, &[&id, &[knock::COME], &point]).await.unwrap();
    let Some((kind::ANSWER, body)) = next(&mut link).await else { panic!() };
    let new = Newcomer::new(me).unwrap();
    let (awaiting, second) = knocking.show(body[..32].try_into().unwrap(), &body[33..], &new.package).unwrap();
    link.write(kind::KNOCK, &[&second]).await.unwrap();
    let Some((kind::KNOCK, body)) = next(host_link).await else { panic!() };
    let package = opening.check(&body[32..])?;
    let number = host_squad.epoch();
    let (change, welcome) = host_squad.add(&id, &package).unwrap();
    let way_in = opening.let_in(&Entrance { welcome, secrets: secrets.clone(), tried: 0, count: number + 1 });
    host_link.change(number, Some(&id), &change, &way_in).await.unwrap();
    assert_eq!(next(host_link).await.unwrap().0, kind::CHANGE);
    host_squad.accepted().unwrap();
    assert_eq!(next(host_link).await, Some((kind::HERE, id.to_vec())));
    let Some((kind::WELCOME, body)) = next(&mut link).await else { panic!() };
    let squad = new.enter(&awaiting.enter(&body[32..]).unwrap().welcome, &host_squad.me.id()).unwrap();
    Some((link, squad))
}

/// What a member's program does with a change.
fn follow(squad: &mut Squad, body: &[u8]) -> Option<Change> {
    let (from, rest) = body.split_first_chunk::<32>()?;
    let (comes, rest) = rest[8..].split_first_chunk::<32>()?;
    let (gone, change) = rest[1..].split_at(usize::from(rest[0]) * 32);
    squad.follow(from, change, About { comes: Some(comes).filter(|id| **id != [0; 32]), gone: gone.as_chunks::<32>().0 })
}

async fn back(server: &Server, name: Name, squad: &Squad, paper: &[u8]) -> Link {
    let mut link = Link::open(server).await.unwrap();
    link.enter(kind::RESUME, &squad.me, &room_of(&name), &[&squad.epoch().to_be_bytes(), paper].concat()).await.unwrap();
    link
}

fn secrets() -> Secrets {
    Secrets { version: 1, short: *b"83TF", long: random() }
}

fn say(callsign: &str) -> Message {
    state(1, Beacon { callsign: callsign.into(), ..Beacon::default() })
}

fn heard(squad: &mut Squad, body: &[u8]) -> Option<String> {
    match squad.open(body[..32].try_into().unwrap(), &body[32..]).ok()? {
        Heard::Message(m) => match *m { Message::State(state) => Some(state.beacon.callsign), _ => None },
        Heard::Talk(..) => None,
    }
}

#[tokio::test]
async fn a_squad_lets_in_who_knows_the_code_and_nobody_else() {
    let server = server().await;
    let (mut a, mut ada, name) = found(&server).await;
    let secrets = secrets();
    let (mut b, mut bob) = come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Short(*b"83TF")).await.unwrap();
    assert_eq!(next(&mut b).await, Some((kind::HERE, ada.me.id().to_vec())));
    a.send(&ada.seal(&say("Ada")).unwrap()).await.unwrap();
    let (kind, body) = next(&mut b).await.unwrap();
    assert_eq!((kind, heard(&mut bob, &body)), (kind::MESSAGE, Some("Ada".into())));
    assert!(come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Short(*b"83TG")).await.is_none());
    // Somebody who only knows the name: no member, so the server passes nothing on from them.
    let mut eve = Link::open(&server).await.unwrap();
    eve.enter(kind::KNOCK, &Session::new(), &room_of(&name), &[0; 34]).await.unwrap();
    eve.send(&bob.seal(&say("Eve")).unwrap()).await.unwrap();
    assert_eq!(next(&mut eve).await, None);
    // Neither joining as on the IFF net nor coming "back" gets a stranger in.
    for (kind, more) in [(kind::JOIN, &[][..]), (kind::TUNE, &[][..]), (kind::RESUME, &1u64.to_be_bytes()[..])] {
        let mut eve = Link::open(&server).await.unwrap();
        eve.enter(kind, &Session::new(), &room_of(&name), more).await.unwrap();
        assert!(matches!(next(&mut eve).await, Some((kind::FULL | kind::NOBODY, _))));
    }
    let mut eve = Link::open(&server).await.unwrap();
    eve.enter(kind::KNOCK, &Session::new(), &room_of(b"00000"), &[0; 34]).await.unwrap();
    assert_eq!(next(&mut eve).await, Some((kind::NOBODY, vec![])));
}

#[tokio::test]
async fn a_lost_member_can_come_back_for_a_while_and_not_later() {
    let server = server().await;
    let (mut a, mut ada, name) = found(&server).await;
    let secrets = secrets();
    let (b, mut bob) = come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    drop(b);
    assert_eq!(next(&mut a).await, Some((kind::AWAY, bob.me.id().to_vec())));
    // Meanwhile somebody else comes in, so there is another key.
    let (_c, carol) = come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    let mut b = Link::open(&server).await.unwrap();
    b.enter(kind::RESUME, &bob.me, &room_of(&name), &bob.epoch().to_be_bytes()).await.unwrap();
    let Some((kind::CHANGE, body)) = next(&mut b).await else { panic!() };
    assert_eq!(follow(&mut bob, &body).unwrap().came, [carol.me.id()]);
    assert_eq!(next(&mut b).await, Some((kind::JOINED, vec![])));
    assert_eq!(next(&mut a).await, Some((kind::HERE, bob.me.id().to_vec())));
    a.send(&ada.seal(&say("Ada")).unwrap()).await.unwrap();
    while let Some((kind, body)) = next(&mut b).await {
        if kind == kind::MESSAGE { assert_eq!(heard(&mut bob, &body), Some("Ada".into())); break }
    }
    drop(b);
    assert_eq!(next(&mut a).await, Some((kind::AWAY, bob.me.id().to_vec())));
    assert_eq!(next(&mut a).await, Some((kind::GONE, bob.me.id().to_vec())), "after the time of a seat");
    let mut b = Link::open(&server).await.unwrap();
    b.enter(kind::RESUME, &bob.me, &room_of(&name), &bob.epoch().to_be_bytes()).await.unwrap();
    assert_eq!(next(&mut b).await, Some((kind::NOBODY, vec![])));
}

#[tokio::test]
async fn an_empty_squad_is_gone_and_a_goodbye_counts_at_once() {
    let server = server().await;
    let (mut a, mut ada, name) = found(&server).await;
    let secrets = secrets();
    let (mut b, bob) = come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    b.leave().await.unwrap();
    assert_eq!(next(&mut a).await, Some((kind::GONE, bob.me.id().to_vec())));
    a.leave().await.unwrap();
    sleep(Duration::from_millis(200)).await;
    let mut late = Link::open(&server).await.unwrap();
    late.enter(kind::KNOCK, &Session::new(), &room_of(&name), &[0; 34]).await.unwrap();
    assert_eq!(next(&mut late).await, Some((kind::NOBODY, vec![])));
}

#[tokio::test]
async fn only_the_next_change_counts_and_only_from_a_member() {
    let server = server().await;
    let (mut a, mut ada, name) = found(&server).await;
    let secrets = secrets();
    let (mut b, mut bob) = come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    assert_eq!(next(&mut b).await.unwrap().0, kind::HERE);
    let number = ada.epoch();
    let change = ada.remove(&[bob.me.id()]).unwrap();
    // Too late, and for a newcomer who is not at the door.
    a.change(number - 1, None, &change, &[]).await.unwrap();
    assert_eq!(next(&mut a).await, Some((kind::STALE, (number - 1).to_be_bytes().to_vec())));
    a.change(number, Some(&random()), &change, &[]).await.unwrap();
    assert_eq!(next(&mut a).await, Some((kind::STALE, number.to_be_bytes().to_vec())));
    // Nor for somebody who still has a place.
    a.change(number, None, &change, &bob.me.id()).await.unwrap();
    assert_eq!(next(&mut a).await, Some((kind::STALE, number.to_be_bytes().to_vec())));
    assert!(quiet(&mut b).await);
    a.change(number, None, &change, &[]).await.unwrap();
    ada.accepted().unwrap();
    let Some((kind::CHANGE, body)) = next(&mut b).await else { panic!() };
    assert_eq!(follow(&mut bob, &body), None, "the server was told something else than what it is");
    assert_eq!(next(&mut a).await.unwrap().0, kind::CHANGE);
}

#[tokio::test]
async fn only_who_leads_takes_others_out() {
    let server = server().await;
    let (mut a, mut ada, name) = found(&server).await;
    let secrets = secrets();
    let (mut b, mut bob) = come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    let (mut c, mut carol) = come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    while let Some((kind, body)) = next(&mut b).await {
        if kind == kind::CHANGE { follow(&mut bob, &body).unwrap(); break }
    }
    for link in [&mut a, &mut b, &mut c] { assert_eq!(told(link).await.0, ada.me.id()) }
    // Bob asks for it, and then says that Ada has gone.
    b.write(kind::TAKE, &[&ada.me.id()]).await.unwrap();
    let change = bob.remove(&[ada.me.id()]).unwrap();
    bob.withdraw();
    b.change(bob.epoch(), None, &change, &ada.me.id()).await.unwrap();
    assert_eq!(next(&mut b).await, Some((kind::STALE, bob.epoch().to_be_bytes().to_vec())));
    assert!(quiet(&mut a).await && quiet(&mut c).await);
    // Ada does it. Bob hears that it was her, and nothing after it.
    a.write(kind::TAKE, &[&bob.me.id(), &ada.me.id(), &random::<32>()]).await.unwrap();
    let told_all = (kind::TAKE, [ada.me.id(), bob.me.id()].concat());
    for link in [&mut a, &mut b, &mut c] { assert_eq!(next(link).await.as_ref(), Some(&told_all)) }
    assert_eq!(next(&mut b).await, None);
    let mut b = back(&server, name, &bob, &[]).await;
    assert_eq!(next(&mut b).await, Some((kind::NOBODY, vec![])));
    let change = ada.remove(&[bob.me.id()]).unwrap();
    a.change(ada.epoch(), None, &change, &bob.me.id()).await.unwrap();
    ada.accepted().unwrap();
    let Some((kind::CHANGE, body)) = next(&mut c).await else { panic!() };
    assert_eq!(follow(&mut carol, &body).unwrap().went, [bob.me.id()]);
    // When Ada goes, Carol leads.
    a.leave().await.unwrap();
    assert_eq!(told(&mut c).await.0, carol.me.id());
}

#[tokio::test]
async fn only_who_leads_hands_that_over() {
    let server = server().await;
    let (mut a, mut ada, name) = found(&server).await;
    let secrets = secrets();
    let (mut b, mut bob) = come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    let (mut c, carol) = come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    while let Some((kind, body)) = next(&mut b).await {
        if kind == kind::CHANGE { follow(&mut bob, &body).unwrap(); break }
    }
    for link in [&mut a, &mut b, &mut c] { assert_eq!(told(link).await.0, ada.me.id()) }
    // Bob takes it, and Ada gives it to herself and to nobody. Nothing happens.
    b.write(kind::LEAD, &[&bob.me.id()]).await.unwrap();
    for to in [ada.me.id(), random()] { a.write(kind::LEAD, &[&to]).await.unwrap() }
    for link in [&mut a, &mut b, &mut c] { assert_eq!(told(link).await.0, [0; 32], "not a word") }
    // Ada gives it to Carol. Now she can do no more than Bob, and Carol can.
    a.write(kind::LEAD, &[&carol.me.id()]).await.unwrap();
    for link in [&mut a, &mut b, &mut c] { assert_eq!(told(link).await.0, carol.me.id()) }
    a.write(kind::TAKE, &[&carol.me.id()]).await.unwrap();
    a.write(kind::LEAD, &[&ada.me.id()]).await.unwrap();
    assert_eq!(told(&mut b).await.0, [0; 32]);
    c.write(kind::TAKE, &[&bob.me.id()]).await.unwrap();
    assert_eq!(next(&mut a).await, Some((kind::TAKE, [carol.me.id(), bob.me.id()].concat())));
    // Nobody can lead who has lost the connection, and after Carol it is Ada again.
    c.write(kind::LEAD, &[&bob.me.id()]).await.unwrap();
    c.leave().await.unwrap();
    assert_eq!(told(&mut a).await.0, ada.me.id());
    // Half an id is no message, nor is one that names more than may be next.
    a.write(kind::LEAD, &[&[1; 16]]).await.unwrap();
    while next(&mut a).await.is_some() {}
}

#[tokio::test]
async fn who_may_assign_is_next_in_line_and_then_who_came_first() {
    let servers = restarts(1, Duration::from_millis(1500)).await;
    let (mut a, mut ada, name) = found(&servers[0]).await;
    let secrets = secrets();
    let (mut b, mut bob) = come_in(&servers[0], name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    let (c, carol) = come_in(&servers[0], name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    while let Some((kind, body)) = next(&mut b).await {
        if kind == kind::CHANGE { follow(&mut bob, &body).unwrap(); break }
    }
    told(&mut b).await; // that Carol is here
    // Bob was asked less often, so he lets Dora in.
    let (mut d, dora) = come_in(&servers[0], name, (&mut b, &mut bob), &secrets, Secret::Long(secrets.long)).await.unwrap();
    let (b, d, ids) = (&mut b, &mut d, [&bob, &carol, &dora].map(|squad| squad.me.id()));
    let leads = async |link: &mut Link, id: Key| timeout(Duration::from_secs(8), async { while told(link).await.0 != id {} }).await.expect("another one leads");
    // Bob, Carol and Dora came in this order, and Carol and Dora may assign. In which order Ada names them does not matter.
    a.write(kind::LEAD, &[&ada.me.id(), &ids[2], &ids[1]]).await.unwrap();
    leads(d, ada.me.id()).await;
    a.leave().await.unwrap();
    leads(b, ids[1]).await;
    leads(d, ids[1]).await;
    // Carol only loses the connection. Once her time is over it is Dora, and Bob comes last although he was there first.
    drop(c);
    leads(d, ids[2]).await;
    leads(b, ids[2]).await;
    d.write(kind::LEAD, &[&[7; 32 * 12]]).await.unwrap();
    while next(d).await.is_some() {}
    leads(b, ids[0]).await;
}

/// Servers with one certificate: each one is the one before it after a restart.
async fn restarts(count: usize, seat: Duration) -> Vec<Server> {
    let certificate = serde_json::to_string(&Certificate::new().unwrap()).unwrap();
    let mut servers = Vec::new();
    for _ in 0..count {
        let certificate: Certificate = serde_json::from_str(&certificate).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        servers.push(Server { address: format!("http://{}", listener.local_addr().unwrap()), fingerprint: certificate.fingerprint(), pass: None });
        tokio::spawn(async move { serve(listener, &certificate, Rules { seat, ..Rules::default() }).await });
    }
    servers
}

/// All frames until it is quiet, and whether the connection has ended.
async fn all(link: &mut Link) -> (Vec<(u8, Vec<u8>)>, bool) {
    let mut frames = Vec::new();
    loop {
        match timeout(Duration::from_millis(300), link.from.recv()).await {
            Ok(Some(frame)) => frames.push(frame),
            Ok(None) => return (frames, true),
            Err(_) => return (frames, false),
        }
    }
}

#[tokio::test]
async fn after_a_restart_only_the_members_find_together_again() {
    let servers = restarts(2, SEAT).await;
    let (before, after) = (&servers[0], &servers[1]);
    let (mut a, mut ada, name) = found(before).await;
    let secrets = secrets();
    let (mut b, mut bob) = come_in(before, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    let (mut c, carol) = come_in(before, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    while let Some((kind, body)) = next(&mut b).await {
        if kind == kind::CHANGE { follow(&mut bob, &body).unwrap(); break }
    }
    let old = told(&mut c).await.1;
    // Ada takes Carol out, and there is a new key.
    a.write(kind::TAKE, &[&carol.me.id()]).await.unwrap();
    let change = ada.remove(&[carol.me.id()]).unwrap();
    a.change(ada.epoch(), None, &change, &carol.me.id()).await.unwrap();
    ada.accepted().unwrap();
    while let Some((kind, body)) = next(&mut b).await {
        if kind == kind::CHANGE { follow(&mut bob, &body).unwrap(); break }
    }
    let (one, two) = (told(&mut a).await.1, told(&mut b).await.1);
    assert!(!old.is_empty() && one == two && one != old);
    // While the server still runs, a paper is worth nothing.
    assert_eq!(next(&mut back(before, name, &carol, &old).await).await, Some((kind::NOBODY, vec![])));
    // Afterwards a changed one is worth nothing either, nor one that names others, nor one for another squad.
    let mut changed = one.clone();
    changed[60] ^= 1;
    let stranger = Squad::found(Session::new()).unwrap();
    for (name, squad, paper) in [(name, &ada, &changed), (name, &ada, &vec![]), (name, &stranger, &one), (name, &carol, &one), (*b"AAAAA", &ada, &one)] {
        assert_eq!(next(&mut back(after, name, squad, paper).await).await, Some((kind::NOBODY, vec![])));
    }
    // Carol is the first, with her old one. She gets in, but nobody can knock at her door.
    let mut c = back(after, name, &carol, &old).await;
    assert_eq!(next(&mut c).await, Some((kind::JOINED, vec![1])));
    let mut late = Link::open(after).await.unwrap();
    late.enter(kind::KNOCK, &Session::new(), &room_of(&name), &[0; 34]).await.unwrap();
    assert_eq!(next(&mut late).await, Some((kind::FULL, vec![])));
    // When somebody comes who really is in the squad, she is out.
    let mut b = back(after, name, &bob, &two).await;
    assert_eq!(next(&mut b).await, Some((kind::JOINED, vec![1])));
    assert_eq!(next(&mut b).await, Some((kind::AWAY, ada.me.id().to_vec())), "and not Carol");
    while let Some((kind, _)) = next(&mut c).await {
        if kind == kind::NOBODY { break }
        assert_eq!(kind, kind::AWAY);
    }
    assert_eq!(next(&mut c).await, None);
    assert_eq!(next(&mut back(after, name, &carol, &old).await).await, Some((kind::NOBODY, vec![])), "nor does she get in again");
    let mut a = back(after, name, &ada, &one).await;
    assert_eq!(next(&mut a).await, Some((kind::JOINED, vec![1])));
    assert_eq!(next(&mut b).await, Some((kind::HERE, ada.me.id().to_vec())));
    // The key is the one from before, and Ada still leads.
    assert_eq!(told(&mut b).await.0, ada.me.id());
    a.send(&ada.seal(&say("Ada")).unwrap()).await.unwrap();
    let (kind, body) = next(&mut b).await.unwrap();
    assert_eq!((kind, heard(&mut bob, &body)), (kind::MESSAGE, Some("Ada".into())));
    // Who does not come back loses the place, as always.
    drop(b);
    assert_eq!(next(&mut a).await, Some((kind::HERE, bob.me.id().to_vec())));
    assert_eq!(next(&mut a).await, Some((kind::AWAY, bob.me.id().to_vec())));
    assert_eq!(next(&mut a).await, Some((kind::GONE, bob.me.id().to_vec())));
}

#[test]
fn a_key_does_not_show_in_the_room() {
    let key: Key = random();
    assert_ne!(Group::new(key).room(), &key);
}

/// Two who are tuned in, and a third who sits in the room, but says no hello. And a
/// server that gives everything to everybody.
#[tokio::test]
async fn on_all_stations_a_key_reaches_only_its_listener() {
    let server = server().await;
    let group = Group::stations(&server.fingerprint);
    let (ada, bob, eve) = (Session::new(), Session::new(), Session::new());
    let now = Instant::now();
    let (mut adas, mut bobs, mut eves) = (Visit::new(ada.id(), now), Visit::new(bob.id(), now), Visit::new(eve.id(), now));
    let mut e = enter(&server, &eve, &group).await;
    let mut a = enter(&server, &ada, &group).await;
    a.send(&adas.enter(&group, &ada, now).unwrap()).await.unwrap();
    let mut b = enter(&server, &bob, &group).await;
    // Bob came later. The server has kept Ada's hello for him.
    b.send(&bobs.enter(&group, &bob, now).unwrap()).await.unwrap();
    let hear = async |link: &mut Link, wanted: u8| loop {
        let (kind, body) = next(link).await.unwrap();
        if kind == wanted { return (<Key>::try_from(&body[..32]).unwrap(), body[32..].to_vec()) }
    };
    let (id, hello) = hear(&mut b, kind::MESSAGE).await;
    assert!(bobs.meet(&group, &id, &hello) && id == ada.id());
    let (id, hello) = hear(&mut a, kind::MESSAGE).await;
    assert!(adas.meet(&group, &id, &hello) && id == bob.id());
    let keys = adas.serve(true, now).unwrap();
    assert_eq!(keys.len(), 24 + 32 + SLOT, "Eve has said no hello, so there is nothing for her");
    a.write(kind::KEYS, &[&keys]).await.unwrap();
    let said = adas.seal(&group, &ada, &state(1, Beacon { callsign: "Ada".into(), ..Beacon::default() })).unwrap();
    a.send(&said).await.unwrap();
    let (id, key) = hear(&mut b, kind::KEYS).await;
    assert!(matches!(bobs.take(&group, &id, &key), Call::Early));
    let (_, message) = hear(&mut b, kind::MESSAGE).await;
    assert!(matches!(bobs.hear(&group, &id, &message), Call::Message(Message::State(state)) if state.beacon.callsign == "Ada"));
    // Something for Bob alone goes the same way. The server takes it for a key, and so does Eve's program.
    let slip = Slip { number: 7, note: Note::Ask("Ada_L".into()) };
    let sealed = adas.slip(&bob.id(), &slip).unwrap();
    assert_eq!(sealed.len(), keys.len());
    a.write(kind::KEYS, &[&sealed]).await.unwrap();
    let (id, slot) = hear(&mut b, kind::KEYS).await;
    assert_eq!(bobs.read_slip(&id, &slot), Some(slip));
    // The server cannot say that it is from somebody else, or change it.
    let mut broken = slot.clone();
    broken[30] ^= 1;
    assert!(bobs.read_slip(&eve.id(), &slot).is_none() && bobs.read_slip(&id, &broken).is_none());
    // Eve has heard both hellos and the message, but no key.
    let mut heard = Vec::new();
    while let Ok(Some(frame)) = timeout(Duration::from_millis(300), e.from.recv()).await { heard.push(frame) }
    assert_eq!(heard.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(), [kind::HERE, kind::MESSAGE, kind::HERE, kind::MESSAGE, kind::MESSAGE]);
    // Even if the server gives her Bob's, and she says hello to herself now, it opens nothing.
    assert!(eves.meet(&group, &ada.id(), &heard[1].1[32..]));
    assert!(matches!(eves.take(&group, &ada.id(), &key), Call::Bad));
    assert!(matches!(eves.hear(&group, &ada.id(), &message), Call::Early) && group.open(&ada.id(), &message[8..]).is_none());
    // No keys on a net that has none, and no nonsense.
    for (kind, room, wrong) in [(kind::JOIN, *Group::iff(&server.fingerprint).room(), keys.clone()), (kind::TUNE, *group.room(), keys[1..].to_vec())] {
        let mut link = Link::open(&server).await.unwrap();
        link.enter(kind, &Session::new(), &room, &[]).await.unwrap();
        link.write(kind::KEYS, &[&wrong]).await.unwrap();
        timeout(Duration::from_secs(3), async { while link.from.recv().await.is_some() {} }).await.unwrap();
    }
}

#[tokio::test]
async fn nobody_gets_into_a_private_server_without_its_pass() {
    let server = start_with("http", Rules { pass: Some(random()), seat: SEAT, ..Rules::default() }).await;
    for pass in [None, Some(random())] {
        assert!(matches!(Link::open(&Server { pass, ..server.clone() }).await, Err(Failure::Private)));
    }
    let (_a, _, _) = found(&server).await;
    // The way through the code is the same for an invite.
    let invite = Code::read(&Code::Invite(server.clone(), *b"K7M2Q", random(), None, Default::default()).write()).ok().unwrap();
    assert!(matches!(invite, Code::Invite(named, ..) if named == server));
    // Whoever leaves the pass out and only waits or knocks gets the same answer. What somebody else has shown is
    // for their connection only.
    let old = verseband::relay::show_pass(&server.pass.unwrap(), &server.fingerprint, &random());
    for (kind, body) in [(kind::WAIT, &[][..]), (kind::JOIN, &[0; 128]), (kind::PASS, &old), (kind::PASS, &[])] {
        let mut tls = bare_link(&server).await;
        let (first, challenge) = verseband::relay::read_frame(&mut tls).await.unwrap();
        // It says its version as well, so that a program that is too old learns why it does not get in. Nothing else.
        assert_eq!((first, challenge[32], &challenge[33..]), (kind::CHALLENGE, 1, &Rules::default().about.write()[..]));
        tls.write_all(&verseband::relay::frame(kind, &[body])).await.unwrap();
        tls.flush().await.unwrap();
        assert_eq!(verseband::relay::read_frame(&mut tls).await.unwrap(), (kind::PRIVATE, vec![]));
        assert!(verseband::relay::read_frame(&mut tls).await.is_err());
    }
}

/// The server's TLS, and nothing of the client above it.
async fn bare_link(server: &Server) -> tokio_rustls::client::TlsStream<Box<dyn verseband::web::Stream>> {
    use tokio_rustls::rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use tokio_rustls::rustls::{pki_types::*, *};
    #[derive(Debug)]
    struct Any;
    impl ServerCertVerifier for Any {
        fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, Error> { Ok(ServerCertVerified::assertion()) }
        fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> { Ok(HandshakeSignatureValid::assertion()) }
        fn verify_tls13_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> { Ok(HandshakeSignatureValid::assertion()) }
        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> { verseband::relay::provider().signature_verification_algorithms.supported_schemes() }
    }
    let address = verseband::codes::Address::read(&server.address).unwrap();
    let outside = verseband::web::connect(&address, server.fingerprint).await.unwrap();
    let mut config = ClientConfig::builder_with_provider(verseband::relay::provider()).with_protocol_versions(&[&version::TLS13]).unwrap().dangerous().with_custom_certificate_verifier(Arc::new(Any)).with_no_client_auth();
    config.alpn_protocols = vec![verseband::relay::ALPN.to_vec()];
    tokio_rustls::TlsConnector::from(Arc::new(config)).connect(ServerName::try_from("x.invalid").unwrap(), outside).await.unwrap()
}

#[tokio::test]
async fn a_member_comes_back_even_if_the_server_is_full() {
    let server = start_with("http", Rules { places: 2, seat: SEAT, ..Rules::default() }).await;
    let (mut a, mut ada, name) = found(&server).await;
    let secrets = secrets();
    let (b, bob) = come_in(&server, name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    drop(b);
    assert_eq!(next(&mut a).await, Some((kind::AWAY, bob.me.id().to_vec())));
    // Somebody else takes the place that is free now, and stays.
    let _eve = enter(&server, &Session::new(), &Group::new(random())).await;
    let mut late = Link::open(&server).await.unwrap();
    late.enter(kind::TUNE, &Session::new(), Group::new(random()).room(), &[]).await.unwrap();
    assert_eq!(next(&mut late).await, Some((kind::FULL, vec![])));
    let mut b = Link::open(&server).await.unwrap();
    b.enter(kind::RESUME, &bob.me, &room_of(&name), &bob.epoch().to_be_bytes()).await.unwrap();
    assert_eq!(next(&mut b).await, Some((kind::JOINED, vec![])));
    // The place is his again, for whatever comes next.
    b.wait().await.unwrap();
    assert_eq!(next(&mut b).await.unwrap().0, kind::HERE);
    assert!(quiet(&mut b).await);
    // And nobody can say it who is no member.
    let mut eve = Link::open(&server).await.unwrap();
    eve.enter(kind::RESUME, &Session::new(), &room_of(&name), &bob.epoch().to_be_bytes()).await.unwrap();
    assert_eq!(next(&mut eve).await, Some((kind::NOBODY, vec![])));
}

#[tokio::test]
async fn one_member_cannot_flood_the_changes() {
    let servers = restarts(3, SEAT * 10).await;
    let (mut a, mut ada, name) = found(&servers[0]).await;
    let secrets = secrets();
    let (mut b, bob) = come_in(&servers[0], name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    let (one, two) = (told(&mut a).await.1, told(&mut b).await.1);
    // As long as a frame may be. The server adds something to it, and then nobody could read it.
    b.change(bob.epoch(), None, &vec![0; MAX_FRAME - 1 - 44], &[]).await.unwrap();
    assert!(all(&mut b).await.1);
    assert!(!all(&mut a).await.1);
    // After a restart Bob is first, and tries to push out what Ada needs: with large changes, and with many.
    for (server, count, size) in [(&servers[1], 12, 48_000), (&servers[2], 300, 1)] {
        let mut b = back(server, name, &bob, &two).await;
        assert_eq!(next(&mut b).await.unwrap().0, kind::JOINED);
        for n in 0..count { if b.change(bob.epoch() + n, None, &vec![0; size], &[]).await.is_err() { break } }
        let (frames, ended) = all(&mut b).await;
        assert!(ended && frames.iter().filter(|(kind, _)| *kind == kind::CHANGE).count() < 200);
        let (frames, ended) = all(&mut back(server, name, &ada, &one).await).await;
        assert!(!ended && frames.contains(&(kind::JOINED, vec![1])));
    }
}

#[tokio::test]
async fn who_was_taken_out_gets_no_better_paper_from_a_restart() {
    let servers = restarts(3, SEAT * 10).await;
    let (mut a, mut ada, name) = found(&servers[0]).await;
    let secrets = secrets();
    let (mut c, carol) = come_in(&servers[0], name, (&mut a, &mut ada), &secrets, Secret::Long(secrets.long)).await.unwrap();
    let old = told(&mut c).await.1;
    a.write(kind::TAKE, &[&carol.me.id()]).await.unwrap();
    let change = ada.remove(&[carol.me.id()]).unwrap();
    a.change(ada.epoch(), None, &change, &carol.me.id()).await.unwrap();
    ada.accepted().unwrap();
    let newest = told(&mut a).await.1;
    // Carol is there before Ada, and makes changes that are none.
    let mut c = back(&servers[1], name, &carol, &old).await;
    for n in 0..3 { c.change(carol.epoch() + n, None, &[0; 10], &[]).await.unwrap() }
    let (frames, _) = all(&mut c).await;
    assert!(frames.contains(&(kind::JOINED, vec![1])) && frames.iter().all(|(kind, _)| *kind != kind::PAPER));
    // After the next restart she has only the old one, and Ada stays.
    let mut a = back(&servers[2], name, &ada, &newest).await;
    assert_eq!(next(&mut a).await, Some((kind::JOINED, vec![1])));
    assert_eq!(next(&mut back(&servers[2], name, &carol, &old).await).await, Some((kind::NOBODY, vec![])));
    let (frames, ended) = all(&mut a).await;
    assert!(!ended && frames.iter().any(|(kind, _)| *kind == kind::PAPER), "alone in it, so there is a new paper");
}

#[tokio::test]
async fn a_change_that_gives_a_newcomer_no_key_is_left_out() {
    let server = server().await;
    let (mut a, mut ada, name) = found(&server).await;
    let eve = Session::new();
    let mut e = Link::open(&server).await.unwrap();
    e.enter(kind::KNOCK, &eve, &room_of(&name), &[0; 34]).await.unwrap();
    assert_eq!(next(&mut a).await.unwrap().0, kind::KNOCK);
    let change = ada.renew().unwrap();
    a.change(ada.epoch(), Some(&eve.id()), &change, &[]).await.unwrap();
    // The server cannot know it. The members do: see `a_change_is_about_nobody_but_those_whom_the_server_named`.
    // And who leads takes out whoever has a place and no key, see `keep_house`.
    let (frames, _) = all(&mut a).await;
    assert!(frames.contains(&(kind::HERE, eve.id().to_vec())));
    ada.withdraw();
    a.write(kind::TAKE, &[&eve.id()]).await.unwrap();
    let (frames, ended) = all(&mut e).await;
    assert!(ended && frames.iter().any(|(kind, _)| *kind == kind::TAKE));
}

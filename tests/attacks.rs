//! What a stranger, a member or a dishonest server could try, against the real server and client.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};
use versesquawk::codes::{Key, Name, Server};
use versesquawk::crypto::{random, Group, Message, Session, State, SEALED_STATE};
use versesquawk::knock::{self, Entrance, Knocking, Opening, Place, Secret};
use versesquawk::link::{Failure, Link};
use versesquawk::squad::{room_of, Heard, Newcomer, Secrets, Squad};
use versesquawk::model::{Beacon, Net};
use versesquawk::relay::{kind, serve, Certificate, MAX_FRAME};
use versesquawk::roster::{Ear, Roster};

async fn start(scheme: &str, cloudflare: bool) -> Server {
    let certificate = Certificate::new().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = Server { address: format!("{scheme}://{}", listener.local_addr().unwrap()), fingerprint: certificate.fingerprint() };
    tokio::spawn(async move { serve(listener, &certificate, cloudflare, SEAT).await });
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
    Message::State(State { number, time_ms: 1, mark: random(), for_friends: vec![], beacon, also: None })
}

fn sealed(group: &Group, from: &Session, number: u64) -> Vec<u8> {
    let beacon = Beacon { callsign: "Ada".into(), ..Beacon::default() };
    group.seal(from, &state(number, beacon)).unwrap()
}

async fn next(link: &mut Link) -> Option<(u8, Vec<u8>)> {
    timeout(Duration::from_secs(3), link.from.recv()).await.expect("nothing came")
}

async fn quiet(link: &mut Link) -> bool {
    timeout(Duration::from_millis(300), link.from.recv()).await.is_err()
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
    roster.receive(group.open(&ada.id(), &body[32..]).unwrap(), group.room(), &EAR, &ada.id(), 1, Instant::now()).unwrap();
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
    let through = Server { address, fingerprint: real.fingerprint };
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
    assert!(matches!(Link::open(&Server { address, fingerprint: real.fingerprint }).await, Err(Failure::NotTrusted)));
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
        assert!(matches!(Link::open(&Server { address, fingerprint: random() }).await, Err(Failure::NotTrusted)));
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
    let provider = versesquawk::relay::provider();
    let run = |key: Vec<u8>| {
        let provider = provider.clone();
        let certificate = real.cert.der().clone();
        async move {
            let fingerprint = versesquawk::relay::fingerprint(&certificate);
            let key = provider.key_provider.load_private_key(PrivatePkcs8KeyDer::from(key).into()).unwrap();
            let mut config = rustls::ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap()
                .with_no_client_auth().with_cert_resolver(Arc::new(Always(Arc::new(CertifiedKey::new(vec![certificate], key)))));
            config.alpn_protocols = vec![versesquawk::relay::ALPN.to_vec()];
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = format!("http://{}", listener.local_addr().unwrap());
            let accept = tokio::spawn(async move {
                let (socket, _) = listener.accept().await.unwrap();
                let tls = tokio_rustls::TlsAcceptor::from(Arc::new(config));
                let (inside, _) = versesquawk::web::accept(socket, &tls, false).await.ok()?;
                let mut tls = tls.accept(inside).await.ok()?;
                tls.write_all(&versesquawk::relay::frame(kind::CHALLENGE, &[&[0; 32]])).await.ok()?;
                tls.flush().await.ok()
            });
            let opened = Link::open(&Server { address, fingerprint }).await.is_ok();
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
    for wrong in [vec![0; SEALED_STATE - 1], vec![0; SEALED_STATE + 1], vec![], vec![0; MAX_FRAME * 3]] {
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
    assert!(page.starts_with("HTTP/1.1 200 OK") && page.contains("VerseSquawk server"));
    assert!(ask("GET /link HTTP/1.1\r\nHost: x\r\n\r\n").await.starts_with("HTTP/1.1 426"));
    assert!(ask("nonsense\r\n\r\n").await.starts_with("HTTP/1.1 400"));
}

#[tokio::test]
async fn the_api_answers_only_with_the_token_and_only_to_this_computer() {
    use versesquawk::api;
    let group = api::Group { net: Net::Tacnet, roster: Roster::default(), me: Some(([1; 32], Beacon { callsign: "Ada".into(), ..Beacon::default() })), server: "x:1".into(), connected: true, silent: 0, away: 0 };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let board = api::Board::default();
    let _seat = board.seat(group);
    let router = api::router(board.clone(), "secret", port);
    tokio::spawn(async move { axum::serve(listener, router).await });
    let ask = |method: &'static str, path: &'static str, host: String, more: &'static str| async move {
        let mut socket = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        socket.write_all(format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{more}\r\n").as_bytes()).await.unwrap();
        let mut answer = String::new();
        socket.read_to_string(&mut answer).await.unwrap();
        answer
    };
    let here = format!("127.0.0.1:{port}");
    let good = "Authorization: Bearer secret\r\nOrigin: https://example.org\r\n";
    let answer = ask("GET", "/v1/contacts", here.clone(), good).await;
    assert!(answer.starts_with("HTTP/1.1 200") && answer.contains(r#""callsign":"Ada""#), "{answer}");
    assert!(!answer.to_lowercase().contains("access-control-allow"));
    for wrong in ["", "Authorization: Bearer \r\n", "Authorization: Bearer secre\r\n", "Authorization: Bearer secrets\r\n", "Authorization: secret\r\n"] {
        let answer = ask("GET", "/v1/contacts", here.clone(), wrong).await;
        assert!(answer.starts_with("HTTP/1.1 401") && !answer.contains("Ada"), "{answer}");
    }
    let answer = ask("GET", "/v1/contacts", format!("evil.example.org:{port}"), good).await;
    assert!(answer.starts_with("HTTP/1.1 421") && !answer.contains("Ada"), "{answer}");
    assert!(ask("POST", "/v1/contacts", here.clone(), good).await.starts_with("HTTP/1.1 405"));
    let page = ask("GET", "/", here, "").await;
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

fn secrets() -> Secrets {
    Secrets { version: 1, short: *b"83TF", long: random() }
}

fn say(callsign: &str) -> Message {
    state(1, Beacon { callsign: callsign.into(), ..Beacon::default() })
}

fn heard(squad: &mut Squad, body: &[u8]) -> Option<String> {
    match squad.open(body[..32].try_into().unwrap(), &body[32..]).ok()? {
        Heard::Message(m) => match *m { Message::State(state) => Some(state.beacon.callsign), Message::Marks(_) => None },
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
    assert_eq!(bob.follow(body[..32].try_into().unwrap(), &body[40..]).unwrap().came, [carol.me.id()]);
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
    assert!(quiet(&mut b).await);
    a.change(number, None, &change, &[]).await.unwrap();
    ada.accepted().unwrap();
    let Some((kind::CHANGE, body)) = next(&mut b).await else { panic!() };
    assert!(bob.follow(body[..32].try_into().unwrap(), &body[40..]).unwrap().out);
    assert_eq!(next(&mut a).await.unwrap().0, kind::CHANGE);
    // Bob still has the connection, and gets what is sent. But he has no key to it any more.
    a.send(&ada.seal(&say("later")).unwrap()).await.unwrap();
    let (_, body) = next(&mut b).await.unwrap();
    assert_eq!(heard(&mut bob, &body), None);
    // The server hears who is out, and ends that as well.
    let change = ada.renew().unwrap();
    a.change(number + 1, None, &change, &bob.me.id()).await.unwrap();
    assert_eq!(next(&mut b).await.unwrap().0, kind::CHANGE);
    assert_eq!(next(&mut b).await, None);
}

#[test]
fn a_key_does_not_show_in_the_room() {
    let key: Key = random();
    assert_ne!(Group::new(key).room(), &key);
}

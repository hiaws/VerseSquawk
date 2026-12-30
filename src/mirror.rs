//! The player's own telemetry once more, for programs on this computer. It is the same service as the
//! game's (gRPC, sc.game.telemetry.v1.GameTelemetryService), with the same passphrase, so a program that
//! reads the game can read this without a change: only the port is another one. It is that of the API. Whoever comes
//! with the game's passphrase gets the mirror there and nothing of the API, see `api`. The API key
//! opens it as well. That one stays the same when the game makes a new one.
//!
//! Every frame is passed on byte by byte, as the game made it. That is more than VerseSquawk itself
//! ever sends, or shows outside the advanced monitor: money, CrimeStat and all the rest. So it answers only this
//! computer, and only who knows the passphrase or the key. The player can switch it off.
//!
//! However many programs listen, the game has one connection to serve. Actions press something in the
//! game. They are passed on like everything else, and the game itself decides whether it takes them: the player
//! switches that on in its settings.
use crate::codes::Key;
use crate::control;
use crate::http2::{message, Status, SERVICE, STREAM};
use crate::sighting::{Ending, Source};
#[cfg(test)]
use crate::sighting::Guard;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode, Version};
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use http_body::Frame;
use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::watch;

const ACT: &str = "TriggerGameAction";
const LIST: &str = "ListTriggerableActions";
const MAX_ASKED: usize = 8 * 1024;
const MAX_CLIENTS: usize = 32;
/// About a second and a half. A program that is slower than that misses frames.
const BEHIND: usize = 32;
const PATIENCE: Duration = Duration::from_secs(15);
/// After so many wrong passphrases, nobody gets in for a second. The game does the same.
const WRONG: u32 = 5;

/// Finds the game and its passphrase. Reads the game's settings, so that a new one is noticed.
pub type Find = Box<dyn Fn() -> Option<Source> + Send + Sync>;

#[derive(Clone)]
enum Piece {
    /// A message, as gRPC sends it.
    Frame(Bytes),
    End(End),
}

/// How a call ended, and what the game said about it.
#[derive(Clone)]
struct End(Status, Vec<u8>);

impl From<Ending> for End {
    fn from(ending: Ending) -> End {
        let status = if ending == Ending::WrongPassphrase { Status::UNAUTHENTICATED } else { Status::UNAVAILABLE };
        End(status, ending.text().into())
    }
}

struct Inner {
    on: AtomicBool,
    find: Find,
    known: Mutex<Option<Source>>,
    /// The hash of the API key, if there is one.
    own: watch::Sender<Option<Key>>,
    wrong: Mutex<(u32, Option<Instant>)>,
    feed: Mutex<Option<broadcast::Sender<Piece>>>,
    clients: Arc<AtomicUsize>,
}

type Shared = Arc<Inner>;

/// With which passphrase a program came.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Game,
    Own(Key),
}

impl Way {
    /// The end as this program should hear it. Only the game's own passphrase gets wrong when the game makes a new
    /// one. Whoever came with ours can simply try again, and "wrong passphrase" would make programs give up.
    fn end(self, end: End) -> End {
        if self != Way::Game && end.0 == Status::UNAUTHENTICATED { End::new(Status::UNAVAILABLE, "The game has a new passphrase. Try again.") } else { end }
    }
}

const RENEWED: &str = "VerseSquawk has a new passphrase.";
const OFF: &str = "The mirror was switched off.";

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// It has no port of its own: `router` is served with the API. All copies are the same mirror.
#[derive(Clone)]
pub struct Mirror {
    inner: Shared,
}

impl Mirror {
    pub fn new(on: bool, own: Option<Key>, find: Find) -> Mirror {
        Mirror { inner: Arc::new(Inner { on: on.into(), find, known: Mutex::default(), own: watch::channel(own).0, wrong: Mutex::default(), feed: Mutex::default(), clients: Arc::default() }) }
    }

    pub fn router(&self) -> Router {
        Router::new().route(&format!("{SERVICE}{{method}}"), post(call)).layer(DefaultBodyLimit::max(MAX_ASKED)).with_state(self.inner.clone())
    }

    pub fn is_on(&self) -> bool {
        self.inner.on.load(Ordering::SeqCst)
    }

    /// Off ends every stream at once.
    pub fn turn(&self, on: bool) {
        let mut feed = lock(&self.inner.feed); // so that no stream begins in between
        self.inner.on.store(on, Ordering::SeqCst);
        if !on { *feed = None }
    }

    /// How many programs listen now.
    pub fn clients(&self) -> usize {
        self.inner.clients.load(Ordering::SeqCst)
    }

    /// Another passphrase of our own. Whoever listens with the old one is out.
    pub fn renew(&self, own: Option<Key>) {
        self.inner.own.send_if_modified(|now| std::mem::replace(now, own) != own);
    }
}

/// Why a port cannot be opened, in short.
pub fn taken(port: u16, why: &std::io::Error) -> String {
    match why.kind() {
        std::io::ErrorKind::AddrInUse => format!("Port {port} is already in use."),
        _ => format!("Port {port} cannot be used: {why}"),
    }
}

/// An answer that is only an end, or one that begins with `body`.
fn answer(end: Option<&End>, body: Body) -> Response {
    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/grpc"));
    if let Some(end) = end { end.write(headers) }
    response
}

impl End {
    fn new(status: Status, why: &str) -> End {
        End(status, why.into())
    }

    fn write(&self, headers: &mut HeaderMap) {
        headers.insert("grpc-status", HeaderValue::from(self.0 .0));
        if let Some(why) = HeaderValue::from_bytes(&self.1).ok().filter(|_| !self.1.is_empty()) {
            headers.insert("grpc-message", why);
        }
    }

    fn trailers(&self) -> Frame<Bytes> {
        let mut headers = HeaderMap::new();
        self.write(&mut headers);
        Frame::trailers(headers)
    }
}

async fn call(State(mirror): State<Shared>, Path(method): Path<String>, version: Version, headers: HeaderMap, body: Bytes) -> Response {
    let kind = headers.get(header::CONTENT_TYPE).map_or(&b""[..], HeaderValue::as_bytes);
    if version != Version::HTTP_2 || !kind.starts_with(b"application/grpc") {
        let mut response = Response::new("This is gRPC, as the game's telemetry.\n".into());
        *response.status_mut() = StatusCode::UNSUPPORTED_MEDIA_TYPE;
        return response;
    }
    let result = match mirror.source(&headers).await {
        Err(end) => Err(end),
        Ok(_) if !mirror.on.load(Ordering::SeqCst) => Err(End::new(Status::UNAVAILABLE, OFF)),
        Ok((source, way)) => match method.as_str() {
            STREAM => mirror.stream(source, way).await,
            ACT | LIST => ask(source, method, body).await.map_err(|end| {
                if end.0 == Status::UNAUTHENTICATED { *lock(&mirror.known) = None }
                way.end(end)
            }),
            _ => Err(End::new(Status::UNIMPLEMENTED, "")),
        },
    };
    result.unwrap_or_else(|end| answer(Some(&end), Body::empty()))
}

/// One question, one answer.
async fn ask(source: Source, method: String, body: Bytes) -> Result<Response, End> {
    let asked = match body.split_first_chunk::<5>() {
        Some(([0, length @ ..], asked)) if u32::from_be_bytes(*length) as usize == asked.len() => asked.to_vec(),
        Some(([1, ..], _)) => return Err(End::new(Status::UNIMPLEMENTED, "Compression is not supported.")),
        _ => return Err(End::new(Status::INTERNAL, "")),
    };
    let done = tokio::task::spawn_blocking(move || -> Result<_, End> {
        let mut stream = source.call(&method, &asked)?;
        let said = stream.next(PATIENCE);
        let end = match said { Ok(Some(_)) => stream.next(PATIENCE).err(), Ok(None) => Some(Status::DEADLINE_EXCEEDED), Err(status) => Some(status) };
        let end = End(end.unwrap_or(Status::INTERNAL), std::mem::take(&mut stream.why));
        Ok((said.ok().flatten(), end))
    });
    let (said, end) = done.await.map_err(|_| End::new(Status::INTERNAL, ""))??;
    let Some(said) = said else { return Err(end) };
    let pieces = [Frame::data(message(&said).into()), end.trailers()].map(Ok::<_, Infallible>);
    Ok(answer(None, Body::new(http_body_util::StreamBody::new(futures_util::stream::iter(pieces)))))
}

/// One program that listens.
struct Client(Arc<AtomicUsize>);

impl Client {
    fn new(count: &Arc<AtomicUsize>) -> Client {
        count.fetch_add(1, Ordering::SeqCst);
        Client(count.clone())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Inner {
    /// The game, if the caller knows its passphrase or ours.
    async fn source(self: &Arc<Self>, headers: &HeaderMap) -> Result<(Source, Way), End> {
        let given = headers.get(header::AUTHORIZATION).and_then(|v| v.as_bytes().strip_prefix(b"Bearer ")).map(<[u8]>::to_vec);
        {
            let mut wrong = lock(&self.wrong);
            if wrong.1.is_none_or(|at| at.elapsed() >= Duration::from_secs(1)) { *wrong = (0, None) }
            if wrong.0 >= WRONG { return Err(End::new(Status::RESOURCE_EXHAUSTED, "Too many wrong passphrases.")) }
        }
        let inner = self.clone();
        let found = tokio::task::spawn_blocking(move || {
            let own = (*inner.own.borrow()).filter(|own| given.as_ref().is_some_and(|given| control::fits(given, own)));
            let way = own.map_or(Way::Game, Way::Own);
            let fits = |source: &Source| own.is_some() || given.as_ref().is_some_and(|given| given.ct_eq(source.passphrase.as_bytes()).into());
            if let Some(source) = lock(&inner.known).clone().filter(fits) { return Ok((source, way)) }
            // The player may have made a new one.
            let source = (inner.find)().ok_or(End::new(Status::UNAVAILABLE, "The game's telemetry passphrase is not known here."))?;
            *lock(&inner.known) = Some(source.clone());
            if fits(&source) { return Ok((source, way)) }
            let mut wrong = lock(&inner.wrong);
            *wrong = (wrong.0 + 1, Some(Instant::now()));
            Err(End::new(Status::UNAUTHENTICATED, "The passphrase is missing or wrong."))
        });
        found.await.map_err(|_| End::new(Status::INTERNAL, ""))?
    }

    async fn stream(self: &Arc<Self>, source: Source, way: Way) -> Result<Response, End> {
        if self.clients.load(Ordering::SeqCst) >= MAX_CLIENTS {
            return Err(End::new(Status::RESOURCE_EXHAUSTED, "Too many apps are connected."));
        }
        let client = Client::new(&self.clients);
        let mut own = self.own.subscribe();
        let mut pieces = self.listen(source).ok_or(End::new(Status::UNAVAILABLE, OFF))?;
        // An end that comes at once is told as the game does it: as the whole answer.
        let first = match tokio::time::timeout(Duration::from_millis(500), pieces.recv()).await {
            Ok(Ok(Piece::End(end))) => return Err(way.end(end)),
            Ok(Ok(frame)) => Some(frame),
            _ => None,
        };
        // Ends when the passphrase is not ours any more. The game's own ends with the game's stream.
        let renewed = Box::pin(async move {
            let Way::Own(came_with) = way else { return std::future::pending().await };
            // An error is a mirror that closes, and then the frames end as well.
            if own.wait_for(|now| *now != Some(came_with)).await.is_err() { std::future::pending().await }
        });
        let state = (client, pieces, first, false, renewed);
        let body = futures_util::stream::unfold(state, move |(client, mut pieces, mut first, over, mut renewed)| async move {
            if over { return None }
            let piece = loop {
                if let Some(first) = first.take() { break first }
                let heard = tokio::select! {
                    biased;
                    () = &mut renewed => break Piece::End(End::new(Status::UNAUTHENTICATED, RENEWED)),
                    heard = pieces.recv() => heard,
                };
                match heard {
                    Ok(Piece::End(end)) => break Piece::End(way.end(end)),
                    Ok(piece) => break piece,
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break Piece::End(End::new(Status::UNAVAILABLE, OFF)),
                }
            };
            let (frame, over) = match piece { Piece::Frame(bytes) => (Frame::data(bytes), false), Piece::End(end) => (end.trailers(), true) };
            Some((Ok::<_, Infallible>(frame), (client, pieces, None, over, renewed)))
        });
        Ok(answer(None, Body::new(http_body_util::StreamBody::new(body))))
    }

    /// All programs hear the same stream. It begins with the first one and ends with the last.
    /// None if the mirror is off.
    fn listen(self: &Arc<Self>, source: Source) -> Option<broadcast::Receiver<Piece>> {
        let mut feed = lock(&self.feed);
        if !self.on.load(Ordering::SeqCst) { return None }
        if let Some(feed) = &*feed { return Some(feed.subscribe()) }
        let (tell, hear) = broadcast::channel(BEHIND);
        *feed = Some(tell.clone());
        let inner = Arc::downgrade(self);
        std::thread::spawn(move || {
            let end = follow(&source, &tell, || {
                let Some(inner) = inner.upgrade() else { return true };
                let mut feed = lock(&inner.feed);
                let ours = feed.as_ref().is_some_and(|feed| feed.same_channel(&tell));
                let alone = tell.receiver_count() == 0; // nobody can come in between, because of the lock
                if ours && alone { *feed = None }
                alone || !ours
            });
            if let (Some(end), Some(inner)) = (end, inner.upgrade()) {
                let mut feed = lock(&inner.feed);
                if feed.as_ref().is_some_and(|feed| feed.same_channel(&tell)) { *feed = None }
                if end.0 == Status::UNAUTHENTICATED { *lock(&inner.known) = None }
                let _ = tell.send(Piece::End(end));
            }
        });
        Some(hear)
    }
}

/// Passes on the game's frames. Returns how the game ended it, or None if nobody listens any more.
fn follow(source: &Source, tell: &broadcast::Sender<Piece>, is_over: impl Fn() -> bool) -> Option<End> {
    let mut stream = match source.call(STREAM, &[]) { Ok(stream) => stream, Err(ending) => return Some(ending.into()) };
    let mut looked = Instant::now();
    loop {
        match stream.next(Duration::from_millis(500)) {
            Ok(Some(frame)) => drop(tell.send(Piece::Frame(message(&frame).into()))),
            Ok(None) => {}
            Err(status) => return Some(End(status, std::mem::take(&mut stream.why))),
        }
        if looked.elapsed() >= Duration::from_millis(500) {
            looked = Instant::now();
            if is_over() { return None }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http2::Stream;
    use std::net::TcpListener;
    use zeroize::Zeroizing;

    const WAIT: Duration = Duration::from_secs(5);

    /// A game that says "frame" until it is told to stop, and answers a question with the question.
    fn game(passphrase: &'static str, calls: Arc<AtomicUsize>, over: Arc<AtomicBool>) -> (u16, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let listener = runtime.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = move |Path(method): Path<String>, headers: HeaderMap, body: Bytes| {
            let (calls, over) = (calls.clone(), over.clone());
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                if headers.get("authorization").unwrap() != &format!("Bearer {passphrase}") {
                    return answer(Some(&End::new(Status::UNAUTHENTICATED, "")), Body::empty());
                }
                let rounds = if method == STREAM { usize::MAX } else { 1 };
                let body = if method == STREAM { Bytes::from(message(b"\x0a\x02\x08\x07 and what no version knows")) } else { body };
                let pieces = futures_util::stream::unfold((rounds, false), move |(left, ended)| {
                    let (body, over) = (body.clone(), over.clone());
                    async move {
                        if ended { return None }
                        if left == 0 || over.load(Ordering::SeqCst) { return Some((End::new(Status::UNAUTHENTICATED, "new%20one").trailers(), (0, true))) }
                        if left > 1 { tokio::time::sleep(Duration::from_millis(20)).await }
                        Some((Frame::data(body), (left - 1, false)))
                    }
                });
                let pieces = futures_util::StreamExt::map(pieces, Ok::<_, Infallible>);
                answer(None, Body::new(http_body_util::StreamBody::new(pieces)))
            }
        };
        let router = Router::new().route(&format!("{SERVICE}{{method}}"), post(handle));
        runtime.spawn(async move { axum::serve(listener, router).await });
        (port, runtime)
    }

    /// Only the mirror, without the API around it.
    fn served(own: Option<Key>, find: Find) -> (Mirror, u16, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let listener = runtime.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let (mirror, port) = (Mirror::new(true, own, find), listener.local_addr().unwrap().port());
        let router = mirror.router();
        runtime.spawn(async move { axum::serve(listener, router).await });
        (mirror, port, runtime)
    }

    #[test]
    fn a_program_cannot_tell_it_from_the_game() {
        let (calls, over): (Arc<AtomicUsize>, Arc<AtomicBool>) = Default::default();
        let (port, _runtime) = game("made up", calls.clone(), over.clone());
        let find = move || Some(Source { port, passphrase: Zeroizing::new("made up".into()), guard: Guard::None, log: None });
        let (mirror, at, _served) = served(None, Box::new(find));
        let open = |passphrase| Stream::open(at, passphrase).unwrap();
        for wrong in [None, Some("made u"), Some("made upp"), Some("")] {
            assert_eq!(open(wrong).next(WAIT), Err(Status::UNAUTHENTICATED));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0, "the game is not bothered with it");
        let (mut one, mut two) = (open(Some("made up")), open(Some("made up")));
        for _ in 0..5 {
            for stream in [&mut one, &mut two] {
                assert_eq!(stream.next(WAIT).unwrap().unwrap(), b"\x0a\x02\x08\x07 and what no version knows");
            }
        }
        assert_eq!((calls.load(Ordering::SeqCst), mirror.clients()), (1, 2), "one connection to the game for both");
        // Questions: the list, and an action.
        let ask = |method| {
            let mut stream = Stream::call(at, Some("made up"), method, b"\x0a\x01x").unwrap();
            (stream.next(WAIT), stream.next(WAIT))
        };
        let echo = (Ok(Some(b"\x0a\x01x".to_vec())), Err(Status::UNAUTHENTICATED));
        assert_eq!(ask(LIST), echo);
        assert_eq!(ask(ACT), echo);
        assert_eq!(ask("Other").0, Err(Status::UNIMPLEMENTED));
        // The player makes a new passphrase: the streams end as the game ends them.
        over.store(true, Ordering::SeqCst);
        let end = std::iter::repeat_with(|| one.next(WAIT)).find_map(Result::err);
        assert_eq!((end, &one.why[..]), (Some(Status::UNAUTHENTICATED), &b"new%20one"[..]));
        over.store(false, Ordering::SeqCst);
        // Switched off, the streams end, and nobody gets a new one until it is on again.
        let mut three = open(Some("made up"));
        assert!(three.next(WAIT).unwrap().is_some());
        mirror.turn(false);
        assert_eq!((std::iter::repeat_with(|| three.next(WAIT)).find_map(Result::err), mirror.is_on()), (Some(Status::UNAVAILABLE), false));
        assert_eq!((open(Some("made up")).next(WAIT), ask(ACT).0), (Err(Status::UNAVAILABLE), Err(Status::UNAVAILABLE)));
        mirror.turn(true);
        three = open(Some("made up"));
        assert!(three.next(WAIT).unwrap().is_some());
        drop((one, two, three));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(mirror.clients(), 0);
        for _ in 0..WRONG { let _ = open(Some("no")).next(WAIT); }
        assert_eq!(open(Some("made up")).next(WAIT), Err(Status::RESOURCE_EXHAUSTED), "guessing is slow");
    }

    #[test]
    fn without_the_game_it_says_so() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let (_mirror, at, _served) = served(None, Box::new(move || Some(Source { port: free, passphrase: Zeroizing::new("x".into()), guard: Guard::None, log: None })));
        assert_eq!(Stream::open(at, Some("x")).unwrap().next(WAIT), Err(Status::UNAVAILABLE));
        let (_nothing, nowhere, _too) = served(None, Box::new(|| None));
        assert_eq!(Stream::open(nowhere, Some("x")).unwrap().next(WAIT), Err(Status::UNAVAILABLE));
    }

    #[test]
    fn our_own_passphrase_opens_it_too() {
        let (calls, over): (Arc<AtomicUsize>, Arc<AtomicBool>) = Default::default();
        let (port, _runtime) = game("made up", calls.clone(), over.clone());
        let find = move || Some(Source { port, passphrase: Zeroizing::new("made up".into()), guard: Guard::None, log: None });
        let ((ours, hash), (new, new_hash)) = (control::passphrase(), control::passphrase());
        let (mirror, at, _served) = served(Some(hash), Box::new(find));
        let open = |passphrase: &str| Stream::open(at, Some(passphrase)).unwrap();
        let end = |stream: &mut Stream| std::iter::repeat_with(|| stream.next(WAIT)).find_map(Result::err);
        assert_eq!(open(&new).next(WAIT), Err(Status::UNAUTHENTICATED));
        let (mut with_ours, mut with_the_games) = (open(&ours), open("made up"));
        for stream in [&mut with_ours, &mut with_the_games] { assert!(stream.next(WAIT).unwrap().is_some()) }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        // It allows the same as the game's, and a wrong one presses nothing.
        assert_eq!(Stream::call(at, Some(&ours), ACT, b"x").unwrap().next(WAIT), Ok(Some(b"x".to_vec())));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(Stream::call(at, Some(&new), ACT, b"x").unwrap().next(WAIT), Err(Status::UNAUTHENTICATED));
        assert_eq!(calls.load(Ordering::SeqCst), 2, "the game does not hear of it");
        // A new one of ours: only who came with the old one is out.
        mirror.renew(Some(hash));
        assert!(with_ours.next(WAIT).unwrap().is_some(), "the same one is no new one");
        mirror.renew(Some(new_hash));
        assert_eq!((end(&mut with_ours), &with_ours.why[..]), (Some(Status::UNAUTHENTICATED), RENEWED.as_bytes()));
        assert_eq!(open(&ours).next(WAIT), Err(Status::UNAUTHENTICATED));
        let mut again = open(&new);
        assert!(again.next(WAIT).unwrap().is_some() && with_the_games.next(WAIT).unwrap().is_some());
        // A new one of the game's: ours is still right, so its programs are told to try again.
        over.store(true, Ordering::SeqCst);
        assert_eq!((end(&mut again), end(&mut with_the_games)), (Some(Status::UNAVAILABLE), Some(Status::UNAUTHENTICATED)));
    }
}

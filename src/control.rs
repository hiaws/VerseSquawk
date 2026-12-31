//! Lets other programs on this computer, such as the one for a Stream Deck, switch what the player has allowed in
//! the window. Off by default, with a port and a passphrase of its own. What is allowed is decided in `switch`.
//!
//!   GET  /v1/control                   how each net is
//!   GET  /v1/control/events            the same at every change
//!   POST /v1/control/cut               {"net":"tacnet"}, or {} for all
//!   POST /v1/control/hold              {"net":"tacnet","do":"connect"}, or "transmit" or "disconnect"
//!   POST /v1/control/hold/<id>/finish  {}
//!   POST /v1/control/window            {"do":"show"}, or {"do":"dock","on":true}, or the same with "pin"
//!   Authorization: Bearer <the passphrase>
//!
//! The address is in control.json in the client's folder while this runs, and the passphrase is not. The client
//! itself keeps only its hash. None of this stops a program that runs as the player: that one can read the
//! passphrase where the other program keeps it. It stops websites, other users of the computer, and mistakes.
use crate::api::{Door, Site, World};
use crate::codes::Key;
use crate::crypto::random;
use crate::model::{Intent, Net, Team};
use crate::switch::{By, Refusal, Switch, What, TOO_LATE, FULL, OVER};
use crate::vault::Address;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, Path as Part, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use data_encoding::BASE64URL_NOPAD;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::convert::Infallible;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tokio::sync::watch;
use zeroize::Zeroizing;

pub const PORT: u16 = 8482;
const MAX_BODY: usize = 1024;
/// Requests per second, and event streams at the same time. A cut is never counted.
const REQUESTS: f64 = 10.0;
const STREAMS: usize = 4;

/// What other programs can do with the window. It never gets the keyboard by this: a key that is held down in the
/// game would agree to something then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Show,
    Dock(bool),
    Pin(bool),
    /// Another status, which the window then shows.
    Status(Option<Intent>),
    /// The squad of the wing that the player is in now, on the server with this place in the list.
    Squad(usize, Option<Team>),
}

/// A new passphrase of Verseband's own, and what is kept of it. It opens the API, the control and the mirror.
pub fn passphrase() -> (Zeroizing<String>, Key) {
    let text = Zeroizing::new(BASE64URL_NOPAD.encode(&*Zeroizing::new(random::<32>())));
    let hash = hash(text.as_bytes());
    (text, hash)
}

fn hash(text: &[u8]) -> Key {
    Sha256::digest(text).into()
}

/// Whether this is the passphrase with that hash.
pub(crate) fn fits(given: &[u8], hash_of: &Key) -> bool {
    hash(given).ct_eq(hash_of).into()
}

/// Whether a request comes with it.
pub(crate) fn brings(headers: &HeaderMap, hash_of: &Key) -> bool {
    fits(headers.get(header::AUTHORIZATION).and_then(|v| v.as_bytes().strip_prefix(b"Bearer ")).unwrap_or_default(), hash_of)
}

/// It runs until this is dropped.
pub struct Control {
    address: Option<Address>,
    hash: watch::Sender<Key>,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Control {
    pub fn open(file: &Path, (port, listener): Door, hash: Key, world: World, window: impl Fn(Window) + Send + Sync + 'static) -> Result<Control, String> {
        let failed = |e: std::io::Error| format!("Remote control cannot be opened: {e}");
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().map_err(failed)?;
        listener.set_nonblocking(true).map_err(failed)?;
        let listener = { let _inside = runtime.enter(); tokio::net::TcpListener::from_std(listener).map_err(failed)? };
        let hash = watch::channel(hash).0;
        let desk = Desk { world, window: Arc::new(window), hash: hash.subscribe(), port, budget: Arc::new(Mutex::new((REQUESTS, Instant::now()))), streams: Arc::default() };
        let router = router(desk);
        let address = Some(Address::write(file, &format!("http://127.0.0.1:{port}/v1/control")).map_err(failed)?);
        runtime.spawn(async move { axum::serve(listener, router).await });
        Ok(Control { address, hash, runtime: Some(runtime) })
    }

    /// Another passphrase. Whoever has the old one is out at once, also from the streams.
    pub fn renew(&self, hash: Key) {
        self.hash.send_replace(hash);
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.address = None; // before the port is free for others
        if let Some(runtime) = self.runtime.take() { runtime.shutdown_timeout(Duration::from_secs(1)) }
    }
}

#[derive(Clone)]
struct Desk {
    world: World,
    window: Arc<dyn Fn(Window) + Send + Sync>,
    hash: watch::Receiver<Key>,
    port: u16,
    /// What is left of the requests, and since when.
    budget: Arc<Mutex<(f64, Instant)>>,
    streams: Arc<AtomicUsize>,
}

fn router(desk: Desk) -> Router {
    Router::new()
        .route("/v1/control", get(state))
        .route("/v1/control/events", get(events))
        .route("/v1/control/cut", post(cut))
        .route("/v1/control/window", post(window))
        .route("/v1/control/status", post(status))
        .route("/v1/control/squad", post(squad))
        .route("/v1/control/hold", post(begin))
        .route("/v1/control/hold/{id}/finish", post(finish))
        .fallback(|| async { no(StatusCode::NOT_FOUND, "not_found", "There is nothing here.") })
        .method_not_allowed_fallback(|| async { no(StatusCode::METHOD_NOT_ALLOWED, "bad_request", "This needs another method.") })
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(desk.clone(), guard))
        .with_state(desk)
}

fn no(status: StatusCode, word: &str, text: &str) -> Response {
    (status, Json(json!({ "error": word, "text": text }))).into_response()
}

fn refused(Refusal(word, text): Refusal) -> Response {
    no(StatusCode::CONFLICT, word, text)
}

/// Keeps out websites first, and then whoever does not have the passphrase. Neither uses up the requests of who has it.
async fn guard(State(desk): State<Desk>, request: Request, next: Next) -> Response {
    let mut response = match desk.lets_in(&request) {
        Ok(()) => next.run(request).await,
        Err(refusal) => *refusal,
    };
    for (name, value) in [("cache-control", "no-store"), ("x-content-type-options", "nosniff"), ("cross-origin-resource-policy", "same-origin"), ("content-security-policy", "default-src 'none'; frame-ancestors 'none'")] {
        response.headers_mut().insert(name, HeaderValue::from_static(value));
    }
    response
}

impl Desk {
    fn lets_in(&self, request: &Request) -> Result<(), Box<Response>> {
        let headers = request.headers();
        let get = |name| headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default();
        // A website can point its own name at 127.0.0.1. Then the browser still sends that name here.
        if ![format!("127.0.0.1:{}", self.port), format!("localhost:{}", self.port)].iter().any(|host| host == get("host")) {
            return Err(Box::new(no(StatusCode::MISDIRECTED_REQUEST, "forbidden", "This is not the address of this computer.")));
        }
        if headers.contains_key(header::ORIGIN) || headers.contains_key("sec-fetch-site") {
            return Err(Box::new(no(StatusCode::FORBIDDEN, "forbidden", "Websites cannot use this.")));
        }
        if request.method() == axum::http::Method::POST && !get("content-type").split(';').next().is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json")) {
            return Err(Box::new(no(StatusCode::UNSUPPORTED_MEDIA_TYPE, "bad_request", "This needs Content-Type: application/json.")));
        }
        if !self.knows(headers) {
            return Err(Box::new(no(StatusCode::UNAUTHORIZED, "unauthorized", "This needs the API key, from the main page of Verseband.")));
        }
        if request.uri().path() != "/v1/control/cut" && !self.has_budget(Instant::now()) {
            return Err(Box::new(no(StatusCode::TOO_MANY_REQUESTS, "too_many", "Too many requests. A cut still works.")));
        }
        Ok(())
    }

    fn knows(&self, headers: &HeaderMap) -> bool {
        brings(headers, &self.hash.borrow())
    }

    fn has_budget(&self, now: Instant) -> bool {
        let mut budget = self.budget.lock().unwrap_or_else(PoisonError::into_inner);
        let (left, since) = *budget;
        let left = (left + now.saturating_duration_since(since).as_secs_f64() * REQUESTS).min(REQUESTS);
        *budget = (if left >= 1.0 { left - 1.0 } else { left }, now);
        left >= 1.0
    }

    /// The server that the window shows, and below it all of them.
    fn state(&self) -> Value {
        let mut state = self.world.here().map(|site| of_one(&site)).unwrap_or_default();
        let all: Vec<Value> = self.world.sites().iter().map(|(_, site)| {
            let mut one = of_one(site);
            one["address"] = json!(site.address);
            one.as_object_mut().map(|one| one.remove("version"));
            one
        }).collect();
        state["servers"] = json!(all);
        state["intent"] = json!(self.world.intent());
        state["app_version"] = json!(crate::update::MINE);
        state
    }

    /// The named server, or the one that the window shows.
    fn switch(&self, name: Option<&str>) -> Result<Switch, Box<Response>> {
        let site = match name { None => self.world.here(), Some(_) => self.world.site(name) };
        site.and_then(|site| site.switch).ok_or_else(|| Box::new(no(StatusCode::BAD_REQUEST, "bad_request", "There is no server with this name or address.")))
    }
}

fn of_one(site: &Site) -> Value {
    let mut state = site.switch.as_ref().map(Switch::show).unwrap_or_default();
    for net in Net::ALL {
        let on_air = state["nets"][net.key()]["state"] == "on_air";
        state["nets"][net.key()]["heard_by"] = json!(on_air.then(|| site.board.heard_by(net)));
    }
    state["squad"] = json!(site.switch.as_ref().and_then(Switch::squad));
    state["server"] = json!((!site.gone).then_some(&site.name));
    state
}

fn read<T: DeserializeOwned>(body: Result<Bytes, BytesRejection>) -> Result<T, Box<Response>> {
    let body = body.map_err(|_| Box::new(no(StatusCode::PAYLOAD_TOO_LARGE, "bad_request", "This is too long.")))?;
    serde_json::from_slice(&body).map_err(|why| Box::new(no(StatusCode::BAD_REQUEST, "bad_request", &why.to_string())))
}

async fn state(State(desk): State<Desk>) -> Response {
    Json(desk.state()).into_response()
}

/// Counts a stream for as long as it is open.
struct Seat(Arc<AtomicUsize>);

impl Drop for Seat {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

async fn events(State(desk): State<Desk>, headers: HeaderMap) -> Response {
    let seat = Seat(desk.streams.clone());
    if desk.streams.fetch_add(1, Ordering::SeqCst) >= STREAMS { return no(StatusCode::TOO_MANY_REQUESTS, "too_many", "There are too many event streams already.") }
    let (mut changes, mut hash) = (desk.world.changed.subscribe(), desk.hash.clone());
    changes.mark_changed(); // the first one comes at once
    hash.borrow_and_update();
    if !desk.knows(&headers) { return no(StatusCode::UNAUTHORIZED, "unauthorized", "The passphrase is another one now.") }
    let stream = futures_util::stream::unfold((desk, changes, hash, Value::Null, seat), |(desk, mut changes, mut hash, before, seat)| async move {
        loop {
            tokio::select! {
                biased;
                _ = hash.changed() => return None,
                changed = changes.changed() => changed.ok()?,
            }
            let state = desk.state();
            if state == before { continue }
            let event = Ok::<_, Infallible>(Event::default().data(state.to_string()));
            return Some((event, (desk, changes, hash, state, seat)));
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15))).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cut {
    net: Option<Net>,
    server: Option<String>,
}

/// Always works. With no net named it is for all, and with no server named, too.
async fn cut(State(desk): State<Desk>, body: Result<Bytes, BytesRejection>) -> Response {
    let Cut { net, server } = match read(body) { Ok(cut) => cut, Err(why) => return *why };
    let switches: Vec<Switch> = match server {
        Some(name) => match desk.switch(Some(&name)) { Ok(switch) => vec![switch], Err(why) => return *why },
        None => desk.world.switches(),
    };
    for switch in switches {
        for net in Net::ALL.into_iter().filter(|of| net.is_none_or(|net| net == *of)) { switch.cut(net, By::Other) }
    }
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
enum Wish {
    Show {},
    Dock { on: bool },
    Pin { on: bool },
}

async fn window(State(desk): State<Desk>, body: Result<Bytes, BytesRejection>) -> Response {
    let wish = match read(body) { Ok(wish) => wish, Err(why) => return *why };
    (desk.window)(match wish { Wish::Show {} => Window::Show, Wish::Dock { on } => Window::Dock(on), Wish::Pin { on } => Window::Pin(on) });
    Json(json!({ "ok": true })).into_response()
}

/// Only words from the lists, and only those get it to whom the player gives their status. Nothing in it means no status.
async fn status(State(desk): State<Desk>, body: Result<Bytes, BytesRejection>) -> Response {
    let intent: Intent = match read(body) { Ok(intent) => intent, Err(why) => return *why };
    desk.world.intend(intent);
    (desk.window)(Window::Status(intent.some()));
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Join {
    squad: Option<Team>,
    server: Option<String>,
}

/// The player's own squad in the wing. Nobody else can be moved from here.
const ASSIGNED: Refusal = Refusal("assigned", "Somebody else has just put the player into a squad. It can be changed after 3 seconds.");

async fn squad(State(desk): State<Desk>, body: Result<Bytes, BytesRejection>) -> Response {
    let Join { squad, server } = match read(body) { Ok(join) => join, Err(why) => return *why };
    let switch = match desk.switch(server.as_deref()) { Ok(switch) => switch, Err(why) => return *why };
    if !switch.join(squad) { return refused(ASSIGNED) }
    if let Some((at, _)) = desk.world.find(server.as_deref()) { (desk.window)(Window::Squad(at, squad)) }
    Json(json!({ "ok": true })).into_response()
}

/// A net has to be named. To disconnect, it can be "all".
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Begin {
    net: String,
    server: Option<String>,
    #[serde(rename = "do")]
    what: What,
}

async fn begin(State(desk): State<Desk>, body: Result<Bytes, BytesRejection>) -> Response {
    let Begin { net, server, what } = match read(body) { Ok(begin) => begin, Err(why) => return *why };
    let net = match (Net::ALL.into_iter().find(|one| one.key() == net), what) {
        (Some(net), _) => Some(net),
        (None, What::Disconnect) if net == "all" => None,
        _ => return no(StatusCode::BAD_REQUEST, "bad_request", "The nets are tacnet, iff and stations. Only to disconnect, there is also all."),
    };
    let switch = match desk.switch(server.as_deref()) { Ok(switch) => switch, Err(why) => return *why };
    if what == What::Connect && !desk.world.has_room(&switch) { return refused(FULL) }
    match switch.begin(net, what, Instant::now()) {
        Ok((id, needs)) => {
            let hold = id.clone();
            tokio::spawn(async move {
                tokio::time::sleep(TOO_LATE).await;
                switch.expire(&hold);
            });
            Json(json!({ "hold": id, "ready_ms": needs.as_millis() as u64, "until_ms": TOO_LATE.as_millis() as u64 })).into_response()
        }
        Err(why) => refused(why),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Finish {}

async fn finish(State(desk): State<Desk>, Part(id): Part<String>, body: Result<Bytes, BytesRejection>) -> Response {
    let Finish {} = match read(body) { Ok(finish) => finish, Err(why) => return *why };
    // Only the server whose hold it is knows the number.
    let mut last = Err(OVER);
    for switch in desk.world.switches() {
        last = switch.finish(&id, Instant::now());
        if !matches!(last, Err(OVER)) { break }
    }
    match last {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(why) => refused(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use crate::codes::Server;
    use crate::model::{Activity, Call, Choice};
    use crate::share::{Entry, Plan};
    use crate::switch::Said;
    use crate::vault::Profile;
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};

    struct Bench {
        control: Option<Control>,
        switch: Switch,
        wishes: Arc<Mutex<Vec<Window>>>,
        said: Arc<Mutex<Vec<Said>>>,
        pass: String,
        port: u16,
        file: PathBuf,
    }

    const JSON: &str = "Content-Type: application/json\r\n";

    impl Bench {
        fn new(name: &str) -> Bench {
            let folder = std::env::temp_dir().join(format!("verseband-control-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let file = folder.join("control.json");
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let (wishes, said) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
            let (to, tell) = (wishes.clone(), said.clone());
            let switch = Switch::new(move |what| tell.lock().unwrap().push(what), || true);
            switch.open(true);
            let (pass, hash) = passphrase();
            let control = Control::open(&file, (port, listener), hash, World::one(switch.clone()), move |wish| to.lock().unwrap().push(wish)).unwrap();
            Bench { control: Some(control), switch, wishes, said, pass: pass.to_string(), port, file }
        }

        fn connect(&self, method: &str, path: &str, more: &str, body: &str) -> TcpStream {
            let mut socket = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let host = if more.contains("Host:") { String::new() } else { format!("Host: 127.0.0.1:{}\r\n", self.port) };
            write!(socket, "{method} /v1/control{path} HTTP/1.1\r\n{host}Connection: close\r\n{more}Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            socket
        }

        /// The status, and the word of the error or "ok".
        fn raw(&self, method: &str, path: &str, more: &str, body: &str) -> (u16, Value) {
            let mut text = String::new();
            let _ = self.connect(method, path, more, body).read_to_string(&mut text);
            let (head, body) = text.split_once("\r\n\r\n").unwrap();
            (head[9..12].parse().unwrap(), serde_json::from_str(body).unwrap_or_default())
        }

        fn auth(&self) -> String { format!("Authorization: Bearer {}\r\n", self.pass) }

        fn post(&self, path: &str, body: &str) -> (u16, Value) { self.raw("POST", path, &(self.auth() + JSON), body) }

        fn offer(&self) -> u64 {
            let server = Server { address: "127.0.0.1:1".into(), fingerprint: [1; 32], pass: None };
            self.switch.offer(&Plan::new(Net::Tacnet, server, Entry::New, "Ada".into(), Choice::default(), &Profile::default()).unwrap())
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            self.control = None;
            assert!(!self.file.exists(), "the file is there only while it runs");
            let _ = std::fs::remove_dir_all(self.file.parent().unwrap());
        }
    }

    #[test]
    fn only_a_program_with_the_passphrase_gets_in() {
        let b = Bench::new("door");
        let file = std::fs::read_to_string(&b.file).unwrap();
        assert!(file.contains(&format!("127.0.0.1:{}", b.port)) && !file.contains(&b.pass));
        assert_eq!(b.raw("GET", "", &b.auth(), "").0, 200);
        assert_eq!(b.raw("GET", "", "", "").0, 401);
        assert_eq!(b.raw("GET", "", "Authorization: Bearer x\r\n", "").0, 401);
        for (more, status) in [("Host: example.org\r\n", 421), ("Origin: null\r\n", 403), ("Sec-Fetch-Site: none\r\n", 403), ("Sec-Fetch-Mode: cors\r\n", 200)] {
            assert_eq!(b.raw("GET", "", &(b.auth() + more), "").0, status, "{more}");
        }
        assert_eq!(b.raw("POST", "/cut", &b.auth(), "{}").0, 415);
        assert_eq!(b.raw("POST", "/cut", &(b.auth() + "Content-Type: text/plain\r\n"), "{}").0, 415);
        assert_eq!(b.post("/cut", &format!("{{\"net\":\"{}\"}}", "x".repeat(2000))).0, 413);
        assert_eq!(b.raw("OPTIONS", "/cut", &b.auth(), "").0, 405);
        assert_eq!(b.raw("GET", "/other", &b.auth(), "").0, 404);
    }

    #[test]
    fn a_server_can_be_named_and_a_cut_is_for_all_of_them() {
        let (tell, listener) = (|_| (), TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap());
        let world = World::default();
        let switches = ["Org", "Public"].map(|name| {
            let switch = Switch::beside(world.changed.clone(), tell, || true);
            switch.open(true);
            world.add(Site { name: name.into(), address: format!("https://{name}.invalid"), board: Default::default(), switch: Some(switch.clone()), gone: false });
            let server = Server { address: format!("https://{name}.invalid"), fingerprint: [1; 32], pass: None };
            let terms = switch.offer(&Plan::new(Net::Tacnet, server, Entry::New, "Ada".into(), Choice::default(), &Profile::default()).unwrap());
            assert!(switch.agree(Net::Tacnet, terms, By::Window));
            switch
        });
        let folder = std::env::temp_dir().join(format!("verseband-control-two-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let ((pass, hash), port, file) = (passphrase(), listener.local_addr().unwrap().port(), folder.join("control.json"));
        let mut b = Bench { control: Some(Control::open(&file, (port, listener), hash, world.clone(), |_| ()).unwrap()), switch: switches[0].clone(), wishes: Arc::default(), said: Arc::default(), pass: pass.to_string(), port, file };
        let on = || switches.each_ref().map(Switch::is_on);
        let state = b.raw("GET", "", &b.auth(), "").1;
        assert_eq!((&state["server"], &state["servers"][1]["server"], &state["servers"][1]["nets"]["tacnet"]["state"]), (&"Org".into(), &"Public".into(), &"connecting".into()));
        assert_eq!(b.post("/hold", r#"{"net":"tacnet","do":"disconnect","server":"Nowhere"}"#).0, 400);
        let hold = b.post("/hold", r#"{"net":"tacnet","do":"disconnect","server":"Public"}"#).1["hold"].as_str().unwrap().to_string();
        std::thread::sleep(crate::switch::HOLD_OFF + Duration::from_millis(50));
        assert_eq!(b.post(&format!("/hold/{hold}/finish"), "{}").0, 200);
        switches[1].ended(Net::Tacnet);
        assert_eq!(on(), [true, false]);
        world.show(1);
        assert_eq!(b.raw("GET", "", &b.auth(), "").1["server"], "Public");
        assert_eq!(b.post("/cut", "{}").0, 200, "for the one that the window does not show, too");
        assert!(!switches[0].is_sending(Net::Tacnet));
        b.control = None;
    }

    #[test]
    fn what_is_not_understood_does_nothing() {
        let b = Bench::new("words");
        for (path, body) in [
            ("/cut", "{\"net\":\"other\"}"), ("/cut", "{\"nets\":\"iff\"}"), ("/cut", ""), ("/hold", "{}"), ("/hold", "{\"do\":\"disconnect\"}"),
            ("/hold", "{\"net\":\"all\",\"do\":\"connect\"}"), ("/window", "{\"do\":\"close\"}"), ("/window", "{\"do\":\"dock\"}"), ("/window", "{\"do\":\"show\",\"on\":true}"),
        ] {
            let (status, answer) = b.post(path, body);
            assert_eq!((status, &answer["error"]), (400, &"bad_request".into()), "{path} {body}");
        }
        assert!(b.wishes.lock().unwrap().is_empty() && b.said.lock().unwrap().is_empty());
    }

    #[test]
    fn a_program_puts_the_player_into_a_squad_of_the_list() {
        let b = Bench::new("squad");
        for body in ["{\"squad\":\"zulu\"}", "{\"squad\":\"Alpha\"}", "{\"squad\":\"alpha\",\"id\":\"x\"}"] { assert_eq!(b.post("/squad", body).0, 400, "{body}") }
        assert_eq!(b.raw("GET", "", &b.auth(), "").1["squad"], Value::Null);
        assert_eq!(b.post("/squad", "{\"squad\":\"bravo\"}").0, 200);
        assert_eq!((&b.raw("GET", "", &b.auth(), "").1["squad"], b.switch.squad()), (&"bravo".into(), Some(Team::Bravo)));
        assert_eq!(b.post("/squad", "{}").0, 200);
        assert_eq!((b.switch.squad(), b.wishes.lock().unwrap().len()), (None, 2));
    }

    #[test]
    fn a_status_comes_from_the_list_or_not_at_all() {
        let b = Bench::new("status");
        for body in ["{\"call\":\"anything\"}", "{\"activity\":\"my own words\"}", "{\"call\":\"Solo\"}", "{\"text\":\"hello\"}"] {
            assert_eq!(b.post("/status", body).0, 400, "{body}");
        }
        assert!(b.wishes.lock().unwrap().is_empty());
        for body in ["{\"call\":\"lfm\",\"activity\":\"heavy_mission\"}", "{\"activity\":\"pvp\"}", "{}"] { assert_eq!(b.post("/status", body).0, 200, "{body}") }
        let both = Intent { call: Some(Call::Lfm), activity: Some(Activity::HeavyMission) };
        assert_eq!(*b.wishes.lock().unwrap(), [Window::Status(Some(both)), Window::Status(Some(Intent { call: None, activity: Some(Activity::Pvp) })), Window::Status(None)]);
    }

    #[test]
    fn a_hold_from_outside() {
        let b = Bench::new("hold");
        let terms = b.offer();
        let hold = |what: &str| b.post("/hold", &format!("{{\"net\":\"tacnet\",\"do\":\"{what}\"}}"));
        let (status, answer) = hold("connect");
        assert_eq!((status, &answer["error"]), (409, &"not_granted".into()));
        b.switch.grant(Net::Tacnet, terms);
        let (_, answer) = hold("connect");
        assert_eq!((&answer["ready_ms"], &answer["until_ms"]), (&2600.into(), &10000.into()));
        let finish = format!("/hold/{}/finish", answer["hold"].as_str().unwrap());
        assert_eq!(hold("connect").1["error"], "busy");
        assert_eq!(b.post(&finish, "{}").1["error"], "too_early");
        assert_eq!(b.post(&finish, "{}").1["error"], "too_late");
        let (_, answer) = hold("connect");
        std::thread::sleep(Duration::from_millis(2650));
        assert_eq!(b.post(&format!("/hold/{}/finish", answer["hold"].as_str().unwrap()), "{}").0, 200);
        assert!(b.said.lock().unwrap().contains(&Said::Agree { net: Net::Tacnet, terms }));
        assert_eq!(b.post("/window", "{\"do\":\"pin\",\"on\":true}").0, 200);
        assert_eq!(b.post("/window", "{\"do\":\"show\"}").0, 200);
        assert_eq!(*b.wishes.lock().unwrap(), [Window::Pin(true), Window::Show]);
    }

    #[test]
    fn a_flood_does_not_keep_out_a_cut() {
        let b = Bench::new("flood");
        // Who does not have the passphrase uses up nothing.
        for _ in 0..30 { assert_eq!(b.raw("GET", "", "", "").0, 401) }
        let answers: Vec<u16> = (0..40).map(|_| b.raw("GET", "", &b.auth(), "").0).collect();
        assert!(answers[..10].iter().all(|status| *status == 200) && answers.contains(&429), "{answers:?}");
        for _ in 0..40 { assert_eq!(b.post("/cut", "{}").0, 200) }
    }

    #[test]
    fn a_stream_tells_every_change_and_ends_with_the_passphrase() {
        let b = Bench::new("stream");
        let mut stream = b.connect("GET", "/events", &b.auth(), "");
        let mut heard = String::new();
        let mut until = |stream: &mut TcpStream, word: &str| {
            let mut part = [0; 4096];
            while !heard.contains(word) {
                match stream.read(&mut part) { Ok(0) | Err(_) => return false, Ok(count) => heard += &String::from_utf8_lossy(&part[..count]) }
            }
            heard.clear();
            true
        };
        assert!(until(&mut stream, "\"state\":\"off\""));
        let terms = b.offer();
        b.switch.agree(Net::Tacnet, terms, By::Window);
        assert!(until(&mut stream, "\"state\":\"connecting\""));
        let more: Vec<TcpStream> = (0..3).map(|_| b.connect("GET", "/events", &b.auth(), "")).collect();
        for mut one in more.iter() { assert!(one.read(&mut [0; 64]).unwrap() > 0) }
        assert_eq!(b.raw("GET", "/events", &b.auth(), "").0, 429);
        drop(more);
        let (new, hash) = passphrase();
        b.control.as_ref().unwrap().renew(hash);
        assert!(!until(&mut stream, "never"), "it is over");
        assert_eq!(b.raw("GET", "", &b.auth(), "").0, 401);
        assert_eq!(b.raw("GET", "", &format!("Authorization: Bearer {}\r\n", *new), "").0, 200);
    }
}

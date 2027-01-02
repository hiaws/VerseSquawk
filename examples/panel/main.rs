//! The panel that comes with Verseband: everybody who is online. It is also an example of an app that uses the API. It stands alone, or
//! snaps to the window of another program and moves with it. That program is not changed: we only look where its
//! window is, and it does not notice.
//!
//! Verseband starts it with the button beside the uplink. Then it gets a key through its standard input, see `listen`.
//!
//! From here comes the overlay over the game, too, see `overlay`.
//!
//! This file does what a web page cannot: it asks the API, keeps the key and places the window. What the panel looks
//! like is in `page`. Those files are built in. With a folder `page` next to the program, it takes them from there, so
//! you can change them without Rust.
//!
//!   cargo run --release --example verseband-panel
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod overlay;
use overlay::Overlay;
use serde::Deserialize;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::{mpsc, OnceLock};
use std::time::Duration;
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::WindowExtWindows;
use tao::window::{Icon, ResizeDirection, Window, WindowBuilder};
use wry::http::{Request, Response};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

/// The program that the panel can snap to, and what to call it. `--snap-to Other.exe` takes another one.
const PARTNER: (&str, &str) = ("SpoonerSystems.exe", "Spooner Systems");
const SIZE: (f64, f64) = (760.0, 820.0);
const LEAST: (f64, f64) = (330.0, 320.0);
/// Beside another window, and what is left of it when it is folded to a tab.
const SLIM: f64 = 320.0;
const TAB: f64 = 34.0;

fn main() {
    let mut words = std::env::args().skip(1);
    let (mut address, mut partner) = (None, (PARTNER.0.to_string(), PARTNER.1.to_string()));
    let mut started = false;
    while let Some(word) = words.next() {
        match word.as_str() {
            // Verseband looks at this before it takes a new version.
            "--version" => return println!("verseband-panel {}", env!("CARGO_PKG_VERSION")),
            "--key-from-stdin" => { started = true; continue }
            _ => {}
        }
        match (word.as_str(), words.next()) {
            ("--api-file", Some(file)) => address = Some(PathBuf::from(file)),
            ("--snap-to", Some(program)) => partner = (program.clone(), program.trim_end_matches(".exe").to_string()),
            _ => return eprintln!("usage: verseband-panel [--snap-to PROGRAM.exe] [--api-file FILE]"),
        }
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    // Verseband writes this file while its API is open.
    let address = address.unwrap_or_else(|| local.join("Verseband").join("api.json"));

    let events = EventLoopBuilder::<News>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Verseband panel")
        .with_window_icon(Icon::from_rgba(include_bytes!("../../src/icon/verseband.rgba").to_vec(), 64, 64).ok())
        .with_inner_size(LogicalSize::new(SIZE.0, SIZE.1))
        .with_min_inner_size(LogicalSize::new(LEAST.0, LEAST.1))
        .with_decorations(false)
        .with_visible(false) // until the page says where it was the last time
        .with_background_color((19, 20, 22, 255))
        .build(&events)
        .expect("Windows can open a window");
    let mut context = WebContext::new(Some(local.join("Verseband panel")));
    let proxy = events.create_proxy();
    let page = WebViewBuilder::new_with_web_context(&mut context)
        .with_devtools(true) // F12, for whoever changes the page
        .with_hotkeys_zoom(false)
        .with_background_color((19, 20, 22, 255))
        .with_custom_protocol("panel".into(), |_, request| serve(&request))
        .with_navigation_handler(|url| url == HOME)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |request: Request<String>| {
            if request.uri() == HOME {
                if let Ok(wish) = serde_json::from_str(request.body()) { let _ = proxy.send_event(News::Wish(wish)); }
            }
        })
        .with_url(HOME)
        .build(&window)
        .expect("this computer has the WebView2 runtime, as every Windows 11 has");

    let (keys, inbox) = mpsc::channel();
    let to_page = events.create_proxy();
    let given = started.then(|| listen(events.create_proxy())).flatten();
    let mut ask = Some(move || ask_forever(&address, given, &inbox, &to_page));
    let mut snap = Snap::new(partner, window.hwnd() as Handle);
    follow(events.create_proxy());
    let (mut over, for_overlay, own) = (None::<Overlay>, events.create_proxy(), window.id());
    let (mut people, mut awake, mut told) = (json!({ "is": "closed" }), true, false);

    events.run(move |event, here, flow| {
        *flow = ControlFlow::Wait;
        // Minimised or hidden, the page draws nothing.
        let shown = is_shown(window.hwnd() as Handle);
        if started && shown != std::mem::replace(&mut told, shown) { let _ = writeln!(std::io::stdout(), "{}", if shown { "shown" } else { "hidden" }); }
        let seen = ask.is_some() || shown;
        if seen != std::mem::replace(&mut awake, seen) { let _ = page.set_visible(seen); }
        let say = |message: Value| drop(page.evaluate_script(&format!("receive({message})")));
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, window_id, .. } if window_id == own => *flow = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::Moved(_) | WindowEvent::Resized(_), window_id, .. } if window_id == own && snap.is_free() && window.is_visible() && !window.is_minimized() => {
                if let Ok(at) = window.outer_position() {
                    let size = window.inner_size();
                    say(json!({ "is": "moved", "x": at.x, "y": at.y, "width": size.width, "height": size.height }));
                }
            }
            Event::WindowEvent { event: WindowEvent::Moved(_), .. } => if let Some(spot) = over.as_mut().and_then(Overlay::moved) { say(json!({ "is": "spot", "spot": spot })) },
            Event::UserEvent(News::Page(message)) => {
                if message["is"] != "kept" {
                    if let Some(over) = &over { over.say(&message) }
                    people = message.clone();
                }
                say(message);
            }
            Event::UserEvent(News::Moved) => {
                if let Some(state) = snap.update(&window) { say(state) }
                if let Some(over) = &mut over { over.place() }
            }
            Event::UserEvent(News::Front) => {
                if window.is_minimized() { window.set_minimized(false) }
                snap.come_back();
                window.set_visible(true);
                if let Some(state) = snap.update(&window) { say(state) }
                window.set_focus();
            }
            Event::UserEvent(News::Away) => snap.go_away(),
            Event::UserEvent(News::End) => *flow = ControlFlow::Exit,
            Event::UserEvent(News::Overlay(wish)) => if let Some(over) = &mut over { over.hear(wish, &people) },
            Event::UserEvent(News::Wish(wish)) => match wish {
                Wish::Hello { snap: on, side, pin, at } => {
                    if let Some(at) = at.filter(|at| on_a_screen(&window, at)) {
                        window.set_outer_position(PhysicalPosition::new(at.x, at.y));
                        window.set_inner_size(PhysicalSize::new(at.width, at.height));
                    }
                    (snap.on, snap.side, snap.pin) = (on, side, pin);
                    window.set_always_on_top(pin);
                    window.set_visible(true);
                    say(snap.update(&window).unwrap_or_else(|| snap.state()));
                    if let Some(ask) = ask.take() { std::thread::spawn(ask); }
                }
                Wish::Snap { on, side } => { (snap.on, snap.side) = (on, side); say(snap.update(&window).unwrap_or_else(|| snap.state())) }
                Wish::Open { on } => { snap.open = on; if let Some(state) = snap.update(&window) { say(state) } }
                Wish::Overlay(set) => match &mut over {
                    _ if !set.on => over = None,
                    Some(over) => over.set(set),
                    None => over = Some(Overlay::open(here, &mut context, for_overlay.clone(), set)),
                },
                Wish::Pin { on } => { snap.pin = on; window.set_always_on_top(on) }
                Wish::Key { key, keep } => drop(keys.send(Some((key, keep)))),
                Wish::Forget => drop(keys.send(None)),
                Wish::Drag => drop(window.drag_window()),
                Wish::Edge { at } => {
                    use ResizeDirection::*;
                    let all = [("n", North), ("s", South), ("w", West), ("e", East), ("nw", NorthWest), ("ne", NorthEast), ("sw", SouthWest), ("se", SouthEast)];
                    if let Some((_, to)) = all.into_iter().find(|(name, _)| *name == at) { let _ = window.drag_resize_window(to); }
                }
                Wish::Low => window.set_minimized(true),
                Wish::Close => *flow = ControlFlow::Exit,
            },
            _ => {}
        }
    });
}

enum News {
    /// For the page, as it is.
    Page(Value),
    /// The other program's window may have moved, opened or closed.
    Moved,
    Wish(Wish),
    /// From the page of the overlay.
    Overlay(overlay::Wish),
    /// Verseband wants the panel in front.
    Front,
    /// And now hidden. The overlay stays.
    Away,
    /// Verseband was closed.
    End,
}

/// What the page can ask for.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
enum Wish {
    Hello { snap: bool, side: Side, pin: bool, at: Option<Place> },
    Snap { on: bool, side: Side },
    /// The tab at the edge of the other window becomes the panel, or the other way round.
    Open { on: bool },
    Pin { on: bool },
    Overlay(overlay::Settings),
    Key { key: String, keep: bool },
    Forget,
    Drag,
    Edge { at: String },
    Low,
    Close,
}

#[derive(Clone, Copy, Deserialize)]
struct Place { x: i32, y: i32, width: u32, height: u32 }

/// A screen may be gone since the last time. Enough of the title has to be on one that is there.
fn on_a_screen(window: &Window, at: &Place) -> bool {
    window.available_monitors().any(|screen| {
        let (start, size) = (screen.position(), screen.size());
        at.x + 80 > start.x && at.x + 80 < start.x + size.width as i32 && at.y >= start.y && at.y + 40 < start.y + size.height as i32
    })
}

// ---- the page

/// Windows shows a page from this program under this name. It is not a real address.
const HOME: &str = "http://panel.localhost/";
/// The page loads its own files and nothing else, so that nothing that other people send can do any harm.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'";
const FILES: [(&str, &[u8]); 15] = [
    ("index.html", include_bytes!("page/index.html")),
    ("panel.css", include_bytes!("page/panel.css")),
    ("panel.js", include_bytes!("page/panel.js")),
    ("overlay.html", include_bytes!("page/overlay.html")),
    ("overlay.css", include_bytes!("page/overlay.css")),
    ("overlay.js", include_bytes!("page/overlay.js")),
    ("ships.js", include_bytes!("page/ships.js")),
    ("stage.js", include_bytes!("page/stage.js")),
    ("map.js", include_bytes!("page/map.js")),
    ("places.js", include_bytes!("page/places.js")),
    ("symbols.js", include_bytes!("page/symbols.js")),
    ("shared.js", include_bytes!("page/shared.js")),
    ("themes.js", include_bytes!("page/themes.js")),
    ("sample.js", include_bytes!("page/sample.js")),
    ("oxanium.woff2", include_bytes!("page/oxanium.woff2")),
];

/// From `page/ships`, listed by build.rs.
const SHIPS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/ships.rs"));

/// From the folder `page` next to the program, if somebody has put one there. Else as they were built in.
fn serve(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let name = match request.uri().path().trim_start_matches('/') { "" => "index.html", name => name };
    // Drawings of ships may lie in a folder of their own.
    let plain = !name.strip_prefix("ships/").unwrap_or(name).contains(['/', '\\', ':', '%']) && !name.starts_with('.') && !name.contains("..");
    let own = std::env::current_exe().ok().and_then(|program| Some(program.parent()?.join("page").join(name))).filter(|_| plain);
    let file = own.and_then(|own| std::fs::read(own).ok()).map(Cow::Owned).or_else(|| FILES.iter().chain(SHIPS).find(|(built_in, _)| *built_in == name).map(|(_, file)| Cow::Borrowed(*file)));
    let kind = match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("woff2") => "font/woff2",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    };
    Response::builder()
        .status(if file.is_some() { 200 } else { 404 })
        .header("Content-Type", kind)
        .header("Content-Security-Policy", POLICY)
        .header("Cache-Control", "no-store")
        .body(file.unwrap_or_default())
        .unwrap_or_default()
}

// ---- the API

/// Verseband starts an app with `--key-from-stdin`. The first line is a key for as long as the app runs. It can only
/// read. Then comes `show` or `hide` whenever the player wants to see the app or not, and the end when Verseband was
/// closed. The app answers with `shown` and `hidden` whenever that changes, so that the button in Verseband is right.
fn listen(to: EventLoopProxy<News>) -> Option<String> {
    let mut lines = std::io::BufRead::lines(std::io::BufReader::new(std::io::stdin()));
    let key = lines.next()?.ok().map(|line| line.trim().to_string()).filter(|key| !key.is_empty());
    std::thread::spawn(move || {
        for line in lines.map_while(Result::ok) {
            match line.trim() {
                "show" => drop(to.send_event(News::Front)),
                "hide" => drop(to.send_event(News::Away)),
                _ => {}
            }
        }
        let _ = to.send_event(News::End);
    });
    key
}

/// Once a second: who is there? For as long as the program runs. A key that was `given` is never kept.
fn ask_forever(file: &std::path::Path, mut given: Option<String>, keys: &mpsc::Receiver<Option<(String, bool)>>, page: &EventLoopProxy<News>) {
    let kept_one = vault::read();
    let (mut kept, mut wrong) = (kept_one.is_some(), false);
    let mut key = given.clone().or(kept_one);
    loop {
        if page.send_event(News::Page(json!({ "is": "kept", "kept": kept }))).is_err() { return }
        let message = match (&key, port(file)) {
            // The key goes only to Verseband itself. Without the file, something else may listen there.
            (_, None) => json!({ "is": "closed" }),
            (None, _) => json!({ "is": "key", "wrong": wrong }),
            (Some(secret), Some(port)) => match get(port, secret) {
                Ok(mut people) if people.is_object() => { people["is"] = "people".into(); people }
                Err(401) => { (key, wrong) = if given.take().is_some() { (vault::read(), false) } else { (None, true) }; continue }
                _ => json!({ "is": "closed" }),
            },
        };
        let waits = message["is"] == "key";
        let _ = page.send_event(News::Page(message));
        // A new key at once, everything else after a second.
        match keys.recv_timeout(Duration::from_secs(if waits { 3 } else { 1 })) {
            Ok(Some((new, keep))) => {
                kept = keep && vault::write(&new);
                (key, wrong) = (Some(new), false);
            }
            Ok(None) => { vault::forget(); (key, kept, wrong) = (None, false, false) }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// `{"url":"http://127.0.0.1:2952/v1/contacts"}`. Any other computer than this one is refused.
fn port(file: &std::path::Path) -> Option<u16> {
    let said: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    said["url"].as_str()?.strip_prefix("http://127.0.0.1:")?.split('/').next()?.parse().ok()
}

/// Any HTTP library does the same. The error is the status, or 0 if nobody answers.
fn get(port: u16, key: &str) -> Result<Value, u16> {
    let ask = || -> std::io::Result<Vec<u8>> {
        let mut stream = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_secs(2))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        write!(stream, "GET /v1/contacts HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {key}\r\nConnection: close\r\n\r\n")?;
        let mut answer = Vec::new();
        stream.take(8 << 20).read_to_end(&mut answer)?;
        Ok(answer)
    };
    read(&ask().map_err(|_| 0u16)?)
}

fn read(answer: &[u8]) -> Result<Value, u16> {
    let end = answer.windows(4).position(|four| four == b"\r\n\r\n").ok_or(0u16)?;
    let status = std::str::from_utf8(&answer[..end]).ok().and_then(|head| head.split(' ').nth(1)?.parse().ok()).unwrap_or(0);
    if status != 200 { return Err(status) }
    serde_json::from_slice(&answer[end + 4..]).map_err(|_| 0)
}

/// Windows keeps the key, in its Credential Manager, where the player can see and remove it. It is in no file of ours.
mod vault {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    #[repr(C)]
    struct Credential { flags: u32, kind: u32, name: *const u16, comment: *const u16, written: [u32; 2], size: u32, blob: *const u8, persist: u32, count: u32, attributes: *const c_void, alias: *const u16, user: *const u16 }
    #[link(name = "advapi32")]
    extern "system" {
        fn CredWriteW(credential: *const Credential, flags: u32) -> i32;
        fn CredReadW(name: *const u16, kind: u32, flags: u32, credential: *mut *mut Credential) -> i32;
        fn CredDeleteW(name: *const u16, kind: u32, flags: u32) -> i32;
        fn CredFree(credential: *const c_void);
    }
    const GENERIC: u32 = 1;
    const THIS_COMPUTER: u32 = 2;

    fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }
    /// Tests have a place of their own.
    fn name() -> Vec<u16> { wide(&std::env::var("VERSEBAND_PANEL_KEY_NAME").unwrap_or_else(|_| "Verseband panel".into())) }

    pub fn read() -> Option<String> {
        let mut found = null_mut();
        unsafe {
            if CredReadW(name().as_ptr(), GENERIC, 0, &mut found) == 0 { return None }
            let key = std::slice::from_raw_parts((*found).blob, (*found).size as usize).to_vec();
            CredFree(found.cast());
            String::from_utf8(key).ok()
        }
    }

    pub fn write(key: &str) -> bool {
        let (name, user) = (name(), wide("API key"));
        let credential = Credential { flags: 0, kind: GENERIC, name: name.as_ptr(), comment: null(), written: [0; 2], size: key.len() as u32, blob: key.as_ptr(), persist: THIS_COMPUTER, count: 0, attributes: null(), alias: null(), user: user.as_ptr() };
        unsafe { CredWriteW(&credential, 0) != 0 }
    }

    pub fn forget() {
        unsafe { CredDeleteW(name().as_ptr(), GENERIC, 0) };
    }
}

// ---- the other window

type Handle = *mut std::ffi::c_void;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }

#[repr(C)]
struct Monitor { size: u32, whole: Rect, work: Rect, flags: u32 }

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(each: extern "system" fn(Handle, isize) -> i32, to: isize) -> i32;
    fn GetWindowThreadProcessId(window: Handle, process: *mut u32) -> u32;
    fn GetForegroundWindow() -> Handle;
    fn IsWindow(window: Handle) -> i32;
    fn IsWindowVisible(window: Handle) -> i32;
    fn IsIconic(window: Handle) -> i32;
    fn GetWindowTextW(window: Handle, text: *mut u16, size: i32) -> i32;
    fn GetWindowLongPtrW(window: Handle, what: i32) -> isize;
    fn GetWindow(window: Handle, which: u32) -> Handle;
    fn GetWindowRect(window: Handle, rect: *mut Rect) -> i32;
    fn SetWindowPos(window: Handle, after: Handle, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    fn MonitorFromWindow(window: Handle, or: u32) -> Handle;
    fn GetMonitorInfoW(monitor: Handle, info: *mut Monitor) -> i32;
    fn GetDpiForWindow(window: Handle) -> u32;
    fn SetWinEventHook(from: u32, to: u32, module: Handle, each: EventHook, process: u32, thread: u32, flags: u32) -> Handle;
}
// For SetWindowPos. The panel never takes the keyboard from the game when it moves or appears.
const TOP: Handle = -1isize as Handle;
const NOT_TOP: Handle = -2isize as Handle;
const KEEP_ORDER: u32 = 0x4;
const KEEP_PLACE: u32 = 0x1 | 0x2;
const QUIET: u32 = 0x10;
const SHOW: u32 = 0x40;
const HIDE: u32 = 0x80;
type EventHook = extern "system" fn(Handle, u32, Handle, i32, i32, u32, u32);
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, process: u32) -> Handle;
    fn QueryFullProcessImageNameW(process: Handle, flags: u32, name: *mut u16, size: *mut u32) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(window: Handle, what: u32, to: *mut Rect, size: u32) -> i32;
}

static WAKE: OnceLock<EventLoopProxy<News>> = OnceLock::new();
/// The window that the panel is at. Only what happens to this one is worth to look at at once.
static AT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Windows tells us when a window moves, comes to the front, is hidden or closed. Whether there is a new one, we
/// look once a second.
fn follow(wake: EventLoopProxy<News>) {
    const FRONT_OR_MINIMISED: (u32, u32) = (0x3, 0x17);
    extern "system" fn moved(_: Handle, what: u32, window: Handle, object: i32, _: i32, _: u32, _: u32) {
        let ours = window as isize == AT.load(std::sync::atomic::Ordering::Relaxed);
        // Which window is in front also matters to the overlay.
        if object == 0 && !window.is_null() && (ours || what == FRONT_OR_MINIMISED.0) {
            if let Some(wake) = WAKE.get() { let _ = wake.send_event(News::Moved); }
        }
    }
    const CLOSED_HIDDEN_OR_MOVED: (u32, u32) = (0x8001, 0x800B);
    const NOT_FROM_US: u32 = 2; // and WINEVENT_OUTOFCONTEXT, which is 0: nothing of ours runs inside of other programs
    let _ = WAKE.set(wake.clone());
    for (from, to) in [FRONT_OR_MINIMISED, CLOSED_HIDDEN_OR_MOVED] { unsafe { SetWinEventHook(from, to, std::ptr::null_mut(), moved, 0, 0, NOT_FROM_US) }; }
    std::thread::spawn(move || while wake.send_event(News::Moved).is_ok() { std::thread::sleep(Duration::from_secs(1)) });
}

fn program_of(window: Handle) -> String {
    let (mut process, mut name, mut size) = (0, [0u16; 1024], 1024);
    unsafe {
        GetWindowThreadProcessId(window, &mut process);
        let open = OpenProcess(0x1000, 0, process); // only its name
        if open.is_null() { return String::new() }
        if QueryFullProcessImageNameW(open, 0, name.as_mut_ptr(), &mut size) == 0 { size = 0 }
        CloseHandle(open);
    }
    String::from_utf16_lossy(&name[..size as usize]).rsplit('\\').next().unwrap_or_default().to_string()
}

/// The largest window of this program that is on the screen. Overlays that let clicks through do not count, and
/// windows that show a part of it, such as "Spooner Systems - Map", only if there is no other.
fn find(program: &str) -> Option<Handle> {
    extern "system" fn each(window: Handle, all: isize) -> i32 {
        unsafe { (*(all as *mut Vec<Handle>)).push(window) };
        1
    }
    let mut all: Vec<Handle> = Vec::new();
    unsafe { EnumWindows(each, &mut all as *mut _ as isize) };
    let rank = |window: Handle| {
        let mut title = [0u16; 200];
        let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), 200) };
        let (at, part) = (frame(window)?, String::from_utf16_lossy(&title[..length.max(0) as usize]).contains(" - "));
        let (width, height) = (at.right - at.left, at.bottom - at.top);
        (width >= 300 && height >= 200).then_some((!part, i64::from(width) * i64::from(height)))
    };
    all.into_iter()
        .filter(|window| is_shown(*window) && unsafe { GetWindowLongPtrW(*window, -20) } & 0x20 == 0 && program_of(*window).eq_ignore_ascii_case(program))
        .filter_map(|window| Some((rank(window)?, window)))
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, window)| window)
}

/// The window right above this one. Windows that belong to it do not count, such as the hidden one for typing that most
/// have: in between, we would keep it from ever going on top again.
fn above(window: Handle) -> Handle {
    let mut above = window;
    loop {
        above = unsafe { GetWindow(above, 3) };
        let mut owner = above;
        while !owner.is_null() && owner != window { owner = unsafe { GetWindow(owner, 4) } }
        if above.is_null() || owner.is_null() { return above }
    }
}

/// The program whose window is in front.
fn find_front() -> String {
    program_of(unsafe { GetForegroundWindow() })
}

fn put(window: Handle, after: Handle, to: Rect, flags: u32) {
    unsafe { SetWindowPos(window, after, to.left, to.top, to.right - to.left, to.bottom - to.top, flags) };
}

fn is_shown(window: Handle) -> bool {
    unsafe { IsWindowVisible(window) != 0 && IsIconic(window) == 0 }
}

/// What the player sees of it. Windows counts invisible edges to most windows.
fn frame(window: Handle) -> Option<Rect> {
    let mut at = Rect::default();
    unsafe {
        (DwmGetWindowAttribute(window, 9, &mut at, 16) == 0 || GetWindowRect(window, &mut at) != 0).then_some(at)
    }
}

/// The screen of this window, without the taskbar if the window leaves that free, too.
fn screen(window: Handle, at: Rect) -> Rect {
    let mut info = Monitor { size: 40, whole: at, work: at, flags: 0 };
    unsafe { GetMonitorInfoW(MonitorFromWindow(window, 2), &mut info) };
    if at.bottom > info.work.bottom || at.top < info.work.top { info.whole } else { info.work }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Side { Auto, Left, Right }

/// Where the panel goes: beside the window if there is room for it, else over its edge.
fn beside(at: Rect, screen: Rect, side: Side, slim: i32, least: i32) -> (Rect, bool) {
    let (right, left) = (at.right + slim <= screen.right, at.left - slim >= screen.left);
    let (to_left, room) = match side {
        Side::Auto => (!right && left, right || left),
        Side::Left => (true, left),
        Side::Right => (false, right),
    };
    let start = match (to_left, room) { (false, true) => at.right, (true, true) => at.left - slim, (false, false) => at.right.min(screen.right) - slim, (true, false) => at.left.max(screen.left) };
    let height = (at.bottom - at.top).max(least).min(screen.bottom - screen.top);
    let top = at.top.min(screen.bottom - height).max(screen.top);
    (Rect { left: start, top, right: start + slim, bottom: top + height }, room)
}

/// The panel at the window of another program.
struct Snap {
    program: String,
    name: String,
    own: Handle,
    /// The player wants it, whether that program runs or not.
    on: bool,
    side: Side,
    pin: bool,
    /// Over the edge of the other window: the whole panel and not only the tab.
    open: bool,
    found: Option<Handle>,
    form: &'static str,
    said: Option<(bool, &'static str)>,
    /// With the other window, while that is minimised.
    hidden: bool,
    /// The player has hidden it in Verseband. Until they want it back, it goes nowhere.
    away: bool,
    /// Where the panel was before.
    before: Option<(PhysicalPosition<i32>, PhysicalSize<u32>)>,
}

impl Snap {
    fn new((program, name): (String, String), own: Handle) -> Snap {
        Snap { program, name, own, on: false, side: Side::Auto, pin: false, open: false, found: None, form: "free", said: None, hidden: false, away: false, before: None }
    }

    fn is_free(&self) -> bool {
        self.before.is_none()
    }

    fn state(&self) -> Value {
        json!({ "is": "snap", "name": self.name, "found": self.found.is_some(), "form": self.form })
    }

    /// Looks where the other window is and goes there. Says so if the page has to know.
    fn update(&mut self, window: &Window) -> Option<Value> {
        if self.away { return None }
        // The same one for as long as it is there, also while it is minimised.
        if !self.found.is_some_and(|found| unsafe { IsWindow(found) } != 0) { self.found = find(&self.program) }
        match self.found.filter(|_| self.on) {
            Some(other) => self.stick(window, other),
            None => self.let_go(window),
        }
        let now = Some((self.found.is_some(), self.form));
        (std::mem::replace(&mut self.said, now) != now).then(|| self.state())
    }

    fn go_away(&mut self) {
        self.away = true;
        put(self.own, std::ptr::null_mut(), Rect::default(), KEEP_ORDER | KEEP_PLACE | QUIET | HIDE);
    }

    fn come_back(&mut self) {
        if !std::mem::take(&mut self.away) { return }
        // At another window, it may not come back to the taskbar.
        self.hidden = !self.is_free();
        put(self.own, std::ptr::null_mut(), Rect::default(), KEEP_ORDER | KEEP_PLACE | QUIET | SHOW);
    }

    fn stick(&mut self, window: &Window, other: Handle) {
        AT.store(other as isize, std::sync::atomic::Ordering::Relaxed);
        if self.before.is_none() {
            if window.is_minimized() { window.set_minimized(false) }
            self.before = Some((window.outer_position().unwrap_or_default(), window.inner_size()));
            window.set_always_on_top(false);
            window.set_min_inner_size(None::<LogicalSize<f64>>);
            window.set_undecorated_shadow(false);
            let _ = window.set_skip_taskbar(true);
        }
        if !is_shown(other) {
            self.hidden = true;
            return put(self.own, std::ptr::null_mut(), Rect::default(), KEEP_ORDER | KEEP_PLACE | QUIET | HIDE);
        }
        let Some(at) = frame(other) else { return };
        let scale = f64::from(unsafe { GetDpiForWindow(other) }.max(96)) / 96.0;
        let size = |points: f64| (points * scale).round() as i32;
        let (mut to, room) = beside(at, screen(other, at), self.side, size(SLIM), size(LEAST.1));
        self.form = if room { "beside" } else if self.open { "over" } else { "tab" };
        if self.form == "tab" {
            if to.left > at.left { to.left = to.right - size(TAB) } else { to.right = to.left + size(TAB) }
        }
        // Right above the other window: what covers that one also covers the panel.
        let is_top = |window: Handle| unsafe { GetWindowLongPtrW(window, -20) } & 0x8 != 0;
        let go = |after: Handle, flags: u32| put(self.own, after, to, flags | QUIET | SHOW);
        if is_top(other) != is_top(self.own) { go(if is_top(other) { TOP } else { NOT_TOP }, 0); }
        let above = above(other);
        if above == self.own {
            go(std::ptr::null_mut(), KEEP_ORDER);
        } else if above.is_null() || is_top(above) && !is_top(other) {
            // The other one is in front of all. Windows lets us pass it only on this way round.
            go(TOP, 0);
            if !is_top(other) { go(NOT_TOP, 0); }
        } else {
            go(above, 0);
        }
        if std::mem::take(&mut self.hidden) { let _ = window.set_skip_taskbar(true); }
    }

    /// As it was before.
    fn let_go(&mut self, window: &Window) {
        AT.store(0, std::sync::atomic::Ordering::Relaxed);
        (self.form, self.open) = ("free", false);
        let Some((at, size)) = self.before.take() else { return };
        let _ = window.set_skip_taskbar(false);
        window.set_undecorated_shadow(true);
        window.set_min_inner_size(Some(LogicalSize::new(LEAST.0, LEAST.1)));
        window.set_outer_position(at);
        window.set_inner_size(size);
        window.set_always_on_top(self.pin);
        self.hidden = false;
        put(self.own, std::ptr::null_mut(), Rect::default(), KEEP_ORDER | KEEP_PLACE | QUIET | SHOW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect { left, top, right, bottom }
    }

    #[test]
    fn it_finds_its_place_beside_the_other_window() {
        let screen = at(0, 0, 1920, 1040);
        for (what, other, side, expected) in [
            ("room on both sides", at(400, 100, 1400, 900), Side::Auto, (at(1400, 100, 1720, 900), true)),
            ("only on the left", at(800, 100, 1800, 900), Side::Auto, (at(480, 100, 800, 900), true)),
            ("the player wants the left", at(400, 100, 1400, 900), Side::Left, (at(80, 100, 400, 900), true)),
            ("the whole screen", at(0, 0, 1920, 1040), Side::Auto, (at(1600, 0, 1920, 1040), false)),
            ("the whole screen, left", at(0, 0, 1920, 1040), Side::Left, (at(0, 0, 320, 1040), false)),
            ("half outside", at(1500, 100, 2500, 900), Side::Right, (at(1600, 100, 1920, 900), false)),
            ("too low for the panel", at(400, 900, 1400, 1000), Side::Auto, (at(1400, 720, 1720, 1040), true)),
            ("higher than the screen", at(400, -50, 1400, 1500), Side::Auto, (at(1400, 0, 1720, 1040), true)),
        ] {
            assert_eq!(beside(other, screen, side, 320, 320), expected, "{what}");
        }
        // A second screen on the left has negative places.
        assert_eq!(beside(at(-1800, 0, -700, 800), at(-1920, 0, 0, 1040), Side::Auto, 320, 320), (at(-700, 0, -380, 800), true));
    }

    #[test]
    fn the_key_goes_to_this_computer_only() {
        let file = std::env::temp_dir().join(format!("verseband-panel-{}.json", std::process::id()));
        for (text, expected) in [
            (r#"{"url":"http://127.0.0.1:2952/v1/contacts"}"#, Some(2952)),
            (r#"{"url":"http://192.0.2.1:2952/v1/contacts"}"#, None),
            (r#"{"url":"http://127.0.0.1:2952@example.invalid/"}"#, None),
            (r#"{"url":"https://127.0.0.1:2952/"}"#, None),
            ("half", None),
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(port(&file), expected, "{text}");
        }
        std::fs::remove_file(&file).unwrap();
        assert_eq!(port(&file), None);
    }

    #[test]
    fn it_reads_what_the_api_says() {
        assert_eq!(read(b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\r\n{\"version\":5}"), Ok(json!({ "version": 5 })));
        assert_eq!(read(b"HTTP/1.1 401 Unauthorized\r\n\r\n"), Err(401));
        for broken in [&b""[..], b"HTTP/1.1 200 OK\r\n", b"HTTP/1.1 200 OK\r\n\r\n{\"ver", b"\r\n\r\n"] { assert_eq!(read(broken), Err(0)) }
    }

    #[test]
    fn the_page_has_only_its_own_files() {
        let get = |path: &str| serve(&Request::builder().uri(format!("http://panel.localhost{path}")).body(Vec::new()).unwrap()).status().as_u16();
        assert_eq!(["/", "/panel.js", "/oxanium.woff2", "/ships/shapes.js", "/ships/aegis-gladius.js"].map(get), [200; 5]);
        assert_eq!(["/no.js", "/../main.rs", "/..%5Cmain.rs", "/C:/Windows/win.ini", "/.git", "/ships/no.js", "/ships/../panel.js", "/ships//panel.js", "/ships/C:panel.js"].map(get), [404; 9]);
    }
}

//! Shows everybody whom VerseSquawk receives, in a window of its own. It uses VerseSquawk's API on this
//! computer, as any other program could, and shares no code with it but the font and colours. It only
//! reads, unless the player has turned on control by other programs in VerseSquawk, see `control`.
//!
//! The page inside gets what the API says, but not the passphrase for it, and may load nothing from the network.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod api;
mod control;
mod key;

use serde::Deserialize;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, ResizeDirection, WindowBuilder};
use wry::http::{header, Request, Response};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

const FILES: &[(&str, &str, &[u8])] = &[
    ("/", "text/html; charset=utf-8", include_bytes!("page/index.html")),
    ("/board.css", "text/css; charset=utf-8", include_bytes!("page/board.css")),
    ("/all.js", "text/javascript; charset=utf-8", include_bytes!("page/all.js")),
    ("/board.js", "text/javascript; charset=utf-8", include_bytes!("page/board.js")),
    ("/demo.js", "text/javascript; charset=utf-8", include_bytes!("page/demo.js")),
    ("/themes.js", "text/javascript; charset=utf-8", include_bytes!("../../src/window/themes.js")),
    ("/oxanium.woff2", "font/woff2", include_bytes!("../../src/window/oxanium.woff2")),
];
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
/// Windows shows a page from this program under this name. It is not a real address.
const HOME: &str = if cfg!(any(windows, target_os = "android")) { "http://board.localhost/" } else { "board://localhost/" };
/// VerseSquawk has new values at most every half second, and most of them change far less often.
const EVERY: Duration = Duration::from_millis(1000);

/// What the page may ask for.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
enum Ask {
    Hello,
    /// Whose telemetry to show in full, in the shape of the game's own. None for nobody.
    Watch { id: Option<String> },
    Drag,
    Resize { edge: String },
    Minimize,
    Maximize,
    Pin { on: bool },
    /// One of the buttons for the nets, see `control`.
    Control { act: control::Act },
    Close,
}

struct Options {
    /// VerseSquawk's folder, in which it leaves the way to its API while it runs.
    home: PathBuf,
    /// Shows this many made-up contacts instead.
    demo: Option<u32>,
}

impl Options {
    fn read() -> Result<Options, String> {
        let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
        let mut o = Options { home: PathBuf::from(base).join("VerseSquawk"), demo: None };
        let mut args = std::env::args().skip(1).peekable();
        while let Some(arg) = args.next() {
            let bad = || format!("Unknown or incomplete option: {arg}. There are --home FOLDER and --demo [1 to 200].");
            match arg.as_str() {
                "--home" => o.home = args.next().ok_or_else(bad)?.into(),
                "--demo" => {
                    let count = args.next_if(|next| !next.starts_with('-')).map(|n| n.parse().ok().filter(|n| (1..=200).contains(n)).ok_or_else(bad));
                    o.demo = Some(count.transpose()?.unwrap_or(100));
                }
                _ => return Err(bad()),
            }
        }
        Ok(o)
    }
}

enum ToWindow {
    Page(Value),
    Ask(Ask),
}

fn main() {
    // VerseSquawk's update checks a new version by this.
    if std::env::args().nth(1).is_some_and(|arg| arg == "--version") {
        let _ = writeln!(std::io::stdout(), "versesquawk-board {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if std::env::args().nth(1).is_some_and(|arg| arg == "licences") {
        let _ = std::io::stdout().write_all(include_bytes!("../../src/licences.txt"));
        return;
    }
    let options = Options::read();
    let events = EventLoopBuilder::<ToWindow>::with_user_event().build();
    let screen = events.primary_monitor().map_or(LogicalSize::new(1280.0, 860.0), |screen| screen.size().to_logical(screen.scale_factor()));
    let window = WindowBuilder::new()
        .with_title("VerseSquawk Board")
        .with_window_icon(Icon::from_rgba(include_bytes!("../../src/icon/versesquawk.rgba").to_vec(), 64, 64).ok())
        .with_inner_size(LogicalSize::new(f64::min(1240.0, screen.width), f64::min(800.0, screen.height - 60.0)))
        .with_min_inner_size(LogicalSize::new(560.0, 360.0))
        .with_decorations(false)
        .with_background_color((19, 20, 22, 255))
        .build(&events)
        .expect("Windows can open a window");

    let (watch, watched) = channel();
    let (press, pressed) = channel();
    // The browser part needs a folder, and keeps nothing in it. Not in VerseSquawk's own folder: that one
    // must not exist before VerseSquawk makes it, because it then takes over an older one.
    let mut context = WebContext::new(Some(std::env::temp_dir().join("versesquawk-board")));
    let proxy = events.create_proxy();
    let page = WebViewBuilder::new_with_web_context(&mut context)
        .with_incognito(true)
        .with_devtools(false)
        .with_hotkeys_zoom(false)
        .with_background_color((19, 20, 22, 255))
        .with_custom_protocol("board".into(), |_, request| serve(&request))
        .with_navigation_handler(|url| url == HOME)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_ipc_handler(move |request: Request<String>| {
            if request.uri() == HOME {
                if let Ok(ask) = serde_json::from_str(request.body()) {
                    let _ = proxy.send_event(ToWindow::Ask(ask));
                }
            }
        })
        .with_url(HOME)
        .build(&window)
        .expect("this computer has the WebView2 runtime, as every Windows 11 has");

    let (start, home) = match options {
        Ok(Options { home, demo }) => (json!({ "is": "start", "demo": demo }), Some(home)),
        Err(why) => (json!({ "is": "start", "problem": why }), None),
    };
    let mut reader = home.map(|home| (home, watched, pressed));
    let news = events.create_proxy();
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            Event::UserEvent(ToWindow::Page(message)) => drop(page.evaluate_script(&format!("receive({message})"))),
            Event::UserEvent(ToWindow::Ask(ask)) => match ask {
                // The page is there. Only now does it make sense to read anything.
                Ask::Hello => {
                    let _ = news.send_event(ToWindow::Page(start.clone()));
                    if let Some((home, watched, pressed)) = reader.take() {
                        let (news, tell) = (news.clone(), news.clone());
                        let key = std::sync::Arc::new(key::Key::new(&home));
                        let control = control::Control::new(&home, key.clone());
                        std::thread::spawn(move || control.run(&pressed, |message| message.is_null() || tell.send_event(ToWindow::Page(message)).is_ok()));
                        std::thread::spawn(move || read(&api::Api::new(&home, key), &watched, &news));
                    }
                }
                Ask::Watch { id } => drop(watch.send(id)),
                Ask::Drag => drop(window.drag_window()),
                Ask::Resize { edge } => if let Some(edge) = direction(&edge) { drop(window.drag_resize_window(edge)) },
                Ask::Minimize => window.set_minimized(true),
                Ask::Maximize => window.set_maximized(!window.is_maximized()),
                Ask::Pin { on } => window.set_always_on_top(on),
                Ask::Control { act } => drop(press.send(act)),
                Ask::Close => *flow = ControlFlow::Exit,
            },
            _ => {}
        }
    });
}

fn direction(edge: &str) -> Option<ResizeDirection> {
    use ResizeDirection::{East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West};
    Some(match edge { "n" => North, "e" => East, "s" => South, "w" => West, "ne" => NorthEast, "nw" => NorthWest, "se" => SouthEast, "sw" => SouthWest, _ => return None })
}

/// Asks again and again who is there, and at once when the player opens a contact.
fn read(api: &api::Api, watched: &Receiver<Option<String>>, news: &EventLoopProxy<ToWindow>) {
    let mut id: Option<String> = None;
    let mut due = Instant::now();
    loop {
        let message = match api.get("contacts") {
            Ok((address, contacts)) => json!({ "is": "contacts", "address": address, "all": contacts }),
            Err(off) => json!({ "is": "off", "why": off.text() }),
        };
        if news.send_event(ToWindow::Page(message)).is_err() { return }
        due = (due + EVERY).max(Instant::now());
        loop {
            // The full telemetry of everybody is large, so the page gets that of one person only.
            if let Some(id) = &id {
                let frame = api.get("telemetry").ok().and_then(|(_, mut all)| all.get_mut(id).map(Value::take));
                if news.send_event(ToWindow::Page(json!({ "is": "frame", "id": id, "frame": frame }))).is_err() { return }
            }
            match watched.recv_timeout(due.saturating_duration_since(Instant::now())) {
                Ok(new) => id = new,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

fn serve(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let file = FILES.iter().find(|(path, ..)| *path == request.uri().path());
    let (status, kind, body) = file.map_or((404, "text/plain", &b""[..]), |(_, kind, body)| (200, *kind, *body));
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, kind)
        .header(header::CONTENT_SECURITY_POLICY, POLICY)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Cow::Borrowed(body))
        .expect("these headers are valid")
}

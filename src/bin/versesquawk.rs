//! The client as a window. The page inside only shows things and passes on what the player does.
//! What may be sent is decided here, with the same code as in the terminal.
//!
//! The page comes out of this program, not from the network, and no port is opened for it. It gets
//! names from other players, so it treats all it gets as text.
#![cfg_attr(windows, windows_subsystem = "windows")]
use serde::Deserialize;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event as Happened, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::monitor::MonitorHandle;
use tao::window::{Icon, WindowBuilder};
use tokio::sync::{mpsc, watch};
use versesquawk::ally::Sight;
use versesquawk::backup::{self, Backup};
use versesquawk::codes::{fingerprint_text, read_short, Code, Key, Server};
use versesquawk::comms::{self, Act, Controls, Den, Event};
use versesquawk::friends::{befriend, Friend, Identity};
use versesquawk::mirror::Mirror;
use versesquawk::model::{tidy, Choice, Net};
use versesquawk::knock::Secret;
use versesquawk::readout;
use versesquawk::share::{self, Entry, Orders, Plan, Trust};
use versesquawk::sighting::{attend, Ending, Game, Typed};
use versesquawk::vault::{self, Part, Profile};
use versesquawk::api::{self, Board, Local};
use versesquawk::demo::Cast;
use versesquawk::{update, FRIENDS};
use wry::http::{header, Request, Response};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};
use zeroize::Zeroizing;

/// The page, its font and its sounds.
const FILES: &[(&str, &str, &[u8])] = &[
    ("/", "text/html; charset=utf-8", include_bytes!("../window/index.html")),
    ("/console.css", "text/css; charset=utf-8", include_bytes!("../window/console.css")),
    ("/themes.js", "text/javascript; charset=utf-8", include_bytes!("../window/themes.js")),
    ("/sound.js", "text/javascript; charset=utf-8", include_bytes!("../window/sound.js")),
    ("/console.js", "text/javascript; charset=utf-8", include_bytes!("../window/console.js")),
    ("/oxanium.woff2", "font/woff2", include_bytes!("../window/oxanium.woff2")),
    ("/sounds/spinup.mp3", "audio/mpeg", include_bytes!("../window/sounds/spinup.mp3")),
    ("/sounds/charge.mp3", "audio/mpeg", include_bytes!("../window/sounds/charge.mp3")),
    ("/sounds/slam.mp3", "audio/mpeg", include_bytes!("../window/sounds/slam.mp3")),
    ("/sounds/cut.mp3", "audio/mpeg", include_bytes!("../window/sounds/cut.mp3")),
    ("/sounds/release.mp3", "audio/mpeg", include_bytes!("../window/sounds/release.mp3")),
    ("/sounds/relay.mp3", "audio/mpeg", include_bytes!("../window/sounds/relay.mp3")),
    ("/licences.txt", "text/plain; charset=utf-8", versesquawk::LICENCES.as_bytes()),
    ("/sounds/restore.mp3", "audio/mpeg", include_bytes!("../window/sounds/restore.mp3")),
    ("/sounds/relay2.mp3", "audio/mpeg", include_bytes!("../window/sounds/relay2.mp3")),
    ("/sounds/switch.mp3", "audio/mpeg", include_bytes!("../window/sounds/switch.mp3")),
    ("/sounds/here.mp3", "audio/mpeg", include_bytes!("../window/sounds/here.mp3")),
];
/// The page may load its own files and nothing else.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
/// Windows shows a page from this program under this name. It is not a real address.
const HOME: &str = if cfg!(any(windows, target_os = "android")) { "http://transponder.localhost/" } else { "transponder://localhost/" };

const CONSOLE: (f64, f64) = (440.0, 900.0);

/// The size that the page wants, or what fits on this screen above the taskbar.
fn fitting(screen: Option<MonitorHandle>, width: f64, height: f64) -> LogicalSize<f64> {
    let screen = screen.map_or(LogicalSize::new(1200.0, 1200.0), |screen| screen.size().to_logical(screen.scale_factor()));
    LogicalSize::new(width.clamp(300.0, 1400.0).min(screen.width), height.clamp(100.0, 1200.0).min(screen.height - 60.0))
}

/// What the page may ask for.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
enum Ask {
    Hello,
    Join { net: Net, server: String, code: String, callsign: String, choice: Choice },
    Trust,
    Passphrase { text: String },
    Choose { net: Net, choice: Choice },
    /// The squad for the next agreement: its code, an invite, or nothing for a new one. Whoever is in
    /// another one leaves it.
    Squad { code: String },
    /// The player agreed to these terms: the comms module may connect. Nothing about them is sent yet.
    Agree { net: Net, terms: u64 },
    /// The player held the button down to the end. Good only while the module runs with these terms.
    Transmit { net: Net, terms: u64 },
    Cut { net: Net },
    Disconnect { net: Net },
    /// Forgets what was set up for this net, or for all.
    Leave { net: Option<Net> },
    Befriend { name: String, code: String },
    Unfriend { name: String },
    /// A new code for the squad. The old one opens nothing any more.
    NewCode,
    /// Ask a member of the squad to be friends.
    Ally { id: String },
    /// A yes to the number has to name it.
    Answer { id: String, yes: bool, number: Option<String> },
    /// Takes a member out of the squad, or all who are there and do not transmit.
    Remove { id: String },
    Silent,
    /// Does not show this stranger any more, or shows all again who were muted.
    Mute { id: String },
    Unmute,
    /// Whether to show what strangers call themselves.
    Callsigns { on: bool },
    /// The player's own telemetry for other programs on this computer.
    Mirror { on: bool, actions: bool },
    /// The API for other programs on this computer, and made-up players in it.
    Api { on: bool, port: u16 },
    Demo { on: bool, cast: Option<Cast> },
    /// Opens the Board, which shows what is in the API.
    Board,
    /// The list of all telemetry is open. Only then is it read.
    Data { on: bool },
    /// The terms and the log are hidden, also at the next start.
    Fold { on: bool },
    /// No, do not bring back what was on air last. It is forgotten then.
    Forget,
    /// Asks GitHub for a newer version now, or switches asking on and off.
    Look,
    Watch { on: bool },
    /// The answer to what the program said about an update.
    Update { yes: bool },
    Backup { password: String },
    Restore { data: String, password: String },
    Drag,
    Minimize,
    Close,
    Pin { on: bool },
    Size { width: f64, height: f64 },
}

/// What comes to the desk: from the page, and from the modules that run.
enum Job {
    Ask(Ask),
    Friend { net: Net, terms: u64, friend: Friend },
    /// With the place in the squad, if it is still there, and whether the module was in one at all.
    Ended { net: Net, end: Result<String, String>, den: Option<Den>, been: bool },
    /// A transmission has begun: this is what the next start offers.
    OnAir,
    /// A place in a squad that nobody wanted any more is given up.
    GaveUp,
}

enum ToWindow {
    Page(Value),
    Ask(Ask),
    /// All modules have disconnected, so the window can go.
    Ended,
    /// The new version is in its place: this one closes, and the new one starts.
    Renew(PathBuf),
}

#[derive(Default)]
struct Options {
    game: Option<PathBuf>,
    game_port: Option<u16>,
    api_port: Option<u16>,
    no_api: bool,
    mirror_port: Option<u16>,
    no_update_check: bool,
    home: Option<PathBuf>,
}

impl Options {
    fn read() -> Result<Options, String> {
        let mut o = Options::default();
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let bad = || format!("Unknown or incomplete option: {}", tidy(&arg, 40));
            let mut value = || args.next().ok_or_else(bad);
            match arg.as_str() {
                "--game" => o.game = Some(value()?.into()),
                "--game-port" => o.game_port = Some(value()?.parse().map_err(|_| bad())?),
                "--api-port" => o.api_port = Some(value()?.parse().map_err(|_| bad())?),
                "--no-api" => o.no_api = true,
                "--mirror-port" => o.mirror_port = Some(value()?.parse().map_err(|_| bad())?),
                "--no-update-check" => o.no_update_check = true,
                "--home" => o.home = Some(value()?.into()),
                _ => return Err(bad()),
            }
        }
        Ok(o)
    }
}

/// The orders for each net.
type Posts = Arc<[watch::Sender<Orders>; 3]>;

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

fn main() {
    if std::env::args().nth(1).is_some_and(|arg| arg == "--version") {
        return update::say_version("versesquawk");
    }
    let options = Options::read();
    let home = match &options {
        Ok(Options { home: Some(home), .. }) => Ok(home.clone()),
        _ => vault::home("VerseSquawk", "Transponder"),
    };
    let events = EventLoopBuilder::<ToWindow>::with_user_event().build();
    let size = fitting(events.primary_monitor(), CONSOLE.0, CONSOLE.1);
    let window = WindowBuilder::new()
        .with_title("VerseSquawk")
        .with_window_icon(Icon::from_rgba(include_bytes!("../icon/versesquawk.rgba").to_vec(), 64, 64).ok())
        .with_inner_size(size)
        .with_resizable(false)
        .with_decorations(false)
        .with_background_color((19, 20, 22, 255))
        .build(&events)
        .expect("Windows can open a window");

    let (asks, inbox) = channel();
    let orders: Posts = Arc::new(Net::ALL.map(|_| watch::channel(Orders::default()).0));
    // The browser part needs a folder. Nothing personal is in it: the page stores nothing, and it is "incognito".
    let mut context = WebContext::new(home.as_ref().ok().map(|home| home.join("window")));
    let proxy = events.create_proxy();
    let page = WebViewBuilder::new_with_web_context(&mut context)
        .with_incognito(true)
        .with_devtools(false)
        .with_autoplay(true)
        .with_hotkeys_zoom(false)
        .with_background_color((19, 20, 22, 255))
        .with_custom_protocol("transponder".into(), |_, request| serve(&request))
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

    let own_home = matches!(&options, Ok(Options { home: Some(_), .. }));
    let (back, folder) = (events.create_proxy(), home.clone());
    let updates = Updates::start(home.as_ref().ok().map(|home| home.join("updates")), !matches!(&options, Ok(Options { no_update_check: false, .. })), events.create_proxy());
    let mut renewed: Option<PathBuf> = None;
    let desk = Desk::new(options, home, events.create_proxy(), orders.clone(), asks.clone());
    std::thread::spawn(move || desk.work(inbox));

    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        // Closing ends the sharing first, so that the others forget the player at once.
        let close = |flow: &mut ControlFlow| {
            CLOSING.store(true, Ordering::SeqCst);
            orders.iter().for_each(|orders| { orders.send_modify(|orders| orders.disconnect(u64::MAX)); });
            window.set_visible(false);
            // A place in a squad may still be kept.
            let _ = asks.send(Job::Ask(Ask::Leave { net: None }));
            if RUNS.load(Ordering::SeqCst) == 0 {
                *flow = ControlFlow::Exit;
            }
        };
        let change = |net: Net| { orders[net as usize].send_modify(|orders| orders.change(ISSUED.load(Ordering::SeqCst))); };
        let off = |net: Net| { orders[net as usize].send_modify(|orders| orders.disconnect(ISSUED.load(Ordering::SeqCst))); };
        match event {
            Happened::WindowEvent { event: WindowEvent::CloseRequested, .. } => close(flow),
            Happened::UserEvent(ToWindow::Ended) => *flow = ControlFlow::Exit,
            Happened::UserEvent(ToWindow::Renew(program)) => { renewed = Some(program); close(flow) }
            Happened::LoopDestroyed => if let Some(program) = renewed.take() {
                let _ = std::process::Command::new(program).args(std::env::args_os().skip(1)).spawn();
            },
            Happened::UserEvent(ToWindow::Page(message)) => {
                let _ = page.evaluate_script(&format!("receive({message})"));
            }
            Happened::UserEvent(ToWindow::Ask(ask)) => match ask {
                Ask::Close => close(flow),
                Ask::Drag => drop(window.drag_window()),
                Ask::Minimize => window.set_minimized(true),
                Ask::Pin { on } => window.set_always_on_top(on),
                Ask::Size { width, height } => window.set_inner_size(fitting(window.current_monitor(), width, height)),
                // Orders do not go through the queue: the desk is busy while the module runs.
                Ask::Transmit { net, terms } => if terms != 0 && terms == RUNNING[net as usize].load(Ordering::SeqCst) {
                    orders[net as usize].send_modify(|orders| orders.transmit(terms));
                },
                Ask::Cut { net } => { orders[net as usize].send_modify(Orders::cut); }
                Ask::NewCode => act(Act::NewCode),
                Ask::Ally { id } => if let Some(id) = member(&id) { act(Act::Ally(id)) },
                Ask::Answer { id, yes, number } => if let Some(id) = member(&id) { act(Act::Answer(id, yes, number)) },
                Ask::Remove { id } => if let Some(id) = member(&id) { act(Act::Remove(id)) },
                Ask::Silent => act(Act::RemoveSilent),
                // Not through the queue either: it changes nothing, so the module can go on.
                Ask::Backup { password } => {
                    let (page, home, own) = (back.clone(), folder.clone(), own_home);
                    std::thread::spawn(move || {
                        let done = home.and_then(|home| write_backup(&home, own, &Zeroizing::new(password)));
                        let (text, failed) = match done { Ok(file) => (format!("Written to {}", file.display()), false), Err(why) => (why, true) };
                        let _ = page.send_event(ToWindow::Page(json!({ "is": "backup", "text": text, "failed": failed })));
                    });
                }
                Ask::Disconnect { net } => off(net),
                Ask::Look => updates.ask(Wish::Look),
                Ask::Watch { on } => updates.ask(Wish::Watch(on)),
                Ask::Update { yes } => updates.ask(if yes { Wish::Yes } else { Wish::No }),
                other => {
                    if matches!(other, Ask::Hello) { updates.ask(Wish::Show) }
                    // Whatever changes the setup of a net ends what was agreed to for it before.
                    match &other {
                        Ask::Join { net, .. } | Ask::Leave { net: Some(net) } => off(*net),
                        Ask::Choose { net, .. } => change(*net),
                        Ask::Squad { .. } => off(Net::Tacnet),
                        Ask::Leave { net: None } | Ask::Restore { .. } => Net::ALL.into_iter().for_each(off),
                        _ => {}
                    }
                    let _ = asks.send(Job::Ask(other));
                }
            },
            _ => {}
        }
    });
}

/// What the player wants of the updates.
enum Wish {
    Show,
    Look,
    Watch(bool),
    Yes,
    No,
}

/// Looks for newer versions, and gets one if the player wants it. Never without a click.
struct Updates {
    wishes: Sender<Wish>,
    cancel: Arc<AtomicBool>,
}

/// Between two questions to GitHub.
const AGAIN: Duration = Duration::from_secs(15 * 60);

/// What is on the screen about updates.
enum News {
    None,
    Out(String),
    Ready(update::Package),
    Failed(String, String),
}

impl Updates {
    /// `file` keeps whether the player wants it. `never` is for this start only.
    fn start(file: Option<PathBuf>, never: bool, page: EventLoopProxy<ToWindow>) -> Updates {
        let (wishes, inbox) = channel();
        let again = wishes.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let called_off = cancel.clone();
        std::thread::spawn(move || {
            let mut watch = file.as_ref().is_none_or(|file| std::fs::read_to_string(file).map_or(true, |text| text.trim() != "off"));
            let (mut news, mut note, mut next) = (News::None, String::new(), std::time::Instant::now());
            let show = |news: &News, note: &str, watch: bool| {
                let (text, yes, no) = match news {
                    News::None => (String::new(), "", ""),
                    News::Out(version) => (format!("VerseSquawk {version} is out."), "Update now", "Download page"),
                    News::Ready(package) => (format!("Version {} is ready. It disconnects you and starts again.", package.version), "Install", "Not now"),
                    News::Failed(_, why) => (why.clone(), "Try again", "Download page"),
                };
                let _ = page.send_event(ToWindow::Page(json!({ "is": "update", "text": text, "yes": yes, "no": no, "watch": watch, "note": note, "mine": update::MINE })));
            };
            loop {
                let wait = if watch && !never { next.saturating_duration_since(std::time::Instant::now()) } else { AGAIN };
                let wish = match inbox.recv_timeout(wait) {
                    Ok(wish) => wish,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        next = std::time::Instant::now() + AGAIN;
                        if !watch || never || matches!(news, News::Ready(_)) { continue }
                        if let Ok(Some(version)) = update::look() { news = News::Out(version) }
                        show(&news, &note, watch);
                        continue;
                    }
                    Err(_) => return,
                };
                note.clear();
                match (wish, std::mem::replace(&mut news, News::None)) {
                    (Wish::Show, before) => news = before,
                    (Wish::Watch(on), before) => {
                        (watch, next, news) = (on, std::time::Instant::now(), before);
                        if !on && matches!(news, News::Out(_)) { news = News::None }
                        if let Some(file) = &file {
                            if let Err(why) = std::fs::write(file, if on { "on" } else { "off" }) { note = format!("This cannot be saved: {why}") }
                        }
                    }
                    (Wish::Look, News::Ready(package)) => news = News::Ready(package),
                    (Wish::Look, _) => match update::look() {
                        Ok(Some(version)) => news = News::Out(version),
                        Ok(None) => note = "This is the newest version.".into(),
                        Err(why) => note = why,
                    },
                    (Wish::Yes, News::Out(version) | News::Failed(version, _)) => {
                        called_off.store(false, Ordering::SeqCst);
                        let doing = |percent: u64| { let _ = page.send_event(ToWindow::Page(json!({ "is": "update", "text": format!("Downloading version {version}: {percent} %"), "yes": "", "no": "Cancel", "watch": watch, "note": "", "mine": update::MINE }))); };
                        doing(0);
                        let mut shown = 0;
                        match update::prepare("versesquawk", &version, &called_off, |percent| if percent != shown { shown = percent; doing(percent) }) {
                            // Who is on a net decides when to leave it.
                            Ok(package) if RUNS.load(Ordering::SeqCst) > 0 => news = News::Ready(package),
                            Ok(package) => news = put_in_place(package, &page),
                            Err(why) if why == update::CANCELLED => (news, note) = (News::Out(version), why),
                            Err(why) => news = News::Failed(version, why),
                        }
                        // What was clicked in the meantime was about the download.
                        let switched: Vec<Wish> = inbox.try_iter().filter(|wish| matches!(wish, Wish::Watch(_))).collect();
                        switched.into_iter().for_each(|wish| drop(again.send(wish)));
                    }
                    (Wish::Yes, News::Ready(package)) => news = put_in_place(package, &page),
                    (Wish::No, News::Ready(package)) => { package.forget(); note = "Not installed.".into() }
                    (Wish::No, before @ (News::Out(_) | News::Failed(..))) => { open_page(); news = before }
                    (_, News::None) => {}
                }
                show(&news, &note, watch);
            }
        });
        Updates { wishes, cancel }
    }

    fn ask(&self, wish: Wish) {
        if matches!(wish, Wish::No) { self.cancel.store(true, Ordering::SeqCst) }
        let _ = self.wishes.send(wish);
    }
}

fn put_in_place(package: update::Package, page: &EventLoopProxy<ToWindow>) -> News {
    let version = package.version.clone();
    match package.install() {
        Ok(program) => { let _ = page.send_event(ToWindow::Renew(program)); News::None }
        Err(why) => News::Failed(version, why),
    }
}

/// The download page in the player's browser. The address is always ours.
fn open_page() {
    let program = if cfg!(windows) { ("rundll32", &["url.dll,FileProtocolHandler", update::PAGE][..]) } else { ("xdg-open", &[update::PAGE][..]) };
    let _ = std::process::Command::new(program.0).args(program.1).spawn();
}

/// Hands it to the module, if one runs.
fn act(act: Act) {
    if let Some(acts) = &*lock(&ACTS) {
        let _ = acts.send(act);
    }
}

fn member(id: &str) -> Option<Key> {
    data_encoding::BASE64URL_NOPAD.decode(id.as_bytes()).ok()?.try_into().ok()
}

/// Writes the backup to the documents, or with --home to that folder. Never over another file.
fn write_backup(home: &Path, own: bool, password: &str) -> Result<PathBuf, String> {
    let profile: Profile = vault::load(&home.join("profile"))?.ok_or("There is nothing to back up yet.")?;
    let secret = profile.secret.filter(|_| FRIENDS).ok_or("This build has no friends.")?;
    let bytes = backup::write(&Backup { secret, friends: profile.friends.clone() }, password)?;
    let user = std::env::var_os("USERPROFILE").map(PathBuf::from).filter(|_| !own);
    let folder = user.map(|user| Some(user.join("Documents")).filter(|documents| documents.is_dir()).unwrap_or(user)).unwrap_or_else(|| home.into());
    let file = (1..1000).map(|n| folder.join(format!("versesquawk-friends-{n}.backup"))).find(|file| !file.exists()).ok_or("There are too many backups already.")?;
    vault::write_private(&file, &bytes).map_err(|e| format!("{} cannot be written: {e}", file.display()))?;
    Ok(file)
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

/// The number of the newest terms. Every set of terms has its own, and is good for one connection.
/// "Disconnect" ends everything up to this number, also an agreement that is still on its way.
static ISSUED: AtomicU64 = AtomicU64::new(0);
/// The terms with which the module of each net is connected. An order to transmit counts only for
/// these, so none can wait for the player to agree.
static RUNNING: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// How many modules run or are about to, or have left a place in a squad to be given up, and whether the window waits for them to close.
static RUNS: AtomicUsize = AtomicUsize::new(0);
static CLOSING: AtomicBool = AtomicBool::new(false);
/// To the module in the squad.
static ACTS: Mutex<Option<mpsc::UnboundedSender<Act>>> = Mutex::new(None);

/// What the thread that watches the game needs.
#[derive(Default)]
struct Watched {
    game: Option<watch::Receiver<Game>>,
    plans: [Option<Plan>; 3],
    mirror: Option<Mirror>,
    /// Whether the player looks at the list of all telemetry.
    data: bool,
}

/// What the player set up for one net.
#[derive(Default)]
struct Seat {
    plan: Option<Plan>,
    /// The terms that are on the screen, if they can still be agreed to.
    open: Option<u64>,
    /// The terms with which its module runs.
    running: Option<u64>,
    /// Set up anew while the old module still ends, so it does not go back to the old squad.
    fresh: bool,
    /// The place in the squad, between two modules.
    den: Option<(Server, Den)>,
    /// Offered at the start, as it was on air last. One hold agrees to all of these.
    recall: bool,
}

/// Does what the page asks for, one thing after the other.
struct Desk {
    options: Options,
    broken: Option<String>,
    home: PathBuf,
    profile: Profile,
    page: EventLoopProxy<ToWindow>,
    orders: Posts,
    /// To this desk, for the modules.
    jobs: Sender<Job>,
    watched: Arc<Mutex<Watched>>,
    seats: [Seat; 3],
    /// The net that is being set up.
    joining: Net,
    /// The passphrase, if the player had to type it.
    typed: Typed,
    /// Who is there, from all nets, and the page and API for this computer while one runs.
    board: Board,
    local: Option<Local>,
    friends: watch::Sender<Vec<Friend>>,
}

impl Desk {
    fn new(options: Result<Options, String>, home: Result<PathBuf, String>, page: EventLoopProxy<ToWindow>, orders: Posts, jobs: Sender<Job>) -> Desk {
        let mut broken = None;
        let options = options.unwrap_or_else(|why| { broken = Some(why); Options::default() });
        let home = home.unwrap_or_else(|why| { broken = Some(why); PathBuf::new() });
        let mut profile = Profile::default();
        if broken.is_none() {
            let file = home.join("profile");
            match vault::load(&file) {
                Ok(Some(known)) => profile = known,
                Ok(None) => broken = vault::save(&file, &profile).err(),
                Err(why) => broken = Some(why),
            }
        }
        let friends = watch::channel(profile.friends.clone()).0;
        Desk { options, broken, home, profile, page, orders, jobs, watched: Arc::default(), seats: Default::default(), joining: Net::default(), typed: Arc::default(), board: Board::default(), local: None, friends }
    }

    fn say(&self, message: Value) {
        let _ = self.page.send_event(ToWindow::Page(message));
    }

    fn work(mut self, inbox: Receiver<Job>) {
        std::thread::spawn({
            let (watched, page) = (self.watched.clone(), self.page.clone());
            move || watch_game(&watched, &page)
        });
        for job in inbox {
            let ask = match job {
                Job::Ask(ask) => ask,
                Job::Friend { net, terms, friend } => { self.new_friend(net, terms, friend); continue }
                Job::Ended { net, end, den, been } => { self.ended(net, end, den, been); continue }
                Job::OnAir => { self.remember(); continue }
                Job::GaveUp => { self.rested(); continue }
            };
            let mut net = self.joining;
            let result = match (&self.broken, ask) {
                (_, Ask::Hello) => { self.hello(); Ok(()) }
                (Some(why), _) => Err(why.clone()),
                (_, Ask::Join { net: to, server, code, callsign, choice }) => { net = to; self.join(net, &server, &code, &callsign, choice) }
                (_, Ask::Trust) => self.trusted(),
                (_, Ask::Passphrase { text }) => { self.passphrase(Zeroizing::new(text)); Ok(()) }
                (_, Ask::Data { on }) => { lock(&self.watched).data = on; Ok(()) }
                (_, Ask::Forget) => { self.forget(); Ok(()) }
                (_, Ask::Mute { id }) => { if let Some(id) = member(&id) { self.board.mute(id) } Ok(()) }
                (_, Ask::Unmute) => { self.board.unmute(); Ok(()) }
                (_, Ask::Callsigns { on }) => { self.callsigns(on); Ok(()) }
                (_, Ask::Fold { on }) => { self.fold(on); Ok(()) }
                (_, Ask::Choose { net: of, choice }) => { net = of; self.choose(net, choice) }
                (_, Ask::Squad { code }) => { net = Net::Tacnet; self.squad(&code) }
                (_, Ask::Agree { net, terms }) => { self.agree(net, terms); Ok(()) }
                (_, Ask::Leave { net }) => { self.leave(net); Ok(()) }
                (_, Ask::Mirror { on, actions }) => { self.mirror(on, actions); Ok(()) }
                (_, Ask::Api { on, port }) => { self.set_api(on, port); Ok(()) }
                (_, Ask::Demo { on, cast }) => { self.demo(on.then(|| cast.unwrap_or_default())); Ok(()) }
                (_, Ask::Board) => { self.open_board(); Ok(()) }
                (_, Ask::Befriend { name, code }) => { self.befriend(&name, &code); Ok(()) }
                (_, Ask::Unfriend { name }) => { self.unfriend(&name); Ok(()) }
                (_, Ask::Restore { data, password }) => { self.restore(&data, &Zeroizing::new(password)); Ok(()) }
                _ => Ok(()),
            };
            if let Err(why) = result {
                self.leave(Some(net));
                self.say(json!({ "is": "error", "net": net, "text": why }));
            }
        }
    }

    fn hello(&mut self) {
        self.board.hide_callsigns(self.profile.no_callsigns);
        let nets: Vec<Value> = Net::ALL.iter().map(|net| json!({ "id": net, "name": net.name(), "meaning": net.meaning().join(" ") })).collect();
        let recall = self.recall();
        let servers: Vec<&String> = self.profile.servers.keys().collect();
        self.say(json!({ "is": "start", "nets": nets, "servers": servers, "last": self.profile.last, "folded": self.profile.folded, "nocallsigns": self.profile.no_callsigns, "problem": self.broken, "recall": recall }));
        self.show_friends(None);
        self.show_mirror(None);
        self.show_api(None);
        for net in Net::ALL { if self.seats[net as usize].recall { let _ = self.offer(net); } }
    }

    /// Sets up what was on air last, for the player to agree to. Nothing connects by that.
    fn recall(&mut self) -> Vec<Value> {
        let parts = self.profile.recall.clone();
        parts.into_iter().filter_map(|part| {
            let seat = &mut self.seats[part.net as usize];
            if seat.plan.is_some() || seat.running.is_some() { return None }
            let plan = Plan::new(part.net, self.profile.server(&part.server)?, Entry::New, part.callsign, part.choice, &self.profile).ok()?;
            (seat.plan, seat.recall) = (Some(plan), true);
            self.joining = part.net;
            Some(json!({ "net": part.net, "live": part.live, "choice": part.choice }))
        }).collect()
    }

    /// Keeps which nets are up and on air now, and with what.
    fn remember(&mut self) {
        let parts: Vec<Part> = Net::ALL.into_iter().filter_map(|net| {
            let (seat, live) = (&self.seats[net as usize], self.orders[net as usize].borrow().is_sending());
            let plan = seat.plan.as_ref().filter(|_| seat.running.is_some())?;
            Some(Part { net, server: plan.server.address.clone(), callsign: plan.callsign.clone(), choice: plan.choice, live })
        }).collect();
        if parts != self.profile.recall { self.recalled(parts) }
    }

    fn recalled(&mut self, parts: Vec<Part>) {
        self.profile.recall = parts;
        let _ = vault::save(&self.home.join("profile"), &self.profile); // without it, the next start only offers nothing
    }

    fn forget(&mut self) {
        self.leave(None);
        self.recalled(Vec::new());
    }

    /// It is off at every start, and works without any net.
    fn mirror(&mut self, on: bool, actions: bool) {
        let mut watched = lock(&self.watched);
        let mut problem = None;
        match (&watched.mirror, on) {
            (_, false) => watched.mirror = None,
            (Some(mirror), true) => mirror.allow_actions(actions),
            (None, true) => {
                let (port, folder, typed) = (self.options.game_port, self.options.game.clone(), self.typed.clone());
                let find = move || share::source(port, folder.as_deref()).ok().or_else(|| lock(&typed).clone());
                match Mirror::open(self.options.mirror_port, actions, Box::new(find)) {
                    Ok(mirror) => watched.mirror = Some(mirror),
                    Err(why) => problem = Some(why),
                }
            }
        }
        drop(watched);
        self.show_mirror(problem);
    }

    fn show_mirror(&self, problem: Option<String>) {
        let port = self.options.mirror_port.unwrap_or(versesquawk::mirror::PORT);
        self.say(json!({ "is": "mirror", "on": lock(&self.watched).mirror.is_some(), "port": port, "problem": problem }));
    }

    /// The port of the API, or None if it is off. An option at the start counts more than what is saved.
    fn api_port(&self) -> Option<u16> {
        let saved = &self.profile.api;
        let on = !self.options.no_api && (self.options.api_port.is_some() || !saved.off);
        on.then(|| self.options.api_port.or(saved.port).unwrap_or(api::PORT))
    }

    /// Another port, or no API at all. It counts at once and is kept.
    fn set_api(&mut self, on: bool, port: u16) {
        let mut problem = None;
        let (before, open) = (self.api_port(), self.local.is_some());
        if on && before != Some(port) {
            // Only a port that can be opened is taken over. What runs goes on until then.
            match api::open_door(Some(port)) {
                Ok(door) if open => {
                    self.local = None;
                    match api::open(&self.home.join("api.json"), door, self.board.clone()) { Ok(local) => self.local = Some(local), Err(why) => problem = Some(why) }
                }
                Ok(_) => {}
                Err(why) => problem = Some(why.lines().next().unwrap_or_default().to_string()),
            }
        }
        if problem.is_none() {
            (self.options.no_api, self.options.api_port) = (false, None);
            (self.profile.api.off, self.profile.api.port) = (!on, Some(port).filter(|port| *port != api::PORT));
            if !on { self.local = None; self.board.demo(None, Instant::now()) }
            problem = vault::save(&self.home.join("profile"), &self.profile).err();
            if on && self.local.is_none() && self.seats.iter().any(|seat| seat.running.is_some()) { problem = self.open_local().err().or(problem) }
        }
        self.show_api(problem);
        if before != self.api_port() {
            for net in Net::ALL { let _ = self.offer(net); } // the terms name the port
        }
    }

    /// It needs no net and no server, and is off at every start.
    fn demo(&mut self, cast: Option<Cast>) {
        self.board.demo(cast, Instant::now());
        let problem = match cast {
            Some(_) if self.api_port().is_none() => Some("Switch the API on first.".into()),
            Some(_) => self.open_local().err(),
            None => None,
        };
        if problem.is_some() { self.board.demo(None, Instant::now()) }
        self.rest_local();
        self.show_api(problem);
    }

    /// It is a program of its own beside this one, and reads the API like any other.
    fn open_board(&self) {
        let own = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("versesquawk-board.exe")));
        let built = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/board/target/debug/versesquawk-board.exe"));
        let program = own.filter(|exe| exe.is_file()).or_else(|| Some(built).filter(|exe| cfg!(debug_assertions) && exe.is_file()));
        let problem = match program.map(|exe| std::process::Command::new(exe).arg("--home").arg(&self.home).spawn()) {
            Some(Ok(_)) => return,
            Some(Err(why)) => format!("The Board could not be started: {why}"),
            None => "versesquawk-board.exe is not in the folder of VerseSquawk. It is in the same download.".into(),
        };
        self.show_api(Some(problem));
    }

    /// The API closes with the last net, unless the demo needs it.
    fn rest_local(&mut self) {
        if !self.board.has_demo() && self.seats.iter().all(|seat| seat.running.is_none()) { self.local = None }
    }

    /// The page gets to know where the password is, and not the password.
    fn show_api(&self, problem: Option<String>) {
        let port = self.api_port();
        let set = self.options.api_port.or(self.profile.api.port).unwrap_or(api::PORT);
        self.say(json!({ "is": "api", "on": port.is_some(), "port": port.unwrap_or(set), "usual": api::PORT, "open": self.local.is_some(), "demo": self.board.has_demo(), "file": self.home.join("api.json").display().to_string(), "problem": problem }));
    }

    fn callsigns(&mut self, on: bool) {
        self.board.hide_callsigns(!on);
        self.profile.no_callsigns = !on;
        let _ = vault::save(&self.home.join("profile"), &self.profile);
    }

    fn fold(&mut self, on: bool) {
        self.profile.folded = on;
        let _ = vault::save(&self.home.join("profile"), &self.profile); // it is no harm if this is forgotten
    }

    fn me(&self) -> Option<Identity> {
        self.profile.secret.filter(|_| FRIENDS).map(Identity::new)
    }

    fn show_friends(&self, problem: Option<String>) {
        self.say(friends(&self.profile, problem));
    }

    fn befriend(&mut self, name: &str, code: &str) {
        let Some(me) = self.me() else { return };
        let mut friends = self.profile.friends.clone();
        let done = befriend(&me, &mut friends, name, code);
        self.keep_friends(friends, done.err());
    }

    fn unfriend(&mut self, name: &str) {
        let mut friends = self.profile.friends.clone();
        friends.retain(|friend| friend.name != name);
        self.keep_friends(friends, None);
    }

    fn keep_friends(&mut self, friends: Vec<Friend>, problem: Option<String>) {
        let mut problem = problem;
        if problem.is_none() {
            let old = std::mem::replace(&mut self.profile.friends, friends);
            if let Err(why) = vault::save(&self.home.join("profile"), &self.profile) {
                self.profile.friends = old;
                problem = Some(why);
            }
        }
        self.tell_friends();
        self.show_friends(problem);
        // It needs at least one. Terms that the player reads already stay as they are.
        let seat = &mut self.seats[Net::Iff as usize];
        if self.profile.friends.is_empty() { seat.open = None } else if seat.open.is_none() { let _ = self.offer(Net::Iff); }
    }

    /// The modules that run go on with the new list. Without friends there is nobody on the IFF net.
    fn tell_friends(&self) {
        self.friends.send_replace(self.profile.friends.clone());
        if self.profile.friends.is_empty() {
            self.orders[Net::Iff as usize].send_modify(|orders| orders.disconnect(ISSUED.load(Ordering::SeqCst)));
        }
    }

    /// Both have compared the number, on the Tacnet.
    fn new_friend(&mut self, net: Net, terms: u64, friend: Friend) {
        if self.seats[net as usize].running != Some(terms) { return }
        let mut friends = self.profile.friends.clone();
        friends.retain(|known| known.id != friend.id && known.name != friend.name);
        friends.push(friend);
        self.keep_friends(friends, None);
    }

    fn restore(&mut self, data: &str, password: &str) {
        let file = data_encoding::BASE64.decode(data.as_bytes()).map_err(|_| "This is not a backup of this program.".to_string());
        let result = file.and_then(|file| backup::read(&file, password)).and_then(|backup| {
            let mut new = self.profile.clone();
            (new.secret, new.friends) = (Some(backup.secret).filter(|_| FRIENDS), backup.friends.clone());
            vault::save(&self.home.join("profile"), &new)?;
            self.leave(None);
            self.profile = new;
            Ok(())
        });
        let (text, failed) = match result {
            Ok(()) => (format!("Restored: your id and {} friends.", self.profile.friends.len()), false),
            Err(why) => (why, true),
        };
        self.say(json!({ "is": "backup", "text": text, "failed": failed }));
        self.tell_friends();
        self.show_friends(None);
    }

    /// Forgets what was set up. Without any net, this also ends the connection to the game.
    fn leave(&mut self, net: Option<Net>) {
        let mut watched = lock(&self.watched);
        for net in Net::ALL.into_iter().filter(|of| net.is_none_or(|net| net == *of)) {
            let seat = &mut self.seats[net as usize];
            (seat.plan, seat.open, seat.fresh, seat.recall) = (None, None, true, false);
            watched.plans[net as usize] = None;
            if let Some((server, den)) = seat.den.take() { give_up(server, den, &self.jobs) }
        }
        drop(watched);
        self.rest();
    }

    /// Nothing is set up and nothing runs: then the game is left alone, too.
    fn rest(&self) {
        if self.seats.iter().all(|seat| seat.plan.is_none() && seat.running.is_none()) {
            lock(&self.watched).game = None;
        }
    }

    /// `at` is the address of a server that the player trusts, a server code, or an invite, which has its own.
    fn join(&mut self, net: Net, at: &str, code: &str, callsign: &str, choice: Choice) -> Result<(), String> {
        self.leave(Some(net));
        self.joining = net;
        // An invite can stand where the server is asked for.
        let (at, code) = match (net, code.trim(), Code::read(at.trim())) {
            (Net::Tacnet, "", Ok(Code::Invite(..))) => ("", at.trim()),
            (_, code, _) => (at.trim(), code),
        };
        let server = |profile: &Profile| match profile.server(at) {
            Some(server) => Ok(server),
            None if at.is_empty() => Err("Choose a server, or paste the code of one.".to_string()),
            None => match Code::read(at)? { Code::Server(server) | Code::Invite(server, ..) => Ok(server), _ => Err("This is not a server code. One starts with tps.".into()) },
        };
        let (server, entry) = match (net, code) {
            (Net::Iff | Net::Stations, _) | (_, "") => (server(&self.profile)?, Entry::New),
            (_, code) => match read_short(code) {
                Some((squad, secret)) => (server(&self.profile)?, Entry::Code { squad, secret: Secret::Short(secret) }),
                None => match Code::read(code).map_err(|why| if code.contains('.') { why } else { "A squad's code has nine letters and digits, such as K7M2Q-83TF.".into() })? {
                    Code::Invite(server, squad, secret) => (server, Entry::Code { squad, secret: Secret::Long(secret) }),
                    Code::Server(server) => (server, Entry::New),
                    Code::Friend(_) => return Err("This is a friend code. Add it under Friends.".into()),
                },
            },
        };
        let known = share::trust(&self.profile, &server)?;
        // An old code of a server that has become private since then does not make us lose the pass.
        let server = Server { pass: server.pass.or_else(|| self.profile.server(&server.address)?.pass), ..server };
        self.seats[net as usize].plan = Some(Plan::new(net, server.clone(), entry, callsign.to_string(), choice, &self.profile)?);
        match known {
            Trust::Known => self.trusted(),
            Trust::New => {
                self.say(json!({ "is": "trust", "address": server.address, "fingerprint": fingerprint_text(&server.fingerprint) }));
                Ok(())
            }
        }
    }

    /// Another squad, on the page of the Tacnet. The player has to agree to it like to every other one.
    fn squad(&mut self, code: &str) -> Result<(), String> {
        let Some(plan) = self.seats[Net::Tacnet as usize].plan.clone() else { return Ok(()) };
        let code = code.trim();
        let entry = match (read_short(code), code) {
            (_, "") => Ok(Entry::New),
            (Some((squad, secret)), _) => Ok(Entry::Code { squad, secret: Secret::Short(secret) }),
            _ if !code.contains('.') => Err("A squad code has nine letters and digits, such as K7M2Q-83TF.".to_string()),
            _ => match Code::read(code) {
                Ok(Code::Invite(server, ..)) if server != plan.server => return self.join(Net::Tacnet, "", code, &plan.callsign, plan.choice),
                Ok(Code::Invite(_, squad, secret)) => Ok(Entry::Code { squad, secret: Secret::Long(secret) }),
                Ok(_) => Err("This is no invite to a squad.".into()),
                Err(why) => Err(why),
            },
        };
        let entry = entry.unwrap_or_else(|why| { self.say(json!({ "is": "squad", "net": Net::Tacnet, "problem": why })); Entry::New });
        let seat = &mut self.seats[Net::Tacnet as usize];
        if let Some(plan) = &mut seat.plan { plan.entry = entry }
        seat.fresh = true;
        if let Some((server, den)) = seat.den.take() { give_up(server, den, &self.jobs) }
        self.offer(Net::Tacnet)
    }

    /// The player looked at the certificate and trusts the server.
    fn trusted(&mut self) -> Result<(), String> {
        let Some(Plan { server, .. }) = &self.seats[self.joining as usize].plan else { return Ok(()) };
        if self.profile.server(&server.address).as_ref() != Some(server) || self.profile.last.as_ref() != Some(&server.address) {
            self.profile.trust(server);
            vault::save(&self.home.join("profile"), &self.profile)?;
        }
        self.offer(self.joining)
    }

    /// Whoever waits for the game tries it at the next opportunity.
    fn passphrase(&mut self, text: Zeroizing<String>) {
        let source = share::typed(self.options.game_port, self.options.game.as_deref(), Zeroizing::new(text.trim().to_string()));
        *lock(&self.typed) = Some(source);
    }

    /// Another choice for a net. If it was not set up yet, it takes server and callsign of another.
    fn choose(&mut self, net: Net, choice: Choice) -> Result<(), String> {
        let other = self.seats[self.joining as usize].plan.clone().or_else(|| self.seats.iter().find_map(|seat| seat.plan.clone()));
        let seat = &mut self.seats[net as usize];
        seat.recall = false;
        let result = match (&mut seat.plan, other) {
            (Some(plan), _) => plan.choose(net, choice, &self.profile),
            (None, Some(other)) => Plan::new(net, other.server, Entry::New, other.callsign, choice, &self.profile).map(|plan| seat.plan = Some(plan)),
            _ => return Ok(()),
        };
        if let Err(why) = result {
            self.say(json!({ "is": "refused", "net": net, "text": why })); // the plan is as it was
        }
        self.offer(net)
    }

    /// Shows the terms for the next connection. Earlier ones cannot be agreed to any more. The game does not
    /// have to run for it: whoever is connected waits for it.
    fn offer(&mut self, net: Net) -> Result<(), String> {
        let api = self.api_port();
        let seat = &mut self.seats[net as usize];
        seat.open = None;
        // While its module still ends, this waits for `ended`.
        let (Some(plan), None) = (&seat.plan, seat.running) else { return Ok(()) };
        if net == Net::Iff && self.profile.friends.is_empty() { return Ok(()) }
        // One connection to the game is enough for all nets.
        let game = lock(&self.watched).game.get_or_insert_with(|| attend(self.options.game_port, self.options.game.clone(), self.typed.clone())).clone();
        let now = share::now_words(&game, plan);
        let more = [("In this window", vec!["The log shows every message as it is sent. It is not saved.".to_string()])];
        let start = if seat.recall { "One hold on this page connects everything that is switched on here and puts it on air as listed. If the game does not run yet, that waits for it, for up to 2 minutes. After that: hold the big button to the end, every time." } else { "Hold the big button to the end, every time." };
        let terms = share::terms(plan, api, &now, &more, start, "Press the big button again to end a transmission. Hold the module switch for a second, or close this window, to end the connection.");
        let squad = match &plan.entry { Entry::Code { squad, .. } | Entry::Back(squad) if net == Net::Tacnet => Some(String::from_utf8_lossy(squad).into_owned()), _ => None };
        let terms: Vec<Value> = terms.iter().map(|(head, lines)| json!({ "head": head, "lines": lines })).collect();
        lock(&self.watched).plans[net as usize] = Some(plan.clone());
        let id = ISSUED.fetch_add(1, Ordering::SeqCst) + 1;
        seat.open = Some(id);
        let message = json!({ "is": "terms", "id": id, "terms": terms, "net": net, "server": plan.server.address, "callsign": plan.callsign, "starts": net == Net::Tacnet && matches!(plan.entry, Entry::New), "back": matches!(plan.entry, Entry::Back(_)), "squad": squad });
        self.say(message);
        Ok(())
    }

    /// Starts the comms module of this net. It runs beside those of the other nets.
    fn agree(&mut self, net: Net, terms: u64) {
        let seat = &mut self.seats[net as usize];
        if seat.running.is_some() { return }
        let agreed = seat.open.take() == Some(terms);
        (seat.running, seat.fresh, seat.recall) = (Some(terms), false, false);
        let plan = seat.plan.clone();
        let den = seat.den.take();
        RUNS.fetch_add(1, Ordering::SeqCst); // first, so that closing the window waits for what comes now
        let game = lock(&self.watched).game.clone();
        if den.is_some() { RUNS.fetch_sub(1, Ordering::SeqCst); } // it counts with this module now
        let started = match (plan, game) {
            (Some(plan), Some(game)) if agreed && !self.orders[net as usize].borrow().is_off(terms) => self.start(plan, game, terms, den),
            _ => Err(("Nothing was sent.".into(), den)),
        };
        if let Err((why, den)) = started {
            let _ = self.jobs.send(Job::Ended { net, end: Err(why), den: den.map(|(_, den)| den), been: false });
        }
    }

    /// The page and API for this computer.
    fn open_local(&mut self) -> Result<(), String> {
        if let (None, Some(port)) = (&self.local, self.api_port()) {
            self.local = Some(api::open(&self.home.join("api.json"), api::open_door(Some(port))?, self.board.clone())?);
            self.show_api(None);
        }
        Ok(())
    }

    fn start(&mut self, plan: Plan, game: watch::Receiver<Game>, terms: u64, den: Option<(Server, Den)>) -> Result<(), (String, Option<(Server, Den)>)> {
        if let Err(why) = self.open_local() { return Err((why, den)) }
        let (page, jobs, net) = (self.page.clone(), self.jobs.clone(), plan.net);
        let been = Arc::new(AtomicBool::new(false));
        let came_in = been.clone();
        let silent = AtomicBool::new(true);
        let tell = Box::new(move |event| {
            match &event {
                // Only the start of a transmission counts: who ends one net after the other gets all of them back.
                Event::Sent { .. } => if silent.swap(false, Ordering::SeqCst) { drop(jobs.send(Job::OnAir)) },
                Event::Cut | Event::GameOver | Event::Retuned => silent.store(true, Ordering::SeqCst),
                Event::Ready => RUNNING[net as usize].store(terms, Ordering::SeqCst),
                Event::Door { .. } => came_in.store(true, Ordering::SeqCst),
                Event::Friend(friend) => drop(jobs.send(Job::Friend { net, terms, friend: friend.clone() })),
                _ => {}
            }
            if let Some(mut message) = message(event, net) {
                message["net"] = json!(net);
                drop(page.send_event(ToWindow::Page(message)));
            }
        });
        let (acts, inbox) = mpsc::unbounded_channel();
        if net == Net::Tacnet { *lock(&ACTS) = Some(acts) }
        let controls = Controls { orders: self.orders[net as usize].subscribe(), acts: inbox, friends: self.friends.subscribe(), terms, den: den.map(|(_, den)| den) };
        let (profile, board, jobs) = (self.profile.clone(), self.board.clone(), self.jobs.clone());
        std::thread::spawn(move || {
            // Whatever goes wrong in there, the desk has to hear that it is over.
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| comms::run(plan, &profile, game, &board, controls, tell)));
            RUNNING[net as usize].store(0, Ordering::SeqCst);
            if net == Net::Tacnet { *lock(&ACTS) = None }
            let (end, den) = end.unwrap_or_else(|_| (Err("The comms module failed. Nothing more is sent.".into()), None));
            let _ = jobs.send(Job::Ended { net, end, den, been: been.load(Ordering::SeqCst) });
        });
        Ok(())
    }

    fn ended(&mut self, net: Net, end: Result<String, String>, den: Option<Den>, been: bool) {
        let seat = &mut self.seats[net as usize];
        seat.running = None;
        // With another choice, the player agrees again, and should not lose the squad by that.
        match (&mut seat.plan, den) {
            (Some(plan), Some(den)) if !seat.fresh => {
                plan.entry = Entry::Back(den.name());
                RUNS.fetch_add(1, Ordering::SeqCst); // the window does not close without giving it up
                seat.den = Some((plan.server.clone(), den));
            }
            (Some(plan), None) if !seat.fresh && (been || matches!(plan.entry, Entry::Back(_))) => plan.entry = Entry::New,
            (plan, Some(den)) => {
                // The server is that of the new plan, if there is one. A place at another one runs out by itself.
                RUNS.fetch_add(1, Ordering::SeqCst);
                let server = plan.as_ref().map(|plan| plan.server.clone());
                match server { Some(server) => give_up(server, den, &self.jobs), None => drop(self.jobs.send(Job::GaveUp)) }
            }
            _ => {}
        }
        self.rest_local();
        self.show_api(None);
        self.rest();
        let (text, failed) = match end { Ok(text) => (text, false), Err(text) => (text, true) };
        self.say(json!({ "is": "ended", "net": net, "text": text, "failed": failed }));
        self.say(everybody(&self.board.snapshot()));
        self.rested();
        if CLOSING.load(Ordering::SeqCst) { return self.leave(None) }
        if let Err(why) = self.offer(net) {
            self.leave(Some(net));
            self.say(json!({ "is": "error", "net": net, "text": why }));
        }
    }

    /// One module less, or one place less to give up.
    fn rested(&self) {
        if RUNS.fetch_sub(1, Ordering::SeqCst) == 1 && CLOSING.load(Ordering::SeqCst) {
            let _ = self.page.send_event(ToWindow::Ended);
        }
    }
}

/// Not on the desk's own thread, as the server may be slow. The place counts as a run until then.
fn give_up(server: Server, den: Den, jobs: &Sender<Job>) {
    let jobs = jobs.clone();
    std::thread::spawn(move || {
        comms::give_up(&server, den);
        let _ = jobs.send(Job::GaveUp);
    });
}

/// Who is there, from all nets.
fn everybody(all: &Value) -> Value {
    json!({ "is": "contacts", "contacts": all["contacts"], "nets": all["nets"] })
}

/// The list, and the player's own code for their friends.
fn friends(profile: &Profile, problem: Option<String>) -> Value {
    let names: Vec<&str> = profile.friends.iter().map(|friend| friend.name.as_str()).collect();
    let code = profile.secret.filter(|_| FRIENDS).map(|secret| Code::Friend(Identity::new(secret).id()).write());
    json!({ "is": "friends", "possible": FRIENDS, "names": names, "code": code, "problem": problem })
}

/// What the page gets to know of it. The password of the API is not among it.
fn message(event: Event, net: Net) -> Option<Value> {
    Some(match event {
        Event::Ready => json!({ "is": "ready" }),
        Event::Door { code, invite, closed } => json!({ "is": "door", "code": code, "invite": invite, "closed": closed }),
        Event::Crew(others) => json!({ "is": "crew", "others": others }),
        Event::Entered => json!({ "is": "entered" }),
        Event::Wrong => json!({ "is": "wrong" }),
        Event::Sent { id, number, time_ms, words, changed, bytes } => {
            json!({ "is": "sent", "id": data_encoding::BASE64URL_NOPAD.encode(&id), "number": number, "time": time_ms, "text": words.text(net), "all": words.all, "friends": words.friends, "changed": changed, "bytes": bytes })
        }
        Event::Cut => json!({ "is": "cut" }),
        Event::NotSent => json!({ "is": "notsent" }),
        Event::Group(all) => everybody(&all),
        Event::Lost => json!({ "is": "lost" }),
        Event::Back => json!({ "is": "back" }),
        Event::ClocksDiffer => json!({ "is": "clocks" }),
        Event::Here(name) => json!({ "is": "here", "name": name }),
        Event::Faded(name) => json!({ "is": "signal", "name": name }),
        Event::Gone { name, dropped } => json!({ "is": "gone", "name": name, "dropped": dropped }),
        Event::Ally { id, name, sight } => {
            let (step, number, text) = match sight {
                Sight::Asked => ("asked", None, None),
                Sight::Wants => ("wants", None, None),
                Sight::Compare(number) => ("compare", Some(number), None),
                Sight::Waiting => ("waiting", None, None),
                Sight::Done(_) => ("done", None, Some(format!("{name} is your friend now. IFF works between you from now on."))),
                Sight::Over(why) => ("over", None, Some(why.to_string())),
            };
            json!({ "is": "befriend", "id": data_encoding::BASE64URL_NOPAD.encode(&id), "name": name, "step": step, "number": number, "text": text })
        }
        Event::Note(text) => json!({ "is": "note", "text": text }),
        Event::Shard(state) => json!({ "is": "shard", "state": state }),
        Event::NoShard => json!({ "is": "noshard" }),
        Event::NoGame => json!({ "is": "nogame" }),
        Event::Paused => json!({ "is": "paused", "seconds": share::RETURN.as_secs() }),
        Event::Resumed => json!({ "is": "resumed" }),
        Event::GameOver => json!({ "is": "gameover" }),
        Event::Retuned => json!({ "is": "retuned" }),
        Event::Friend(_) => return None,
    })
}

/// Tells the page which vehicle the player controls, for the colours, and what a message would say now.
fn watch_game(watched: &Mutex<Watched>, page: &EventLoopProxy<ToWindow>) {
    let (mut shown, mut clients) = (Value::Null, None);
    let (mut listed, mut listed_at): (Option<Vec<readout::Row>>, _) = (None, Instant::now());
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let (game, plans, listen, data) = { let now = lock(watched); (now.game.clone(), now.plans.clone(), now.mirror.as_ref().map(Mirror::clients), now.data) };
        if listen != clients {
            clients = listen;
            if page.send_event(ToWindow::Page(json!({ "is": "listeners", "count": clients }))).is_err() { return }
        }
        if !data {
            listed = None;
        } else if listed.is_none() || listed_at.elapsed() >= Duration::from_millis(500) {
            listed_at = Instant::now();
            let frame = game.as_ref().and_then(|game| match &*game.borrow() { Game::Playing(seen, at) if at.elapsed() < share::GAME_SILENT => Some(seen.frame()), _ => None });
            let rows = readout::rows(frame.as_deref());
            if let Some(message) = list(&rows, listed.as_deref()) {
                if page.send_event(ToWindow::Page(message)).is_err() { return }
            }
            listed = Some(rows);
        }
        let Some(game) = game.filter(|_| plans.iter().any(Option::is_some)) else {
            shown = Value::Null;
            continue;
        };
        let mut nets = json!({});
        for plan in plans.iter().flatten() {
            let words = share::now_words(&game, plan);
            nets[plan.net.key()] = json!({ "all": words.all, "friends": words.friends });
        }
        // Why there is no game, if there is none.
        let ended = match &*game.borrow() { Game::Ended(ending) => Some(*ending), _ => None };
        let own = share::own_vehicle(&game);
        let message = json!({
            "is": "now",
            "class": own.as_ref().map(|(class, _)| class),
            "ship": own.as_ref().map(|(_, name)| name),
            "signal": matches!(&*game.borrow(), Game::Playing(_, at) if at.elapsed() < share::GAME_SILENT),
            "shard": share::shard(&game).is_some(), // which one it is does not leave the program
            "nets": nets,
            "game": share::has_game(&game),
            "ended": ended.map(Ending::text),
            "brief": ended.map(Ending::brief),
            "ask": matches!(ended, Some(Ending::NoPassphrase | Ending::WrongPassphrase)),
        });
        if message != shown {
            shown = message.clone();
            if page.send_event(ToWindow::Page(message)).is_err() {
                return;
            }
        }
    }
}

/// The list of all telemetry for the page: all of it, or if its lines are the same as before, only the values
/// that are new. None if nothing is.
fn list(rows: &[readout::Row], before: Option<&[readout::Row]>) -> Option<Value> {
    match before.filter(|before| before.len() == rows.len() && before.iter().zip(rows).all(|(old, new)| old.path == new.path)) {
        None => Some(json!({ "is": "data", "rows": rows.iter().map(|row| json!([row.path, row.value, readout::sent_as(&row.path)])).collect::<Vec<_>>() })),
        Some(before) => {
            let new: Vec<Value> = before.iter().zip(rows).enumerate().filter(|(_, (old, new))| old.value != new.value).map(|(at, (_, new))| json!([at, new.value])).collect();
            (!new.is_empty()).then(|| json!({ "is": "values", "values": new }))
        }
    }
}

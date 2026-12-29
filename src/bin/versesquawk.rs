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
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event as Happened, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::monitor::MonitorHandle;
use tao::window::{Icon, WindowBuilder};
use tokio::sync::{mpsc, watch};
use versesquawk::ally::Sight;
use versesquawk::backup::{self, Backup};
use versesquawk::codes::{fingerprint_text, read_short, Code, Key, Server};
use versesquawk::comms::{self, Act, Controls, Den, Event};
use versesquawk::control::{self, Control};
use versesquawk::drawers::{self, Given, Set, GROUPS, ITEMS};
use versesquawk::friends::{self, befriend, Friend, Identity};
use versesquawk::hands::{self, Deed, Gate, Outcome, Press, Right, Rights, ACTIONS};
use versesquawk::mirror::Mirror;
use versesquawk::model::{tidy, Choice, Net};
use versesquawk::knock::Secret;
use versesquawk::once::{self, Claim};
use versesquawk::roster;
use versesquawk::share::{self, Entry, Plan, Trust};
use versesquawk::sighting::{attend, Ending, Game, Typed};
use versesquawk::switch::{By, Said, Switch, What};
use versesquawk::vault::{self, ControlChoice, Part, Profile};
use versesquawk::api::{self, Board, Door, Local, Place};
use versesquawk::demo::Cast;
use versesquawk::{update, FRIENDS};
use wry::http::{header, Request, Response};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};
use zeroize::Zeroizing;

/// The page, its font and its sounds.
const FILES: &[(&str, &str, &[u8])] = &[
    ("/", "text/html; charset=utf-8", include_bytes!("../window/index.html")),
    ("/window.css", "text/css; charset=utf-8", include_bytes!("../window/window.css")),
    ("/themes.js", "text/javascript; charset=utf-8", include_bytes!("../window/themes.js")),
    ("/sound.js", "text/javascript; charset=utf-8", include_bytes!("../window/sound.js")),
    ("/window.js", "text/javascript; charset=utf-8", include_bytes!("../window/window.js")),
    ("/people.js", "text/javascript; charset=utf-8", include_bytes!("../window/people.js")),
    ("/settings.js", "text/javascript; charset=utf-8", include_bytes!("../window/settings.js")),
    ("/hands.js", "text/javascript; charset=utf-8", include_bytes!("../window/hands.js")),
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

const SIZE: (f64, f64) = (860.0, 830.0);
/// Down to the title and the key at the bottom.
const LEAST: (f64, f64) = (640.0, 158.0);

/// The size that the page wants, or what fits on this screen above the taskbar.
fn fitting(screen: Option<MonitorHandle>, width: f64, height: f64) -> LogicalSize<f64> {
    let screen = screen.map_or(LogicalSize::new(1200.0, 1200.0), |screen| screen.size().to_logical(screen.scale_factor()));
    LogicalSize::new(width.clamp(LEAST.0, 1400.0).min(screen.width), height.clamp(100.0, 1200.0).min(screen.height - 60.0))
}

/// The window grows to the right and down. If it would leave the screen by that, it moves back as far as it has to.
fn resize(window: &tao::window::Window, width: f64, height: f64) {
    let screen = window.current_monitor();
    let (before, inside, size) = (window.outer_size(), window.inner_size(), fitting(screen.clone(), width, height));
    window.set_inner_size(size);
    let (Some(screen), Ok(at)) = (screen, window.outer_position()) else { return };
    let mut new = size.to_physical::<i32>(window.scale_factor());
    // Windows counts an invisible edge to the window.
    new.width += before.width.saturating_sub(inside.width) as i32;
    new.height += before.height.saturating_sub(inside.height) as i32;
    let back = |at: i32, old: u32, new: i32, start: i32, room: u32| {
        let end = start + room as i32;
        // Only if it was whole on the screen before: the player may want it half outside.
        if new > old as i32 && at + old as i32 <= end && at + new > end { (end - new).max(start.min(at)) } else { at }
    };
    let to = PhysicalPosition::new(back(at.x, before.width, new.width, screen.position().x, screen.size().width), back(at.y, before.height, new.height, screen.position().y, screen.size().height));
    if to != at { window.set_outer_position(to) }
}

/// What the page may ask for.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
enum Ask {
    Hello,
    /// The server, by its code or as one that is trusted, and the callsign, both for everybody. It ends what runs.
    Setup { server: String, callsign: String },
    Trust,
    Passphrase { text: String },
    /// What the people of this net get. While it is connected, less counts at once, and more waits for `Refresh`.
    Choose { net: Net, choice: Choice },
    /// The player clicked to send this as well, which the window has named to them.
    Refresh { net: Net, terms: u64, choice: Choice },
    /// The squad for the next agreement: its code, an invite, or nothing for a new one. Whoever is in
    /// another one leaves it. Without a squad, it is `Leave`.
    Squad { code: String },
    /// The player agreed to these terms, by the hold that starts everything, or by a click for one net more: the
    /// net connects, and goes on air as soon as it can.
    Agree { net: Net, terms: u64 },
    /// The player presses a button that has to be held, or lets it go.
    Hold { on: bool },
    /// The player clicked to go on air again, on another shard. Good only while the module runs with these terms.
    Transmit { net: Net, terms: u64 },
    /// Ends everything.
    Stop,
    /// Forgets what was set up for this net, or for all.
    Leave { net: Option<Net> },
    Befriend { name: String, code: String },
    Unfriend { name: String },
    /// What this friend gets on IFF, by the places in the list of values. None is the standard. `agreed` says
    /// that the player held the button for it, which it takes to give more.
    /// `lets` is what they may do in the player's game, see `hands`. Without it, that stays as it is.
    Give { name: String, values: Option<Vec<usize>>, lets: Option<Rights>, agreed: bool },
    /// The player took the risk of letting friends press, or locks that for all of them.
    Risk { on: bool },
    /// A click for a friend, at their controls.
    Press { name: String, press: Press },
    /// The player does what a friend asked for, or does not. `never` takes from them that they may ask.
    Do { id: u64 },
    Refuse { id: u64, never: bool },
    /// Nothing more from this friend.
    Mine { id: String },
    /// The list of what friends have pressed was read.
    Fine,
    /// About a self-destruct that runs: press its key once more, or the alarm is over.
    Boom { again: bool },
    /// The page with what friends may see is open. Only then does it get what they give.
    Drawers { on: bool },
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
    /// Whether other programs here can switch the nets, and a new passphrase for them.
    Control { on: bool, port: u16 },
    Rekey,
    /// The same hold also lets them do it with these terms, until this program closes or the player stops in the
    /// window. Only if they may do such things at all.
    Lend { net: Net, terms: u64 },
    /// One line for each player, also at the next start.
    Less { on: bool },
    /// How loud the page is.
    Sound { level: u8, muted: bool },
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
    /// The player pulls at an edge of the window, such as "n" or "se".
    Edge { at: String },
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
    /// Another program connects with the terms that are in the window.
    Connect { net: Net, terms: u64 },
    /// Tries once more to open the control for other programs.
    Control,
    /// A friend has pressed, see `hands`.
    Hand { terms: u64, friend: Key, press: Press, number: u64, at: Instant },
    /// What the game said to a press.
    Triggered { deed: Deed, press: Press, by: Hand, outcome: Outcome },
    /// A question to the player or an alarm has been there long enough.
    Over { id: u64 },
    /// IFF is silent, so what friends asked for is void.
    Silent,
}

/// Whose press it is that goes to the game.
#[derive(Clone)]
enum Hand {
    /// A friend's, whom the player lets press. With the number of the message, for the answer.
    Friend { id: Key, name: String, number: u64 },
    /// The player's, because this friend has asked.
    Asked { id: Key, name: String, number: u64 },
    /// The player's, for a self-destruct that runs.
    Player,
}

/// How long a friend's question stays, and an alarm that nobody answers.
const ASKED: Duration = Duration::from_secs(10);
const ALARM: Duration = Duration::from_secs(300);
/// The list of presses keeps so many lines.
const LISTED: usize = 200;

struct Asking {
    id: u64,
    friend: Key,
    name: String,
    press: Press,
    deed: Deed,
    number: u64,
    until: Instant,
}

struct Done {
    friend: Key,
    /// What they were called then.
    name: String,
    words: &'static str,
    /// The last time, as the page counts time, and how often in a row.
    at: u64,
    times: u32,
}

struct Alarm {
    id: u64,
    name: String,
    asked: bool,
    since: Instant,
    /// What became of pressing once more.
    note: Option<String>,
}

/// What friends do in the player's game. All of it is gone when the program closes.
#[derive(Default)]
struct Hands {
    gate: Gate,
    asking: Vec<Asking>,
    done: Vec<Done>,
    alarm: Option<Alarm>,
    /// The game has not answered the last press yet.
    busy: bool,
    count: u64,
}

enum ToWindow {
    Page(Value),
    Ask(Ask),
    /// Another program wants something of the window.
    Wish(control::Window),
    /// Something that the player must not miss, above all other windows, or its end.
    Alarm(bool),
    /// All modules have disconnected, so the window can go.
    Ended,
    /// The new version is in its place: this one closes, and the new one starts.
    Renew(PathBuf),
    /// The player has started the program again, and wants to see this one.
    Front,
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
    // Tests need several side by side, so programs that are built for debugging go on also without the place.
    let mut only = None;
    match &home {
        Ok(home) if cfg!(debug_assertions) => only = once::hold(home),
        Ok(home) => match once::claim(home, Duration::from_secs(8)) {
            Claim::Mine(place) => only = Some(place),
            Claim::Shown => return,
            Claim::Silent => return already(),
        },
        Err(_) => {}
    }
    let events = EventLoopBuilder::<ToWindow>::with_user_event().build();
    let size = fitting(events.primary_monitor(), SIZE.0, SIZE.1);
    let window = WindowBuilder::new()
        .with_title("VerseSquawk")
        .with_window_icon(Icon::from_rgba(include_bytes!("../icon/versesquawk.rgba").to_vec(), 64, 64).ok())
        .with_inner_size(size)
        .with_min_inner_size(LogicalSize::new(LEAST.0, LEAST.1))
        .with_decorations(false)
        .with_background_color((19, 20, 22, 255))
        .build(&events)
        .expect("Windows can open a window");

    let (asks, inbox) = channel();
    let watched: Arc<Mutex<Watched>> = Arc::default();
    let switch = {
        let (page, desk, watched) = (events.create_proxy(), asks.clone(), watched.clone());
        let tell = move |what| match what {
            Said::Agree { net, terms } => drop(desk.send(Job::Connect { net, terms })),
            what => drop(page.send_event(ToWindow::Page(said(what)))),
        };
        Switch::new(tell, move || lock(&watched).game.as_ref().is_some_and(share::has_game))
    };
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
    // An alarm runs, and whether it is the only reason why the window is above all others.
    let (mut alarm, mut raised) = (false, false);
    let desk = Desk::new(options, home, events.create_proxy(), switch.clone(), watched, asks.clone());
    std::thread::spawn(move || desk.work(inbox));
    if let (Ok(home), true) = (&folder, only.is_some()) {
        let front = events.create_proxy();
        once::listen(home, move || !CLOSING.load(Ordering::SeqCst) && front.send_event(ToWindow::Front).is_ok());
    }

    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        // Closing ends the sharing first, so that the others forget the player at once.
        let close = |flow: &mut ControlFlow| {
            CLOSING.store(true, Ordering::SeqCst);
            switch.close();
            window.set_visible(false);
            // A place in a squad may still be kept.
            let _ = asks.send(Job::Ask(Ask::Leave { net: None }));
            if RUNS.load(Ordering::SeqCst) == 0 {
                *flow = ControlFlow::Exit;
            }
        };
        let off = |net: Net| switch.disconnect(net, By::Window);
        match event {
            Happened::WindowEvent { event: WindowEvent::CloseRequested, .. } => close(flow),
            Happened::UserEvent(ToWindow::Ended) => *flow = ControlFlow::Exit,
            Happened::UserEvent(ToWindow::Renew(program)) => { renewed = Some(program); close(flow) }
            Happened::LoopDestroyed => {
                vault::remove_addresses(); // the desk is not dropped
                drop(only.take()); // else the new one would find the place taken
                if let Some(program) = renewed.take() { let _ = std::process::Command::new(program).args(std::env::args_os().skip(1)).spawn(); }
            }
            Happened::UserEvent(ToWindow::Page(message)) => {
                let _ = page.evaluate_script(&format!("receive({message})"));
            }
            Happened::UserEvent(ToWindow::Wish(wish)) => {
                if wish == control::Window::Show { show_only(&window) }
                let (what, on) = match wish { control::Window::Show => ("show", true), control::Window::Dock(on) => ("dock", on), control::Window::Pin(on) => ("pin", on) };
                let _ = page.evaluate_script(&format!("receive({})", json!({ "is": "window", "do": what, "on": on })));
            }
            Happened::UserEvent(ToWindow::Front) => {
                window.set_minimized(false);
                show_only(&window);
                window.set_focus();
            }
            Happened::UserEvent(ToWindow::Alarm(on)) => {
                alarm = on;
                if on && !window.is_always_on_top() { keep_above(&window, true); raised = true }
                if on { show_only(&window) } else if std::mem::take(&mut raised) { window.set_always_on_top(false) }
            }
            Happened::UserEvent(ToWindow::Ask(ask)) => match ask {
                Ask::Close => close(flow),
                Ask::Drag => drop(window.drag_window()),
                Ask::Edge { at } => {
                    use tao::window::ResizeDirection::*;
                    let all = [("n", North), ("s", South), ("w", West), ("e", East), ("nw", NorthWest), ("ne", NorthEast), ("sw", SouthWest), ("se", SouthEast)];
                    if let Some((_, to)) = all.into_iter().find(|(name, _)| *name == at) { let _ = window.drag_resize_window(to); }
                }
                Ask::Minimize => window.set_minimized(true),
                Ask::Pin { on } => { raised = alarm && !on; keep_above(&window, on || alarm) }
                Ask::Size { width, height } => resize(&window, width, height),
                // Orders do not go through the queue: the desk is busy while the module runs.
                Ask::Hold { on } => switch.window_holds(on),
                Ask::Transmit { net, terms } => switch.transmit(net, terms),
                Ask::Stop => switch.halt(By::Window),
                Ask::Lend { net, terms } => switch.grant(net, terms),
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
                Ask::Look => updates.ask(Wish::Look),
                Ask::Watch { on } => updates.ask(Wish::Watch(on)),
                Ask::Update { yes } => updates.ask(if yes { Wish::Yes } else { Wish::No }),
                other => {
                    if matches!(other, Ask::Hello) { updates.ask(Wish::Show) }
                    // Whatever changes the setup of a net ends what was agreed to for it before.
                    match &other {
                        Ask::Setup { .. } => switch.halt(By::Window),
                        Ask::Leave { net: Some(net) } => off(*net),
                        Ask::Choose { net, choice } => drop(switch.adjust(*net, *choice)),
                        Ask::Refresh { net, terms, choice } => drop(switch.refresh(*net, *terms, *choice)), // the desk shows what came of it
                        Ask::Agree { net, terms } => switch.start(*net, *terms),
                        Ask::Squad { .. } => off(Net::Tacnet),
                        Ask::Leave { net: None } => Net::ALL.into_iter().for_each(off), // a backup is read first, see `restore`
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

/// Puts the window above the others, for good if it is to stay there. `show`: also if it was minimized. The keyboard
/// stays where it is: a key that is held down in the game must not agree to anything here.
#[cfg(windows)]
fn raise(window: &tao::window::Window, show: bool) {
    use std::ffi::c_void;
    use tao::platform::windows::WindowExtWindows;
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(window: *mut c_void, how: i32) -> i32;
        fn SetWindowPos(window: *mut c_void, after: *mut c_void, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    }
    const SHOW_NO_ACTIVATE: i32 = 4;
    const STAY: u32 = 0x1 | 0x2 | 0x10; // the size, the place, and not active
    let (own, first, normal) = (window.hwnd() as *mut c_void, -1isize as *mut c_void, -2isize as *mut c_void);
    let place = |after| unsafe { SetWindowPos(own, after, 0, 0, 0, 0, STAY) };
    // SAFETY: the window is ours and exists, and the two others are the numbers that Windows has for this.
    if show { unsafe { ShowWindow(own, SHOW_NO_ACTIVATE); } }
    // Windows ignores the first wish of a window that was never in front, unless it has heard the opposite before.
    place(normal);
    place(first);
    if !window.is_always_on_top() { place(normal); }
}

#[cfg(not(windows))]
fn raise(window: &tao::window::Window, show: bool) {
    if show { window.set_minimized(false) }
}

/// Somebody has the place, but shows nothing: it may hang, or still be busy with closing.
#[cfg(windows)]
fn already() {
    use std::ptr::null_mut;
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(owner: *mut std::ffi::c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide("VerseSquawk is already open, but does not answer. Close it first, if need be in the Task Manager."), wide("VerseSquawk"));
    const NOTE: u32 = 0x40;
    // SAFETY: both texts end with a zero and live until the call returns. It needs no owner.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), NOTE); }
}

#[cfg(not(windows))]
fn already() {
    eprintln!("VerseSquawk is already open.");
}

fn show_only(window: &tao::window::Window) {
    raise(window, true)
}

/// Keeps the window above all others, or not any more.
fn keep_above(window: &tao::window::Window, on: bool) {
    window.set_always_on_top(on);
    if on { raise(window, false) }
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
    let friends = profile.friends.iter().map(|friend| Friend { lets: Rights::default(), ..friend.clone() }).collect(); // each computer has a risk of its own
    let bytes = backup::write(&Backup { secret, friends }, password)?;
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

/// How many modules run or are about to, or have left a place in a squad to be given up, and whether the window waits for them to close.
static RUNS: AtomicUsize = AtomicUsize::new(0);
static CLOSING: AtomicBool = AtomicBool::new(false);
/// To the module in the squad.
static ACTS: Mutex<Option<mpsc::UnboundedSender<Act>>> = Mutex::new(None);
/// To the module on IFF, for presses.
static HANDS: Mutex<Option<mpsc::UnboundedSender<Act>>> = Mutex::new(None);

/// What the thread that watches the game needs.
#[derive(Default)]
struct Watched {
    game: Option<watch::Receiver<Game>>,
    mirror: Option<Mirror>,
    /// Whether the player looks at one of their friends.
    drawers: bool,
    /// Whether it is about presses as well.
    hands: bool,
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
    /// More than what goes out now, until the player confirms it.
    asked: Option<Choice>,
}

/// What the player has typed. With a callsign it is for everybody, else only the squad is on that server.
struct Next {
    server: Server,
    callsign: Option<String>,
    /// The squad's code or invite, if there was one.
    squad: String,
}

/// Does what the page asks for, one thing after the other.
struct Desk {
    options: Options,
    broken: Option<String>,
    home: PathBuf,
    profile: Profile,
    page: EventLoopProxy<ToWindow>,
    switch: Switch,
    /// To this desk, for the modules.
    jobs: Sender<Job>,
    watched: Arc<Mutex<Watched>>,
    seats: [Seat; 3],
    /// A new server, until the player trusts it.
    next: Option<Next>,
    /// The passphrase, if the player had to type it.
    typed: Typed,
    /// Who is there, from all nets, and the page and API for this computer while one runs.
    board: Board,
    local: Option<Local>,
    /// With the lock on its file.
    control: Option<(Control, std::fs::File)>,
    friends: watch::Sender<Vec<Friend>>,
    /// The file that `hands` needs was there at the start, and still was when it was last looked at. If it comes
    /// later it counts from the next start on, so that nothing opens in the middle of a connection.
    dev: bool,
    hands: Hands,
}

impl Desk {
    fn new(options: Result<Options, String>, home: Result<PathBuf, String>, page: EventLoopProxy<ToWindow>, switch: Switch, watched: Arc<Mutex<Watched>>, jobs: Sender<Job>) -> Desk {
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
        let dev = FRIENDS && broken.is_none() && hands::is_allowed(&home);
        lock(&watched).hands = dev;
        let friends = watch::channel(known(&profile, dev)).0;
        Desk { options, broken, home, profile, page, switch, jobs, watched, seats: Default::default(), next: None, typed: Arc::default(), board: Board::default(), local: None, control: None, friends, dev, hands: Hands::default() }
    }

    fn say(&self, message: Value) {
        let _ = self.page.send_event(ToWindow::Page(message));
    }

    fn work(mut self, inbox: Receiver<Job>) {
        drop(Place::take(&self.home)); // takes away the address of the API that a crashed program has left
        std::thread::spawn({
            let (watched, page, board) = (self.watched.clone(), self.page.clone(), self.board.clone());
            move || watch_game(&watched, &page, &board)
        });
        for job in inbox {
            let ask = match job {
                Job::Ask(ask) => ask,
                Job::Friend { net, terms, friend } => { self.new_friend(net, terms, friend); continue }
                Job::Ended { net, end, den, been } => { self.ended(net, end, den, been); continue }
                Job::OnAir => { self.remember(); continue }
                Job::GaveUp => { self.rested(); continue }
                Job::Connect { net, terms } => { self.agree(net, terms, By::Other); continue }
                Job::Hand { terms, friend, press, number, at } => { self.hand(terms, friend, press, number, at); continue }
                Job::Triggered { deed, press, by, outcome } => { self.triggered(&deed, press, by, outcome); continue }
                Job::Over { id } => { self.over(id); continue }
                Job::Silent => { self.nobody_asks(|_| true, Outcome::No); continue }
                Job::Control => { let problem = self.start_control().err(); self.show_control(problem); continue }
            };
            let mut net = None;
            let result = match (&self.broken, ask) {
                (_, Ask::Hello) => { self.hello(); Ok(()) }
                (Some(why), _) => Err(why.clone()),
                (_, Ask::Setup { server, callsign }) => self.set_up(&server, &callsign),
                (_, Ask::Trust) => self.trusted(),
                (_, Ask::Passphrase { text }) => { self.passphrase(Zeroizing::new(text)); Ok(()) }
                (_, Ask::Drawers { on }) => { self.look_again(); lock(&self.watched).drawers = on; Ok(()) }
                (_, Ask::Forget) => { self.forget(); Ok(()) }
                (_, Ask::Mute { id }) => { if let Some(id) = member(&id) { self.board.mute(id) } Ok(()) }
                (_, Ask::Unmute) => { self.board.unmute(); Ok(()) }
                (_, Ask::Callsigns { on }) => { self.callsigns(on); Ok(()) }
                (_, Ask::Less { on }) => { self.profile.less = on; self.keep(); Ok(()) }
                (_, Ask::Sound { level, muted }) => { (self.profile.sound, self.profile.muted) = (level.min(100), muted); self.keep(); Ok(()) }
                (_, Ask::Choose { net: of, choice }) => { net = Some(of); self.choose(of, choice) }
                (_, Ask::Refresh { net, .. }) => { self.follow(net); Ok(()) }
                (_, Ask::Squad { code }) => { net = Some(Net::Tacnet); self.squad(&code) }
                (_, Ask::Agree { net, terms }) => { self.agree(net, terms, By::Window); Ok(()) }
                (_, Ask::Leave { net }) => { self.leave(net); Ok(()) }
                (_, Ask::Mirror { on, actions }) => { self.mirror(on, actions); Ok(()) }
                (_, Ask::Api { on, port }) => { self.set_api(on, port); Ok(()) }
                (_, Ask::Demo { on, cast }) => { self.demo(on.then(|| cast.unwrap_or_default())); Ok(()) }
                (_, Ask::Control { on, port }) => { self.set_control(on, port); Ok(()) }
                (_, Ask::Rekey) => { self.rekey(); Ok(()) }
                (_, Ask::Befriend { name, code }) => { self.befriend(&name, &code); Ok(()) }
                (_, Ask::Unfriend { name }) => { self.unfriend(&name); Ok(()) }
                (_, Ask::Give { name, values, lets, agreed }) => { self.give(&name, values.map(Set::of), lets, agreed); Ok(()) }
                (_, Ask::Risk { on }) => { self.risk(on); Ok(()) }
                (_, Ask::Press { name, press }) => { if self.look_again() { hand_over(Act::Press { name, press, at: Instant::now() }) } Ok(()) }
                (_, Ask::Do { id }) => { self.do_it(id); Ok(()) }
                (_, Ask::Refuse { id, never }) => { self.refuse(id, never); Ok(()) }
                (_, Ask::Mine { id }) => { if let Some(id) = member(&id) { self.take_from(&id, |_| Right::Off) } Ok(()) }
                (_, Ask::Fine) => { self.hands.done.clear(); self.show_hands(); Ok(()) }
                (_, Ask::Boom { again }) => { self.boom(again); Ok(()) }
                (_, Ask::Restore { data, password }) => { self.restore(&data, &Zeroizing::new(password)); Ok(()) }
                _ => Ok(()),
            };
            if let Err(why) = result {
                if net.is_some() { self.leave(net) }
                self.say(json!({ "is": "error", "net": net, "text": why }));
            }
        }
    }

    /// For what is no harm if it is forgotten.
    fn keep(&self) {
        let _ = vault::save(&self.home.join("profile"), &self.profile);
    }

    fn hello(&mut self) {
        self.board.hide_callsigns(self.profile.no_callsigns);
        let servers: Vec<&String> = self.profile.servers.keys().collect();
        let groups: Vec<Value> = GROUPS.iter().map(|(key, name)| json!({ "key": key, "name": name, "values": ITEMS.iter().enumerate().filter(|(_, item)| item.group == *key).map(|(at, item)| json!([at, item.label, item.path])).collect::<Vec<_>>() })).collect();
        // What each row of the table stands for among the values that friends can get.
        let one = |ship, condition, flight, money| Set::standard(Choice { ship, condition, flight, money, ..Choice::default() }).all().collect::<Vec<_>>();
        let rows = json!({ "handle": [drawers::HANDLE], "place": [drawers::PLACE], "ship": one(true, false, false, false), "condition": one(false, true, false, false), "both": one(true, true, false, false), "flight": one(false, false, true, false), "money": one(false, false, false, true) });
        let callsign = self.profile.callsign.clone().or_else(|| self.profile.recall.first().map(|part| part.callsign.clone())).filter(|callsign| !callsign.is_empty());
        let recall: Vec<Net> = self.profile.recall.iter().filter(|part| part.live).map(|part| part.net).collect();
        let wants: Vec<Value> = Net::ALL.iter().map(|net| json!([net, self.profile.wants(*net)])).collect();
        let last = self.profile.last.clone().filter(|last| self.profile.servers.contains_key(last));
        self.say(json!({ "is": "start", "groups": groups, "rows": rows, "wants": wants, "servers": servers, "server": last, "callsign": callsign, "less": self.profile.less, "sound": self.profile.sound, "muted": self.profile.muted, "nocallsigns": self.profile.no_callsigns, "problem": self.broken, "recall": recall }));
        self.show_friends(None);
        self.show_mirror(None);
        self.show_api(None);
        self.say(json!({ "is": "key", "known": self.profile.control.hash.is_some() }));
        let problem = self.start_control().err();
        if problem.is_some() {
            // After an update, the old program may still have to close.
            let jobs = self.jobs.clone();
            std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(2)); jobs.send(Job::Control) });
        }
        self.show_control(problem);
        if let (None, Some(last), Some(callsign)) = (&self.broken, last, callsign) {
            if let Err(why) = self.set_up(&last, &callsign) { self.say(json!({ "is": "error", "net": null, "text": why })) }
        }
    }

    /// Keeps which nets are up and on air now, and with what.
    fn remember(&mut self) {
        let parts: Vec<Part> = Net::ALL.into_iter().filter_map(|net| {
            let (seat, live) = (&self.seats[net as usize], self.switch.is_sending(net));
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
                let find = move || { let by_hand = lock(&typed).clone(); by_hand.or_else(|| share::source(port, folder.as_deref()).ok()) };
                match Mirror::open(self.options.mirror_port, actions, self.profile.control.hash, Box::new(find)) {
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

    /// The same, but None also without a passphrase: then nobody could ask, so the API stays closed.
    fn api_door(&self) -> Option<u16> {
        self.api_port().filter(|_| self.profile.control.hash.is_some())
    }

    /// Another port, or no API at all. It counts at once and is kept.
    fn set_api(&mut self, on: bool, port: u16) {
        if on && !self.has_passphrase() { return }
        let mut problem = None;
        let (before, open) = (self.api_port(), self.local.is_some());
        if on && self.profile.control.on && port == self.control_port() {
            problem = Some("The control for other programs uses this port.".into());
        } else if on && before != Some(port) {
            // Only a port that can be opened is taken over. What runs goes on until then.
            match api::open_door(Some(port)) {
                Ok(door) if open => {
                    self.local = None;
                    problem = Place::take(&self.home).and_then(|place| self.open_at(place, door)).err();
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
        if cast.is_some() && self.api_port().is_some() && !self.has_passphrase() { return }
        self.board.demo(cast, Instant::now());
        let problem = match cast {
            Some(_) if self.api_port().is_none() => Some("Switch the API on first.".into()),
            Some(_) => self.open_local().err(),
            None => None,
        };
        if problem.is_some() { self.board.demo(None, Instant::now()) }
        self.rest_local();
        self.show_api(problem);
        self.say(everybody(&self.board.shown()));
    }

    /// The API closes with the last net, unless the demo needs it.
    fn rest_local(&mut self) {
        if !self.board.has_demo() && self.seats.iter().all(|seat| seat.running.is_none()) { self.local = None }
    }

    fn show_api(&self, problem: Option<String>) {
        let port = self.api_door();
        let set = self.options.api_port.or(self.profile.api.port).unwrap_or(api::PORT);
        self.say(json!({ "is": "api", "on": port.is_some(), "port": port.unwrap_or(set), "usual": api::PORT, "open": self.local.is_some(), "off": self.api_port().is_none(), "demo": self.board.has_demo(), "file": self.home.join("api.json").display().to_string(), "problem": problem }));
    }

    fn control_port(&self) -> u16 {
        self.profile.control.port.unwrap_or(control::PORT)
    }

    /// The control for other programs, if the player has switched it on. It does not need a net. A file from a
    /// program that has crashed would send others to a port that is not ours any more. The lock says whether it is
    /// from a program that still runs. Windows gives it back even after a crash.
    fn start_control(&mut self) -> Result<(), String> {
        if self.control.is_some() || self.broken.is_some() { return Ok(()) }
        let file = self.home.join("control.json");
        let held = std::fs::File::create(self.home.join("control.lock")).map_err(|why| why.to_string())?;
        if held.try_lock().is_err() {
            return if self.profile.control.on { Err("Another VerseSquawk that runs has it.".into()) } else { Ok(()) };
        }
        let _ = std::fs::remove_file(&file);
        let Some(hash) = self.profile.control.hash.filter(|_| self.profile.control.on) else { return Ok(()) };
        let door = api::open_door(Some(self.control_port())).map_err(|why| why.lines().next().unwrap_or_default().to_string())?;
        let page = self.page.clone();
        let control = Control::open(&file, door, hash, self.switch.clone(), self.board.clone(), move |wish| drop(page.send_event(ToWindow::Wish(wish))))?;
        self.control = Some((control, held));
        self.switch.open(true);
        Ok(())
    }

    /// Off, on, or on another port. It is kept, but what other programs may do is not.
    fn set_control(&mut self, on: bool, port: u16) {
        if on && !self.has_passphrase() { return }
        let old = self.profile.control.clone();
        self.profile.control = ControlChoice { on, port: Some(port).filter(|port| *port != control::PORT), hash: old.hash };
        self.control = None;
        self.switch.open(false);
        if !on { self.switch.revoke_all() }
        let result = match () {
            _ if on && self.api_port() == Some(port) => Err("The API uses this port.".into()),
            _ => self.start_control(),
        };
        let result = result.and_then(|()| vault::save(&self.home.join("profile"), &self.profile));
        if result.is_err() {
            // What ran before goes on.
            (self.profile.control, self.control) = (old, None);
            let _ = self.start_control();
        }
        self.show_control(result.err());
    }

    /// Whether there is a passphrase now. For what needs one, the first one is made here, by the player's click.
    fn has_passphrase(&mut self) -> bool {
        if self.profile.control.hash.is_none() { self.rekey() }
        self.profile.control.hash.is_some()
    }

    /// A new passphrase of VerseSquawk's own, for the API, the control and the mirror. It counts only after it is saved.
    /// With the old one goes all that other programs were allowed to do. The page gets it once, to show it. After that,
    /// nobody has it here.
    fn rekey(&mut self) {
        let (text, hash) = control::passphrase();
        let old = self.profile.control.hash.replace(hash);
        if let Err(why) = vault::save(&self.home.join("profile"), &self.profile) {
            self.profile.control.hash = old;
            return self.say(json!({ "is": "key", "known": old.is_some(), "problem": why }));
        }
        self.switch.revoke_all();
        if let Some((control, _)) = &self.control { control.renew(hash) }
        if let Some(local) = &self.local { local.renew(hash) }
        if let Some(mirror) = &lock(&self.watched).mirror { mirror.renew(Some(hash)) }
        self.say(json!({ "is": "key", "known": true, "secret": text.as_str() }));
        if old.is_none() {
            // The API can open now.
            let problem = if self.seats.iter().any(|seat| seat.running.is_some()) { self.open_local().err() } else { None };
            self.show_api(problem);
            for net in Net::ALL { let _ = self.offer(net); } // the terms name the port
        }
    }

    fn show_control(&self, problem: Option<String>) {
        self.say(json!({ "is": "control", "on": self.profile.control.on, "open": self.control.is_some(), "port": self.control_port(), "file": self.home.join("control.json").display().to_string(), "problem": problem }));
    }

    fn callsigns(&mut self, on: bool) {
        self.board.hide_callsigns(!on);
        self.profile.no_callsigns = !on;
        self.keep();
    }

    fn me(&self) -> Option<Identity> {
        self.profile.secret.filter(|_| FRIENDS).map(Identity::new)
    }

    fn show_friends(&self, problem: Option<String>) {
        let mut message = friends(&self.profile, problem);
        if self.dev {
            let presses: Vec<Value> = Press::ALL.iter().map(|press| json!([press, press.name(), press.action()])).collect();
            message["hands"] = json!({ "risk": self.profile.risk, "actions": ACTIONS, "presses": presses, "lets": self.profile.friends.iter().map(|friend| friend.lets).collect::<Vec<_>>() });
        }
        self.say(message);
    }

    // ---- friends at the controls

    /// What friends may do in the player's game now. Nobody anything, without the file and the player's yes to
    /// the risk.
    fn lets(&self) -> Vec<(String, Rights)> {
        known(&self.profile, self.dev).into_iter().filter(|friend| friend.lets.any()).map(|friend| (friend.name, friend.lets)).collect()
    }

    /// Looks whether the file is still there. If it is gone, so is all that needs it, at once.
    fn look_again(&mut self) -> bool {
        if self.dev && !hands::is_allowed(&self.home) {
            self.dev = false;
            lock(&self.watched).hands = false;
            self.nobody_asks(|_| true, Outcome::Refused);
            self.keep_friends(self.profile.friends.clone(), None);
        }
        self.dev
    }

    /// The player has held the button for it, or locks it for all friends.
    fn risk(&mut self, on: bool) {
        if on && !self.look_again() { return }
        let before = std::mem::replace(&mut self.profile.risk, on);
        let mut friends = self.profile.friends.clone();
        // In both cases it begins with nothing.
        friends.iter_mut().for_each(|friend| friend.lets = Rights::default());
        self.keep_friends(friends, None);
        // Not to be saved is no reason to keep it open, but one not to open it.
        if on && !before && vault::load::<Profile>(&self.home.join("profile")).ok().flatten().is_none_or(|kept| !kept.risk) {
            self.profile.risk = false;
            self.show_friends(Some("This cannot be saved, so it stays locked.".into()));
        }
    }

    fn take_from(&mut self, id: &Key, to: impl Fn(Right) -> Right) {
        let mut friends = self.profile.friends.clone();
        let Some(friend) = friends.iter_mut().find(|friend| friend.id == *id) else { return };
        friend.lets = friend.lets.less(&Rights(friend.lets.0.map(to)));
        self.keep_friends(friends, None);
    }

    /// A friend has pressed. The module has seen that it is new and really theirs. Whether it is allowed is
    /// looked up here once more, with what counts now.
    fn hand(&mut self, terms: u64, friend: Key, press: Press, number: u64, at: Instant) {
        if self.seats[Net::Iff as usize].running != Some(terms) { return }
        let open = self.look_again() && self.switch.is_sending(Net::Iff);
        let (Some(found), Some(game)) = (known(&self.profile, open).into_iter().find(|known| known.id == friend), lock(&self.watched).game.clone()) else { return };
        let right = found.lets.of(press);
        let outcome = match right {
            Right::Off => Outcome::Refused,
            _ if at.elapsed() > comms::STALE => Outcome::Late,
            _ if !self.hands.gate.pass(&friend, press, Instant::now()) || self.hands.asking.iter().any(|asking| asking.friend == friend) => Outcome::TooMany,
            _ => {
                let deed = press.deed(&share::now_all(&game).1);
                if right == Right::Yes { return self.trigger(deed, press, Hand::Friend { id: friend, name: found.name, number }) }
                self.hands.count += 1;
                let id = self.hands.count;
                self.hands.asking.push(Asking { id, friend, name: found.name, press, deed, number, until: Instant::now() + ASKED });
                self.later(id, ASKED);
                self.show_hands();
                Outcome::Asked
            }
        };
        hand_over(Act::Handled { friend, number, outcome });
    }

    fn later(&self, id: u64, wait: Duration) {
        let jobs = self.jobs.clone();
        std::thread::spawn(move || { std::thread::sleep(wait); jobs.send(Job::Over { id }) });
    }

    /// The only way to the game's keys. One at a time and once, and never again if it does not work.
    fn trigger(&mut self, deed: Deed, press: Press, by: Hand) {
        if std::mem::replace(&mut self.hands.busy, true) {
            match by {
                Hand::Friend { id, number, .. } | Hand::Asked { id, number, .. } => hand_over(Act::Handled { friend: id, number, outcome: Outcome::TooMany }),
                Hand::Player => {
                    if let Some(alarm) = &mut self.hands.alarm { alarm.note = Some("Not pressed: the game was busy with another press. Try again.".into()) }
                    self.show_hands();
                }
            }
            return;
        }
        let (port, folder, typed, jobs) = (self.options.game_port, self.options.game.clone(), self.typed.clone(), self.jobs.clone());
        std::thread::spawn(move || {
            let by_hand = lock(&typed).clone(); // it comes first for the telemetry as well
            let source = by_hand.or_else(|| share::source(port, folder.as_deref()).ok());
            let outcome = source.map_or(Outcome::NotNow, |source| hands::trigger(&source, &deed));
            jobs.send(Job::Triggered { deed, press, by, outcome })
        });
    }

    fn triggered(&mut self, deed: &Deed, press: Press, by: Hand, outcome: Outcome) {
        self.hands.busy = false;
        let maybe = matches!(outcome, Outcome::Done | Outcome::Unknown);
        let (name, asked) = match &by { Hand::Friend { name, .. } => (name.clone(), false), Hand::Asked { name, .. } => (name.clone(), true), Hand::Player => (String::new(), true) };
        if let Hand::Friend { id, number, .. } | Hand::Asked { id, number, .. } = by { hand_over(Act::Handled { friend: id, number, outcome }) }
        self.say(json!({ "is": "pressed", "name": name, "asked": asked, "words": deed.words, "text": outcome.text(), "failed": !maybe }));
        match (press, &by) {
            (Press::Destruct, Hand::Player) => if let Some(alarm) = &mut self.hands.alarm { alarm.note = Some(format!("Pressed again. {}", outcome.text())) },
            (Press::Destruct, _) if maybe => {
                self.hands.count += 1;
                self.hands.alarm = Some(Alarm { id: self.hands.count, name, asked, since: Instant::now(), note: None });
                self.later(self.hands.count, ALARM);
                let _ = self.page.send_event(ToWindow::Alarm(true));
            }
            (_, Hand::Friend { id, .. }) if maybe => {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64);
                match self.hands.done.iter_mut().rev().find(|done| done.friend == *id) {
                    Some(done) if done.words == deed.words => (done.at, done.times) = (now, done.times + 1),
                    _ => self.hands.done.push(Done { friend: *id, name, words: deed.words, at: now, times: 1 }),
                }
                if self.hands.done.len() > LISTED { self.hands.done.remove(0); }
            }
            _ => {}
        }
        self.show_hands();
    }

    /// The player's own click on what a friend has asked for.
    fn do_it(&mut self, id: u64) {
        if self.hands.busy {
            // The question stays.
            self.say(json!({ "is": "outside", "text": "Not pressed: the game was busy with another press. Press again." }));
            return self.show_hands();
        }
        let Some(at) = self.hands.asking.iter().position(|asking| asking.id == id) else { return };
        let Asking { friend, name, press, deed, number, until, .. } = self.hands.asking.remove(at);
        let open = self.look_again() && self.switch.is_sending(Net::Iff) && Instant::now() < until;
        if open && known(&self.profile, true).iter().any(|known| known.id == friend && known.lets.of(press) != Right::Off) {
            self.trigger(deed, press, Hand::Asked { id: friend, name, number });
        } else {
            hand_over(Act::Handled { friend, number, outcome: Outcome::No });
        }
        self.show_hands();
    }

    fn refuse(&mut self, id: u64, never: bool) {
        let friend = self.hands.asking.iter().find(|asking| asking.id == id).map(|asking| asking.friend);
        self.nobody_asks(|asking| asking.id == id, Outcome::No);
        if let Some(friend) = friend.filter(|_| never) { self.take_from(&friend, |right| if right == Right::Ask { Right::Off } else { right }) }
    }

    /// These questions are over, and whoever asked gets to know.
    fn nobody_asks(&mut self, which: impl Fn(&Asking) -> bool, outcome: Outcome) {
        let gone: Vec<Asking> = self.hands.asking.extract_if(.., |asking| which(asking)).collect();
        for asking in &gone { hand_over(Act::Handled { friend: asking.friend, number: asking.number, outcome }) }
        if !gone.is_empty() { self.show_hands() }
    }

    fn over(&mut self, id: u64) {
        self.nobody_asks(|asking| asking.id == id, Outcome::No);
        if self.hands.alarm.as_ref().is_some_and(|alarm| alarm.id == id) { self.boom(false) }
    }

    /// Once more on the key of the self-destruct, or the alarm is over. Nobody here knows whether pressing again
    /// stops it, and the page says so.
    fn boom(&mut self, again: bool) {
        if self.hands.alarm.is_none() { return }
        if again { return self.trigger(Press::Destruct.deed(&[]), Press::Destruct, Hand::Player) }
        self.hands.alarm = None;
        let _ = self.page.send_event(ToWindow::Alarm(false));
        self.show_hands();
    }

    fn show_hands(&self) {
        let Hands { asking, done, alarm, .. } = &self.hands;
        let asking: Vec<Value> = asking.iter().map(|a| json!({ "id": a.id, "name": a.name, "words": a.deed.words, "boom": a.press == Press::Destruct, "left": a.until.saturating_duration_since(Instant::now()).as_millis() as u64 })).collect();
        // By the name that they have now.
        let done: Vec<Value> = done.iter().map(|done| {
            let name = self.profile.friends.iter().find(|friend| friend.id == done.friend).map_or_else(|| format!("{} (removed)", done.name), |friend| friend.name.clone());
            json!([name, done.words, done.at, done.times, data_encoding::BASE64URL_NOPAD.encode(&done.friend)])
        }).collect();
        let alarm = alarm.as_ref().map(|alarm| json!({ "name": alarm.name, "asked": alarm.asked, "ago": alarm.since.elapsed().as_millis() as u64, "note": alarm.note }));
        self.say(json!({ "is": "hands", "asking": asking, "done": done, "alarm": alarm }));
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
                let new = std::mem::replace(&mut self.profile.friends, old);
                // What was taken away stays away, at least until the program closes.
                let standard = self.standard();
                let mut taken = false;
                for friend in &mut self.profile.friends {
                    let before = (friend.gives, friend.lets);
                    match new.iter().find(|now| now.id == friend.id) {
                        Some(now) => {
                            if !drawers::adds(friend.gives, now.gives, standard) { friend.gives = now.gives }
                            friend.lets = friend.lets.less(&now.lets);
                        }
                        None => friend.lets = Rights::default(),
                    }
                    taken |= before != (friend.gives, friend.lets);
                }
                problem = Some(if taken { format!("{why} What you have taken away counts only until you close VerseSquawk.") } else { why });
            }
        }
        self.tell_friends();
        self.show_friends(problem);
        self.ready(Net::Iff);
        if !self.hands.done.is_empty() { self.show_hands() }
        let may = known(&self.profile, self.dev);
        self.nobody_asks(|asking| !may.iter().any(|friend| friend.id == asking.friend && friend.lets.of(asking.press) != Right::Off), Outcome::No);
        // It needs at least one. Terms that the player reads already stay as they are, unless somebody gets
        // something else now.
        let (own, api, game) = ((share::drawers(&self.profile), self.lets(), self.dev), self.api_door(), lock(&self.watched).game.clone());
        let seat = &mut self.seats[Net::Iff as usize];
        let new = seat.plan.as_mut().is_some_and(|plan| {
            let new = (&plan.drawers, &plan.hands, plan.presses) != (&own.0, &own.1, own.2);
            (plan.drawers, plan.hands, plan.presses) = own;
            new
        });
        if self.profile.friends.is_empty() {
            seat.open = None;
            self.switch.withdraw(Net::Iff)
        } else if let (Some(plan), Some(_), true, Some(game)) = (&seat.plan, seat.running, new, game) {
            // The module goes on with it. What is more was agreed to by the hold, and here it can be read.
            let told = terms(plan, api, &game);
            self.switch.renew(plan);
            self.say(json!({ "is": "told", "net": Net::Iff, "terms": told }));
        } else if new || seat.open.is_none() {
            let _ = self.offer(Net::Iff);
        }
    }

    /// What all friends get, if IFF is set up.
    fn standard(&self) -> Option<Set> {
        self.seats[Net::Iff as usize].plan.as_ref().map(|plan| Set::standard(plan.choice))
    }

    /// Another choice for one friend. Less counts at once, more needs the player's hold.
    fn give(&mut self, name: &str, gives: Option<Set>, lets: Option<Rights>, agreed: bool) {
        let open = self.profile.risk && self.look_again();
        let mut friends = self.profile.friends.clone();
        let Some(friend) = friends.iter_mut().find(|friend| friend.name == name) else { return };
        let standard = self.standard();
        let lets = lets.filter(|_| open).unwrap_or(friend.lets);
        if !agreed && (lets.adds(&friend.lets) || drawers::adds(friend.gives, gives, standard)) {
            // The page did not know the newest state. What it wanted to take away is still taken away.
            let before = (friend.gives, friend.lets);
            friend.lets = friend.lets.less(&lets);
            if let (Some(now), Some(to)) = (friend.gives.or(standard), gives.or(standard)) {
                let less = Set::of(now.all().filter(|at| to.has(*at)));
                if less != now { friend.gives = Some(less) }
            }
            if before != (friend.gives, friend.lets) { self.keep_friends(friends, None) }
            return self.show_friends(Some(format!("To give {name} more, hold the button.")));
        }
        (friend.gives, friend.lets) = (gives, lets);
        self.keep_friends(friends, None);
    }

    /// The modules that run go on with the new list. Without friends there is nobody on the IFF net.
    fn tell_friends(&self) {
        self.friends.send_replace(known(&self.profile, self.dev));
        if self.profile.friends.is_empty() {
            self.switch.disconnect(Net::Iff, By::Itself);
        }
    }

    /// Both have compared the number, on the Tacnet.
    fn new_friend(&mut self, net: Net, terms: u64, friend: Friend) {
        if self.seats[net as usize].running != Some(terms) { return }
        let (Some(me), mut friends) = (self.me(), self.profile.friends.clone()) else { return };
        let done = friends::add(&me, &mut friends, &friend.name, friend.id);
        self.keep_friends(friends, done.err());
    }

    fn restore(&mut self, data: &str, password: &str) {
        let file = data_encoding::BASE64.decode(data.as_bytes()).map_err(|_| "This is not a backup of this program.".to_string());
        let result = file.and_then(|file| backup::read(&file, password)).and_then(|backup| {
            let mut new = self.profile.clone();
            (new.secret, new.friends) = (Some(backup.secret).filter(|_| FRIENDS), backup.friends.iter().map(|friend| Friend { lets: Rights::default(), ..friend.clone() }).collect());
            vault::save(&self.home.join("profile"), &new)?;
            Net::ALL.into_iter().for_each(|net| self.switch.disconnect(net, By::Window));
            self.leave(None);
            self.profile = new;
            for net in Net::ALL {
                self.ready(net);
                let _ = self.offer(net); // the backup is in place, whatever comes of this
            }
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
        let mut gone = Vec::new();
        for net in Net::ALL.into_iter().filter(|of| net.is_none_or(|net| net == *of)) {
            let seat = &mut self.seats[net as usize];
            (seat.plan, seat.open, seat.fresh) = (None, None, true);
            gone.push(net);
            if let Some((server, den)) = seat.den.take() { give_up(server, den, &self.jobs) }
        }
        for net in gone {
            self.switch.withdraw(net);
            self.switch.revoke(net);
            self.say(json!({ "is": "left", "net": net }));
        }
        self.rest();
    }

    /// Nothing is set up and nothing runs: then the game is left alone, too.
    fn rest(&self) {
        if self.seats.iter().all(|seat| seat.plan.is_none() && seat.running.is_none()) {
            lock(&self.watched).game = None;
        }
    }

    /// `at` is the address of a server that the player trusts, a server code, or an invite, which names one too.
    fn set_up(&mut self, at: &str, callsign: &str) -> Result<(), String> {
        let at = at.trim();
        let (server, squad) = match self.profile.server(at) {
            Some(server) => (server, ""),
            None if at.is_empty() => return Err("Paste the code of the server.".into()),
            None => match Code::read(at)? { Code::Server(server) => (server, ""), Code::Invite(server, ..) => (server, at), _ => return Err("This is not a server code. One starts with tps.".into()) },
        };
        // Only to see whether the callsign is good.
        let plan = Plan::new(Net::Stations, server.clone(), Entry::New, callsign.into(), Choice::default(), &self.profile)?;
        self.meet(Next { server, callsign: Some(plan.callsign), squad: squad.into() })
    }

    /// Goes on with a server that the player trusts, and asks about any other.
    fn meet(&mut self, next: Next) -> Result<(), String> {
        let known = share::trust(&self.profile, &next.server)?;
        // An old code of a server that has become private since then does not make us lose the pass.
        let pass = next.server.pass.or_else(|| self.profile.server(&next.server.address)?.pass);
        let next = Next { server: Server { pass, ..next.server }, ..next };
        if let Trust::New = known {
            self.say(json!({ "is": "trust", "address": next.server.address, "fingerprint": fingerprint_text(&next.server.fingerprint), "squad": next.callsign.is_none() }));
        }
        self.next = Some(next);
        if let Trust::Known = known { self.trusted() } else { Ok(()) }
    }

    /// The player trusts the server, or did so before.
    fn trusted(&mut self) -> Result<(), String> {
        let Some(Next { server, callsign, squad }) = self.next.take() else { return Ok(()) };
        let last = self.profile.last.clone();
        self.profile.trust(&server);
        if callsign.is_none() { self.profile.last = last } else { self.profile.callsign = callsign.clone() }
        vault::save(&self.home.join("profile"), &self.profile)?;
        let Some(callsign) = callsign else { return self.enter(server, &squad) };
        self.say(json!({ "is": "ready_to_start", "server": server.address, "callsign": callsign }));
        for net in Net::ALL {
            let seat = &mut self.seats[net as usize];
            match &mut seat.plan {
                // The place in the squad stays.
                Some(plan) if net == Net::Tacnet && squad.is_empty() && plan.server == server => plan.callsign = callsign.clone(),
                _ => { self.leave(Some(net)); if net != Net::Tacnet { self.ready(net) } }
            }
            self.offer(net)?;
        }
        if squad.is_empty() { Ok(()) } else { self.enter(server, &squad) }
    }

    /// Sets this net up with the server and the callsign that are for everybody. Friends need somebody to be there.
    fn ready(&mut self, net: Net) {
        if self.seats[net as usize].plan.is_some() || net == Net::Iff && self.profile.friends.is_empty() { return }
        let (Some(server), Some(callsign)) = (self.profile.last.as_ref().and_then(|last| self.profile.server(last)), self.profile.callsign.clone()) else { return };
        self.seats[net as usize].plan = Plan::new(net, server, Entry::New, callsign, self.profile.wants(net), &self.profile).ok();
    }

    /// Another squad: by its code, by an invite, or a new one. The player has to agree to it like to every other one.
    fn squad(&mut self, code: &str) -> Result<(), String> {
        let Some(server) = self.profile.last.as_ref().and_then(|last| self.profile.server(last)) else { return Ok(()) };
        match Code::read(code.trim()) {
            Ok(Code::Invite(other, ..)) if other != server => self.meet(Next { server: other, callsign: None, squad: code.into() }),
            _ => self.enter(server, code),
        }
    }

    fn enter(&mut self, server: Server, code: &str) -> Result<(), String> {
        let code = code.trim();
        let entry = match (read_short(code), code) {
            (_, "") => Ok(Entry::New),
            (Some((squad, secret)), _) => Ok(Entry::Code { squad, secret: Secret::Short(secret) }),
            _ if !code.contains('.') => Err("A squad code has nine letters and digits, such as K7M2Q-83TF.".to_string()),
            _ => match Code::read(code) {
                Ok(Code::Invite(_, squad, secret)) => Ok(Entry::Code { squad, secret: Secret::Long(secret) }),
                Ok(_) => Err("This is no invite to a squad.".into()),
                Err(why) => Err(why),
            },
        };
        self.leave(Some(Net::Tacnet));
        let Some(callsign) = self.profile.callsign.clone() else { return Ok(()) };
        self.seats[Net::Tacnet as usize].plan = Some(Plan::new(Net::Tacnet, server, entry?, callsign, self.profile.wants(Net::Tacnet), &self.profile)?);
        self.offer(Net::Tacnet)
    }

    /// Whoever waits for the game tries it at the next opportunity.
    fn passphrase(&mut self, text: Zeroizing<String>) {
        let source = share::typed(self.options.game_port, self.options.game.as_deref(), Zeroizing::new(text.trim().to_string()));
        *lock(&self.typed) = Some(source);
    }

    /// Takes over what a connected net sends now, and shows it with the terms for all of it. False if none runs.
    fn follow(&mut self, net: Net) -> bool {
        let (api, game) = (self.api_door(), lock(&self.watched).game.clone());
        let seat = &mut self.seats[net as usize];
        let (Some(plan), Some(id), Some(game), Some((now, asked))) = (&mut seat.plan, seat.running, game, self.switch.gives(net)) else { return false };
        (plan.choice, seat.asked) = (now, asked);
        let told = terms(plan, api, &game);
        self.say(json!({ "is": "gives", "net": net, "id": id, "choice": now, "asked": asked, "terms": told }));
        self.want(net, asked.unwrap_or(now));
        self.remember_choice(net);
        true
    }

    fn want(&mut self, net: Net, choice: Choice) {
        if self.profile.want(net, choice) { self.keep() }
    }

    /// The next start offers what went out last, and nothing that was switched off since.
    fn remember_choice(&mut self, net: Net) {
        let mut parts = self.profile.recall.clone();
        let Some(plan) = &self.seats[net as usize].plan else { return };
        parts.iter_mut().filter(|part| part.net == net).for_each(|part| part.choice = plan.choice);
        if parts != self.profile.recall { self.recalled(parts) }
    }

    /// Another choice for the people of a net.
    fn choose(&mut self, net: Net, choice: Choice) -> Result<(), String> {
        // Once more, as the module may have begun since the click. The same choice twice changes nothing.
        if self.switch.adjust(net, choice).is_some() && self.follow(net) { return Ok(()) }
        self.want(net, choice.on(net));
        if let Some(plan) = &mut self.seats[net as usize].plan { let _ = plan.choose(net, choice, &self.profile); }
        self.offer(net)
    }

    /// Shows the terms for the next connection. Earlier ones cannot be agreed to any more. The game does not
    /// have to run for it: whoever is connected waits for it.
    fn offer(&mut self, net: Net) -> Result<(), String> {
        let (api, lets, dev) = (self.api_door(), self.lets(), self.dev);
        self.switch.withdraw(net);
        let seat = &mut self.seats[net as usize];
        seat.open = None;
        if let Some(plan) = seat.plan.as_mut().filter(|_| net == Net::Iff) { (plan.hands, plan.presses) = (lets, dev) }
        // While its module still ends, this waits for `ended`.
        let (Some(plan), None) = (&seat.plan, seat.running) else { return Ok(()) };
        if net == Net::Iff && self.profile.friends.is_empty() { return Ok(()) }
        // One connection to the game is enough for all nets.
        let game = lock(&self.watched).game.get_or_insert_with(|| attend(self.options.game_port, self.options.game.clone(), self.typed.clone())).clone();
        let terms = terms(plan, api, &game);
        let squad = match &plan.entry { Entry::Code { squad, .. } | Entry::Back(squad) if net == Net::Tacnet => Some(String::from_utf8_lossy(squad).into_owned()), _ => None };
        let id = self.switch.offer(plan);
        seat.open = Some(id);
        let message = json!({ "is": "terms", "id": id, "terms": terms, "net": net, "choice": plan.choice, "server": plan.server.address, "callsign": plan.callsign, "starts": net == Net::Tacnet && matches!(plan.entry, Entry::New), "back": matches!(plan.entry, Entry::Back(_)), "squad": squad });
        self.say(message);
        Ok(())
    }

    /// Starts the comms module of this net. It runs beside those of the other nets.
    fn agree(&mut self, net: Net, terms: u64, by: By) {
        let seat = &mut self.seats[net as usize];
        if seat.running.is_some() { return }
        let agreed = seat.open.take() == Some(terms) && self.switch.agree(net, terms, by);
        (seat.running, seat.fresh) = (Some(terms), false);
        let plan = seat.plan.clone();
        let den = seat.den.take();
        RUNS.fetch_add(1, Ordering::SeqCst); // first, so that closing the window waits for what comes now
        let game = lock(&self.watched).game.clone();
        if den.is_some() { RUNS.fetch_sub(1, Ordering::SeqCst); } // it counts with this module now
        let started = match (plan, game) {
            (Some(plan), Some(game)) if agreed => self.start(plan, game, terms, den),
            _ => Err(("Nothing was sent.".into(), den)),
        };
        if let Err((why, den)) = started {
            let _ = self.jobs.send(Job::Ended { net, end: Err(why), den: den.map(|(_, den)| den), been: false });
        }
    }

    /// The page and API for this computer, if they are on and there is a passphrase.
    fn open_local(&mut self) -> Result<(), String> {
        if let (None, Some(port)) = (&self.local, self.api_door()) {
            let place = Place::take(&self.home)?; // first, because its reason is the better one
            self.open_at(place, api::open_door(Some(port))?)?;
            self.show_api(None);
        }
        Ok(())
    }

    fn open_at(&mut self, place: Place, door: Door) -> Result<(), String> {
        let Some(hash) = self.profile.control.hash else { return Ok(()) };
        self.local = Some(api::open(place, door, hash, self.board.clone())?);
        Ok(())
    }

    fn start(&mut self, plan: Plan, game: watch::Receiver<Game>, terms: u64, den: Option<(Server, Den)>) -> Result<(), (String, Option<(Server, Den)>)> {
        if let Err(why) = self.open_local() {
            // The terminal client can have the API. That is no reason to stay off the net.
            if Place::take(&self.home).is_ok() { return Err((why, den)) }
            self.show_api(Some(why));
        }
        let (page, jobs, net) = (self.page.clone(), self.jobs.clone(), plan.net);
        let been = Arc::new(AtomicBool::new(false));
        let came_in = been.clone();
        let silent = AtomicBool::new(true);
        let (switch, crowd) = (self.switch.clone(), self.board.clone());
        let tell = Box::new(move |event| {
            switch.hear(net, terms, &event);
            // The others do not go on either: nobody is left who could tell them anything new. Only the strangers
            // go alone, if the game is still there and says nothing.
            let alone = matches!(event, Event::GameOver) && net == Net::Stations && switch.is_on_air();
            if let (Event::GameOver, false) = (&event, alone) { switch.halt(By::Itself) }
            match &event {
                // Only the start of a transmission counts: who ends one net after the other gets all of them back.
                Event::Sent { .. } => if silent.swap(false, Ordering::SeqCst) { drop(jobs.send(Job::OnAir)) },
                Event::Cut | Event::GameOver | Event::Retuned => { silent.store(true, Ordering::SeqCst); if net == Net::Iff { drop(jobs.send(Job::Silent)) } }
                Event::Paused if net == Net::Iff => drop(jobs.send(Job::Silent)),
                Event::Door { .. } => came_in.store(true, Ordering::SeqCst),
                Event::Hand { friend, press, number, at } => drop(jobs.send(Job::Hand { terms, friend: *friend, press: *press, number: *number, at: *at })),
                Event::Friend(friend) => drop(jobs.send(Job::Friend { net, terms, friend: friend.clone() })),
                _ => {}
            }
            if let (Event::Group(_), true) = (&event, crowd.has_demo()) { return } // `watch_game` shows those
            if let Some(mut message) = message(event) {
                (message["net"], message["terms"]) = (json!(net), json!(terms));
                if alone { message["alone"] = json!(true) }
                if message["is"] == "sent" { message["other"] = json!(switch.is_by_other(net)) }
                drop(page.send_event(ToWindow::Page(message)));
            }
        });
        let (acts, inbox) = mpsc::unbounded_channel();
        match net { Net::Tacnet => *lock(&ACTS) = Some(acts), Net::Iff => *lock(&HANDS) = Some(acts), Net::Stations => {} }
        let controls = Controls { orders: self.switch.orders(net), acts: inbox, friends: self.friends.subscribe(), terms, hands: self.dev, den: den.map(|(_, den)| den) };
        let (mut profile, board, jobs) = (self.profile.clone(), self.board.clone(), self.jobs.clone());
        profile.friends = known(&self.profile, self.dev);
        std::thread::spawn(move || {
            // Whatever goes wrong in there, the desk has to hear that it is over.
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| comms::run(plan, &profile, game, &board, controls, tell)));
            match net { Net::Tacnet => *lock(&ACTS) = None, Net::Iff => *lock(&HANDS) = None, Net::Stations => {} }
            let (end, den) = end.unwrap_or_else(|_| (Err("The comms module failed. Nothing more is sent.".into()), None));
            let _ = jobs.send(Job::Ended { net, end, den, been: been.load(Ordering::SeqCst) });
        });
        Ok(())
    }

    fn ended(&mut self, net: Net, end: Result<String, String>, den: Option<Den>, been: bool) {
        self.switch.ended(net);
        if net == Net::Iff { self.nobody_asks(|_| true, Outcome::No) }
        let seat = &mut self.seats[net as usize];
        seat.running = None;
        // Whoever connects again agrees to what they wanted last.
        if let (Some(asked), Some(plan)) = (seat.asked.take(), &mut seat.plan) { plan.choice = asked }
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
        self.say(everybody(&self.board.shown()));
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

/// The terms for the page. It speaks of friends, the squad and strangers, and not of nets.
fn terms(plan: &Plan, api: Option<u16>, game: &watch::Receiver<Game>) -> Vec<Value> {
    let start = "One hold starts everything that is ready: friends, squad and strangers. If the game does not run yet, that waits for it, for up to 2 minutes. Strangers wait until you are on a shard. Something new after that needs one more click.";
    let terms = share::terms(plan, api, &share::now_words(game, plan), &[], start, "Click \"Stop uplink\", or close this window. That ends it for everybody.");
    terms.iter().skip(1).map(|(head, lines)| json!({ "head": head, "lines": lines.iter().map(|line| plainly(line)).collect::<Vec<_>>() })).collect()
}

/// The names of the nets are for the terminal client and the API.
fn plainly(text: &str) -> String {
    const WORDS: [(&str, &str); 8] = [("you also use All stations: which contact there is you,", "strangers see you too: which of the callsigns there is yours,"), ("and that you use IFF, but", "and that you have friends here, but"), ("If you use two nets", "It can tell that"), ("there, it can tell that both are you.", "all of your connections are yours."), ("the shard, the transmission ends.", "the shard, this ends, until you click \"Refresh uplink\"."), ("for this net only", "for these people only"), ("Only while you transmit on this net.", "Only while your uplink runs."), ("until you disconnect", "until you stop")];
    WORDS.iter().fold(text.to_string(), |text, (net, plain)| text.replace(net, plain))
}

/// Not on the desk's own thread, as the server may be slow. The place counts as a run until then.
fn give_up(server: Server, den: Den, jobs: &Sender<Job>) {
    let jobs = jobs.clone();
    std::thread::spawn(move || {
        comms::give_up(&server, den);
        let _ = jobs.send(Job::GaveUp);
    });
}

/// What the page gets to know about the switches.
fn said(what: Said) -> Value {
    let held = |is: &str, net: Option<Net>, what: What, done: bool| json!({ "is": is, "net": net, "what": what, "done": done });
    match what {
        Said::Held { net, what } => held("held", net, what, false),
        Said::LetGo { net, what, done } => held("letgo", net, what, done),
        Said::Agree { .. } => Value::Null, // that is for the desk
        Said::Drop { net } => json!({ "is": "drop", "net": net }),
        Said::CalledOff { net } => json!({ "is": "calledoff", "net": net }),
        Said::Going { net } => json!({ "is": "going", "net": net }),
        Said::Expired { net } => json!({ "is": "expired", "net": net }),
        Said::Grants(grants) => json!({ "is": "grants", "nets": Net::ALL.map(|net| (net.key(), grants[net as usize])).into_iter().collect::<std::collections::BTreeMap<_, _>>() }),
        Said::Note(text) => json!({ "is": "outside", "text": text }),
    }
}

/// The friends as all others here get to know them: what they may do in the player's game is only there with
/// the file and the player's yes to the risk.
fn known(profile: &Profile, dev: bool) -> Vec<Friend> {
    profile.friends.iter().map(|friend| Friend { lets: if dev && profile.risk { friend.lets } else { Rights::default() }, ..friend.clone() }).collect()
}

/// Hands it to the module on IFF, if one runs.
fn hand_over(act: Act) {
    if let Some(acts) = &*lock(&HANDS) { let _ = acts.send(act); }
}

/// Who is there, from all nets.
fn everybody(all: &Value) -> Value {
    json!({ "is": "contacts", "demo": all["demo"], "contacts": all["contacts"], "nets": all["nets"] })
}

/// The list, and the player's own code for their friends.
fn friends(profile: &Profile, problem: Option<String>) -> Value {
    let names: Vec<&str> = profile.friends.iter().map(|friend| friend.name.as_str()).collect();
    let code = profile.secret.filter(|_| FRIENDS).map(|secret| Code::Friend(Identity::new(secret).id()).write());
    let gives: Vec<Option<Vec<usize>>> = profile.friends.iter().map(|friend| friend.gives.map(|set| set.all().collect())).collect();
    json!({ "is": "friends", "possible": FRIENDS, "names": names, "gives": gives, "code": code, "problem": problem })
}

/// What the page gets to know of it. The passphrase for the API is not among it.
fn message(event: Event) -> Option<Value> {
    Some(match event {
        Event::Ready => json!({ "is": "ready" }),
        Event::Door { code, invite, closed } => json!({ "is": "door", "code": code, "invite": invite, "closed": closed }),
        Event::Crew(others) => json!({ "is": "crew", "others": others }),
        Event::Entered => json!({ "is": "entered" }),
        Event::Wrong => json!({ "is": "wrong" }),
        Event::Sent { .. } => json!({ "is": "sent" }),
        Event::Gives(choice) => json!({ "is": "heard", "choice": choice }),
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
                Sight::Done(_) => ("done", None, Some(format!("{name} is your friend now. From now on you see each other on every shard."))),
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
        Event::Pressed { name, press, number } => json!({ "is": "went", "name": name, "press": press, "number": number }),
        Event::Friend(_) | Event::Hand { .. } => return None,
    })
}

/// Tells the page which vehicle the player controls, for the colours, and what a message would say now.
fn watch_game(watched: &Mutex<Watched>, page: &EventLoopProxy<ToWindow>, board: &Board) {
    let (mut shown, mut clients) = (Value::Null, None);
    let (mut readings, mut looks) = (Value::Null, 0u32);
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let (game, listen, open, hands) = { let now = lock(watched); (now.game.clone(), now.mirror.as_ref().map(Mirror::clients), now.drawers, now.hands) };
        if listen != clients {
            clients = listen;
            if page.send_event(ToWindow::Page(json!({ "is": "listeners", "count": clients }))).is_err() { return }
        }
        looks += 1;
        if looks % 4 == 0 && board.has_demo() && page.send_event(ToWindow::Page(everybody(&board.shown()))).is_err() { return }
        if !open {
            readings = Value::Null;
        } else if readings.is_null() || looks % 2 == 0 {
            let new = both(game.as_ref(), board, hands);
            if new != readings {
                readings = new.clone();
                if page.send_event(ToWindow::Page(new)).is_err() { return }
            }
        }
        let Some(game) = game else {
            shown = Value::Null;
            continue;
        };
        // Why there is no game, if there is none.
        let ended = match &*game.borrow() { Game::Ended(ending) => Some(*ending), _ => None };
        let own = share::own_vehicle(&game);
        let message = json!({
            "is": "now",
            "class": own.as_ref().map(|(class, _)| class),
            "ship": own.as_ref().map(|(_, name)| name),
            "signal": matches!(&*game.borrow(), Game::Playing(_, at) if at.elapsed() < share::GAME_SILENT),
            "shard": share::shard(&game).is_some(), // which one it is does not leave the program
            "mine": mine(&game),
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

/// What the page writes beside each row: the player's own values, also those that nobody gets. No money: somebody may
/// be watching a stream.
fn mine(game: &watch::Receiver<Game>) -> Value {
    let (beacon, values) = share::now_all(game);
    let value = |path: &str| drawers::item(path).and_then(|at| values.get(at)?.clone());
    let speed = value("vehicle.state.flight.instruments.speed").and_then(|speed| speed.split(' ').next()?.parse::<f64>().ok()).map(f64::round);
    json!({ "handle": beacon.handle, "ship": beacon.ship, "status": beacon.status, "place": beacon.place, "condition": beacon.condition, "speed": speed })
}

/// Every value as it is for the player now, whether they give it or not, and what their friends give them.
fn both(game: Option<&watch::Receiver<Game>>, board: &Board, hands: bool) -> Value {
    let lets = |gift: &roster::Gift| hands.then(|| json!({ "rights": gift.lets.rights, "answer": gift.lets.answer.map(|(number, outcome)| (number, outcome.text(), outcome == Outcome::Asked)) }));
    let mine = game.map(share::now_all).map(|(beacon, values)| Given::new(Set::of(0..ITEMS.len()), &beacon, values).values).unwrap_or_default();
    let theirs: Vec<(String, Value)> = board.gifts().into_iter().map(|(name, gift)| (name, json!({ "set": gift.given.set.all().filter(|at| *at < ITEMS.len()).collect::<Vec<_>>(), "values": gift.given.values, "age": gift.at.elapsed().as_secs(), "lets": lets(&gift) }))).collect();
    json!({ "is": "readings", "mine": mine, "theirs": theirs })
}

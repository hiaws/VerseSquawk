//! The client as a window. The page inside only shows things and passes on what the player does.
//! What may be sent is decided here, with the same code as in the terminal.
//!
//! The page comes out of this program, not from the network, and no port is opened for it. It gets
//! names from other players, so it treats all it gets as text.
#![cfg_attr(windows, windows_subsystem = "windows")]
use serde::Deserialize;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::BTreeMap;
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
use verseband::ally::Sight;
use verseband::backup::{self, Backup};
use verseband::codes::{fingerprint_text, read_short, short_text, Code, Key, Name, Server, Short};
use verseband::comms::{self, Act, Controls, Den, Event, Who};
use verseband::control::{self, Control};
use verseband::drawers::{self, Given, Set, GROUPS, ITEMS};
use verseband::fit::{About, Fit, HAND_OVER};
use verseband::alias::{self, Named, Own};
use verseband::friends::{self, Friend, Identity};
use verseband::hands::{self, Deed, Gate, Outcome, Press, Right, Rights, ACTIONS};
use verseband::mirror::Mirror;
use verseband::model::{tidy, Choice, Intent, Needs, Net, Team};
use verseband::places;
use verseband::wing::Kind;
use verseband::knock::Secret;
use verseband::once::{self, Claim};
use verseband::overture::{self, Step};
use verseband::roster;
use verseband::share::{self, Entry, Plan, Trust};
use verseband::sighting::{attend, Ending, Game, Typed};
use verseband::startup::{self, Startup};
use verseband::switch::{By, Said, Switch, What};
use verseband::vault::{self, ControlChoice, Part, Profile};
use verseband::apps::{self, Running};
use verseband::api::{self, Board, Door, Local, Place, Site, World, UPLINKS};
use verseband::demo::Cast;
use verseband::{update, FRIENDS};
use wry::http::{header, Request, Response};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};
use zeroize::Zeroizing;

/// The page, its font and its sounds.
const FILES: &[(&str, &str, &[u8])] = &[
    ("/", "text/html; charset=utf-8", include_bytes!("../window/index.html")),
    ("/window.css", "text/css; charset=utf-8", include_bytes!("../window/window.css")),
    ("/themes.js", "text/javascript; charset=utf-8", include_bytes!("../window/themes.js")),
    ("/lang.js", "text/javascript; charset=utf-8", include_bytes!("../window/lang.js")),
    ("/lang/de.js", "text/javascript; charset=utf-8", include_bytes!("../window/lang/de.js")),
    ("/sound.js", "text/javascript; charset=utf-8", include_bytes!("../window/sound.js")),
    ("/window.js", "text/javascript; charset=utf-8", include_bytes!("../window/window.js")),
    ("/status.js", "text/javascript; charset=utf-8", include_bytes!("../window/status.js")),
    ("/wing.js", "text/javascript; charset=utf-8", include_bytes!("../window/wing.js")),
    ("/operation.js", "text/javascript; charset=utf-8", include_bytes!("../window/operation.js")),
    ("/places.csv", "text/csv; charset=utf-8", include_bytes!("../places.csv")),
    ("/people.js", "text/javascript; charset=utf-8", include_bytes!("../window/people.js")),
    ("/settings.js", "text/javascript; charset=utf-8", include_bytes!("../window/settings.js")),
    ("/guide.js", "text/javascript; charset=utf-8", include_bytes!("../window/guide.js")),
    ("/hands.js", "text/javascript; charset=utf-8", include_bytes!("../window/hands.js")),
    ("/oxanium.woff2", "font/woff2", include_bytes!("../window/oxanium.woff2")),
    ("/sounds/spinup.mp3", "audio/mpeg", include_bytes!("../window/sounds/spinup.mp3")),
    ("/sounds/charge.mp3", "audio/mpeg", include_bytes!("../window/sounds/charge.mp3")),
    ("/sounds/slam.mp3", "audio/mpeg", include_bytes!("../window/sounds/slam.mp3")),
    ("/sounds/cut.mp3", "audio/mpeg", include_bytes!("../window/sounds/cut.mp3")),
    ("/sounds/release.mp3", "audio/mpeg", include_bytes!("../window/sounds/release.mp3")),
    ("/sounds/relay.mp3", "audio/mpeg", include_bytes!("../window/sounds/relay.mp3")),
    ("/licences.txt", "text/plain; charset=utf-8", verseband::LICENCES.as_bytes()),
    ("/sounds/restore.mp3", "audio/mpeg", include_bytes!("../window/sounds/restore.mp3")),
    ("/sounds/relay2.mp3", "audio/mpeg", include_bytes!("../window/sounds/relay2.mp3")),
    ("/sounds/here.mp3", "audio/mpeg", include_bytes!("../window/sounds/here.mp3")),
];
/// The page may load its own files and nothing else.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
/// Windows shows a page from this program under this name. It is not a real address.
const HOME: &str = if cfg!(any(windows, target_os = "android")) { "http://transponder.localhost/" } else { "transponder://localhost/" };

const SIZE: (f64, f64) = (860.0, 870.0);
/// The whole window needs so much. On a larger screen, the page makes everything larger.
const LEAST: (f64, f64) = (800.0, 560.0);
/// Beside the game: only the title, the servers and the key at the bottom. It can be made wider.
const DOCKED: (f64, f64) = (640.0, 198.0);

/// This size, or what fits on this screen above the taskbar.
fn fitting(screen: Option<MonitorHandle>, (width, height): (f64, f64)) -> LogicalSize<f64> {
    let screen = screen.map_or(LogicalSize::new(1200.0, 1200.0), |screen| screen.size().to_logical(screen.scale_factor()));
    LogicalSize::new(width.min(screen.width), height.min(screen.height - 60.0))
}

/// The window grows to the right and down. If it would leave the screen by that, it moves back as far as it has to.
fn resize(window: &tao::window::Window, to: (f64, f64)) {
    let screen = window.current_monitor();
    let (before, inside, size) = (window.outer_size(), window.inner_size(), fitting(screen.clone(), to));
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

/// How the window was before it was docked: its size, and whether it had the whole screen.
type Before = Option<((f64, f64), bool)>;

fn dock(window: &tao::window::Window, on: bool, before: &mut Before) {
    if on == before.is_some() { return }
    if on {
        let full = window.is_maximized();
        if full { window.set_maximized(false) }
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        *before = Some(((size.width, size.height), full));
        window.set_min_inner_size(Some(LogicalSize::new(DOCKED.0, DOCKED.1)));
        resize(window, DOCKED);
        window.set_max_inner_size(Some(LogicalSize::new(4000.0, DOCKED.1)));
    } else if let Some((size, full)) = before.take() {
        window.set_max_inner_size(None::<LogicalSize<f64>>);
        window.set_min_inner_size(Some(fitting(window.current_monitor(), LEAST)));
        resize(window, size);
        if full { window.set_maximized(true) }
    }
}

/// What the page may ask for.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
enum Ask {
    Hello,
    /// A server, by its code or as one that is trusted, and the callsign, which is for all of them. Another callsign
    /// ends what runs.
    Setup { server: String, callsign: String, name: Option<String> },
    Trust,
    Passphrase { text: String },
    /// What the people of this net get. While it is connected, less counts at once, and more waits for `Refresh`.
    Choose { net: Net, choice: Choice },
    /// The player clicked to send this as well, which the window has named to them.
    Refresh { net: Net, terms: u64, choice: Choice },
    /// The squad for the next agreement: its code, an invite, or nothing for a new one. Whoever is in
    /// another one leaves it. Without a squad, it is `Leave`. `needs` is what a new squad requires of its members, or what
    /// the player has read that this one does.
    Squad { code: String, #[serde(default)] needs: Needs },
    /// The player agreed to these terms, by the hold that starts everything, or by a click for one net more: the
    /// net connects, and goes on air as soon as it can.
    Agree { net: Net, terms: u64 },
    /// The player presses a button that has to be held, or lets it go.
    Hold { on: bool },
    /// The player clicked to go on air again. Good only while the module runs with these terms.
    Transmit { net: Net, terms: u64 },
    /// Ends everything on this server, or on all of them.
    Stop,
    StopAll,
    /// The status that the player has set. It goes to whom they give it, on all servers, at once.
    Status { intent: Intent },
    /// The window shows another server. Nothing else changes.
    Show,
    /// What the player calls this server. Nobody else gets to know it.
    Rename { name: String },
    /// Forgets this server, while no uplink is on there.
    RemoveServer,
    /// Forgets what was set up for this net, or for all.
    Leave { net: Option<Net> },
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
    /// Ask somebody in the squad or a stranger to be friends. A stranger gets the player's in-game handle with it, so
    /// that came from a hold, as does the yes to a stranger.
    Ally { net: Net, id: String },
    /// A yes to the number has to name it.
    Answer { net: Net, id: String, yes: bool, number: Option<String> },
    /// To a stranger, about forming a squad: "ask", "yes", "no" or "off". The first two came from a hold, and tell
    /// them the player's in-game handle, and what the player's squad requires.
    Overture { id: String, wish: String, #[serde(default)] needs: Needs },
    /// The player goes into this squad of the wing, or into none.
    Join { squad: Option<Team> },
    /// The same for somebody else. Only who leads can do it.
    Move { ids: Vec<String>, squad: Option<Team> },
    /// The player leads the squad and hands that over.
    Lead { id: String },
    /// The player leads the squad and closes it for everybody.
    Abandon,
    /// Where everybody is to meet, as the table of places has it, or nowhere. For who leads and the officers.
    Rally { place: Option<String> },
    /// Whether this member is an officer, who may put others into squads, too.
    Allow { id: String, yes: bool },
    /// The icon of a squad in the wing.
    Sign { squad: Team, icon: Option<Kind> },
    /// Takes a member out of the squad, or all who are there and do not transmit.
    Remove { id: String },
    Silent,
    /// Does not show this stranger any more, or shows all again who were muted.
    Mute { id: String },
    Unmute,
    /// The player's own telemetry for other programs on this computer.
    Mirror { on: bool },
    /// The API for other programs on this computer, and made-up players in it.
    Api { port: u16 },
    Demo { on: bool, cast: Option<Cast> },
    /// Whether other programs here can switch the nets, and a new passphrase for them.
    Control { on: bool, port: u16 },
    Rekey,
    /// Shows or hides the panel, see `apps`.
    Panel { on: bool },
    /// The same hold also lets them do it with these terms, until this program closes or the player stops in the
    /// window. Only if they may do such things at all.
    Lend { net: Net, terms: u64 },
    /// One line for each player, also at the next start.
    Less { on: bool },
    /// The language of the window.
    Lang { lang: String },
    /// How loud the page is.
    Sound { level: u8, muted: bool },
    /// No, do not bring back what was on air last. It is forgotten then.
    Forget,
    /// The same, if the player has not switched it off: a server says that this version is too old.
    Soon,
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
    /// Whether Windows opens Verseband. Without a wish, only how it is now.
    Startup { on: Option<bool> },
    /// The window fills the screen, or not any more.
    Full,
    Dock { on: bool },
}

/// What the page asks for, and about which server: its place in the list.
#[derive(Deserialize)]
struct Asked {
    #[serde(default)]
    site: usize,
    #[serde(flatten)]
    ask: Value,
}

fn asked(text: &str) -> Option<(usize, Ask)> {
    let Asked { site, ask } = serde_json::from_str(text).ok()?;
    Some((site, serde_json::from_value(ask).ok()?))
}

type Called = (String, String);

/// Who of the friends is there, and what they call themselves.
fn called(all: &Value) -> Vec<Called> {
    let text = |value: &Value| value.as_str().map(str::to_string);
    all["contacts"].as_array().into_iter().flatten().filter(|one| one["lost"] != true).filter_map(|one| Some((text(&one["friend_name"])?, text(&one["callsign"])?))).collect()
}

/// What comes to the desk: from the page, and from the modules that run. With each comes the server that it is about.
enum Job {
    Ask(Ask),
    /// The friends who are there, each with the name in the list and the callsign.
    Names(Vec<Called>),
    /// The game has said the player's own name.
    Named(Named),
    /// Gained by the uplink that began with this id of ours.
    Friend { me: Option<Key>, friend: Friend },
    /// With the place in the squad, if it is still there, and whether the module was in one at all.
    Ended { net: Net, end: Result<String, String>, den: Option<Den>, been: bool },
    /// A transmission has begun: this is what the next start offers.
    OnAir,
    /// The player is in the squad on this server now.
    CameIn,
    /// The squad requires this, and the player has not agreed to it yet.
    Needs(Needs),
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
    /// Whether the player sees the panel with this key now.
    Seen(Key, bool),
    /// The panel has ended, and with it its key.
    Closed(Key),
}

/// Whose press it is that goes to the game.
#[derive(Clone)]
enum Hand {
    /// A friend's, whom the player lets press. With the server and the number of the message, for the answer.
    Friend { at: usize, id: Key, name: String, number: u64 },
    /// The player's, because this friend has asked.
    Asked { at: usize, id: Key, name: String, number: u64 },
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
    /// The server over which it came.
    at: usize,
    friend: Key,
    name: String,
    press: Press,
    deed: Deed,
    /// What the player should know before they say yes.
    why: Option<&'static str>,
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
    Ask(usize, Ask),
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
    /// The game has begun to send, and no uplink is on.
    Game,
}

#[derive(Default)]
struct Options {
    game: Option<PathBuf>,
    game_port: Option<u16>,
    api_port: Option<u16>,
    no_api: bool,
    no_update_check: bool,
    home: Option<PathBuf>,
    /// Windows has started it, so it stays out of the way.
    at_login: bool,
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
                "--no-update-check" => o.no_update_check = true,
                "--home" => o.home = Some(value()?.into()),
                startup::AT_LOGIN => o.at_login = true,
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
        return update::say_version("verseband");
    }
    let options = Options::read();
    let home = match &options {
        Ok(Options { home: Some(home), .. }) => Ok(home.clone()),
        _ => vault::home("Verseband", &["VerseSquawk", "Transponder"]),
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
    let size = fitting(events.primary_monitor(), SIZE);
    let at_login = matches!(&options, Ok(Options { at_login: true, .. }));
    let window = WindowBuilder::new()
        .with_title("Verseband")
        .with_window_icon(Icon::from_rgba(include_bytes!("../icon/verseband.rgba").to_vec(), 64, 64).ok())
        .with_inner_size(size)
        .with_min_inner_size(fitting(events.primary_monitor(), LEAST))
        .with_decorations(false)
        .with_visible(!at_login)
        .with_background_color((19, 20, 22, 255))
        .build(&events)
        .expect("Windows can open a window");

    let (asks, inbox) = channel();
    let watched: Arc<Mutex<Watched>> = Arc::default();
    let world = World::default();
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
                if let Some((site, ask)) = asked(request.body()) {
                    let _ = proxy.send_event(ToWindow::Ask(site, ask));
                }
            }
        })
        .with_url(HOME)
        .build(&window)
        .expect("this computer has the WebView2 runtime, as every Windows 11 has");
    if at_login {
        window.set_minimized(true);
        window.set_visible(true);
    }

    let own_home = matches!(&options, Ok(Options { home: Some(_), .. }));
    let (back, folder) = (events.create_proxy(), home.clone());
    let updates = Updates::start(home.as_ref().ok().map(|home| home.join("updates")), !matches!(&options, Ok(Options { no_update_check: false, .. })), events.create_proxy());
    let mut renewed: Option<PathBuf> = None;
    // An alarm runs, and whether it is the only reason why the window is above all others.
    let (mut alarm, mut raised) = (false, false);
    let (mut docked, mut full): (Before, bool) = (None, false);
    let desk = Desk::new(options, home, events.create_proxy(), world.clone(), watched, asks.clone());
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
            world.switches().iter().for_each(Switch::close);
            window.set_visible(false);
            // A place in a squad may still be kept.
            let _ = asks.send((0, Job::Ask(Ask::Leave { net: None })));
            if RUNS.load(Ordering::SeqCst) == 0 {
                *flow = ControlFlow::Exit;
            }
        };
        match event {
            Happened::WindowEvent { event: WindowEvent::CloseRequested, .. } => close(flow),
            Happened::WindowEvent { event: WindowEvent::Focused(true), .. } => window.request_user_attention(None),
            // Also by a double click on the title, or by the keys of Windows.
            Happened::WindowEvent { event: WindowEvent::Resized(_), .. } => if full != window.is_maximized() {
                full = !full;
                let _ = page.evaluate_script(&format!("receive({})", json!({ "is": "window", "do": "full", "on": full })));
            },
            Happened::UserEvent(ToWindow::Ended) => *flow = ControlFlow::Exit,
            Happened::UserEvent(ToWindow::Renew(program)) => { renewed = Some(program); close(flow) }
            Happened::LoopDestroyed => {
                vault::remove_addresses(); // the desk is not dropped
                drop(only.take()); // else the new one would find the place taken
                if let Some(program) = renewed.take() { let _ = std::process::Command::new(program).args(std::env::args_os().skip(1).filter(|arg| arg != startup::AT_LOGIN)).spawn(); }
            }
            // Only a few times: somebody who wants to play without it has seen it then.
            Happened::UserEvent(ToWindow::Game) => window.request_user_attention(Some(tao::window::UserAttentionType::Informational)),
            Happened::UserEvent(ToWindow::Page(message)) => {
                // Without the sound, somebody in another window would not know that they are asked.
                if waits_for_player(&message) { window.request_user_attention(Some(tao::window::UserAttentionType::Critical)) }
                let _ = page.evaluate_script(&format!("receive({message})"));
            }
            Happened::UserEvent(ToWindow::Wish(wish)) => {
                if let control::Window::Status(intent) = wish {
                    let _ = page.evaluate_script(&format!("receive({})", json!({ "is": "intent", "intent": intent })));
                    return;
                }
                if let control::Window::Squad(at, squad) = wish {
                    let _ = page.evaluate_script(&format!("receive({})", json!({ "is": "team", "site": at, "squad": squad, "by": null })));
                    return;
                }
                if wish == control::Window::Show { show_only(&window) }
                if let control::Window::Dock(on) = wish { dock(&window, on, &mut docked) }
                let (what, on) = match wish { control::Window::Show => ("show", true), control::Window::Dock(on) => ("dock", on), control::Window::Pin(on) => ("pin", on), control::Window::Status(_) | control::Window::Squad(..) => return };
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
            Happened::UserEvent(ToWindow::Ask(site, ask)) => match ask {
                Ask::Close => close(flow),
                Ask::Drag => drop(window.drag_window()),
                Ask::Edge { at } => {
                    use tao::window::ResizeDirection::*;
                    let all = [("n", North), ("s", South), ("w", West), ("e", East), ("nw", NorthWest), ("ne", NorthEast), ("sw", SouthWest), ("se", SouthEast)];
                    if let Some((_, to)) = all.into_iter().find(|(name, _)| *name == at) { let _ = window.drag_resize_window(to); }
                }
                Ask::Minimize => window.set_minimized(true),
                Ask::Pin { on } => { raised = alarm && !on; keep_above(&window, on || alarm) }
                Ask::Startup { on } => {
                    let list = Startup::new();
                    let problem = list.as_ref().and_then(|list| on.and_then(|on| list.turn(on).err()));
                    let _ = page.evaluate_script(&format!("receive({})", json!({ "is": "startup", "on": list.map(|list| list.is_on()), "problem": problem })));
                }
                Ask::Full => if docked.is_none() { window.set_maximized(!window.is_maximized()) },
                Ask::Dock { on } => dock(&window, on, &mut docked),
                // Orders do not go through the queue: the desk is busy while the module runs.
                // Whoever holds a button here comes before other programs, on every server.
                Ask::Hold { on } => world.switches().iter().for_each(|switch| switch.window_holds(on)),
                Ask::Transmit { net, terms } => if let Some(switch) = world.switch(site) { switch.transmit(net, terms) },
                Ask::Stop => if let Some(switch) = world.switch(site) { switch.halt(By::Window) },
                Ask::Status { intent } => world.intend(intent),
                Ask::StopAll => world.switches().iter().for_each(|switch| switch.halt(By::Window)),
                Ask::Lend { net, terms } => if let Some(switch) = world.switch(site) { switch.grant(net, terms) },
                Ask::NewCode => act(site, Act::NewCode),
                Ask::Ally { net, id } => if let Some(id) = member(&id) { friendship(site, net, Act::Ally(id)) },
                Ask::Answer { net, id, yes, number } => if let Some(id) = member(&id) { friendship(site, net, Act::Answer(id, yes, number)) },
                Ask::Overture { id, wish, needs } => {
                    let wish = match wish.as_str() { "ask" => Some(overture::Wish::Ask(needs)), "yes" => Some(overture::Wish::Yes), "bring" => Some(overture::Wish::Bring(needs)), "no" => Some(overture::Wish::No), "off" => Some(overture::Wish::CallOff), _ => None };
                    let may = !matches!(wish, Some(overture::Wish::Ask(_) | overture::Wish::Bring(_))) || world.sites().iter().find(|(at, _)| *at == site).is_none_or(|(_, own)| own.board.may_invite());
                    if let (Some(id), Some(wish), true) = (member(&id), wish, may) { overture(site, id, wish) }
                }
                Ask::Remove { id } => if let Some(id) = member(&id) { act(site, Act::Remove(id)) },
                Ask::Silent => act(site, Act::RemoveSilent),
                Ask::Join { squad } => if let Some(switch) = world.switch(site) {
                    if !switch.join(squad) { let _ = page.evaluate_script(&format!("receive({})", json!({ "is": "team", "site": site, "squad": switch.squad(), "by": null }))); }
                },
                Ask::Abandon => act(site, Act::Close),
                // Nothing but a known place goes out.
                Ask::Rally { place: None } => act(site, Act::Rally(None)),
                Ask::Rally { place: Some(place) } => if let Some(at) = places::spot(&place) { act(site, Act::Rally(Some(at))) },
                Ask::Lead { id } => if let Some(id) = member(&id) { act(site, Act::Lead(id)) },
                Ask::Allow { id, yes } => if let Some(id) = member(&id) { act(site, Act::Allow(id, yes)) },
                Ask::Sign { squad, icon } => act(site, Act::Sign(squad, icon)),
                Ask::Move { ids, squad } => act(site, Act::Move(ids.iter().filter_map(|id| member(id)).collect(), squad)),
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
                Ask::Soon => updates.ask(Wish::Soon),
                Ask::Watch { on } => updates.ask(Wish::Watch(on)),
                Ask::Update { yes } => updates.ask(if yes { Wish::Yes } else { Wish::No }),
                other => {
                    if matches!(other, Ask::Hello) { updates.ask(Wish::Show) }
                    // Whatever changes the setup of a net ends what was agreed to for it before.
                    match (&other, world.switch(site)) {
                        (Ask::Leave { net: Some(net) }, Some(switch)) => switch.disconnect(*net, By::Window),
                        (Ask::Choose { net, choice }, Some(switch)) => drop(switch.adjust(*net, *choice)),
                        (Ask::Refresh { net, terms, choice }, Some(switch)) => drop(switch.refresh(*net, *terms, *choice)), // the desk shows what came of it
                        (Ask::Agree { net, terms }, Some(switch)) => switch.start(*net, *terms),
                        // The squad of an invite can be on another server. Then the one here goes on.
                        (Ask::Squad { code, .. }, Some(switch)) if !world.sites().iter().any(|(at, own)| *at == site && elsewhere(code, &own.address).is_some()) => switch.disconnect(Net::Tacnet, By::Window),
                        (Ask::Leave { net: None }, _) => for switch in world.switches() { Net::ALL.into_iter().for_each(|net| switch.disconnect(net, By::Window)) },
                        _ => {}
                    }
                    let _ = asks.send((site, Job::Ask(other)));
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
    /// A server says that this version is too old. If the player lets us look at all, now is the time.
    Soon,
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
                let (title, text, yes, no) = match news {
                    News::None => ("", String::new(), "", ""),
                    News::Out(version) => ("Update available", format!("Verseband {version} is out. You have {}.", update::MINE), "Update now", "Download page"),
                    News::Ready(package) => ("Update ready", format!("Installing version {} disconnects you and starts Verseband again.", package.version), "Install", "Not now"),
                    News::Failed(_, why) => ("Update failed", why.clone(), "Try again", "Download page"),
                };
                let _ = page.send_event(ToWindow::Page(json!({ "is": "update", "title": title, "text": text, "yes": yes, "no": no, "watch": watch, "note": note, "mine": update::MINE })));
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
                    (Wish::Soon, before) => { if matches!(before, News::None) { next = std::time::Instant::now() } news = before }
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
                        let doing = |percent: u64| { let _ = page.send_event(ToWindow::Page(json!({ "is": "update", "title": "Updating", "text": format!("Downloading version {version}: {percent} %"), "yes": "", "no": "Cancel", "watch": watch, "note": "", "mine": update::MINE }))); };
                        doing(0);
                        let mut shown = 0;
                        match update::prepare("verseband", &version, &called_off, |percent| if percent != shown { shown = percent; doing(percent) }) {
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
    let (text, title) = (wide("Verseband is already open, but does not answer. Close it first, if need be in the Task Manager."), wide("Verseband"));
    const NOTE: u32 = 0x40;
    // SAFETY: both texts end with a zero and live until the call returns. It needs no owner.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), NOTE); }
}

#[cfg(not(windows))]
fn already() {
    eprintln!("Verseband is already open.");
}

fn show_only(window: &tao::window::Window) {
    raise(window, true)
}

/// Keeps the window above all others, or not any more.
fn keep_above(window: &tao::window::Window, on: bool) {
    window.set_always_on_top(on);
    if on { raise(window, false) }
}

/// Hands it to the module of the squad on this server, if one runs.
fn act(at: usize, act: Act) {
    if let Some(acts) = lock(&ACTS).get(&at) {
        let _ = acts.send(act);
    }
}

/// The same, or to the module among the strangers.
fn friendship(at: usize, net: Net, what: Act) {
    if net != Net::Stations { return act(at, what) }
    if let Some(acts) = lock(&CALLS).get(&at) { let _ = acts.send(what); }
}

/// Hands it to the module among the strangers on this server, if one runs.
fn overture(at: usize, id: Key, wish: overture::Wish) {
    if let Some(acts) = lock(&CALLS).get(&at) { let _ = acts.send(Act::Overture(id, wish)); }
}

/// Between the strangers and the squad on one server: once both have said yes, the other one gets the code,
/// as soon as there is one.
#[derive(Default)]
struct Bridge {
    door: Option<(Name, Short)>,
    /// Too many wrong codes were tried, so it takes a new one.
    closed: bool,
    waits: Option<Key>,
}

impl Bridge {
    fn hear(&mut self, at: usize, net: Net, event: &Event) {
        match event {
            Event::Door { code, closed, .. } if net == Net::Tacnet => {
                (self.door, self.closed) = (read_short(code).filter(|_| !closed), *closed);
            }
            Event::Overture { id, step: Step::Agreed(_), .. } => {
                self.waits = Some(*id);
                if self.closed { act(at, Act::NewCode) }
            }
            Event::Overture { id, step: Step::Over(_), .. } if self.waits == Some(*id) => self.waits = None,
            _ => return,
        }
        if let (Some(id), Some((name, secret))) = (self.waits, self.door) {
            self.waits = None;
            act(at, Act::Brings(id));
            overture(at, id, overture::Wish::Code(name, secret));
        }
    }
}

/// The server of an invite, if it is not the one with this address.
fn elsewhere(code: &str, address: &str) -> Option<Server> {
    match Code::read(code.trim()) { Ok(Code::Invite(server, ..)) if server.address != address => Some(server), _ => None }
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
    let file = (1..1000).map(|n| folder.join(format!("verseband-friends-{n}.backup"))).find(|file| !file.exists()).ok_or("There are too many backups already.")?;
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
type Modules = Mutex<BTreeMap<usize, mpsc::UnboundedSender<Act>>>;
/// To the module in the squad, for each server.
static ACTS: Modules = Mutex::new(BTreeMap::new());
/// To the module among the strangers, for squads with them.
static CALLS: Modules = Mutex::new(BTreeMap::new());
/// To the module on IFF, for presses.
static HANDS: Modules = Mutex::new(BTreeMap::new());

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
    /// What the squad requires that the module did not go into, until the player is asked.
    needs: Option<Needs>,
    /// The terms on the screen are the second ones, with what the squad requires.
    asks: bool,
}

/// What the player has typed. With a callsign it is for everybody, else only the squad is on that server.
struct Next {
    server: Server,
    callsign: Option<String>,
    /// The squad's code or invite, if there was one.
    squad: String,
    /// What the player calls the server, if they said so.
    name: Option<String>,
}

/// One server. Each has its own switch, its own squad and its own people, and knows nothing of the others.
struct Link {
    /// Empty before the player has any server, and after they have removed it.
    address: String,
    switch: Switch,
    seats: [Seat; 3],
    /// Who is there, from all nets of this server.
    board: Board,
    bridge: Arc<Mutex<Bridge>>,
}

/// Does what the page asks for, one thing after the other.
struct Desk {
    options: Options,
    broken: Option<String>,
    home: PathBuf,
    profile: Profile,
    page: EventLoopProxy<ToWindow>,
    /// All servers, in an order that stays until the program ends. There is always at least one place.
    links: Vec<Link>,
    /// The one that this is about now.
    at: usize,
    /// The same for the API and the control.
    world: World,
    /// To this desk, for the modules.
    jobs: Sender<(usize, Job)>,
    watched: Arc<Mutex<Watched>>,
    /// A new server, until the player trusts it.
    next: Option<Next>,
    /// The passphrase, if the player had to type it.
    typed: Typed,
    /// Whether a friend gets that value. Only then the game's log is searched for it.
    helmet: Arc<AtomicBool>,
    /// The page and API for this computer.
    local: Option<Local>,
    /// With the lock on its file.
    control: Option<(Control, std::fs::File)>,
    friends: watch::Sender<Vec<Friend>>,
    /// The file that `hands` needs was there at the start, and still was when it was last looked at. If it comes
    /// later it counts from the next start on, so that nothing opens in the middle of a connection.
    dev: bool,
    hands: Hands,
    /// Whether the game is still about the same player.
    own: Own,
    panel: Option<Panel>,
}

/// The panel while it runs, see `apps`.
struct Panel {
    running: Running,
    key: Key,
    /// The player may have hidden or minimised it.
    seen: bool,
}

impl Desk {
    fn new(options: Result<Options, String>, home: Result<PathBuf, String>, page: EventLoopProxy<ToWindow>, world: World, watched: Arc<Mutex<Watched>>, jobs: Sender<(usize, Job)>) -> Desk {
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
        let helmet = Arc::new(AtomicBool::new(share::gives_helmet(&profile)));
        let own = Own::default();
        own.is(profile.secret.filter(|_| FRIENDS).map(Identity::new), profile.own);
        let mut desk = Desk { options, broken, home, profile, page, links: Vec::new(), at: 0, world, jobs, watched, next: None, typed: Arc::default(), helmet, own, local: None, control: None, friends, dev, hands: Hands::default(), panel: None };
        let known: Vec<String> = desk.profile.servers.keys().cloned().collect();
        for address in &known { desk.link_to(address); }
        if known.is_empty() { desk.add_link(""); }
        desk.at = desk.profile.last.as_ref().and_then(|last| known.iter().position(|address| address == last)).unwrap_or(0);
        desk.world.show(desk.at);
        desk
    }

    /// The place of this server in the list. A new one gets the place of nobody, or another one at the end.
    fn link_to(&mut self, address: &str) -> usize {
        if let Some(at) = self.links.iter().position(|link| link.address == address) { return at }
        let free = |link: &Link| link.address.is_empty() && link.seats.iter().all(|seat| seat.running.is_none() && seat.den.is_none());
        let at = match self.links.iter().position(free) { Some(at) => at, None => self.add_link(address) };
        self.links[at].address = address.into();
        let name = self.profile.name(address);
        self.world.change(at, |site| (site.name, site.address, site.gone) = (name, address.into(), false));
        at
    }

    fn add_link(&mut self, address: &str) -> usize {
        let at = self.links.len();
        let (page, jobs, watched) = (self.page.clone(), self.jobs.clone(), self.watched.clone());
        let tell = move |what| match what {
            Said::Agree { net, terms } => drop(jobs.send((at, Job::Connect { net, terms }))),
            what => { let mut message = said(what); message["site"] = json!(at); drop(page.send_event(ToWindow::Page(message))) }
        };
        let switch = Switch::beside(self.world.changed.clone(), tell, move || lock(&watched).game.as_ref().is_some_and(share::has_game));
        let board = Board::default();
        board.know(&self.profile.friends);
        switch.open(self.control.is_some());
        switch.intend(self.world.intent());
        self.world.add(Site { name: String::new(), address: String::new(), board: board.clone(), switch: Some(switch.clone()), gone: true });
        self.links.push(Link { address: address.into(), switch, seats: Default::default(), board, bridge: Default::default() });
        at
    }

    /// Does the same for every server of the player.
    fn everywhere(&mut self, mut each: impl FnMut(&mut Desk)) {
        let before = self.at;
        for at in 0..self.links.len() {
            self.at = at;
            each(self);
        }
        self.at = before;
    }

    /// With the server that it is about. For what is about none, that does no harm.
    fn say(&self, mut message: Value) {
        message["site"] = json!(self.at);
        let _ = self.page.send_event(ToWindow::Page(message));
    }

    fn work(mut self, inbox: Receiver<(usize, Job)>) {
        drop(Place::take(&self.home)); // takes away the address of the API that a crashed program has left
        std::thread::spawn({
            let (watched, page, world, own, jobs) = (self.watched.clone(), self.page.clone(), self.world.clone(), self.own.clone(), self.jobs.clone());
            move || watch_game(&watched, &page, &world, &own, &jobs)
        });
        for (at, job) in inbox {
            if at >= self.links.len() { continue }
            self.at = at;
            let ask = match job {
                Job::Ask(ask) => ask,
                Job::Names(all) => { self.names(&all); continue }
                Job::Named(named) => { self.named(named); continue }
                Job::Friend { me, friend } => { self.new_friend(me, friend); continue }
                Job::Ended { net, end, den, been } => { self.ended(net, end, den, been); continue }
                Job::OnAir => { self.remember(); continue }
                Job::CameIn => { self.only_squad(); continue }
                Job::Needs(needs) => { self.links[self.at].seats[Net::Tacnet as usize].needs = Some(needs); continue }
                Job::GaveUp => { self.rested(); continue }
                Job::Connect { net, terms } => { self.agree(net, terms, By::Other); continue }
                Job::Hand { terms, friend, press, number, at } => { self.hand(terms, friend, press, number, at); continue }
                Job::Triggered { deed, press, by, outcome } => { self.triggered(&deed, press, by, outcome); continue }
                Job::Over { id } => { self.over(id); continue }
                Job::Seen(key, yes) => { if let Some(panel) = self.panel.as_mut().filter(|panel| panel.key == key) { panel.seen = yes; self.show_panel(None) } continue }
                Job::Closed(key) => { self.closed(&key); continue }
                Job::Silent => { self.nobody_asks(|asking| asking.at == at, Outcome::No); continue }
                Job::Control => { let late = self.open_local().err(); self.show_api(late); let problem = self.start_control().err(); self.show_control(problem); continue }
            };
            let mut net = None;
            let result = match (&self.broken, ask) {
                (_, Ask::Hello) => { self.hello(); Ok(()) }
                (Some(why), _) => Err(why.clone()),
                (_, Ask::Setup { server, callsign, name }) => self.set_up(&server, &callsign, name),
                (_, Ask::Trust) => self.trusted(),
                (_, Ask::Passphrase { text }) => { self.passphrase(Zeroizing::new(text)); Ok(()) }
                (_, Ask::Drawers { on }) => { self.look_again(); lock(&self.watched).drawers = on; Ok(()) }
                (_, Ask::Show) => { self.show(at); Ok(()) }
                (_, Ask::Rename { name }) => self.rename(&name),
                (_, Ask::RemoveServer) => self.remove_server(),
                (_, Ask::Forget) => { self.forget(); Ok(()) }
                (_, Ask::Mute { id }) => { if let Some(id) = member(&id) { self.links[self.at].board.mute(id) } Ok(()) }
                (_, Ask::Unmute) => { self.links[self.at].board.unmute(); Ok(()) }
                (_, Ask::Lang { lang }) => { if lang.len() == 2 && lang.bytes().all(|c| c.is_ascii_lowercase()) { self.profile.lang = Some(lang); self.keep(); } Ok(()) }
                (_, Ask::Less { on }) => { self.profile.less = on; self.keep(); Ok(()) }
                (_, Ask::Sound { level, muted }) => { (self.profile.sound, self.profile.muted) = (level.min(100), muted); self.keep(); Ok(()) }
                (_, Ask::Choose { net: of, choice }) => { net = Some(of); self.choose(of, choice) }
                (_, Ask::Refresh { net, .. }) => { self.follow(net); Ok(()) }
                (_, Ask::Squad { code, needs }) => match elsewhere(&code, &self.links[at].address) {
                    Some(server) => self.meet(Next { server, callsign: None, squad: code, name: None }),
                    None => { net = Some(Net::Tacnet); self.squad(&code, needs) }
                },
                (_, Ask::Agree { net, terms }) => { self.agree(net, terms, By::Window); Ok(()) }
                (_, Ask::Leave { net: None }) => { self.everywhere(|desk| desk.leave(None)); Ok(()) }
                (_, Ask::Leave { net }) => { self.leave(net); Ok(()) }
                (_, Ask::Mirror { on }) => { self.set_mirror(on); Ok(()) }
                (_, Ask::Api { port }) => { self.set_api(port); Ok(()) }
                (_, Ask::Demo { on, cast }) => { self.demo(on.then(|| cast.unwrap_or_default())); Ok(()) }
                (_, Ask::Control { on, port }) => { self.set_control(on, port); Ok(()) }
                (_, Ask::Rekey) => { self.rekey(); Ok(()) }
                (_, Ask::Panel { on }) => { self.switch_panel(on); Ok(()) }
                (_, Ask::Unfriend { name }) => { self.unfriend(&name); Ok(()) }
                (_, Ask::Give { name, values, lets, agreed }) => { self.give(&name, values.map(Set::of), lets, agreed); Ok(()) }
                (_, Ask::Risk { on }) => { self.risk(on); Ok(()) }
                (_, Ask::Press { name, press }) => { if self.look_again() { hand_over(at, Act::Press { name, press, at: Instant::now() }) } Ok(()) }
                (_, Ask::Do { id }) => { self.do_it(id); Ok(()) }
                (_, Ask::Refuse { id, never }) => { self.refuse(id, never); Ok(()) }
                (_, Ask::Mine { id }) => { if let Some(id) = member(&id) { self.take_from(&id, |_, _| Right::Off) } Ok(()) }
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
        if self.broken.is_none() { self.show_sites() }
        let groups: Vec<Value> = GROUPS.iter().map(|(key, name)| json!({ "key": key, "name": name, "values": ITEMS.iter().enumerate().filter(|(_, item)| item.group == *key).map(|(at, item)| json!([at, item.label, item.path])).collect::<Vec<_>>() })).collect();
        // What each row of the table stands for among the values that friends can get.
        let one = |ship, condition, flight, money| Set::standard(Choice { ship, condition, flight, money, ..Choice::default() }).all().collect::<Vec<_>>();
        let rows = json!({ "handle": [drawers::HANDLE], "place": [drawers::PLACE], "ship": one(true, false, false, false), "condition": one(false, true, false, false), "both": one(true, true, false, false), "flight": one(false, false, true, false), "money": one(false, false, false, true) });
        let callsign = self.profile.callsign.clone().or_else(|| self.profile.recall.first().map(|part| part.callsign.clone())).filter(|callsign| !callsign.is_empty());
        let recall: Vec<Value> = self.profile.recall.iter().filter(|part| part.live).filter_map(|part| Some(json!([self.links.iter().position(|link| link.address == part.server)?, part.net]))).collect();
        let last = self.profile.last.clone().filter(|last| self.profile.servers.contains_key(last));
        self.say(json!({ "is": "start", "groups": groups, "rows": rows, "server": last, "callsign": callsign, "less": self.profile.less, "lang": self.profile.lang, "sound": self.profile.sound, "muted": self.profile.muted, "problem": self.broken, "recall": recall }));
        self.show_friends(None);
        self.show_mirror(None);
        self.say(json!({ "is": "key", "known": self.profile.control.hash.is_some() }));
        let late = self.open_local().err();
        self.show_api(late.clone());
        let problem = self.start_control().err();
        if problem.is_some() || late.is_some() {
            // After an update, the old program may still have to close.
            let jobs = self.jobs.clone();
            std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(2)); jobs.send((0, Job::Control)) });
        }
        self.show_control(problem);
        self.show_panel(None);
        if let (None, Some(last), Some(callsign)) = (&self.broken, last, callsign) {
            // All of them are ready to start, and none connects before the player holds the button.
            let done = self.set_up(&last, &callsign, None);
            if let Err(why) = done { return self.say(json!({ "is": "error", "net": null, "text": why })) }
            self.say(json!({ "is": "begun" }));
        }
    }

    /// Keeps which nets are up and on air now, and with what.
    fn remember(&mut self) {
        let parts: Vec<Part> = self.links.iter().flat_map(|link| Net::ALL.into_iter().filter_map(|net| {
            let (seat, live) = (&link.seats[net as usize], link.switch.is_sending(net));
            let plan = seat.plan.as_ref().filter(|_| seat.running.is_some())?;
            Some(Part { net, server: plan.server.address.clone(), callsign: plan.callsign.clone(), choice: self.wish(link, net, plan.choice), live })
        })).collect();
        if parts != self.profile.recall { self.recalled(parts) }
    }

    fn recalled(&mut self, parts: Vec<Part>) {
        self.profile.recall = parts;
        let _ = vault::save(&self.home.join("profile"), &self.profile); // without it, the next start only offers nothing
    }

    fn forget(&mut self) {
        self.recalled(Vec::new());
    }

    /// It works without any net, at the API's port. The game is asked only when a program comes that knows a passphrase.
    fn mirror(&self) -> Mirror {
        lock(&self.watched).mirror.get_or_insert_with(|| {
            let (port, folder, typed) = (self.options.game_port, self.options.game.clone(), self.typed.clone());
            let find = move || { let by_hand = lock(&typed).clone(); by_hand.or_else(|| share::source(port, folder.as_deref()).ok()) };
            Mirror::new(self.has_mirror(), self.profile.control.hash, Box::new(find))
        }).clone()
    }

    fn has_mirror(&self) -> bool {
        self.profile.mirror.on && self.broken.is_none()
    }

    /// Off or on. It is kept.
    fn set_mirror(&mut self, on: bool) {
        let old = std::mem::replace(&mut self.profile.mirror.on, on);
        let problem = vault::save(&self.home.join("profile"), &self.profile).err();
        if problem.is_some() { self.profile.mirror.on = old }
        self.mirror().turn(self.has_mirror());
        let late = self.open_local().err();
        if !self.needs_port() { self.local = None }
        self.show_mirror(problem);
        self.show_api(late);
    }

    fn show_mirror(&self, problem: Option<String>) {
        self.say(json!({ "is": "mirror", "on": self.has_mirror(), "problem": problem }));
    }

    /// The port of the API. An option at the start counts more than what is saved, and only an option can switch it off.
    fn api_port(&self) -> Option<u16> {
        let on = !self.options.no_api || self.options.api_port.is_some();
        on.then(|| self.options.api_port.or(self.profile.api.port).unwrap_or(api::PORT))
    }

    /// The same, but None also without a key: then nobody can ask who is online.
    fn api_door(&self) -> Option<u16> {
        self.api_port().filter(|_| self.has_askers())
    }

    /// Whoever has the player's key, or an app that was started here.
    fn has_askers(&self) -> bool {
        self.profile.control.hash.is_some() || self.world.has_guests()
    }

    /// For the API or for the mirror.
    fn needs_port(&self) -> bool {
        self.has_askers() || self.has_mirror()
    }

    /// Another port. It counts at once and is kept. The same one again is another try, if it was taken before.
    fn set_api(&mut self, port: u16) {
        let mut problem = None;
        let before = self.api_port();
        if self.profile.control.on && port == self.control_port() {
            problem = Some("Remote start and stop uses this port.".into());
        } else if before != Some(port) || self.local.is_none() {
            // Only a port that can be opened is taken over. What runs goes on until then.
            match api::open_door(Some(port)) {
                Ok(door) if self.needs_port() => {
                    self.local = None;
                    problem = Place::take(&self.home).and_then(|place| self.open_at(place, door)).err();
                }
                Ok(_) => {}
                Err(why) => problem = Some(why.lines().next().unwrap_or_default().to_string()),
            }
        }
        if problem.is_none() {
            (self.options.no_api, self.options.api_port) = (false, None);
            self.profile.api.port = Some(port).filter(|port| *port != api::PORT);
            problem = vault::save(&self.home.join("profile"), &self.profile).err();
        }
        self.show_api(problem);
        if before != self.api_port() { self.offer_all() } // the terms name the port
    }

    /// It needs no net and no server, and is off at every start.
    fn demo(&mut self, cast: Option<Cast>) {
        self.world.demo(cast, Instant::now());
        self.show_api(None);
        self.show_people();
    }

    fn show_api(&self, problem: Option<String>) {
        let port = self.api_port();
        self.say(json!({ "is": "api", "port": port.unwrap_or(api::PORT), "open": self.local.is_some() && self.has_askers(), "served": self.local.is_some(), "off": port.is_none(), "command": self.command(), "demo": self.world.has_demo(), "file": self.home.join("api.json").display().to_string(), "problem": problem }));
    }

    /// How an AI program starts its way in, see `mcp`.
    fn command(&self) -> Vec<String> {
        let me = std::env::current_exe().unwrap_or_default();
        let program = me.with_file_name(update::name_in(me.parent().unwrap_or(&me), "verseband-terminal"));
        let mut all = vec![program.display().to_string(), "mcp".into()];
        if let Some(home) = &self.options.home { all.extend(["--home".into(), std::path::absolute(home).unwrap_or(home.clone()).display().to_string()]) }
        all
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
            return if self.profile.control.on { Err("Another Verseband that runs has it.".into()) } else { Ok(()) };
        }
        let _ = std::fs::remove_file(&file);
        let Some(hash) = self.profile.control.hash.filter(|_| self.profile.control.on) else { return Ok(()) };
        let door = api::open_door(Some(self.control_port())).map_err(|why| why.lines().next().unwrap_or_default().to_string())?;
        let page = self.page.clone();
        let control = Control::open(&file, door, hash, self.world.clone(), move |wish| drop(page.send_event(ToWindow::Wish(wish))))?;
        self.control = Some((control, held));
        self.links.iter().for_each(|link| link.switch.open(true));
        Ok(())
    }

    /// Off, on, or on another port. It is kept, but what other programs may do is not.
    fn set_control(&mut self, on: bool, port: u16) {
        if on && !self.has_passphrase() { return }
        let old = self.profile.control.clone();
        self.profile.control = ControlChoice { on, port: Some(port).filter(|port| *port != control::PORT), hash: old.hash };
        self.control = None;
        for link in &self.links {
            link.switch.open(false);
            if !on { link.switch.revoke_all() }
        }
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

    /// Whether there is an API key now. For what needs one, the first one is made here, by the player's click.
    fn has_passphrase(&mut self) -> bool {
        if self.profile.control.hash.is_none() { self.rekey() }
        self.profile.control.hash.is_some()
    }

    /// A new API key, also for the control and the mirror. It counts only after it is saved.
    /// With the old one goes all that other programs were allowed to do. The page gets it once, to show it. After that,
    /// nobody has it here.
    fn rekey(&mut self) {
        let (text, hash) = control::passphrase();
        let old = self.profile.control.hash.replace(hash);
        if let Err(why) = vault::save(&self.home.join("profile"), &self.profile) {
            self.profile.control.hash = old;
            return self.say(json!({ "is": "key", "known": old.is_some(), "problem": why }));
        }
        self.links.iter().for_each(|link| link.switch.revoke_all());
        if let Some((control, _)) = &self.control { control.renew(hash) }
        if let Some(local) = &self.local { local.renew(hash) }
        self.mirror().renew(Some(hash));
        self.say(json!({ "is": "key", "known": true, "secret": text.as_str() }));
        // Without a key it was closed.
        let problem = self.open_local().err();
        self.show_api(problem);
        if old.is_none() { self.offer_all() } // the terms name the port
    }

    /// It goes on while it is hidden: the overlay belongs to it.
    fn switch_panel(&mut self, on: bool) {
        let problem = match &mut self.panel {
            // It says itself when that has happened.
            Some(panel) => return panel.running.show(on),
            None if on => self.start_panel().err(),
            None => None,
        };
        self.show_panel(problem);
    }

    /// With a key of its own that ends with it. The player's key is not even known here.
    fn start_panel(&mut self) -> Result<(), String> {
        if self.api_port().is_none() { return Err("The panel needs the API, which is off until the next start because of --no-api.".into()) }
        let before = self.api_door();
        let (secret, key) = control::passphrase();
        self.world.admit(key);
        let file = std::path::absolute(self.home.join("api.json")).map_err(|why| why.to_string());
        let started = self.open_local().and(file).and_then(|file| apps::start(&file, &secret));
        match started {
            Ok((mut child, running, seen)) => {
                self.panel = Some(Panel { running, key, seen: true });
                let jobs = self.jobs.clone();
                std::thread::spawn(move || {
                    seen.follow(|yes| drop(jobs.send((0, Job::Seen(key, yes)))));
                    let _ = child.wait();
                    jobs.send((0, Job::Closed(key)))
                });
                if before != self.api_door() { self.offer_all() } // the terms name the port
                Ok(())
            }
            Err(why) => { self.closed(&key); Err(why.lines().next().unwrap_or_default().into()) }
        }
    }

    fn closed(&mut self, key: &Key) {
        let before = self.api_door();
        self.world.dismiss(key);
        self.panel = None;
        if self.local.is_some() && !self.needs_port() { self.local = None }
        if before != self.api_door() {
            self.show_api(None);
            self.offer_all();
        }
        self.show_panel(None);
    }

    fn show_panel(&self, problem: Option<String>) {
        self.say(json!({ "is": "panel", "possible": apps::POSSIBLE, "seen": self.panel.as_ref().is_some_and(|panel| panel.seen), "problem": problem }));
    }

    fn show_control(&self, problem: Option<String>) {
        self.say(json!({ "is": "control", "on": self.profile.control.on, "open": self.control.is_some(), "port": self.control_port(), "file": self.home.join("control.json").display().to_string(), "problem": problem }));
    }

    fn me(&self) -> Option<Identity> {
        self.profile.secret.filter(|_| FRIENDS).map(Identity::new)
    }

    fn show_friends(&self, problem: Option<String>) {
        let mut message = friends(&self.profile, problem);
        if self.dev {
            let presses: Vec<Value> = Press::all().map(|press| json!([press, press.name(), press.action()])).collect();
            message["hands"] = json!({ "risk": self.profile.risk, "later": if self.profile.risk_later { &[][..] } else { &hands::LATER[..] }, "actions": ACTIONS, "presses": presses, "lets": self.profile.friends.iter().map(|friend| friend.lets).collect::<Vec<_>>() });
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
        let before = (std::mem::replace(&mut self.profile.risk, on), std::mem::replace(&mut self.profile.risk_later, on));
        let mut friends = self.profile.friends.clone();
        // It begins with nothing, and locked it ends with nothing. Who only says yes to what came later keeps the rest.
        if before != (true, false) || !on { friends.iter_mut().for_each(|friend| friend.lets = Rights::default()) }
        self.keep_friends(friends, None);
        // Not to be saved is no reason to keep it open, but one not to open it.
        if on && before != (true, true) && vault::load::<Profile>(&self.home.join("profile")).ok().flatten().is_none_or(|kept| !kept.risk || !kept.risk_later) {
            (self.profile.risk, self.profile.risk_later) = before;
            self.show_friends(Some("This cannot be saved, so it stays locked.".into()));
        }
    }

    fn take_from(&mut self, id: &Key, to: impl Fn(usize, Right) -> Right) {
        let mut friends = self.profile.friends.clone();
        let Some(friend) = friends.iter_mut().find(|friend| friend.id == *id) else { return };
        friend.lets = friend.lets.less(&Rights(std::array::from_fn(|at| to(at, friend.lets.0[at]))));
        self.keep_friends(friends, None);
    }

    /// A friend has pressed. The module has seen that it is new and really theirs. Whether it is allowed is
    /// looked up here once more, with what counts now.
    fn hand(&mut self, terms: u64, friend: Key, press: Press, number: u64, at: Instant) {
        if self.links[self.at].seats[Net::Iff as usize].running != Some(terms) { return }
        let open = self.look_again() && self.links[self.at].switch.is_sending(Net::Iff);
        let (Some(found), Some(game)) = (known(&self.profile, open).into_iter().find(|known| known.id == friend), lock(&self.watched).game.clone()) else { return };
        let right = found.lets.of(press);
        let outcome = match right {
            Right::Off => Outcome::Refused,
            _ if at.elapsed() > comms::STALE => Outcome::Late,
            _ if !self.hands.gate.pass(&friend, press, Instant::now()) || self.hands.asking.iter().any(|asking| asking.friend == friend) => Outcome::TooMany,
            _ => {
                let values = share::now_all(&game).1;
                let (deed, why) = (press.deed(&values), press.needs_asking(&values));
                if right == Right::Yes && why.is_none() { return self.trigger(deed, press, Hand::Friend { at: self.at, id: friend, name: found.name, number }) }
                self.hands.count += 1;
                let id = self.hands.count;
                self.hands.asking.push(Asking { id, at: self.at, friend, name: found.name, press, deed, why, number, until: Instant::now() + ASKED });
                self.later(id, ASKED);
                self.show_hands();
                Outcome::Asked
            }
        };
        hand_over(self.at, Act::Handled { friend, number, outcome });
    }

    fn later(&self, id: u64, wait: Duration) {
        let jobs = self.jobs.clone();
        std::thread::spawn(move || { std::thread::sleep(wait); jobs.send((0, Job::Over { id })) });
    }

    /// The only way to the game's keys. One at a time and once, and never again if it does not work.
    fn trigger(&mut self, deed: Deed, press: Press, by: Hand) {
        if std::mem::replace(&mut self.hands.busy, true) {
            match by {
                Hand::Friend { at, id, number, .. } | Hand::Asked { at, id, number, .. } => hand_over(at, Act::Handled { friend: id, number, outcome: Outcome::TooMany }),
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
            jobs.send((0, Job::Triggered { deed, press, by, outcome }))
        });
    }

    fn triggered(&mut self, deed: &Deed, press: Press, by: Hand, outcome: Outcome) {
        self.hands.busy = false;
        let maybe = matches!(outcome, Outcome::Done | Outcome::Unknown);
        let (name, asked) = match &by { Hand::Friend { name, .. } => (name.clone(), false), Hand::Asked { name, .. } => (name.clone(), true), Hand::Player => (String::new(), true) };
        if let Hand::Friend { at, id, number, .. } | Hand::Asked { at, id, number, .. } = by { hand_over(at, Act::Handled { friend: id, number, outcome }) }
        self.say(json!({ "is": "pressed", "name": name, "asked": asked, "words": deed.words, "text": outcome.text(), "failed": !maybe }));
        match (press, &by) {
            (Press::DESTRUCT, Hand::Player) => if let Some(alarm) = &mut self.hands.alarm { alarm.note = Some(format!("Pressed again. {}", outcome.text())) },
            (Press::DESTRUCT, _) if maybe => {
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
        let Asking { at, friend, name, press, deed, number, until, .. } = self.hands.asking.remove(at);
        let open = self.look_again() && self.links[at].switch.is_sending(Net::Iff) && Instant::now() < until;
        if open && known(&self.profile, true).iter().any(|known| known.id == friend && known.lets.of(press) != Right::Off) {
            self.trigger(deed, press, Hand::Asked { at, id: friend, name, number });
        } else {
            hand_over(at, Act::Handled { friend, number, outcome: Outcome::No });
        }
        self.show_hands();
    }

    fn refuse(&mut self, id: u64, never: bool) {
        let friend = self.hands.asking.iter().find(|asking| asking.id == id).map(|asking| (asking.friend, asking.press));
        self.nobody_asks(|asking| asking.id == id, Outcome::No);
        // What was asked for may have been a "Yes" that still needed the player.
        if let Some((friend, press)) = friend.filter(|_| never) { self.take_from(&friend, |at, right| if right == Right::Ask || at == press.action() { Right::Off } else { right }) }
    }

    /// These questions are over, and whoever asked gets to know.
    fn nobody_asks(&mut self, which: impl Fn(&Asking) -> bool, outcome: Outcome) {
        let gone: Vec<Asking> = self.hands.asking.extract_if(.., |asking| which(asking)).collect();
        for asking in &gone { hand_over(asking.at, Act::Handled { friend: asking.friend, number: asking.number, outcome }) }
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
        if again { return self.trigger(Press::DESTRUCT.deed(&[]), Press::DESTRUCT, Hand::Player) }
        self.hands.alarm = None;
        let _ = self.page.send_event(ToWindow::Alarm(false));
        self.show_hands();
    }

    fn show_hands(&self) {
        let Hands { asking, done, alarm, .. } = &self.hands;
        let asking: Vec<Value> = asking.iter().map(|a| json!({ "id": a.id, "name": a.name, "words": a.deed.words, "boom": a.press == Press::DESTRUCT, "why": a.why, "left": a.until.saturating_duration_since(Instant::now()).as_millis() as u64 })).collect();
        // By the name that they have now.
        let done: Vec<Value> = done.iter().map(|done| {
            let name = self.profile.friends.iter().find(|friend| friend.id == done.friend).map_or_else(|| format!("{} (removed)", done.name), |friend| friend.name.clone());
            json!([name, done.words, done.at, done.times, data_encoding::BASE64URL_NOPAD.encode(&done.friend)])
        }).collect();
        let alarm = alarm.as_ref().map(|alarm| json!({ "name": alarm.name, "asked": alarm.asked, "ago": alarm.since.elapsed().as_millis() as u64, "note": alarm.note }));
        self.say(json!({ "is": "hands", "asking": asking, "done": done, "alarm": alarm }));
    }

    /// Tells the player if one of them has another callsign than before.
    fn names(&mut self, all: &[Called]) {
        let Some(me) = self.me() else { return };
        let mut save = false;
        for (name, callsign) in all {
            let Some(id) = self.profile.friends.iter().find(|friend| friend.name == *name).map(|friend| friend.id) else { continue };
            let (news, new) = alias::look(&me, &mut self.profile.seen, &id, callsign);
            if news { self.say(json!({ "is": "renamed", "name": name, "callsign": callsign })) }
            save |= new;
        }
        if save { self.keep() }
    }

    /// The game says the player's own name for the first time, or another one. Then they are somebody else from now on,
    /// and all uplinks end: what goes on would show that it is the same person.
    fn named(&mut self, named: Named) {
        match named {
            Named::First(mark) => {
                self.profile.own = Some(mark);
                self.keep();
            }
            Named::Other if !self.own.is_other() => {} // done already
            Named::Other => {
                let mut new = self.profile.clone();
                new.reroll();
                let kept = vault::save(&self.home.join("profile"), &new).err();
                self.become_other(new);
                self.tell_friends();
                self.show_friends(kept);
                self.say(json!({ "is": "fresh" }));
            }
        }
    }

    /// With another id nothing goes on that has begun.
    fn become_other(&mut self, new: Profile) {
        self.everywhere(|desk| {
            Net::ALL.into_iter().for_each(|net| desk.links[desk.at].switch.disconnect(net, By::Window));
            desk.leave(None);
        });
        self.profile = new;
        self.own.is(self.me(), self.profile.own);
        self.everywhere(|desk| for net in Net::ALL {
            desk.ready(net);
            let _ = desk.offer(net); // the id is in place, whatever comes of this
        });
    }

    fn unfriend(&mut self, name: &str) {
        let mut friends = self.profile.friends.clone();
        friends.retain(|friend| friend.name != name);
        self.keep_friends(friends, None);
    }

    fn keep_friends(&mut self, friends: Vec<Friend>, problem: Option<String>) {
        let mut problem = problem;
        if problem.is_none() {
            self.profile.seen.retain(|seen| friends.iter().any(|friend| friend.id == seen.id)); // nothing stays about others
            let old = std::mem::replace(&mut self.profile.friends, friends);
            if let Err(why) = vault::save(&self.home.join("profile"), &self.profile) {
                let new = std::mem::replace(&mut self.profile.friends, old);
                // What was taken away stays away, at least until the program closes.
                let standards = self.standards();
                let mut taken = false;
                for friend in &mut self.profile.friends {
                    let before = (friend.gives, friend.lets);
                    match new.iter().find(|now| now.id == friend.id) {
                        Some(now) => {
                            if !adds(friend.gives, now.gives, &standards) { friend.gives = now.gives }
                            friend.lets = friend.lets.less(&now.lets);
                        }
                        None => friend.lets = Rights::default(),
                    }
                    taken |= before != (friend.gives, friend.lets);
                }
                problem = Some(if taken { format!("{why} The change applies only until you close Verseband.") } else { why });
            }
        }
        self.tell_friends();
        self.show_friends(problem);
        self.everywhere(|desk| desk.ready(Net::Iff));
        if !self.hands.done.is_empty() { self.show_hands() }
        let may = known(&self.profile, self.dev);
        self.nobody_asks(|asking| !may.iter().any(|friend| friend.id == asking.friend && friend.lets.of(asking.press) != Right::Off), Outcome::No);
        self.everywhere(Desk::friends_changed);
    }

    /// It needs at least one. Terms that the player reads already stay as they are, unless somebody gets
    /// something else now.
    fn friends_changed(&mut self) {
        let (own, api, game) = ((share::drawers(&self.profile), self.lets(), self.dev), self.api_door(), lock(&self.watched).game.clone());
        let Link { seats, switch, .. } = &mut self.links[self.at];
        let seat = &mut seats[Net::Iff as usize];
        let new = seat.plan.as_mut().is_some_and(|plan| {
            let new = (&plan.drawers, &plan.hands, plan.presses) != (&own.0, &own.1, own.2);
            (plan.drawers, plan.hands, plan.presses) = own;
            new
        });
        if self.profile.friends.is_empty() {
            seat.open = None;
            switch.withdraw(Net::Iff)
        } else if let (Some(plan), Some(_), true, Some(game)) = (&seat.plan, seat.running, new, game) {
            // The module goes on with it. What is more was agreed to by the hold, and here it can be read.
            let told = terms(plan, api, &game);
            switch.renew(plan);
            self.say(json!({ "is": "told", "net": Net::Iff, "terms": told }));
        } else if new || seat.open.is_none() {
            let _ = self.offer(Net::Iff);
        }
    }

    /// What all friends get, on each server where that is set up.
    fn standards(&self) -> Vec<Set> {
        self.links.iter().filter_map(|link| link.seats[Net::Iff as usize].plan.as_ref()).map(|plan| Set::standard(plan.choice)).collect()
    }

    /// Another choice for one friend. Less counts at once, more needs the player's hold.
    fn give(&mut self, name: &str, gives: Option<Set>, lets: Option<Rights>, agreed: bool) {
        let open = self.profile.risk && self.look_again();
        let mut friends = self.profile.friends.clone();
        let Some(friend) = friends.iter_mut().find(|friend| friend.name == name) else { return };
        let gives = gives.map(Set::with_handle);
        friend.gives = friend.gets();
        let standards = self.standards();
        let lets = allowed(&self.profile, true, lets.filter(|_| open).unwrap_or(friend.lets));
        if !agreed && (lets.adds(&friend.lets) || adds(friend.gives, gives, &standards)) {
            // The page did not know the newest state. What it wanted to take away is still taken away.
            let before = (friend.gives, friend.lets);
            friend.lets = friend.lets.less(&lets);
            // The friend's own choice is for all servers, so it must not be more than on any of them.
            let standard = standards.into_iter().reduce(|a, b| Set::of(a.all().filter(|at| b.has(*at))));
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
        self.helmet.store(share::gives_helmet(&self.profile), Ordering::Relaxed);
        if self.profile.friends.is_empty() {
            self.links.iter().for_each(|link| link.switch.disconnect(Net::Iff, By::Itself));
        }
    }

    /// Both have compared the number, on the Tacnet.
    /// Also if the uplink has ended in the meantime: the other one has us on their list already. Only an id that is no
    /// longer ours has no friends.
    fn new_friend(&mut self, mine: Option<Key>, friend: Friend) {
        let Some(me) = self.me().filter(|me| Some(me.id()) == mine) else { return };
        let mut friends = self.profile.friends.clone();
        let name = friends::free_name(&friends, &friend.name, &friend.id);
        let done = friends::add(&me, &mut friends, &name, friend.id);
        self.keep_friends(friends, done.err());
    }

    fn restore(&mut self, data: &str, password: &str) {
        let file = data_encoding::BASE64.decode(data.as_bytes()).map_err(|_| "This is not a backup of this program.".to_string());
        let result = file.and_then(|file| backup::read(&file, password)).and_then(|backup| {
            let mut new = self.profile.clone();
            (new.secret, new.friends) = (Some(backup.secret).filter(|_| FRIENDS), backup.friends.iter().map(|friend| Friend { lets: Rights::default(), ..friend.clone() }).collect());
            (new.seen, new.own) = (Vec::new(), None); // another id of ours makes other marks
            vault::save(&self.home.join("profile"), &new)?;
            self.become_other(new);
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
            let seat = &mut self.links[self.at].seats[net as usize];
            (seat.plan, seat.open, seat.fresh, seat.asks) = (None, None, true, false);
            gone.push(net);
            if let Some((server, den)) = seat.den.take() { give_up(server, den, &self.jobs) }
        }
        for net in gone {
            self.links[self.at].switch.withdraw(net);
            self.links[self.at].switch.revoke(net);
            self.say(json!({ "is": "left", "net": net }));
            if net == Net::Tacnet { self.join(None) }
        }
        self.rest();
    }

    /// One squad at a time, on all servers together. The one on another server ends only now, so that a wrong code
    /// does not cost it.
    fn only_squad(&mut self) {
        let here = self.at;
        if self.links[here].seats[Net::Tacnet as usize].running.is_none() { return } // stopped again in the meantime
        let mut left = Vec::new();
        self.everywhere(|desk| {
            let link = &desk.links[desk.at];
            let seat = &link.seats[Net::Tacnet as usize];
            if desk.at == here || seat.plan.is_none() { return }
            if seat.running.is_some() || seat.den.is_some() { left.push(desk.profile.name(&link.address)) }
            link.switch.disconnect(Net::Tacnet, By::Window);
            desk.leave(Some(Net::Tacnet));
        });
        for name in left { self.say(json!({ "is": "note", "text": format!("You left your squad on {name}.") })) }
    }

    /// Nothing is set up and nothing runs: then the game is left alone, too.
    fn rest(&self) {
        if self.links.iter().flat_map(|link| &link.seats).all(|seat| seat.plan.is_none() && seat.running.is_none()) {
            lock(&self.watched).game = None;
        }
    }

    /// `at` is the address of a server that the player trusts, a server code, or an invite, which names one too.
    fn set_up(&mut self, at: &str, callsign: &str, name: Option<String>) -> Result<(), String> {
        let at = at.trim();
        let (server, squad) = match self.profile.server(at) {
            Some(server) => (server, ""),
            None if at.is_empty() => return Err("Paste the code of the server.".into()),
            None => match Code::read(at)? { Code::Server(server) => (server, ""), Code::Invite(server, ..) => (server, at), _ => return Err("This is not a server code. One starts with tps.".into()) },
        };
        // Only to see whether the callsign is good.
        let plan = Plan::new(Net::Stations, server.clone(), Entry::New, callsign.into(), Choice::default(), &self.profile)?;
        self.meet(Next { server, callsign: Some(plan.callsign), squad: squad.into(), name })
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
        let Some(Next { server, callsign, squad, name }) = self.next.take() else { return Ok(()) };
        let before = self.profile.last.clone();
        let new = !self.profile.servers.contains_key(&server.address);
        self.profile.trust(&server);
        if new { self.profile.begin(&server.address, before.as_deref()) }
        if callsign.is_some() { self.profile.callsign = callsign }
        let named = name.map_or(Ok(()), |name| self.profile.rename(&server.address, &name));
        vault::save(&self.home.join("profile"), &self.profile)?;
        let at = self.link_to(&server.address);
        let name = self.profile.name(&server.address);
        self.world.change(at, |site| site.name = name);
        self.show_sites();
        self.show(at);
        self.say(json!({ "is": "ready_to_start", "callsign": self.profile.callsign }));
        // The callsign is for all of them.
        let mut result = Ok(());
        self.everywhere(|desk| if let Err(why) = desk.set_up_link() { if desk.at == at { result = Err(why) } });
        self.at = at;
        if squad.is_empty() { result.and(named) } else { self.enter(server, &squad, Needs::default()) }
    }

    /// Gets one server ready with the callsign and the code that count now. What is so already goes on.
    fn set_up_link(&mut self) -> Result<(), String> {
        let Link { address, seats, switch, .. } = &self.links[self.at];
        let (Some(server), Some(callsign)) = (self.profile.server(address), self.profile.callsign.clone()) else { return Ok(()) };
        let old = |plan: &Plan| plan.server != server || plan.callsign != callsign;
        if seats.iter().any(|seat| seat.plan.as_ref().is_some_and(old)) { switch.halt(By::Window) }
        for net in Net::ALL {
            match &mut self.links[self.at].seats[net as usize].plan {
                Some(plan) if !old(plan) => continue,
                // The place in the squad stays.
                Some(plan) if net == Net::Tacnet && plan.server == server => plan.callsign = callsign.clone(),
                _ => { self.leave(Some(net)); if net != Net::Tacnet { self.ready(net) } }
            }
            self.offer(net)?;
        }
        Ok(())
    }

    /// The window shows this server from now on, also at the next start.
    fn show(&mut self, at: usize) {
        self.at = at;
        self.world.show(at);
        let address = self.links[at].address.clone();
        if !address.is_empty() && self.profile.last.as_ref() != Some(&address) {
            self.profile.last = Some(address);
            self.keep();
        }
        self.say(json!({ "is": "shown" }));
    }

    fn show_sites(&self) {
        let sites: Vec<Value> = self.world.sites().into_iter().map(|(at, site)| {
            let wants: Vec<Value> = Net::ALL.iter().map(|net| json!([net, self.profile.wants(&site.address, *net)])).collect();
            json!({ "at": at, "name": site.name, "address": site.address, "wants": wants })
        }).collect();
        self.say(json!({ "is": "sites", "sites": sites, "most": UPLINKS }));
    }

    /// Who is really there, for every server, or the made-up ones.
    fn show_people(&self) {
        if self.world.has_demo() { return self.say(everybody(&self.world.shown())) }
        for (at, link) in self.links.iter().enumerate() {
            let mut all = everybody(&link.board.snapshot());
            all["site"] = json!(at);
            let _ = self.page.send_event(ToWindow::Page(all));
        }
    }

    fn rename(&mut self, name: &str) -> Result<(), String> {
        let address = self.links[self.at].address.clone();
        if address.is_empty() { return Ok(()) }
        self.profile.rename(&address, name)?;
        vault::save(&self.home.join("profile"), &self.profile)?;
        let name = self.profile.name(&address);
        self.world.change(self.at, |site| site.name = name);
        self.show_sites();
        Ok(())
    }

    /// The player has to stop the uplink there first, so that this never ends anything by surprise.
    fn remove_server(&mut self) -> Result<(), String> {
        let link = &self.links[self.at];
        if link.switch.is_on() || link.seats.iter().any(|seat| seat.running.is_some()) { return Err("Stop the uplink to this server first.".into()) }
        let (at, address) = (self.at, link.address.clone());
        if !self.profile.forget(&address) { return Ok(()) }
        vault::save(&self.home.join("profile"), &self.profile)?;
        self.leave(None);
        self.links[at].address.clear();
        self.world.change(at, |site| site.gone = true);
        self.show_sites();
        let next = self.world.sites().first().map(|(at, _)| *at);
        if let Some(next) = next { self.show(next) } else { self.say(json!({ "is": "noserver" })) }
        Ok(())
    }

    fn offer_all(&mut self) {
        self.everywhere(|desk| for net in Net::ALL { let _ = desk.offer(net); });
    }

    /// Sets this net up on this server. Friends need somebody to be there.
    fn ready(&mut self, net: Net) {
        if self.links[self.at].seats[net as usize].plan.is_some() || net == Net::Iff && self.profile.friends.is_empty() { return }
        let (Some(server), Some(callsign)) = (self.profile.server(&self.links[self.at].address), self.profile.callsign.clone()) else { return };
        self.links[self.at].seats[net as usize].plan = Plan::new(net, server, Entry::New, callsign, self.profile.wants(&self.links[self.at].address, net), &self.profile).ok();
    }

    /// Another squad: by its code, by an invite, or a new one. The player has to agree to it like to every other one.
    fn squad(&mut self, code: &str, needs: Needs) -> Result<(), String> {
        let Some(server) = self.profile.server(&self.links[self.at].address) else { return Ok(()) };
        match Code::read(code.trim()) {
            // With another key it must be trusted anew, and with a new pass it is the same server.
            Ok(Code::Invite(other, ..)) if other != server => self.meet(Next { server: other, callsign: None, squad: code.into(), name: None }),
            _ => self.enter(server, code, needs),
        }
    }

    /// The player's squad in the wing, which begins anew with every other one.
    fn join(&self, squad: Option<Team>) {
        self.links[self.at].switch.put(squad);
        self.say(json!({ "is": "team", "squad": squad, "by": null }));
    }

    fn enter(&mut self, server: Server, code: &str, needs: Needs) -> Result<(), String> {
        let code = code.trim();
        let (mut wing, mut needs) = (None, needs);
        let entry = match (read_short(code), code) {
            (_, "") => Ok(Entry::New),
            (Some((squad, secret)), _) => Ok(Entry::Code { squad, secret: Secret::Short(secret) }),
            _ if !code.contains('.') => Err("A squad code has nine letters and digits, such as K7M2Q-83TF.".to_string()),
            _ => match Code::read(code) {
                Ok(Code::Invite(_, squad, secret, into, all)) => { (wing, needs) = (into, all); Ok(Entry::Code { squad, secret: Secret::Long(secret) }) }
                Ok(_) => Err("This is no invite to a squad.".into()),
                Err(why) => Err(why),
            },
        };
        self.leave(Some(Net::Tacnet));
        self.join(wing);
        let Some(callsign) = self.profile.callsign.clone() else { return Ok(()) };
        self.links[self.at].seats[Net::Tacnet as usize].plan = Some(Plan::new(Net::Tacnet, server, entry?, callsign, self.profile.wants(&self.links[self.at].address, Net::Tacnet), &self.profile)?.requiring(needs));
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
        let Link { seats, switch, .. } = &mut self.links[self.at];
        let seat = &mut seats[net as usize];
        let (Some(plan), Some(id), Some(game), Some((now, asked))) = (&mut seat.plan, seat.running, game, switch.gives(net)) else { return false };
        (plan.choice, seat.asked) = (now, asked);
        let told = terms(plan, api, &game);
        self.say(json!({ "is": "gives", "net": net, "id": id, "choice": now, "asked": asked, "terms": told }));
        self.want(net, asked.unwrap_or(now));
        self.remember_choice(net);
        true
    }

    /// The player's own part of it. What a squad requires is only for as long as they are in it.
    fn wish(&self, link: &Link, net: Net, choice: Choice) -> Choice {
        let needs = link.seats[net as usize].plan.as_ref().map(|plan| plan.needs).unwrap_or_default();
        choice.own(needs, self.profile.wants(&link.address, net))
    }

    fn want(&mut self, net: Net, choice: Choice) {
        let (address, choice) = (self.links[self.at].address.clone(), self.wish(&self.links[self.at], net, choice));
        if self.profile.want(&address, net, choice) { self.keep() }
    }

    /// The next start offers what went out last, and nothing that was switched off since.
    fn remember_choice(&mut self, net: Net) {
        let mut parts = self.profile.recall.clone();
        let Some(plan) = &self.links[self.at].seats[net as usize].plan else { return };
        let choice = self.wish(&self.links[self.at], net, plan.choice);
        parts.iter_mut().filter(|part| part.net == net && part.server == plan.server.address).for_each(|part| part.choice = choice);
        if parts != self.profile.recall { self.recalled(parts) }
    }

    /// Another choice for the people of a net.
    fn choose(&mut self, net: Net, choice: Choice) -> Result<(), String> {
        // Once more, as the module may have begun since the click. The same choice twice changes nothing.
        if self.links[self.at].switch.adjust(net, choice).is_some() && self.follow(net) { return Ok(()) }
        self.want(net, choice.on(net));
        if let Some(plan) = &mut self.links[self.at].seats[net as usize].plan { let _ = plan.choose(net, choice, &self.profile); }
        self.offer(net)
    }

    /// Shows the terms for the next connection. Earlier ones cannot be agreed to any more. The game does not
    /// have to run for it: whoever is connected waits for it.
    fn offer(&mut self, net: Net) -> Result<(), String> {
        let (api, lets, dev) = (self.api_door(), self.lets(), self.dev);
        self.links[self.at].switch.withdraw(net);
        let Link { seats, switch, .. } = &mut self.links[self.at];
        let seat = &mut seats[net as usize];
        seat.open = None;
        if let Some(plan) = seat.plan.as_mut().filter(|_| net == Net::Iff) { (plan.hands, plan.presses) = (lets, dev) }
        // While its module still ends, this waits for `ended`.
        let (Some(plan), None) = (&seat.plan, seat.running) else { return Ok(()) };
        if net == Net::Iff && self.profile.friends.is_empty() { return Ok(()) }
        // One connection to the game is enough for all nets.
        let game = lock(&self.watched).game.get_or_insert_with(|| attend(self.options.game_port, self.options.game.clone(), self.typed.clone(), self.helmet.clone(), self.own.clone())).clone();
        let terms = terms(plan, api, &game);
        let squad = match &plan.entry { Entry::Code { squad, .. } | Entry::Back(squad) if net == Net::Tacnet => Some(String::from_utf8_lossy(squad).into_owned()), _ => None };
        let id = switch.offer(plan);
        seat.open = Some(id);
        let message = json!({ "is": "terms", "id": id, "terms": terms, "net": net, "choice": plan.choice, "server": plan.server.address, "callsign": plan.callsign, "starts": net == Net::Tacnet && matches!(plan.entry, Entry::New), "back": matches!(plan.entry, Entry::Back(_)), "squad": squad, "needs": plan.needs, "asks": seat.asks });
        self.say(message);
        Ok(())
    }

    /// Starts the comms module of this net. It runs beside those of the other nets.
    fn agree(&mut self, net: Net, terms: u64, by: By) {
        let others = self.links.iter().enumerate().filter(|(at, link)| *at != self.at && link.seats.iter().any(|seat| seat.running.is_some())).count();
        let Link { seats, switch, .. } = &mut self.links[self.at];
        let seat = &mut seats[net as usize];
        if seat.running.is_some() { return }
        let agreed = seat.open.take() == Some(terms) && switch.agree(net, terms, by);
        (seat.running, seat.fresh, seat.asks) = (Some(terms), false, false);
        let plan = seat.plan.clone();
        let den = seat.den.take();
        RUNS.fetch_add(1, Ordering::SeqCst); // first, so that closing the window waits for what comes now
        let game = lock(&self.watched).game.clone();
        if den.is_some() { RUNS.fetch_sub(1, Ordering::SeqCst); } // it counts with this module now
        let started = match (plan, game) {
            _ if others >= UPLINKS => Err((format!("Uplinks to {UPLINKS} servers are on already. Stop one of them first. Nothing was sent."), den)),
            (Some(plan), Some(game)) if agreed => self.start(plan, game, terms, den),
            _ => Err(("Nothing was sent.".into(), den)),
        };
        if let Err((why, den)) = started {
            let _ = self.jobs.send((self.at, Job::Ended { net, end: Err(why), den: den.map(|(_, den)| den), been: false }));
        }
    }

    /// The page, the API and the mirror for this computer, from the start to the end of the program.
    fn open_local(&mut self) -> Result<(), String> {
        if let (None, Some(port)) = (&self.local, self.api_port().filter(|_| self.needs_port())) {
            let place = Place::take(&self.home)?; // first, because its reason is the better one
            self.open_at(place, api::open_door(Some(port))?)?;
            self.show_api(None);
        }
        Ok(())
    }

    fn open_at(&mut self, place: Place, door: Door) -> Result<(), String> {
        self.local = Some(api::open(place, door, self.profile.control.hash, self.world.clone(), Some(&self.mirror()))?);
        Ok(())
    }

    fn start(&mut self, plan: Plan, game: watch::Receiver<Game>, terms: u64, den: Option<(Server, Den)>) -> Result<(), (String, Option<(Server, Den)>)> {
        // Another program can have the port, or the terminal client the API. That is no reason to stay off the net.
        if let Err(why) = self.open_local() { self.show_api(Some(why)) }
        let (page, jobs, net, at, me) = (self.page.clone(), self.jobs.clone(), plan.net, self.at, self.me().map(|me| me.id()));
        let been = Arc::new(AtomicBool::new(false));
        let came_in = been.clone();
        let silent = AtomicBool::new(true);
        let last = Mutex::new(Vec::new());
        let bridge = self.links[self.at].bridge.clone();
        let meeting = bridge.clone();
        let (switch, world) = (self.links[self.at].switch.clone(), self.world.clone());
        let tell = Box::new(move |event| {
            switch.hear(net, terms, &event);
            lock(&meeting).hear(at, net, &event);
            if event == Event::GameOver { switch.game_over() }
            if let Event::Moved { squad, .. } = &event { switch.assign(*squad) }
            match &event {
                // Only the start of a transmission counts: who ends one net after the other gets all of them back.
                Event::Sent { .. } => if silent.swap(false, Ordering::SeqCst) { drop(jobs.send((at, Job::OnAir))) },
                Event::Cut | Event::GameOver => { silent.store(true, Ordering::SeqCst); if net == Net::Iff { drop(jobs.send((at, Job::Silent))) } }
                Event::Away(true) => drop(jobs.send((at, Job::Silent))),
                Event::Needs(needs) => drop(jobs.send((at, Job::Needs(*needs)))),
                Event::Door { .. } => if !came_in.swap(true, Ordering::SeqCst) { drop(jobs.send((at, Job::CameIn))) },
                Event::Hand { friend, press, number, at: when } => drop(jobs.send((at, Job::Hand { terms, friend: *friend, press: *press, number: *number, at: *when }))),
                Event::Group(all) => {
                    let (now, mut last) = (called(all), lock(&last));
                    if *last != now { last.clone_from(&now); drop(jobs.send((at, Job::Names(now)))) }
                }
                Event::Friend(friend) => drop(jobs.send((at, Job::Friend { me, friend: friend.clone() }))),
                _ => {}
            }
            if let (Event::Group(_), true) = (&event, world.has_demo()) { return } // `watch_game` shows those
            if let Some(mut message) = message(event) {
                (message["net"], message["terms"], message["site"]) = (json!(net), json!(terms), json!(at));
                if message["is"] == "sent" { message["other"] = json!(switch.is_by_other(net)) }
                drop(page.send_event(ToWindow::Page(message)));
            }
        });
        let (acts, inbox) = mpsc::unbounded_channel();
        match net { Net::Tacnet => drop(lock(&ACTS).insert(at, acts)), Net::Iff => drop(lock(&HANDS).insert(at, acts)), Net::Stations => drop(lock(&CALLS).insert(at, acts)) }
        let controls = Controls { orders: self.links[self.at].switch.orders(net), acts: inbox, friends: self.friends.subscribe(), terms, hands: self.dev, den: den.map(|(_, den)| den) };
        let (mut profile, board, jobs) = (self.profile.clone(), self.links[self.at].board.clone(), self.jobs.clone());
        profile.friends = known(&self.profile, self.dev);
        std::thread::spawn(move || {
            // Whatever goes wrong in there, the desk has to hear that it is over.
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| comms::run(plan, &profile, game, &board, controls, tell)));
            match net { Net::Tacnet => drop(lock(&ACTS).remove(&at)), Net::Iff => drop(lock(&HANDS).remove(&at)), Net::Stations => drop(lock(&CALLS).remove(&at)) }
            if net == Net::Tacnet { let mut bridge = lock(&bridge); (bridge.door, bridge.closed) = (None, false) }
            let (end, den) = end.unwrap_or_else(|_| (Err("The comms module failed. Nothing more is sent.".into()), None));
            let _ = jobs.send((at, Job::Ended { net, end, den, been: been.load(Ordering::SeqCst) }));
        });
        Ok(())
    }

    fn ended(&mut self, net: Net, end: Result<String, String>, den: Option<Den>, been: bool) {
        self.links[self.at].switch.ended(net);
        let at = self.at;
        if net == Net::Iff { self.nobody_asks(|asking| asking.at == at, Outcome::No) }
        let seat = &mut self.links[self.at].seats[net as usize];
        seat.running = None;
        // At its door the squad has said what it requires. The player sees that now, and holds again or stays out.
        let needs = seat.needs.take().filter(|_| !seat.fresh);
        if let (Some(needs), Some(plan)) = (needs, &mut seat.plan) { *plan = plan.clone().requiring(needs); }
        seat.asks = needs.is_some();
        // Whoever connects again agrees to what they wanted last.
        if let (Some(asked), Some(plan)) = (seat.asked.take(), &mut seat.plan) { plan.choice = asked.with(plan.needs) }
        // With another choice, the player agrees again, and should not lose the squad by that.
        match (&mut seat.plan, den) {
            (Some(plan), Some(den)) if !seat.fresh => {
                plan.entry = Entry::Back(den.name());
                RUNS.fetch_add(1, Ordering::SeqCst); // the window does not close without giving it up
                seat.den = Some((plan.server.clone(), den));
            }
            (Some(plan), None) if !seat.fresh && (been || matches!(plan.entry, Entry::Back(_))) => {
                plan.entry = Entry::New;
                plan.needs = Needs::default();
                let wants = self.profile.wants(&self.links[at].address, net);
                if let Some(plan) = &mut self.links[at].seats[net as usize].plan { let _ = plan.choose(net, wants, &self.profile); }
                if net == Net::Tacnet { self.join(None) }
            }
            (plan, Some(den)) => {
                // The server is that of the new plan, if there is one. A place at another one runs out by itself.
                RUNS.fetch_add(1, Ordering::SeqCst);
                let server = plan.as_ref().map(|plan| plan.server.clone());
                match server { Some(server) => give_up(server, den, &self.jobs), None => drop(self.jobs.send((0, Job::GaveUp))) }
            }
            _ => {}
        }
        self.rest();
        let (text, failed) = match end { Ok(text) => (text, false), Err(text) => (text, needs.is_none()) };
        // Then there is no squad any more, and the player has not asked for a new one.
        let closed = net == Net::Tacnet && (text == comms::CLOSED || text.ends_with(comms::CLOSED_BY));
        if closed { self.leave(Some(net)) }
        self.say(json!({ "is": "ended", "net": net, "text": text, "failed": failed && text != comms::CLOSED, "closed": closed }));
        if !self.world.has_demo() { self.say(everybody(&self.links[at].board.snapshot())) }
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
    let start = "One hold starts everything that is ready: friends, squad and strangers. If the game does not run yet, squad and strangers wait for it, for up to 2 minutes. Something new after that needs one more click.";
    let terms = share::terms(plan, api, &share::now_words(game, plan, None), &[], start, "Click \"Stop uplink\", or close this window. That ends it for everybody.");
    terms.iter().skip(1).map(|(head, lines)| json!({ "head": head, "lines": lines.iter().map(|line| plainly(line)).collect::<Vec<_>>() })).collect()
}

/// The names of the nets are for the terminal client and the API.
fn plainly(text: &str) -> String {
    const WORDS: [(&str, &str); 7] = [("you also use All stations: which contact there is you,", "strangers see you too: which of the callsigns there is yours,"), ("and that you use IFF, but", "and that you have friends here, but"), ("If you use two nets", "It can tell that"), ("there, it can tell that both are you.", "all of your connections are yours."), ("for this net only", "for these people only"), ("Only while you transmit on this net.", "Only while your uplink runs."), ("until you disconnect", "until you stop")];
    WORDS.iter().fold(text.to_string(), |text, (net, plain)| text.replace(net, plain))
}

/// Not on the desk's own thread, as the server may be slow. The place counts as a run until then.
fn give_up(server: Server, den: Den, jobs: &Sender<(usize, Job)>) {
    let jobs = jobs.clone();
    std::thread::spawn(move || {
        comms::give_up(&server, den);
        let _ = jobs.send((0, Job::GaveUp));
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
    profile.friends.iter().map(|friend| Friend { lets: allowed(profile, dev, friend.lets), ..friend.clone() }).collect()
}

fn allowed(profile: &Profile, dev: bool, lets: Rights) -> Rights {
    match (dev && profile.risk, profile.risk_later) { (false, _) => Rights::default(), (true, false) => lets.as_before(), (true, true) => lets }
}

/// Hands it to the module on IFF of this server, if one runs.
fn hand_over(at: usize, act: Act) {
    if let Some(acts) = lock(&HANDS).get(&at) { let _ = acts.send(act); }
}

/// Whether a friend gets something more by this on any server.
fn adds(before: Option<Set>, after: Option<Set>, standards: &[Set]) -> bool {
    if standards.is_empty() { drawers::adds(before, after, None) } else { standards.iter().any(|standard| drawers::adds(before, after, Some(*standard))) }
}

/// Who is there, from all nets.
fn everybody(all: &Value) -> Value {
    json!({ "is": "contacts", "demo": all["demo"], "contacts": all["contacts"], "nets": all["nets"], "squad": all["me"]["squad"] })
}

/// The list, and what each of them gets.
fn friends(profile: &Profile, problem: Option<String>) -> Value {
    let names: Vec<&str> = profile.friends.iter().map(|friend| friend.name.as_str()).collect();
    let gives: Vec<Option<Vec<usize>>> = profile.friends.iter().map(|friend| friend.gets().map(|set| set.all().collect())).collect();
    json!({ "is": "friends", "possible": FRIENDS, "names": names, "gives": gives, "problem": problem })
}

/// The same invite, but into each squad of the wing.
fn into(invite: &str) -> Value {
    let Ok(Code::Invite(server, name, secret, _, needs)) = Code::read(invite) else { return Value::Null };
    let one = |squad: Team| (json!(squad).as_str().unwrap_or_default().to_string(), json!(Code::Invite(server.clone(), name, secret, Some(squad), needs).write()));
    Value::Object(Team::ALL.into_iter().map(one).collect())
}

/// Whether this is about a friend or a squad, and only the player can go on with it. Then the taskbar blinks.
fn waits_for_player(message: &Value) -> bool {
    let step = message["step"].as_str().unwrap_or_default();
    match message["is"].as_str() {
        Some("befriend") => matches!(step, "wants" | "compare"),
        Some("overture") => matches!(step, "wants" | "invites" | "agreed"),
        _ => false,
    }
}

/// What the page gets to know of it. The passphrase for the API is not among it.
fn message(event: Event) -> Option<Value> {
    Some(match event {
        Event::Met(about) => {
            let fit = about.map(|about| match About::client().fits(&about) { Fit::Good => "good", Fit::WeAreOld(_) => "app", Fit::TheyAreOld(_) => "server" });
            json!({ "is": "met", "version": about.map(|about| about.number()), "fit": fit, "hands_over": about.is_some_and(|about| about.can(HAND_OVER)) })
        }
        Event::Ready => json!({ "is": "ready" }),
        Event::Door { code, invite, closed } => json!({ "is": "door", "code": code, "invite": invite, "into": into(&invite), "closed": closed }),
        Event::Crew(others) => json!({ "is": "crew", "others": others }),
        Event::Entered => json!({ "is": "entered" }),
        Event::Joined { who, by } => {
            let one = |who: Who| match who {
                Who::You => json!({ "you": true }),
                Who::Somebody => json!({ "name": null }),
                Who::One(id, name) => json!({ "id": data_encoding::BASE64URL_NOPAD.encode(&id), "name": name }),
            };
            json!({ "is": "joined", "who": one(who), "by": by.map(one) })
        }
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
        Event::Ally { id, name, handle, sight } => {
            let (step, number, text) = match sight {
                Sight::Asked => ("asked", None, None),
                Sight::Wants => ("wants", None, None),
                Sight::Compare(number) => ("compare", Some(number), None),
                Sight::Waiting => ("waiting", None, None),
                Sight::Done(_) => ("done", None, Some(format!("{name} is your friend now. From now on you see each other on every shard."))),
                Sight::Over(why) => ("over", None, Some(why.to_string())),
            };
            json!({ "is": "befriend", "id": data_encoding::BASE64URL_NOPAD.encode(&id), "name": name, "handle": handle, "step": step, "number": number, "text": text })
        }
        Event::Overture { id, name, step } => {
            let (mut number, mut needs) = (None, None);
            let (step, handle, code, text) = match step {
                Step::Compare(handle, digits) => { number = Some(digits); ("compare", Some(handle), None, None) }
                Step::Waiting => ("waiting", None, None, None),
                Step::Old(handle) => ("old", Some(handle), None, None),
                Step::Asked => ("asked", None, None, None),
                Step::Wants(handle, all) => { needs = Some(all); ("wants", Some(handle), None, None) }
                Step::Invites(handle, all) => { needs = Some(all); ("invites", Some(handle), None, None) }
                Step::Said => ("said", None, None, None),
                Step::Agreed(handle) => ("agreed", Some(handle), None, None),
                Step::Code(name, secret) => ("code", None, Some(short_text(&name, &secret)), None),
                Step::Sent => ("sent", None, None, None),
                Step::Over(why) => ("over", None, None, Some(why)),
            };
            json!({ "is": "overture", "id": data_encoding::BASE64URL_NOPAD.encode(&id), "name": name, "step": step, "handle": handle, "number": number, "code": code, "text": text, "needs": needs })
        }
        Event::Note(text) => json!({ "is": "note", "text": text }),
        Event::Moved { squad, by } => json!({ "is": "team", "squad": squad, "by": by }),
        Event::NoGame => json!({ "is": "nogame" }),
        Event::Away(on) => json!({ "is": "away", "on": on }),
        Event::Paused => json!({ "is": "paused", "seconds": share::RETURN.as_secs() }),
        Event::Resumed => json!({ "is": "resumed" }),
        Event::GameOver => json!({ "is": "gameover" }),
        Event::Pressed { name, press, number } => json!({ "is": "went", "name": name, "press": press, "number": number }),
        Event::Friend(_) | Event::Hand { .. } | Event::Needs(_) => return None,
    })
}

/// Tells the page which vehicle the player controls, for the colours, and what a message would say now.
fn watch_game(watched: &Mutex<Watched>, page: &EventLoopProxy<ToWindow>, world: &World, own: &Own, jobs: &Sender<(usize, Job)>) {
    let (mut shown, mut clients) = (Value::Null, None);
    let (mut readings, mut looks, mut there) = (Value::Null, 0u32, false);
    loop {
        std::thread::sleep(Duration::from_millis(250));
        if let Some(named) = own.named() { drop(jobs.send((0, Job::Named(named)))) }
        let (game, listen, open, hands) = { let now = lock(watched); (now.game.clone(), now.mirror.as_ref().map(Mirror::clients), now.drawers, now.hands) };
        if listen != clients {
            clients = listen;
            if page.send_event(ToWindow::Page(json!({ "is": "listeners", "count": clients }))).is_err() { return }
        }
        looks += 1;
        if looks % 4 == 0 && world.has_demo() && page.send_event(ToWindow::Page(everybody(&world.shown()))).is_err() { return }
        if !open {
            readings = Value::Null;
        } else if readings.is_null() || looks % 2 == 0 {
            let new = both(game.as_ref(), &world.here().map(|site| site.board).unwrap_or_default(), hands);
            if new != readings {
                readings = new.clone();
                if page.send_event(ToWindow::Page(new)).is_err() { return }
            }
        }
        let Some(game) = game else {
            (shown, there) = (Value::Null, false);
            continue;
        };
        let before = std::mem::replace(&mut there, share::has_game(&game));
        if there && !before && RUNS.load(Ordering::SeqCst) == 0 && page.send_event(ToWindow::Game).is_err() { return }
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
            "game": there,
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

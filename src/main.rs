//! The client. A person at the keyboard decides what is shared, with whom, and for how long.
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use tokio::sync::{mpsc, watch};
use verseband::alias::{Named, Own};
use verseband::backup::{self, Backup};
use verseband::codes::{fingerprint_text, read_short, Code, Key, Server};
use verseband::api::{self, Board, Place, World};
use verseband::comms::{self, Controls, Event};
use verseband::drawers::ITEMS;
use verseband::friends::{befriend, Identity};
use verseband::model::{Choice, Needs, Net};
use verseband::knock::Secret;
use verseband::mcp;
use verseband::mirror::Mirror;
use verseband::share::{self, Entry, Orders, Plan, Trust};
use verseband::sighting::{attend, Ending, Game, Typed};
use verseband::vault::{self, Profile};
use verseband::{control, once, update, FRIENDS};
use zeroize::Zeroizing;

const USAGE: &str = "usage:
  verseband-terminal [options]                 share with a squad, your friends or strangers
  verseband-terminal id                        show your friend code
  verseband-terminal id --reroll               get a new permanent id, and lose your friends
  verseband-terminal friends                   list your friends
  verseband-terminal friends add NAME CODE     add a friend, or give one a new code
  verseband-terminal friends remove NAME
  verseband-terminal friends backup FILE       write your id and friends to a file with a password
  verseband-terminal friends restore FILE      replace your id and friends with those of such a file
  verseband-terminal servers                   list the servers that you trust
  verseband-terminal servers forget ADDRESS
  verseband-terminal mirror                    pass on your own telemetry and the game's actions to apps on this computer
  verseband-terminal demo                      made-up players in the API, to try your own program with
  verseband-terminal key                       make a new API key, for apps that use the API or the mirror
  verseband-terminal mcp                       for an AI program that starts it: who is there, read only
  verseband-terminal update                    get the newest version from GitHub
  verseband-terminal licences                  show the licences of all that is built in

options:
  --game FOLDER      the game's folder, such as D:\\StarCitizen\\LIVE
  --game-port 2942   the port of the game's telemetry
  --api-port 2952    the port of the page, the API and the mirror on this computer
  --no-api           without them
  --hide-callsigns   do not show what strangers on All stations call themselves
  --home FOLDER      where to keep your id, friends and trusted servers";

const NO_FRIENDS: &str = "This build has no permanent id and no friends list.";

fn main() {
    verseband::hear_ctrl_c();
    if let Err(why) = run(std::env::args().skip(1).collect()) {
        eprintln!("{why}");
        std::process::exit(1);
    }
}

#[derive(Default)]
struct Options {
    game: Option<PathBuf>,
    game_port: Option<u16>,
    api_port: Option<u16>,
    no_api: bool,
    hide_callsigns: bool,
    home: Option<PathBuf>,
    words: Vec<String>,
}

impl Options {
    fn read(args: Vec<String>) -> Result<Options, String> {
        let mut o = Options::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(USAGE);
            match arg.as_str() {
                "--game" => o.game = Some(value()?.into()),
                "--game-port" => o.game_port = Some(value()?.parse().map_err(|_| USAGE)?),
                "--api-port" => o.api_port = Some(value()?.parse().map_err(|_| USAGE)?),
                "--no-api" => o.no_api = true,
                "--hide-callsigns" => o.hide_callsigns = true,
                "--home" => o.home = Some(value()?.into()),
                "--version" if o.words.is_empty() => o.words.push(arg),
                "--reroll" if o.words == ["id"] => o.words.push(arg),
                "--actions" if o.words == ["mirror"] => o.words.push(arg),
                _ if arg.starts_with('-') => return Err(USAGE.into()),
                _ => o.words.push(arg),
            }
        }
        Ok(o)
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    let o = Options::read(args)?;
    // These touch no settings. The version before starts us with --version before it gives us its place, and would
    // not find its settings any more if we took them over then and the update failed.
    match o.words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--version"] => return Ok(update::say_version("verseband-terminal")),
        ["update"] => return update::in_terminal("verseband-terminal"),
        ["licences"] => return Ok(verseband::show_licences()),
        _ => {}
    }
    let home = o.home.clone().map_or_else(|| vault::home("Verseband", &["VerseSquawk", "Transponder"]), Ok)?;
    let file = home.join("profile");
    let words: Vec<&str> = o.words.iter().map(String::as_str).collect();
    match words[..] {
        [] => share_with_group(&o, &home, &file),
        ["id"] => show_id(&file),
        ["id", "--reroll"] => alone(&home).and_then(|_only| reroll(&file)),
        ["friends"] => list_friends(&file),
        ["friends", "add", name, code] => alone(&home).and_then(|_only| add_friend(&o, &home, &file, name, code)),
        ["friends", "remove", name] => alone(&home).and_then(|_only| remove_friend(&file, name)),
        ["friends", "backup", to] => write_backup(&file, Path::new(to)),
        ["friends", "restore", from] => alone(&home).and_then(|_only| restore(&file, Path::new(from))),
        ["servers"] => list_servers(&file),
        ["servers", "forget", address] => alone(&home).and_then(|_only| forget_server(&file, address)),
        ["mirror"] | ["mirror", "--actions"] => mirror(&o, &home, &file),
        ["demo"] => demo(&o, &home, &file),
        ["key"] | ["passphrase"] => new_key(&home, &file),
        ["mcp"] => mcp::serve(&home, std::env::var(mcp::KEY).ok().as_deref(), std::io::stdin().lock(), std::io::stdout().lock()).map_err(|e| e.to_string()),
        _ => Err(USAGE.into()),
    }
}

/// The player's own telemetry for other programs here, until Ctrl+C. No server is asked for anything.
fn mirror(o: &Options, home: &Path, file: &Path) -> Result<(), String> {
    let place = Place::take(home)?;
    if share::source(o.game_port, o.game.as_deref()).is_err() {
        return Err("The game's telemetry passphrase cannot be read from its settings. Start the game once with telemetry switched on, or name its folder with --game.".into());
    }
    let own = vault::load(file)?.and_then(|profile: Profile| profile.control.hash);
    let door = api::open_door(o.api_port)?;
    let port = door.0;
    let _local = api::open(place, door, own, World::default(), Some(&the_mirror(o, own)))?;
    println!("Your telemetry is at 127.0.0.1:{}, for apps on this computer that have the game's passphrase{}.", port, if own.is_some() { " or the API key" } else { "" });
    println!("It has everything that the game sends, including your money and CrimeStat.");
    println!("These apps can also use the game's actions, if you have switched them on in the game.");
    println!("Ctrl+C stops it.");
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?.block_on(stop());
    Ok(())
}

/// What the game says and takes, for apps here.
fn the_mirror(o: &Options, own: Option<Key>) -> Mirror {
    let (port, folder) = (o.game_port, o.game.clone());
    Mirror::new(true, own, Box::new(move || share::source(port, folder.as_deref()).ok()))
}

const NO_KEY: &str = "There is no API key yet. Make one with: verseband-terminal key";

/// It is shown here once. After that, only its hash is there.
fn new_key(home: &Path, file: &Path) -> Result<(), String> {
    // The window has the settings in its memory. It would go on with the old one, and write that back.
    let Some(_only) = once::hold(home) else { return Err("The window of Verseband is open. Make a new key there, on its main page, or close it first.".into()) };
    let _place = Place::take(home)?;
    let mut profile = profile(file)?;
    if profile.control.hash.is_some() && !yes("There is a key already. A new one ends it, and every app that uses it needs the new one. Make a new one?")? {
        return Err("Nothing was changed.".into());
    }
    let (text, hash) = control::passphrase();
    profile.control.hash = Some(hash);
    vault::save(file, &profile)?;
    println!("The API key, shown only now:\n\n{}\n", *text);
    println!("It opens the API and the mirror, which has all of your telemetry, including your money, and the game's actions. It also opens remote start and stop, if you switch that on.");
    println!("Give it only to apps on this computer that you trust.");
    Ok(())
}

/// The API with made-up players, for whoever writes a program that reads it, until Ctrl+C.
fn demo(o: &Options, home: &Path, file: &Path) -> Result<(), String> {
    let place = Place::take(home)?;
    let hash = vault::load(file)?.and_then(|profile: Profile| profile.control.hash).ok_or(NO_KEY)?;
    let board = World::default();
    board.demo(Some(verseband::demo::Cast::default()), std::time::Instant::now());
    let local = api::open(place, api::open_door(o.api_port)?, Some(hash), board, None)?;
    println!("The API answers with made-up players. Nothing is sent, and nobody real is in it.");
    println!("Look at them in a browser: {}", local.url);
    println!("Your app finds the address in {}. It needs the API key.", home.join("api.json").display());
    println!("Ctrl+C stops it.");
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?.block_on(stop());
    Ok(())
}

// ---- the permanent id, friends and servers

/// The window keeps the settings in its memory and would write over what is changed here meanwhile.
fn alone(home: &Path) -> Result<once::Only, String> {
    once::hold(home).ok_or_else(|| "The window of Verseband is open. Do this there, or close it first.".into())
}

/// The profile. It is made and saved at the first use.
fn profile(file: &Path) -> Result<Profile, String> {
    if let Some(profile) = vault::load(file)? {
        return Ok(profile);
    }
    let new = Profile::default();
    vault::save(file, &new)?;
    Ok(new)
}

fn identity(profile: &Profile) -> Result<Identity, String> {
    profile.secret.filter(|_| FRIENDS).map(Identity::new).ok_or_else(|| NO_FRIENDS.into())
}

fn show_id(file: &Path) -> Result<(), String> {
    let me = identity(&profile(file)?)?;
    println!("Your friend code:\n\n{}\n", Code::Friend(me.id()).write());
    println!("Give it to friends only, and add theirs. Then you recognise each other, and IFF works between you.");
    println!("Whoever has it cannot find you or read anything. They also need you to add them.");
    println!("If you want a new one: verseband-terminal id --reroll");
    Ok(())
}

fn reroll(file: &Path) -> Result<(), String> {
    needs_person()?;
    let mut profile = profile(file)?;
    identity(&profile)?;
    println!("You get a new permanent id. Your {} friends are deleted here and no longer recognise you.", profile.friends.len());
    println!("This cannot be undone.");
    if ask("Type REROLL to go on: ")? != "REROLL" {
        return Err("Nothing was changed.".into());
    }
    profile.reroll();
    vault::save(file, &profile)?;
    show_id(file)
}

fn list_friends(file: &Path) -> Result<(), String> {
    let profile = profile(file)?;
    identity(&profile)?;
    if profile.friends.is_empty() {
        println!("You have no friends here yet. Add one: verseband-terminal friends add NAME CODE");
    }
    for friend in &profile.friends {
        let own = friend.gets().map(|set| format!("  gets {} of {} values on IFF", set.count(), ITEMS.len())).unwrap_or_default();
        println!("{:<24} {}{own}", friend.name, Code::Friend(friend.id).write());
    }
    if profile.friends.iter().any(|friend| friend.gives.is_some()) {
        println!("What they get is chosen in the window of Verseband, under IFF.");
    }
    Ok(())
}

fn add_friend(o: &Options, home: &Path, file: &Path, name: &str, code: &str) -> Result<(), String> {
    let mut profile = profile(file)?;
    let me = identity(&profile)?;
    // Friends see each other's in-game name, so there has to be one.
    if share::now_all(&find_game(o, home, &profile, false, false)?).0.handle.is_none() { return Err("The game has not said your in-game name yet. Without it, nobody can be added.".into()) }
    let name = befriend(&me, &mut profile.friends, name, code)?;
    vault::save(file, &profile)?;
    println!("{name} is added. {name} must also add your code: verseband-terminal id");
    Ok(())
}

fn remove_friend(file: &Path, name: &str) -> Result<(), String> {
    let mut profile = profile(file)?;
    identity(&profile)?;
    let before = profile.friends.len();
    profile.friends.retain(|friend| friend.name != name);
    if profile.friends.len() == before {
        return Err(format!("There is no friend with the name {name}."));
    }
    vault::save(file, &profile)?;
    println!("{name} is removed, and no longer recognises you.");
    Ok(())
}

fn ask_password(question: &str) -> Result<Zeroizing<String>, String> {
    rpassword::prompt_password(question).map(Zeroizing::new).map_err(|_| "Nothing was changed.".into())
}

fn write_backup(file: &Path, to: &Path) -> Result<(), String> {
    needs_person()?;
    let profile = profile(file)?;
    let secret = profile.secret.filter(|_| FRIENDS).ok_or(NO_FRIENDS)?;
    let password = ask_password("A password for the backup, at least 10 characters: ")?;
    if *password != *ask_password("The same again: ")? {
        return Err("These were not the same. Nothing was written.".into());
    }
    let bytes = backup::write(&Backup { secret, friends: profile.friends.clone() }, &password)?;
    if to.exists() {
        return Err(format!("{} exists already. Nothing was written.", to.display()));
    }
    vault::write_private(to, &bytes).map_err(|e| format!("{} cannot be written: {e}", to.display()))?;
    println!("Written to {}. Whoever has the file and the password can pretend to be you to your friends.", to.display());
    Ok(())
}

fn restore(file: &Path, from: &Path) -> Result<(), String> {
    needs_person()?;
    let mut profile = profile(file)?;
    identity(&profile)?;
    let bytes = std::fs::read(from).map_err(|e| format!("{} cannot be read: {e}", from.display()))?;
    let backup = backup::read(&bytes, &ask_password("The password of the backup: ")?)?;
    println!("This replaces your permanent id and your {} friends here with those of the backup ({} friends).", profile.friends.len(), backup.friends.len());
    if !yes("Go on?")? {
        return Err("Nothing was changed.".into());
    }
    profile.reroll();
    (profile.secret, profile.friends) = (Some(backup.secret), backup.friends.clone());
    vault::save(file, &profile)?;
    println!("Restored.");
    Ok(())
}

fn list_servers(file: &Path) -> Result<(), String> {
    let profile = profile(file)?;
    if profile.servers.is_empty() {
        println!("You have not trusted any server yet.");
    }
    for (address, fingerprint) in &profile.servers {
        println!("{address}\n  {}", fingerprint_text(fingerprint));
    }
    Ok(())
}

fn forget_server(file: &Path, address: &str) -> Result<(), String> {
    let mut profile = profile(file)?;
    if !profile.forget(address) { return Err("You have not trusted a server with this address.".into()) }
    vault::save(file, &profile)?;
    println!("{address} is forgotten. You are asked again before it is used.");
    Ok(())
}

// ---- questions

fn needs_person() -> Result<(), String> {
    match std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        true => Ok(()),
        false => Err("Start this in a window. Only a person can agree to this.".into()),
    }
}

fn ask(question: &str) -> Result<String, String> {
    print!("{question}");
    let mut line = String::new();
    let read = std::io::stdout().flush().and_then(|()| std::io::stdin().read_line(&mut line));
    match read {
        Ok(count) if count > 0 => Ok(line.trim().to_string()),
        _ => Err("\nStopped. Nothing is shared.".into()),
    }
}

fn yes(question: &str) -> Result<bool, String> {
    loop {
        match ask(&format!("{question} [y/n] "))?.to_lowercase().as_str() {
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => println!("Please type y or n."),
        }
    }
}

fn ask_passphrase() -> Result<Zeroizing<String>, String> {
    let typed = rpassword::prompt_password("Game Telemetry Passphrase (hidden, stays on this computer): ");
    typed.map(|t| Zeroizing::new(t.trim().to_string())).map_err(|_| "Stopped. Nothing is shared.".into())
}

/// Whether the player trusts this server. Every server is asked about once.
fn trust(file: &Path, profile: &mut Profile, server: &Server) -> Result<(), String> {
    if let Trust::Known = share::trust(profile, server)? {
        // A private server can have a new pass.
        if server.pass.is_none() || profile.server(&server.address).as_ref() == Some(server) { return Ok(()) }
        profile.trust(server);
        return vault::save(file, profile);
    }
    println!("\nYou have not used this server before.\n  address      {}\n  certificate  {}", server.address, fingerprint_text(&server.fingerprint));
    println!("Its owner sees the same certificate in the server's window. The server cannot read what you share,");
    println!("but it sees your internet address, when you are connected, and who is in a squad together.");
    println!("If a service such as Cloudflare is in front of it, that one sees your address and the times too.");
    if !yes("Trust this server from now on?")? {
        return Err("Nothing was shared.".into());
    }
    // The window may have changed something while the question was open.
    if let Some(now) = vault::load(file)? { *profile = now }
    profile.trust(server);
    vault::save(file, profile)
}

/// Keeps the player's name in the game, and ends the program if it is another one: they get a new id then. Nothing goes
/// out under the new name before that. If the window is open as well, it does this, because it has the settings.
fn own(home: &Path, profile: &Profile) -> Own {
    let own = Own::default();
    own.is(identity(profile).ok(), profile.own);
    let (hear, home) = (own.clone(), home.to_path_buf());
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let Some(named) = hear.named() else { continue };
        let (file, only) = (home.join("profile"), once::hold(&home));
        let mut done = Ok(());
        if let (Some(_), Ok(Some(mut profile))) = (&only, vault::load::<Profile>(&file)) {
            match named { Named::First(mark) => profile.own = Some(mark), Named::Other => profile.reroll() }
            done = vault::save(&file, &profile);
        }
        if named == Named::Other {
            println!("\nYou have another name in the game, so you have a new id, and your friends list is empty. Nothing was sent under the new name.");
            if let Err(why) = done { println!("{why}") }
            std::process::exit(1);
        }
    });
    own
}

/// Listens to the game. The passphrase comes from the game's own settings if possible, else from the player.
/// `without`: it does not have to run.
fn find_game(o: &Options, home: &Path, profile: &Profile, helmet: bool, without: bool) -> Result<watch::Receiver<Game>, String> {
    let own = own(home, profile);
    let typed = Typed::default();
    let helmet = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(helmet));
    loop {
        let game = attend(o.game_port, o.game.clone(), typed.clone(), helmet.clone(), own.clone());
        match share::first_words(&game) {
            Ok(()) => return Ok(game),
            Err(why @ (Ending::NoPassphrase | Ending::WrongPassphrase)) => {
                println!("{}", why.text());
                let source = share::typed(o.game_port, o.game.as_deref(), ask_passphrase()?);
                *typed.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(source);
            }
            Err(Ending::NotRunning | Ending::Closed) if without => {
                println!("\nThe game does not run. Your friends see that, and nothing from it.");
                return Ok(game);
            }
            Err(ending) => return Err(ending.text().into()),
        }
    }
}

// ---- sharing

fn show_terms(terms: &[share::Term]) {
    let line = "-".repeat(60);
    println!("{line}\nPLEASE READ. Nothing has been sent yet.\n");
    for (head, lines) in terms {
        for (n, text) in lines.iter().enumerate() {
            println!("{:<15}{text}", if n == 0 { head } else { "" });
        }
    }
    println!("{line}");
}

/// The net, and whether it can be used at all.
fn ask_net(profile: &Profile) -> Result<Net, String> {
    println!("Which net?\n");
    let nets: Vec<Net> = Net::ALL.into_iter().rev().filter(|net| FRIENDS || *net != Net::Iff).collect();
    for net in &nets {
        println!("  {}  {:<14}{}\n                   {}", &net.name()[..1], net.name(), net.meaning()[0], net.meaning()[1]);
    }
    let letters = if FRIENDS { "A, I or T" } else { "A or T" };
    loop {
        match ask(&format!("\n{letters}: "))?.to_lowercase().as_str() {
            "t" | "tacnet" => return Ok(Net::Tacnet),
            "a" | "all stations" => return Ok(Net::Stations),
            "i" | "iff" if !FRIENDS => println!("{NO_FRIENDS}"),
            "i" | "iff" if profile.friends.is_empty() => println!("You have no friends here yet. Add one first: verseband-terminal friends add NAME CODE"),
            "i" | "iff" => return Ok(Net::Iff),
            _ => println!("Please type {letters}."),
        }
    }
}

fn ask_choice(net: Net) -> Result<Choice, String> {
    let mut choice = Choice::default();
    if net == Net::Stations {
        println!("Strangers on this server get this. Nothing else about you is sent, also if you want it.");
        choice.place = yes("Share your location with them?")?;
        return Ok(choice);
    }
    println!("Your callsign and your in-game handle always go along.");
    choice.ship = yes("Share your ship?")?;
    choice.condition = yes(if choice.ship { "Share your condition, and that of your ship? Without it, nobody sees that you need help." } else { "Share your condition? Without it, nobody sees that you need help." })?;
    choice.place = yes("Share your location?")?;
    if net == Net::Iff {
        choice.flight = yes("Share everything about your flight and your weapons?")?;
        choice.money = yes("Share your money and your CrimeStat?")?;
    }
    Ok(choice)
}

fn share_with_group(o: &Options, home: &Path, file: &Path) -> Result<(), String> {
    needs_person()?;
    let mut profile = profile(file)?;
    println!("Verseband, prototype.\n");
    let net = ask_net(&profile)?;
    println!("\n{}", if net == Net::Iff { "Paste the code of the server where your friends are." } else if net == Net::Stations { "Paste the code of a server." } else { "Type a squad's code such as K7M2Q-83TF, paste an invite, or paste a server code to start a new squad." });
    let typed = ask("Code: ")?;
    let mut wing = None;
    let (server, entry) = match read_short(&typed).filter(|_| net == Net::Tacnet) {
        Some((squad, secret)) => {
            let known = profile.last.as_ref().and_then(|last| profile.server(last));
            let server = match known {
                Some(server) if yes(&format!("On the server {}?", server.address))? => server,
                _ => match Code::read(&ask("The code of the server: ")?)? { Code::Server(server) => server, _ => return Err("This is not a server code.".into()) },
            };
            (server, Entry::Code { squad, secret: Secret::Short(secret) })
        }
        None => match Code::read(&typed)? {
            Code::Invite(server, squad, secret, into, _) => { wing = into; (server, Entry::Code { squad, secret: Secret::Long(secret) }) }
            Code::Server(server) => (server, Entry::New),
            Code::Friend(_) => return Err("This is a friend code. Add it with: verseband-terminal friends add NAME CODE".into()),
        },
    };
    trust(file, &mut profile, &server)?;
    let callsign = ask("\nCallsign, the name to show. It always goes out, and does not have to be your account name: ")?.trim().to_string();
    let choice = ask_choice(net)?;
    let plan = Plan::new(net, server, entry, callsign, choice, &profile)?;
    // Nothing can be switched off here later, so a squad may require whatever the player shares anyway.
    let plan = if matches!(plan.entry, Entry::Code { .. }) { let needs = Needs::of(plan.choice); plan.requiring(needs) } else { plan };
    // The place is taken in any case: that takes away what a crashed program has left. Sharing works without the API too.
    let mut door = None;
    match (Place::take(home), profile.control.hash) {
        _ if o.no_api => {}
        (Err(why), _) => println!("\nThe API stays closed. {why}"),
        (Ok(place), hash) => {
            if hash.is_none() { println!("\nNo app can see who is online. {NO_KEY}") }
            if hash.is_some() || profile.mirror.on { door = Some((place, api::open_door(o.api_port)?, hash)) }
        }
    }
    let game = find_game(o, home, &profile, share::gives_helmet(&profile), !net.needs_game())?;
    let first = share::now_words(&game, &plan, None);
    show_terms(&share::terms(&plan, door.as_ref().filter(|(_, _, hash)| hash.is_some()).map(|(_, (port, _), _)| *port), &first, &[], "Here it starts as soon as you agree.", "Press Ctrl+C or close this window. You are asked again next time."));
    if ask("Type SHARE to start. Anything else ends this: ")? != "SHARE" {
        return Err("Nothing was shared.".into());
    }
    const TERMS: u64 = 1; // there is only one agreement in a run of this program
    let mut orders = Orders::default();
    orders.transmit(TERMS);
    orders.squad = wing;
    let (give, take) = watch::channel(orders);
    let over = give.clone();
    std::thread::spawn(move || {
        if let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
            runtime.block_on(stop());
        }
        give.send_modify(|orders| orders.disconnect(TERMS));
    });
    let tell = Box::new(move |event| {
        if let Some(line) = line(&event, net) { println!("{line}") }
        // Here, the player agreed to one transmission. For another one they start this again.
        if let Event::Moved { squad, .. } = &event { over.send_modify(|orders| orders.squad = *squad) }
        if matches!(event, Event::NoGame | Event::GameOver) { over.send_modify(|orders| orders.disconnect(TERMS)) }
    });
    let (_acts, none) = mpsc::unbounded_channel();
    let board = Board::default();
    board.hide_callsigns(o.hide_callsigns);
    let local = door.map(|(place, door, hash)| {
        let mirror = profile.mirror.on.then(|| the_mirror(o, hash));
        api::open(place, door, hash, World::of(board.clone(), &plan.server.address), mirror.as_ref())
    }).transpose()?;
    if let Some(local) = local.as_ref().filter(|_| profile.control.hash.is_some()) {
        println!("\nWho is there, on this computer only:\n\n{}\n\nThe page asks for the API key.\n", local.url);
    }
    let (_friends, news) = watch::channel(profile.friends.clone());
    let server = plan.server.clone();
    let (end, den) = comms::run(plan, &profile, game, &board, Controls { orders: take, acts: none, friends: news, terms: TERMS, hands: false, den: None }, tell);
    drop(local);
    if let Some(den) = den { comms::give_up(&server, den) }
    println!("\n{}", end?);
    Ok(())
}

/// What the terminal says about it, if anything.
fn line(event: &Event, net: Net) -> Option<String> {
    Some(match event {
        Event::Met(about) => format!("The server runs version {}.", about.as_ref()?.number()),
        Event::Needs(_) => "Start again and share what the squad requires, or join it in the window.".into(),
        Event::Ready => "Connected. Every change that is sent is shown here. Ctrl+C stops.\n".into(),
        Event::Sent { words, changed: true, .. } => format!("sent  {}", words.text(net)),
        Event::Lost => "The connection is lost. Trying again.".into(),
        Event::Back => "The server is back.".into(),
        Event::ClocksDiffer => "Somebody's messages are refused because the clocks differ. Set both with Windows' Settings > Time > Sync now.".into(),
        Event::Here(name) => format!("{name} is here."),
        Event::Faded(name) => format!("The signal of {name} is lost."),
        Event::Gone { name, dropped: false } => format!("{name} is gone."),
        Event::Gone { name, .. } => format!("{name} is gone, after some minutes without a signal."),
        Event::Door { closed: true, .. } => "Too many wrong codes were tried. The short code opens nothing until somebody makes a new one in the window. The invite still works.".into(),
        Event::Door { code, invite, .. } => format!("\nThe squad's code, to read out:  {code}\nThe same as an invite, with the server in it:\n\n{invite}\n"),
        Event::Entered => "Somebody came in with the code.".into(),
        Event::Wrong => "Somebody tried a wrong code.".into(),
        Event::Note(note) => note.clone(),
        Event::Moved { squad: Some(squad), by } => format!("{by} moved you to the squad {squad:?}."),
        Event::Moved { by, .. } => format!("{by} took you out of your squad. You are still in the wing."),
        Event::Away(true) => "The game has closed. Your friends see that you are not in it, and nothing else from it.".into(),
        Event::Away(false) => "The game is back.".into(),
        Event::Paused => "The game's telemetry has stopped, so nothing is sent. If it is back within 2 minutes, this goes on by itself.".into(),
        Event::Resumed => "The game is back, and you are on air again.".into(),
        Event::NoGame | Event::GameOver => "The game's telemetry is not there, so the transmission is over.".into(),
        Event::Sent { .. } | Event::Gives(_) | Event::Cut | Event::NotSent | Event::Group(_) | Event::Crew(_) | Event::Joined { .. } | Event::Ally { .. } | Event::Overture { .. } | Event::Friend(_) | Event::Hand { .. } | Event::Pressed { .. } => return None,
    })
}

/// Ends when the player wants to stop: Ctrl+C, a closed window, or Windows shutting down.
async fn stop() {
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_close, ctrl_shutdown};
        if let (Ok(mut pause), Ok(mut close), Ok(mut shutdown)) = (ctrl_break(), ctrl_close(), ctrl_shutdown()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = pause.recv() => {}
                _ = close.recv() => {}
                _ = shutdown.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

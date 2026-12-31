//! Which shard the player is on, from the game's own log. The game writes it at every join, also without
//! "Game Telemetry Debug Info". And whether the player's helmet is on, but only while they give that to a friend:
//! before, those lines are not looked at. Nothing else is taken from the log, and nothing is written.
//!
//! The lines about helmets name other players as well. They are compared with the player's own name and dropped.
//!
//! CIG does not describe this file, so it may change. Then the shard can still come from the telemetry, and the
//! helmet is unknown.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Between two looks into the file.
const AGAIN: Duration = Duration::from_secs(1);
/// The first bytes of the log have the time of its start. If they are others, the game started anew.
const HEAD: usize = 64;
/// No line that we want is so long.
const MAX_LINE: usize = 16 << 10;

pub struct GameLog {
    file: PathBuf,
    head: Vec<u8>,
    /// How far it was read, and the line that was not complete there.
    at: u64,
    line: Vec<u8>,
    looked: Option<Instant>,
    shard: Option<String>,
    /// The log says that the player is on no shard: they left, or the game has started anew.
    left: bool,
    /// Whose helmet is looked for. None if nobody gets to know.
    who: Option<String>,
    helmet: Helmet,
}

/// What the log said last about the player's helmet. It misses some changes, so nothing may depend on it.
#[derive(Default)]
struct Helmet {
    worn: Option<bool>,
    /// The number of the one that they wore last.
    item: Option<String>,
    /// This log has had a helmet in its place, so it still has the words that we know.
    seen: bool,
}

impl Helmet {
    fn hear(&mut self, port: &str, item: &str) {
        match port {
            // A new character. The log now lists what is on it, the body first.
            "Body_ItemPort" => (self.item, self.worn) = (None, self.seen.then_some(false)),
            "Armor_Helmet" => (self.item, self.worn, self.seen) = (Some(item.to_string()), Some(true), true),
            _ => if self.item.as_deref() == Some(item) { self.worn = Some(false) } // it is somewhere else now
        }
    }
}

impl GameLog {
    pub fn new(folder: &Path) -> GameLog {
        GameLog { file: folder.join("Game.log"), head: Vec::new(), at: 0, line: Vec::new(), looked: None, shard: None, left: false, who: None, helmet: Helmet::default() }
    }

    /// From now on, whether this player's helmet is on, or nobody's any more. Without a name, it stays as it was:
    /// the game does not say it in every moment.
    pub fn watch(&mut self, wanted: bool, handle: &str) {
        let who = match handle { _ if !wanted => None, "" => return, handle => Some(handle) };
        if self.who.as_deref() == who { return }
        self.forget(); // what was before is in the log, too
        (self.who, self.looked) = (who.map(str::to_string), None);
    }

    /// None if nobody wants to know. Good after `shard`, which reads on.
    pub fn helmet(&self) -> Option<&'static str> {
        self.who.as_ref().map(|_| match self.helmet.worn { Some(true) => "on", Some(false) => "off", None => "unknown" })
    }

    /// None in the menu, in other game modes, and without the file.
    pub fn shard(&mut self) -> Option<&str> {
        if self.looked.is_none_or(|at| at.elapsed() >= AGAIN) {
            if self.read_on().is_err() { self.forget() }
            self.looked = Some(Instant::now());
        }
        self.shard.as_deref()
    }

    /// Whether it is sure that there is none, and not only unknown.
    pub fn has_left(&self) -> bool {
        self.left
    }

    fn forget(&mut self) {
        (self.at, self.shard, self.left) = (0, None, false);
        self.head.clear();
        self.line.clear();
        self.helmet = Helmet::default();
    }

    fn read_on(&mut self) -> std::io::Result<()> {
        let mut file = File::open(&self.file)?;
        let mut head = Vec::new();
        (&mut file).take(HEAD as u64).read_to_end(&mut head)?;
        // A log that has only just begun may still have had a shorter one.
        if !head.starts_with(&self.head) || file.metadata()?.len() < self.at { self.forget(); self.left = true }
        self.head = head;
        file.seek(SeekFrom::Start(self.at))?;
        let mut piece = vec![0; 1 << 20];
        loop {
            let n = file.read(&mut piece)?;
            if n == 0 { return Ok(()) }
            self.at += n as u64;
            for part in piece[..n].split_inclusive(|byte| *byte == b'\n') {
                if self.line.len() + part.len() <= MAX_LINE { self.line.extend_from_slice(part) }
                if part.ends_with(b"\n") {
                    let line = String::from_utf8_lossy(&self.line);
                    if let Some(news) = news(&line) { (self.left, self.shard) = (news.is_none(), news) }
                    if let Some((port, item)) = self.who.as_deref().and_then(|who| attached(&line, who)) { self.helmet.hear(port, item) }
                    self.line.clear();
                }
            }
        }
    }
}

/// What a line says about the shard, if it says something. The words have to be where the game puts
/// them: in the middle of a line, they may be from another player.
fn news(line: &str) -> Option<Option<String>> {
    let said = line.strip_prefix('<')?.split_once("> ")?.1.trim_end();
    if said.starts_with("Requesting game mode ") { return Some(None) } // the menu, or a game without a shard
    let said = said.strip_prefix("[Notice] ").unwrap_or(said);
    if said.starts_with("<SystemQuit>") { return Some(None) }
    let name = match said.strip_prefix("<Join PU> ") {
        Some(rest) => rest.split_once(" shard[")?.1.split_once(']')?.0,
        None => said.strip_prefix("<Update Shard Id> New Shard Id: ")?.split_once(". Old Shard Id")?.0,
    };
    let name = name.trim();
    Some((!name.is_empty() && name.len() <= 200).then(|| name.to_string()))
}

/// Where the game has put something on this player, and the number of it. Nothing for anybody else.
fn attached<'a>(line: &'a str, who: &str) -> Option<(&'a str, &'a str)> {
    let said = line.strip_prefix('<')?.split_once("> ")?.1;
    let said = said.strip_prefix("[Notice] ").unwrap_or(said).strip_prefix("<AttachmentReceived> Player[")?;
    let (what, rest) = said.strip_prefix(who)?.strip_prefix("] Attachment[")?.split_once("] Status[")?;
    let item = what.rsplit_once(", ")?.1;
    let port = rest.split_once("] Port[")?.1.split_once(']')?.0;
    (!who.is_empty() && !item.is_empty() && item.len() <= 20 && item.bytes().all(|byte| byte.is_ascii_digit())).then_some((port, item))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const MENU: &str = "<2026-01-01T10:00:00.000Z> Requesting game mode Frontend_Main/SC_Frontend\r\n";
    fn join(shard: &str) -> String {
        format!("<2026-01-01T10:01:00.000Z> [Notice] <Join PU> address[192.0.2.1] port[64300] shard[{shard}] locationId[-1] [Team_GameServices][GIM][Matchmaking]\r\n")
    }

    #[test]
    fn a_line_says_which_shard() {
        let shard = |line: &str| news(line);
        assert_eq!(shard(&join("pub_test_1_2")), Some(Some("pub_test_1_2".into())));
        assert_eq!(shard("<2026-01-01T10:01:01.000Z> [Notice] <Update Shard Id> New Shard Id: pub_test_1_2. Old Shard Id: . [Team_OnlineTech][Telemetry]\r\n"), Some(Some("pub_test_1_2".into())));
        assert_eq!(shard("<2026-01-01T10:01:01.000Z> [Notice] <Update Shard Id> New Shard Id: . Old Shard Id: pub_test_1_2 [Team_OnlineTech]\r\n"), Some(None));
        assert_eq!(shard(&join("")), Some(None));
        assert_eq!(shard(MENU), Some(None));
        for other in ["", "\r\n", "<", "<x> ", "<2026-01-01T10:01:00.000Z> [Notice] <Join PU> address[192.0.2.1]", "<Join PU> shard[pub_evil_1]",
            "<2026-01-01T10:01:00.000Z> [Notice] <Chat> somebody: <Join PU> address[1] shard[pub_evil_1] x", "<2026-01-01T10:01:00.000Z> [Notice] <Chat> somebody: Requesting game mode x"] {
            assert_eq!(shard(other), None, "{other}");
        }
    }

    fn put(who: &str, item: u32, port: &str) -> String {
        format!("<2026-01-01T10:02:00.000Z> [Notice] <AttachmentReceived> Player[{who}] Attachment[made_up_{item}, made_up, {item}] Status[persistent] Port[{port}] Elapsed[1.5] [Team_CoreGameplayFeatures][Inventory]\r\n")
    }

    #[test]
    fn only_the_players_own_things_count() {
        assert_eq!(attached(&put("Ada_L", 7, "Armor_Helmet"), "Ada_L"), Some(("Armor_Helmet", "7")));
        for other in [put("Ada_L2", 7, "Armor_Helmet"), put("ada_l", 7, "Armor_Helmet"), put("Eve", 7, "Armor_Helmet"), put("Eve] x <AttachmentReceived> Player[Ada_L", 7, "Armor_Helmet"),
            format!("<2026-01-01T10:02:00.000Z> [Notice] <Chat> somebody: {}", &put("Ada_L", 7, "Armor_Helmet")[36..]), put("Ada_L", 7, "Armor_Helmet").replace(", 7]", ", x]"), put("Ada_L", 7, "Armor_Helmet").replace("Port[", "Place["), String::new()] {
            assert_eq!(attached(&other, "Ada_L"), None, "{other}");
        }
        assert_eq!(attached(&put("", 7, "Armor_Helmet"), ""), None);
    }

    #[test]
    fn the_helmet_is_only_looked_for_while_somebody_gets_it() {
        let folder = std::env::temp_dir().join(format!("verseband-helmet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("Game.log");
        let mut log = GameLog::new(&folder);
        let mut now = |wanted: bool, who: &str| { log.watch(wanted, who); log.looked = None; let shard = log.shard().map(str::to_string); (log.helmet(), shard.is_some()) };
        let add = |text: &str| std::fs::OpenOptions::new().append(true).create(true).open(&path).unwrap().write_all(text.as_bytes()).unwrap();
        assert_eq!(now(true, "Ada_L"), (Some("unknown"), false), "there is no log");
        add(&(join("pub_test_1") + &put("Ada_L", 1, "Body_ItemPort")));
        assert_eq!(now(true, "Ada_L"), (Some("unknown"), true), "it may be that the game has other words for a helmet now");
        add(&(put("Ada_L", 5, "Armor_Helmet") + &put("Eve", 1, "Body_ItemPort") + &put("Eve", 5, "hand_right")));
        assert_eq!(now(true, "Ada_L"), (Some("on"), true), "what others do is nothing to us");
        assert_eq!(now(true, ""), (Some("on"), true), "the game does not say the name for a moment");
        assert_eq!(now(false, "Ada_L"), (None, true));
        add(&put("Ada_L", 5, "hand_right"));
        assert_eq!((now(false, "Ada_L"), now(true, "Ada_L")), ((None, true), (Some("off"), true)), "what came in between counts from now on");
        add(&put("Ada_L", 6, "Armor_Helmet"));
        add(&put("Ada_L", 5, "backpack"));
        assert_eq!(now(true, "Ada_L"), (Some("on"), true), "that is the old one");
        add(&put("Ada_L", 1, "Body_ItemPort"));
        assert_eq!(now(true, "Ada_L"), (Some("off"), true), "a new character without one");
        assert_eq!(now(true, "Eve"), (Some("unknown"), true), "another player at this computer");
        std::fs::write(&path, MENU.replace("10:00:00", "12:00:00")).unwrap();
        assert_eq!(now(true, "Ada_L"), (Some("unknown"), false), "a new log");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn it_follows_the_log_and_notices_a_new_one() {
        let folder = std::env::temp_dir().join(format!("verseband-gamelog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("Game.log");
        let mut log = GameLog::new(&folder);
        // The shard, or whether it is sure that there is none.
        let mut now = || { log.looked = None; log.shard().map(str::to_string).ok_or(log.has_left()) };
        let add = |text: &str| std::fs::OpenOptions::new().append(true).create(true).open(&path).unwrap().write_all(text.as_bytes()).unwrap();
        assert_eq!(now(), Err(false), "there is no log");
        add(MENU);
        assert_eq!(now(), Err(true));
        let line = join("pub_test_1");
        let (first, rest) = line.split_at(90);
        add(first);
        assert_eq!(now(), Err(true), "half a line says nothing");
        add(rest);
        assert_eq!(now().as_deref(), Ok("pub_test_1"));
        add(&"x".repeat(3 << 20)); // a line that is far too long
        add("\r\n");
        assert_eq!(now().as_deref(), Ok("pub_test_1"));
        add(&join("pub_test_2"));
        assert_eq!(now().as_deref(), Ok("pub_test_2"));
        add(MENU);
        assert_eq!(now(), Err(true), "back in the menu");
        add(&join("pub_test_2"));
        assert_eq!(now().as_deref(), Ok("pub_test_2"));
        // The game started again. The new log is longer than the old one was at the last look.
        std::fs::write(&path, format!("{}{}", MENU.replace("10:00:00", "12:00:00"), "y\r\n".repeat(2 << 20))).unwrap();
        assert_eq!(now(), Err(true));
        add(&join("pub_test_3"));
        assert_eq!(now().as_deref(), Ok("pub_test_3"));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(now(), Err(false), "unknown is not left");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

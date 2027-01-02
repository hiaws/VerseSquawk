//! What one player tells the others.
use crate::shard::Mark;
use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};
use unicode_normalization::char::{decompose_canonical, decompose_compatible, is_combining_mark};
use unicode_normalization::UnicodeNormalization;

/// In letters. The others are in bytes, so that every message fits, see `wire`.
pub const MAX_CALLSIGN: usize = 24;
pub const MAX_CALLSIGN_BYTES: usize = 48;
pub const MAX_HANDLE: usize = 32;
/// Also for the destination.
pub const MAX_SHIP: usize = 64;
pub const MAX_PLACE: usize = 128;
const MAX_FACES: usize = 6;
/// A quantum jump does not take longer than a day.
pub const MAX_ETA: u32 = 86_400;

/// What the player has chosen about one value for somebody. Somebody can get it in several ways, such as a friend who
/// is in the squad as well: one `Allow` is enough, and `NotSet` never stands in its way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Allow,
    /// It is not sent this way.
    #[default]
    NotSet,
    /// Reserved. Nothing sets it yet, and it does no more than `NotSet`.
    Deny,
}

impl Access {
    pub fn of(given: bool) -> Access {
        if given { Access::Allow } else { Access::NotSet }
    }
}

/// Who gets a message, and what is in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Net {
    /// A squad. Its members have let each other in.
    #[default]
    Tacnet,
    /// Only friends, wherever they are on this server.
    Iff,
    /// Everybody with the program who is on air on the same server, on whatever shard of the game.
    Stations,
}

impl Net {
    /// Friends are told that the player is not in the game. For all others there is nothing to say without it.
    pub fn needs_game(self) -> bool {
        self != Net::Iff
    }

    pub const ALL: [Net; 3] = [Net::Tacnet, Net::Iff, Net::Stations];

    pub fn name(self) -> &'static str {
        match self {
            Net::Tacnet => "Tacnet",
            Net::Iff => "IFF",
            Net::Stations => "All stations",
        }
    }

    /// As in the API.
    pub fn key(self) -> &'static str {
        match self {
            Net::Tacnet => "tacnet",
            Net::Iff => "iff",
            Net::Stations => "stations",
        }
    }

    /// What the name means, and who can read it.
    pub fn meaning(self) -> [&'static str; 2] {
        match self {
            Net::Tacnet => ["Short for tactical network: a squad's own radio net.", "Only who has its code gets in and can read it."],
            Net::Iff => ["Identification, friend or foe: how a military transponder", "tells friends from strangers. Only people you both added can read it."],
            Net::Stations => ["The radio call to everybody who listens. It reaches all players on", "this server. Treat it as public: strangers can read it."],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    #[serde(rename = "on foot")]
    OnFoot,
    #[serde(rename = "EVA")]
    Eva,
    #[serde(rename = "seated")]
    Seated,
    #[serde(rename = "driving")]
    Driving,
    #[serde(rename = "landed")]
    Landed,
    #[serde(rename = "flying")]
    Flying,
    #[serde(rename = "quantum travel")]
    Quantum,
    #[serde(rename = "downed")]
    Downed,
    #[serde(rename = "dead")]
    Dead,
    #[serde(rename = "not in game")]
    NotInGame,
    #[serde(rename = "no signal")]
    NoSignal,
    #[serde(other, rename = "unknown")]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Pilot,
    Gunner,
    Crew,
    #[serde(other)]
    Unknown,
}

/// The game has no value for "in combat". These are what it does show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Alert {
    #[serde(rename = "incoming missile")]
    Missile,
    #[serde(rename = "incoming fire")]
    Fire,
    /// Health, hull or shields fell. That can also be a crash or a fall.
    #[serde(rename = "taking damage")]
    Damage,
    #[serde(other, rename = "unknown")]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[serde(rename = "NAV")]
    Nav,
    #[serde(rename = "SCM")]
    Scm,
    #[serde(rename = "stealth")]
    Stealth,
    #[serde(other, rename = "unknown")]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum System {
    Power,
    Weapons,
    Thrusters,
    Shields,
    Cooling,
    Quantum,
    Radar,
    #[serde(other)]
    Unknown,
}

/// The vehicle that the player controls. Numbers are percent, if not said otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Craft {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hull: Option<u8>,
    /// One for each side: front, back, left, right. Fewer if the shield has fewer sides.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shields: Vec<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hydrogen: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantum: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    /// How many are left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decoys: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise: Option<u16>,
    /// The systems with a warning light.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<System>,
    /// Where a quantum jump goes. Left out with the location.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// Seconds until it arrives, when the message was sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta_s: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Condition {
    /// The player's health in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hp: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alert: Option<Alert>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub craft: Option<Craft>,
}

/// How the player wants to play now, with whom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Call {
    Solo,
    Lfg,
    Lfm,
    CanHelp,
    NeedsHelp,
    Busy,
}

/// What they do, or want to do. In four groups, each of which begins with the one that says no more than its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Missions,
    Bounties,
    Mercenary,
    HeavyMission,
    ContestedZone,
    Pvp,
    Industry,
    Mining,
    Salvage,
    Hauling,
    Trading,
    Crafting,
    Support,
    Medical,
    Escort,
    Transport,
    Refuel,
    Crew,
    FreeTime,
    Exploring,
    Racing,
    Event,
    Learning,
    Roleplay,
}

impl Call {
    pub const ALL: [Call; 6] = [Call::Solo, Call::Lfg, Call::Lfm, Call::CanHelp, Call::NeedsHelp, Call::Busy];

    pub fn name(self) -> &'static str {
        match self {
            Call::Solo => "Solo",
            Call::Lfg => "Looking for group",
            Call::Lfm => "Looking for more",
            Call::CanHelp => "Can help",
            Call::NeedsHelp => "Needs help",
            Call::Busy => "Busy",
        }
    }
}

impl Activity {
    pub const ALL: [Activity; 24] = [
        Activity::Missions, Activity::Bounties, Activity::Mercenary, Activity::HeavyMission, Activity::ContestedZone, Activity::Pvp,
        Activity::Industry, Activity::Mining, Activity::Salvage, Activity::Hauling, Activity::Trading, Activity::Crafting,
        Activity::Support, Activity::Medical, Activity::Escort, Activity::Transport, Activity::Refuel, Activity::Crew,
        Activity::FreeTime, Activity::Exploring, Activity::Racing, Activity::Event, Activity::Learning, Activity::Roleplay,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Activity::Missions => "Missions",
            Activity::Bounties => "Bounties",
            Activity::Mercenary => "Mercenary",
            Activity::HeavyMission => "Heavy mission",
            Activity::ContestedZone => "Contested zone",
            Activity::Pvp => "PvP",
            Activity::Industry => "Industry",
            Activity::Mining => "Mining",
            Activity::Salvage => "Salvage",
            Activity::Hauling => "Hauling",
            Activity::Trading => "Trading",
            Activity::Crafting => "Crafting",
            Activity::Support => "Support",
            Activity::Medical => "Medical",
            Activity::Escort => "Escort",
            Activity::Transport => "Transport",
            Activity::Refuel => "Refuel, repair",
            Activity::Crew => "Ship crew",
            Activity::FreeTime => "Free time",
            Activity::Exploring => "Exploring",
            Activity::Racing => "Racing",
            Activity::Event => "Event",
            Activity::Learning => "Learning",
            Activity::Roleplay => "Roleplay",
        }
    }
}

/// The status that the player sets by hand. Only words from these two lists, so nobody can send a text with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Intent {
    pub call: Option<Call>,
    pub activity: Option<Activity>,
}

impl Intent {
    /// None if it says nothing.
    pub fn some(self) -> Option<Intent> {
        Some(self).filter(|of| of.call.is_some() || of.activity.is_some())
    }

    pub fn text(self) -> String {
        [self.call.map(Call::name), self.activity.map(Activity::name)].into_iter().flatten().collect::<Vec<_>>().join(": ")
    }
}

/// Which squad of a wing somebody is in. A wing is everybody who came in with one code, and everybody in it picks
/// for themselves, or the one who leads moves them. The names are fixed, so nobody can send a text with one. The
/// order is the format, and 0 is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Team {
    Alpha = 1,
    Bravo,
    Charlie,
    Delta,
    Echo,
    Foxtrot,
    Golf,
    Hotel,
    India,
    Juliett,
}

impl Team {
    pub const ALL: [Team; 10] = [Team::Alpha, Team::Bravo, Team::Charlie, Team::Delta, Team::Echo, Team::Foxtrot, Team::Golf, Team::Hotel, Team::India, Team::Juliett];

    pub fn byte(team: Option<Team>) -> u8 {
        team.map_or(0, |team| team as u8)
    }

    /// One that only a newer version knows is none.
    pub fn read(byte: u8) -> Option<Team> {
        Team::ALL.into_iter().find(|team| *team as u8 == byte)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Beacon {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub callsign: String,
    /// The player's name in the game, as their own program says. Nobody checks it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ship: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intent: Option<Intent>,
    /// By this the others see whether they are on the same shard, see `shard`. It says nothing by itself, so
    /// what others show is only the answer.
    #[serde(skip)]
    pub shard: Option<Mark>,
    /// Only the wing gets it, see `Message::write`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub squad: Option<Team>,
}

impl Beacon {
    /// Used for what is sent, and again for what arrives: other clients may not keep the limits.
    pub fn tidied(self) -> Beacon {
        let text = |t: Option<String>, max| t.map(|t| cut(&tidy(&t, max), max)).filter(|t| !t.is_empty());
        let percent = |p: Option<u8>| p.map(|p| p.min(100));
        Beacon {
            callsign: crate::names::callsign(&self.callsign),
            handle: text(self.handle, MAX_HANDLE),
            ship: text(self.ship, MAX_SHIP),
            place: text(self.place, MAX_PLACE),
            status: self.status,
            intent: self.intent.and_then(Intent::some),
            shard: self.shard,
            squad: self.squad,
            condition: self.condition.map(|c| Condition {
                hp: percent(c.hp),
                craft: c.craft.map(|mut craft| {
                    craft.shields.truncate(MAX_FACES);
                    craft.warnings.truncate(8);
                    Craft {
                        hull: percent(craft.hull),
                        shields: craft.shields.into_iter().map(|s| s.min(100)).collect(),
                        hydrogen: percent(craft.hydrogen),
                        quantum: percent(craft.quantum),
                        destination: text(craft.destination, MAX_SHIP),
                        eta_s: craft.eta_s.map(|eta| eta.min(MAX_ETA)),
                        ..craft
                    }
                }),
                ..c
            }),
        }
    }
}

/// One message: what everybody on the net can read, and what only friends can.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    pub all: Beacon,
    pub friends: Option<Beacon>,
    /// The temporary id on All stations, so that squad and friends see one contact and not two.
    pub also: Option<crate::codes::Key>,
}

/// What is different from the message before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum News {
    Nothing,
    Something,
    /// An alert, another status, seat or handle.
    Urgent,
}

/// These move a little all the time, so they are sent in steps. What was sent stays until the value is
/// clearly away from it. Nothing and all are exact.
fn step(now: u8, before: Option<u8>) -> u8 {
    match before {
        _ if now == 0 || now >= 100 => now.min(100),
        Some(before) if (1..100).contains(&before) && before.abs_diff(now) < 3 => before,
        _ => ((now + 2) / 5 * 5).clamp(1, 99),
    }
}

impl Words {
    /// The part that says how the player is. On IFF that is the friends' one, as the other is empty there.
    fn main(&self) -> &Beacon {
        self.friends.as_ref().filter(|_| self.all == Beacon::default()).unwrap_or(&self.all)
    }

    fn craft(&self) -> Option<&Craft> {
        self.main().condition.as_ref()?.craft.as_ref()
    }

    fn craft_mut(&mut self) -> Option<&mut Craft> {
        let main = if self.all == Beacon::default() && self.friends.is_some() { self.friends.as_mut()? } else { &mut self.all };
        main.condition.as_mut()?.craft.as_mut()
    }

    /// The same in the steps that are sent.
    pub fn steady(mut self, before: Option<&Words>) -> Words {
        let old = before.and_then(Words::craft).cloned().unwrap_or_default();
        if let Some(craft) = self.craft_mut() {
            craft.hydrogen = craft.hydrogen.map(|now| step(now, old.hydrogen));
            craft.quantum = craft.quantum.map(|now| step(now, old.quantum));
            for (at, face) in craft.shields.iter_mut().enumerate() {
                *face = step(*face, old.shields.get(at).copied());
            }
        }
        self
    }

    /// What is new since `before`, which was sent so many seconds ago.
    pub fn news(&self, before: &Words, ago: u32) -> News {
        let urgent = |words: &Words| (words.main().status, words.main().condition.as_ref().map(|c| (c.role, c.alert)), words.main().intent, words.main().handle.clone(), words.all.squad);
        if urgent(self) != urgent(before) {
            return News::Urgent;
        }
        // The time until the arrival runs down by itself. That is no news.
        let mut same = self.clone();
        let eta = |words: &Words| words.craft().and_then(|craft| craft.eta_s);
        if let (Some(now), Some(then)) = (eta(self), eta(before)) {
            if then.saturating_sub(ago).abs_diff(now) > 10 {
                return News::Something;
            } else if now != then {
                if let Some(craft) = same.craft_mut() { craft.eta_s = Some(then) }
            }
        }
        if same == *before { News::Nothing } else { News::Something }
    }

    /// As it is sent, for the player to read.
    pub fn text(&self, net: Net) -> String {
        let json = |b: &Beacon| serde_json::to_string(b).unwrap_or_default();
        let mut text = match (&self.friends, net) {
            (Some(friends), Net::Iff) => json(friends),
            (Some(friends), _) => format!("{}\nOnly for friends: {}", json(&self.all), json(friends)),
            (None, _) => json(&self.all),
        };
        if self.main().shard.is_some() {
            text += "\nAnd a mark by which they see whether they are on your shard";
        }
        if self.also.is_some() {
            text += "\nAnd your temporary id on All stations";
        }
        text
    }
}

/// At most so many bytes, and only whole letters.
pub(crate) fn cut(text: &str, max: usize) -> String {
    let end = (0..=max.min(text.len())).rev().find(|end| text.is_char_boundary(*end)).unwrap_or(0);
    text[..end].trim_end().to_string()
}

/// Marks that any letter can carry, whatever its script. Two are enough for every real name.
fn is_accent(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

/// What cannot be seen, reorders the text, or looks different on every computer.
fn is_hidden(c: char) -> bool {
    c.is_control() || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{e000}'..='\u{f8ff}' | '\u{fe00}'..='\u{fe0e}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffc}' | '\u{fffe}'..='\u{ffff}'
        | '\u{1d159}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{10ffff}')
}

/// A text from somebody else, or for them, at most `max` long. Every script stays as it is. What goes is
/// what cannot be seen, and piles of marks that would cover the lines around it.
pub fn tidy(text: &str, max: usize) -> String {
    let mut kept = String::new();
    // The marks on the letter before, or none if there is nothing to carry them. And whether a joiner came last.
    let (mut marks, mut joined): (Option<Vec<char>>, bool) = (None, false);
    // The same letter can be written in two ways. After this there is one.
    for c in text.nfc() {
        let joins = std::mem::replace(&mut joined, c == '\u{200d}');
        if c.is_whitespace() {
            if !kept.is_empty() && !kept.ends_with(' ') { kept.push(' ') }
            marks = None;
        } else if is_hidden(c) {
        } else if is_combining_mark(c) {
            let Some(marks) = &mut marks else { continue };
            // This one makes a symbol colourful, and is nothing on a letter.
            if c == '\u{fe0f}' && kept.ends_with(char::is_alphanumeric) { continue }
            // A script's own marks can be more: Burmese has four on one letter, and Hindi three.
            let fits = marks.len() < 4 && (!is_accent(c) || marks.iter().filter(|c| is_accent(**c)).count() < 2);
            if fits && !marks.contains(&c) {
                marks.push(c);
                kept.push(c);
            }
        } else {
            // One picture made of several stays the first of them. And one letter is no whole sentence.
            let (mut parts, picture) = (0, joins && !c.is_alphanumeric());
            decompose_compatible(c, |_| parts += 1);
            if picture || parts > 4 || matches!(c, '\u{a9c5}' | '\u{fdfd}' | '\u{12031}' | '\u{12219}' | '\u{1242b}') { continue }
            kept.push(c);
            let mut own = Vec::new(); // an é has one already
            decompose_canonical(c, |part| if is_combining_mark(part) { own.push(part) });
            marks = Some(own);
        }
    }
    kept.chars().take(max).collect::<String>().trim_end().to_string()
}

/// What every member of a squad has to share, besides the callsign and the handle. Whoever starts the squad picks it once,
/// and then it stays, see `squad::Squad::found`. The bits are the format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Needs(u8);

impl Needs {
    pub const SHIP: u8 = 1;
    pub const CONDITION: u8 = 2;
    pub const PLACE: u8 = 4;
    pub const INTENT: u8 = 8;
    #[cfg(test)]
    pub const PLACE_ONLY: Needs = Needs(Needs::PLACE);
    /// With the names that `Choice` has for them, and how a sentence says them.
    const ALL: [(u8, &'static str, &'static str); 4] = [(Needs::SHIP, "ship", "your ship"), (Needs::CONDITION, "condition", "your condition"), (Needs::PLACE, "place", "your location"), (Needs::INTENT, "intent", "your status")];

    /// None if a newer version requires something that this one does not know. Nobody can agree to that here.
    pub fn read(byte: u8) -> Option<Needs> {
        (byte < 16).then_some(Needs(byte))
    }

    pub fn byte(self) -> u8 {
        self.0
    }

    pub fn has(self, one: u8) -> bool {
        self.0 & one != 0
    }

    pub fn any(self) -> bool {
        self.0 != 0
    }

    /// All that this choice shares.
    pub fn of(choice: Choice) -> Needs {
        Needs([(Needs::SHIP, choice.ship), (Needs::CONDITION, choice.condition), (Needs::PLACE, choice.place), (Needs::INTENT, choice.intent)].into_iter().filter(|(_, on)| *on).map(|(bit, _)| bit).sum())
    }

    /// Whether whoever has agreed to `more` has agreed to all of this.
    pub fn within(self, more: Needs) -> bool {
        self.0 & !more.0 == 0
    }

    pub fn text(self) -> String {
        Needs::ALL.iter().filter(|(bit, ..)| self.has(*bit)).map(|(.., text)| *text).collect::<Vec<_>>().join(", ")
    }
}

impl Serialize for Needs {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_seq(Needs::ALL.iter().filter(|(bit, ..)| self.has(*bit)).map(|(_, name, _)| name))
    }
}

impl<'de> Deserialize<'de> for Needs {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Needs, D::Error> {
        let names = Vec::<String>::deserialize(from)?;
        let bit = |name: &String| Needs::ALL.iter().find(|(_, known, _)| known == name).map(|(bit, ..)| *bit).ok_or_else(|| serde::de::Error::custom("no such value"));
        names.iter().try_fold(Needs(0), |all, name| Ok(Needs(all.0 | bit(name)?)))
    }
}

/// What the player agreed to share where the net leaves the choice. See `Choice::on`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Choice {
    /// It always goes out, on every net.
    pub callsign: bool,
    pub handle: bool,
    /// Its name, and together with the condition also how it is.
    pub ship: bool,
    /// Health and trouble, and that of the ship if the ship is on.
    pub condition: bool,
    pub place: bool,
    /// All values of the groups Flight and Weapons. Only for friends, as is the next one.
    pub flight: bool,
    pub money: bool,
    /// The status that the player sets by hand, see `Intent`. While none is set, nothing of it is sent.
    pub intent: bool,
    /// Whether friends recognise the player and get the handle. Always so, in a build with friends.
    pub friends: bool,
}

impl Choice {
    /// With what always belongs to the net. This is the one place that says so.
    pub fn on(self, net: Net) -> Choice {
        match net {
            Net::Tacnet => Choice { callsign: true, handle: true, flight: false, money: false, friends: crate::FRIENDS, ..self },
            Net::Iff => Choice { callsign: true, handle: true, friends: true, ..self },
            // Nothing else goes to strangers, whatever was asked for.
            Net::Stations => Choice { callsign: true, place: self.place, intent: self.intent, ..Choice::default() },
        }
    }

    /// Together with what a squad requires of its members, see `Needs`.
    pub fn with(self, needs: Needs) -> Choice {
        let has = |key| needs.has(key);
        Choice { ship: self.ship || has(Needs::SHIP), condition: self.condition || has(Needs::CONDITION), place: self.place || has(Needs::PLACE), intent: self.intent || has(Needs::INTENT), ..self }
    }

    /// The same, but what a squad requires is as it was `before`: that is not the player's own wish, and ends with the squad.
    pub fn own(self, needs: Needs, before: Choice) -> Choice {
        let pick = |key, now, was| if needs.has(key) { was } else { now };
        Choice { ship: pick(Needs::SHIP, self.ship, before.ship), condition: pick(Needs::CONDITION, self.condition, before.condition), place: pick(Needs::PLACE, self.place, before.place), intent: pick(Needs::INTENT, self.intent, before.intent), ..self }
    }

    /// Where somebody begins who uses the program for the first time.
    pub fn first(net: Net) -> Choice {
        match net {
            Net::Tacnet | Net::Iff => Choice { ship: true, condition: true, place: true, flight: true, intent: true, ..Choice::default() },
            // The status is there to be seen, and has only fixed words. It goes out once the player has set one.
            Net::Stations => Choice { intent: true, ..Choice::default() },
        }.on(net)
    }

    /// What versions up to 0.7.0 sent with such a choice, whether it was in it or not.
    pub fn as_before(self, net: Net) -> Choice {
        match net {
            Net::Tacnet => Choice { ship: true, condition: true, ..self },
            Net::Iff | Net::Stations => self,
        }.on(net)
    }

    /// Row by row for the API, also those that this net never has.
    pub fn access(self, net: Net) -> BTreeMap<&'static str, Access> {
        let Choice { callsign, handle, ship, condition, place, flight, money, intent, friends: _ } = self.on(net);
        [("callsign", callsign), ("handle", handle), ("ship", ship), ("condition", condition), ("place", place), ("flight", flight), ("money", money), ("intent", intent)].map(|(row, on)| (row, Access::of(on))).into()
    }

    fn all(self) -> [bool; 9] {
        let Choice { callsign, handle, ship, condition, place, flight, money, intent, friends } = self;
        [callsign, handle, ship, condition, place, flight, money, intent, friends]
    }

    /// Whether it sends nothing that the other one does not.
    pub fn is_within(self, other: Choice) -> bool {
        self.all().into_iter().zip(other.all()).all(|(this, other)| !this || other)
    }

    /// Only what both send.
    pub fn and(self, other: Choice) -> Choice {
        Choice {
            callsign: self.callsign && other.callsign, handle: self.handle && other.handle, ship: self.ship && other.ship, condition: self.condition && other.condition,
            place: self.place && other.place, flight: self.flight && other.flight, money: self.money && other.money, intent: self.intent && other.intent, friends: self.friends && other.friends,
        }
    }

    /// Whether friends get more than fits into the state, see `drawers`.
    pub fn has_more(self) -> bool {
        self.condition || self.flight || self.money
    }
}

impl Beacon {
    /// Only what the choice says. This is the one place where something is left out. `about` is without what
    /// the player's health does to it.
    pub fn only(self, choice: Choice, about: Option<Status>) -> Beacon {
        let Choice { ship, condition, place, .. } = choice;
        let trouble = |status: &Status| matches!(status, Status::Downed | Status::Dead | Status::NotInGame | Status::NoSignal);
        Beacon {
            callsign: if choice.callsign { self.callsign } else { String::new() },
            handle: self.handle.filter(|_| choice.handle),
            ship: self.ship.filter(|_| ship),
            place: self.place.filter(|_| place),
            intent: self.intent.filter(|_| choice.intent),
            shard: self.shard,
            squad: self.squad,
            status: match (ship, condition) {
                (true, true) => self.status,
                (true, false) => about,
                (false, true) => self.status.filter(trouble),
                (false, false) => None,
            },
            condition: self.condition.filter(|_| condition).map(|of| Condition {
                role: of.role.filter(|_| ship),
                // It says where the player is going, so it goes with the location.
                craft: of.craft.filter(|_| ship).map(|craft| Craft { destination: craft.destination.filter(|_| place), eta_s: craft.eta_s.filter(|_| place), ..craft }),
                ..of
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window has the same lists with the same words, each with its icon.
    #[test]
    fn the_window_knows_every_status() {
        let page = include_str!("window/status.js");
        let word = |value: serde_json::Value| value.as_str().unwrap().to_string();
        let all = Call::ALL.iter().map(|call| (word(serde_json::to_value(call).unwrap()), call.name())).chain(Activity::ALL.iter().map(|what| (word(serde_json::to_value(what).unwrap()), what.name())));
        for (word, name) in all {
            assert!(page.contains(&format!("{word}: word('{name}')")) && page.contains(&format!("{word}: 'M")), "{word}");
        }
    }

    fn words(shield: u8, eta_s: Option<u32>, status: Status) -> Words {
        let craft = Craft { shields: vec![shield], hull: Some(80), eta_s, ..Craft::default() };
        Words { all: Beacon { status: Some(status), condition: Some(Condition { craft: Some(craft), ..Condition::default() }), ..Beacon::default() }, ..Words::default() }
    }

    #[test]
    fn a_choice_knows_whether_it_is_less() {
        for net in Net::ALL {
            let (first, all) = (Choice::first(net), Choice { callsign: true, handle: true, ship: true, condition: true, place: true, flight: true, money: true, intent: true, friends: true }.on(net));
            assert!(first.callsign && first.on(net) == first && first.is_within(all) && first.handle == (net != Net::Stations));
            assert_eq!((first.and(all), all.and(first), Choice::default().and(all)), (first, first, Choice::default()));
        }
        // What the versions before always sent is in it, and nothing of what they could not send.
        let before = Net::ALL.map(|net| Choice::default().as_before(net));
        assert!(before[0].ship && before[0].condition && before[0].handle && !before[0].place);
        assert!(before[1].handle && !before[1].has_more() && !before[1].ship);
        assert_eq!(before[2], Choice { callsign: true, ..Choice::default() });
    }

    #[test]
    fn a_value_at_an_edge_does_not_flip() {
        for (now, before, sent) in [(52, None, 50), (52, Some(50), 50), (53, Some(50), 55), (53, Some(55), 55), (52, Some(55), 50), (1, None, 1), (1, Some(0), 1), (0, Some(1), 0), (99, Some(100), 99), (100, Some(99), 100), (98, None, 99), (3, Some(1), 1)] {
            assert_eq!(step(now, before), sent, "{now} after {before:?}");
        }
    }

    #[test]
    fn a_text_keeps_its_script_and_loses_its_tricks() {
        // Real words, also from scripts that put a lot on one letter: Vietnamese, Thai, Hindi, Burmese, Hebrew, Tibetan.
        for text in ["Ada", "Zoé", "Nguyễn", "ที่นี่", "ज़िंदगी", "မြို့", "שָׁלוֹם", "བསྒྲུབས", "محمد", "Дима", "明日香", "김민준", "Ada 🚀", "❤\u{fe0f}", "👋🏽", "x² ½ ﬁ"] {
            assert_eq!(tidy(text, 24), text.nfc().collect::<String>(), "{text}");
        }
        assert_eq!(tidy("Zoe\u{301}", 24), tidy("Zoé", 24));
        for (text, left) in [
            (format!("A{}da", "\u{301}\u{302}\u{303}\u{489}\u{20dd}".repeat(5)), "Á\u{302}da".to_string()),
            ("\u{301}\u{302}\u{303}".into(), String::new()), (" \u{301}a".into(), "a".into()), ("\u{2800}\u{2800}".into(), String::new()), ("\u{e000}\u{f8ff}\u{10fffd}".into(), String::new()),
            ("\u{fdfd}".repeat(16), String::new()), ("👨\u{200d}👩\u{200d}👧 Ada".into(), "👨 Ada".into()), ("A\u{fe0f}\u{fe00}\u{34f}da".into(), "Ada".into()),
            ("A\u{202e}da\u{200b}".into(), "Ada".into()), ("  Ada \u{a0}\u{3000}\n 1  ".into(), "Ada 1".into()), ("Adele Ada".into(), "Adele".into()),
        ] {
            assert_eq!(tidy(&text, if text == "Adele Ada" { 6 } else { 24 }), left, "{text:?}");
        }
    }

    #[test]
    fn only_what_matters_is_news() {
        let before = words(50, Some(100), Status::Quantum);
        let news = |now: Words, ago| now.steady(Some(&before)).news(&before, ago);
        assert_eq!(news(words(52, Some(100), Status::Quantum), 0), News::Nothing);
        assert_eq!(news(words(50, Some(70), Status::Quantum), 30), News::Nothing, "the time runs down by itself");
        assert_eq!(news(words(50, Some(100), Status::Quantum), 30), News::Something, "it arrives later");
        assert_eq!(news(words(50, None, Status::Quantum), 0), News::Something);
        assert_eq!(news(words(60, Some(100), Status::Quantum), 0), News::Something);
        assert_eq!(news(words(50, Some(100), Status::Dead), 0), News::Urgent);
        let mut called = words(50, Some(100), Status::Quantum);
        called.all.intent = Some(Intent { call: Some(Call::Lfg), activity: None });
        assert_eq!(news(called, 0), News::Urgent, "the player has just set it");
    }

    #[test]
    fn a_text_is_cut_between_letters() {
        assert_eq!((cut("aé", 2), cut("a b", 2), cut("abc", 9)), ("a".into(), "a".into(), "abc".into()));
    }
}

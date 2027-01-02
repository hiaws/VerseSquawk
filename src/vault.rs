//! What stays on the disk. On Windows it is encrypted for this Windows user, so that a copied
//! file is worth nothing on another computer.
use crate::codes::{Key, Pass, Server};
use crate::crypto::random;
use crate::friends::Friend;
use crate::model::{Choice, Net};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use zeroize::{Zeroize, Zeroizing};

/// What the client keeps: never a ship, a place, a group, or a player who is not a friend.
#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    /// The permanent id. A build without friends has none.
    pub secret: Option<Key>,
    pub friends: Vec<Friend>,
    /// By which another name in the game is noticed, which makes a new id. Not the name.
    #[serde(default)]
    pub own: Option<crate::alias::Mark>,
    /// The same for the callsigns of friends, which are only news.
    #[serde(default)]
    pub seen: Vec<crate::alias::Seen>,
    /// The servers that the player trusts, and their certificates.
    pub servers: BTreeMap<String, Key>,
    /// What lets the player into those that are private.
    #[serde(default)]
    pub passes: BTreeMap<String, Pass>,
    /// The address of the server that was used last.
    #[serde(default)]
    pub last: Option<String>,
    /// How the player set the API of the window.
    #[serde(default)]
    pub api: ApiChoice,
    /// Whether other programs here can switch the nets, see `control`. What they may do is never kept.
    #[serde(default)]
    pub control: ControlChoice,
    /// The player's own telemetry for programs here, see `mirror`.
    #[serde(default)]
    pub mirror: MirrorChoice,
    /// What the player is called, for the window.
    #[serde(default)]
    pub callsign: Option<String>,
    /// What everybody on a server gets, as it was last in the window. Nothing goes out by that before the player agrees.
    #[serde(default)]
    pub choices: BTreeMap<String, Vec<(Net, Choice)>>,
    /// What the player calls their servers. It stays on this computer.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    /// How loud the window is, from 0 to 100, and whether it is silent.
    #[serde(default = "quiet")]
    pub sound: u8,
    #[serde(default)]
    pub muted: bool,
    /// The window shows one line for each player.
    #[serde(default)]
    pub less: bool,
    /// The language of the window, such as "de". Without one, it is that of Windows.
    #[serde(default)]
    pub lang: Option<String>,
    /// The nets as they were when the player last went on air, to offer them once at the next start.
    /// Never the code of a squad: it is a new one after everybody who leaves. Up to 0.7.0 it was "recall", and
    /// those versions could not read this one.
    #[serde(default, rename = "nets", alias = "recall")]
    pub recall: Vec<Part>,
    /// The player has read what it means that friends press in their game, and took the risk. See `hands`.
    #[serde(default)]
    pub risk: bool,
    /// The same for `hands::LATER`, which came after 0.9.0.
    #[serde(default)]
    pub risk_later: bool,
}

fn quiet() -> u8 { 25 }

/// One net of the last transmission.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "OldPart")]
pub struct Part {
    pub net: Net,
    /// The address of its server. The certificate is with the trusted ones.
    pub server: String,
    pub callsign: String,
    pub choice: Choice,
    /// On air, not only connected.
    pub live: bool,
}

/// As it is on the disk, perhaps from a version that sent some things whatever the choice was.
#[derive(Deserialize)]
struct OldPart {
    net: Net,
    server: String,
    callsign: String,
    choice: serde_json::Map<String, serde_json::Value>,
    live: bool,
}

impl From<OldPart> for Part {
    fn from(old: OldPart) -> Part {
        let OldPart { net, server, mut callsign, choice, live } = old;
        let before = !choice.contains_key("condition");
        let mut choice: Choice = serde_json::from_value(choice.into()).unwrap_or_default();
        // The callsign always goes out now. Who did not want that is not offered it: without one, there is no plan.
        if before && !choice.callsign && net != Net::Tacnet { callsign.clear() }
        if before { choice = choice.as_before(net) }
        Part { net, server, callsign, choice, live }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ApiChoice {
    /// Not used any more, but 0.7.0 cannot read a profile without it.
    pub off: bool,
    /// None is the usual one.
    pub port: Option<u16>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ControlChoice {
    pub on: bool,
    /// None is the usual one.
    pub port: Option<u16>,
    /// The SHA-256 of the API key, which is for the control and the mirror as well. The key itself is
    /// shown once and not kept.
    pub hash: Option<Key>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MirrorChoice {
    pub on: bool,
}

impl Default for MirrorChoice {
    fn default() -> MirrorChoice {
        MirrorChoice { on: true }
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

impl Default for Profile {
    fn default() -> Profile {
        Profile { secret: crate::FRIENDS.then(random), friends: Vec::new(), own: None, seen: Vec::new(), servers: BTreeMap::new(), passes: BTreeMap::new(), last: None, api: ApiChoice::default(), control: ControlChoice::default(), mirror: MirrorChoice::default(), callsign: None, choices: BTreeMap::new(), names: BTreeMap::new(), sound: quiet(), muted: false, less: false, lang: None, recall: Vec::new(), risk: false, risk_later: false }
    }
}

impl Profile {
    pub fn server(&self, address: &str) -> Option<Server> {
        self.servers.get(address).map(|fingerprint| Server { address: address.into(), fingerprint: *fingerprint, pass: self.passes.get(address).copied() })
    }

    pub fn trust(&mut self, server: &Server) {
        self.servers.insert(server.address.clone(), server.fingerprint);
        if let Some(pass) = server.pass { self.passes.insert(server.address.clone(), pass); }
        self.last = Some(server.address.clone());
    }

    /// False if the player did not trust it.
    pub fn forget(&mut self, address: &str) -> bool {
        self.passes.remove(address);
        self.names.remove(address);
        self.choices.remove(address);
        self.recall.retain(|part| part.server != address);
        if self.last.as_deref() == Some(address) { self.last = None }
        self.servers.remove(address).is_some()
    }

    /// What the player calls this server, or its address.
    pub fn name(&self, address: &str) -> String {
        self.names.get(address).cloned().unwrap_or_else(|| crate::api::plain(address).into())
    }

    /// Another name, or none for the address again. No two servers may have the same, so that nobody mixes them up.
    pub fn rename(&mut self, address: &str, name: &str) -> Result<(), String> {
        let name = crate::model::tidy(name, 32);
        if name.is_empty() || name == crate::api::plain(address) {
            self.names.remove(address);
            return Ok(());
        }
        let same = |other: &str| other.to_lowercase() == name.to_lowercase();
        if self.servers.keys().any(|other| other != address && (same(&self.name(other)) || same(crate::api::plain(other)) || same(other))) {
            return Err("Another server has this name already.".into());
        }
        self.names.insert(address.into(), name);
        Ok(())
    }

    /// What the player wants to send to these people on this server: as last time, or as everybody begins.
    pub fn wants(&self, address: &str, net: Net) -> Choice {
        let kept = self.choices.get(address).and_then(|all| all.iter().find(|(of, _)| *of == net)).map(|(_, choice)| *choice);
        let last = || self.recall.iter().find(|part| part.net == net && part.server == address).map(|part| part.choice);
        kept.or_else(last).unwrap_or_else(|| Choice::first(net)).on(net)
    }

    /// False if it was so already.
    pub fn want(&mut self, address: &str, net: Net, choice: Choice) -> bool {
        let all = self.choices.entry(address.into()).or_default();
        if all.iter().any(|(of, known)| *of == net && *known == choice) { return false }
        all.retain(|(of, _)| *of != net);
        all.push((net, choice));
        true
    }

    /// A new server begins as every other one, but without what the player has switched off on the one before.
    pub fn begin(&mut self, address: &str, before: Option<&str>) {
        for net in Net::ALL {
            let like = before.map_or(Choice::first(net), |before| self.wants(before, net));
            self.want(address, net, Choice::first(net).and(like));
        }
    }

    /// A new permanent id. The friends go, because none of them would recognise it.
    pub fn reroll(&mut self) {
        self.secret = crate::FRIENDS.then(random);
        self.friends.clear();
        self.seen.clear();
        self.own = None; // its mark was made with the id
    }
}

/// None if there is no such file. A file that cannot be read is an error, never a fresh start:
/// it may hold the player's friends.
pub fn load<T: DeserializeOwned>(file: &Path) -> Result<Option<T>, String> {
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{} cannot be read: {e}", file.display())),
    };
    let plain = unprotect(&bytes).map(Zeroizing::new);
    let bad = || format!("{} is damaged, or belongs to another Windows user. Delete it to start over.", file.display());
    serde_json::from_slice(&plain.ok_or_else(bad)?).map(Some).map_err(|_| bad())
}

pub fn save<T: Serialize>(file: &Path, value: &T) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{} cannot be written: {e}", file.display());
    let plain = Zeroizing::new(serde_json::to_vec(value).map_err(|e| e.to_string())?);
    let bytes = protect(&plain).ok_or("Windows could not encrypt the settings.")?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let new = file.with_extension("new"); // then a crash cannot leave half a file
    write_private(&new, &bytes).and_then(|()| std::fs::rename(&new, file)).map_err(failed)
}

/// Writes a file that other users of this computer cannot read.
pub fn write_private(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let _ = std::fs::remove_file(file);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(file)?;
    std::io::Write::write_all(&mut file, bytes)?;
    file.sync_all() // before it takes the place of the old one, or a power cut could leave an empty file
}

/// A file with the address of what other programs here can ask, while it is open. They send their passphrase there, so
/// the file must not be left behind: later, another program could listen at that address.
pub struct Address(PathBuf);

static ADDRESSES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

impl Address {
    pub fn write(file: &Path, url: &str) -> std::io::Result<Address> {
        let mut all = ADDRESSES.lock().unwrap_or_else(PoisonError::into_inner);
        write_private(file, serde_json::json!({ "url": url }).to_string().as_bytes())?;
        all.push(file.into());
        Ok(Address(file.into()))
    }
}

impl Drop for Address {
    fn drop(&mut self) {
        let mut all = ADDRESSES.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|file| *file != self.0);
        let _ = std::fs::remove_file(&self.0);
    }
}

/// For a program that ends without dropping everything.
pub fn remove_addresses() {
    for file in ADDRESSES.lock().unwrap_or_else(PoisonError::into_inner).drain(..) { let _ = std::fs::remove_file(file); }
}

/// The folder for the settings of `name`. On Windows, only this user can read it. A folder from
/// before the program got this name is taken over, with the player's id, friends and servers.
pub fn home(name: &str, before: &[&str]) -> Result<PathBuf, String> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/share"))
    };
    let base = base.ok_or("There is no folder for settings. Name one with --home.")?;
    Ok(take_over(&base.join(name), before.iter().map(|name| base.join(name))))
}

/// The first of the old ones that is there becomes the new one.
fn take_over(new: &Path, mut before: impl Iterator<Item = PathBuf>) -> PathBuf {
    if new.exists() { return new.into() }
    match before.find(|old| old.exists()) {
        Some(old) if std::fs::rename(&old, new).is_err() => old, // such as while the old program still runs
        _ => new.into(),
    }
}

#[cfg(not(windows))]
fn protect(plain: &[u8]) -> Option<Vec<u8>> {
    Some(plain.to_vec())
}

#[cfg(not(windows))]
fn unprotect(bytes: &[u8]) -> Option<Vec<u8>> {
    Some(bytes.to_vec())
}

#[cfg(windows)]
use dpapi::{protect, unprotect};

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    #[repr(C)]
    struct Blob {
        length: u32,
        data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(data: *const Blob, name: *const u16, extra: *const Blob, r: *const c_void, p: *const c_void, flags: u32, out: *mut Blob) -> i32;
        fn CryptUnprotectData(data: *const Blob, name: *mut *mut u16, extra: *const Blob, r: *const c_void, p: *const c_void, flags: u32, out: *mut Blob) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    const NO_WINDOW: u32 = 1;

    fn run(input: &[u8], call: impl Fn(*const Blob, *mut Blob) -> i32) -> Option<Vec<u8>> {
        let data = Blob { length: input.len().try_into().ok()?, data: input.as_ptr().cast_mut() };
        let mut out = Blob { length: 0, data: null_mut() };
        // SAFETY: both blobs live until the call returns. Windows only reads the first one. After
        // a success, the second one points to `length` bytes that are ours until LocalFree.
        unsafe {
            if call(&data, &mut out) == 0 || out.data.is_null() {
                return None;
            }
            let memory = std::slice::from_raw_parts_mut(out.data, out.length as usize);
            let copy = memory.to_vec();
            zeroize::Zeroize::zeroize(memory);
            LocalFree(out.data.cast());
            Some(copy)
        }
    }

    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        // SAFETY: see `run`. The other parameters may be null.
        run(plain, |data, out| unsafe { CryptProtectData(data, null(), null(), null(), null(), NO_WINDOW, out) })
    }

    pub fn unprotect(bytes: &[u8]) -> Option<Vec<u8>> {
        // SAFETY: see `run`. The other parameters may be null.
        run(bytes, |data, out| unsafe { CryptUnprotectData(data, null_mut(), null(), null(), null(), NO_WINDOW, out) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_old_folder_is_taken_over_once() {
        let base = std::env::temp_dir().join(format!("transponder-move-{}", std::process::id()));
        let (new, old, oldest) = (base.join("new"), base.join("old"), base.join("oldest"));
        let take_over = || take_over(&new, [old.clone(), oldest.clone()].into_iter());
        assert_eq!(take_over(), new);
        std::fs::create_dir_all(&oldest).unwrap();
        std::fs::write(oldest.join("profile"), "b").unwrap();
        assert!(take_over() == new && !oldest.exists() && std::fs::read(new.join("profile")).unwrap() == b"b");
        std::fs::rename(&new, &oldest).unwrap();
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("profile"), "a").unwrap();
        // Windows moves no folder in which a program has a file open. Then it stays where it is for now.
        #[cfg(windows)]
        {
            let open = std::fs::File::open(old.join("profile")).unwrap();
            assert!(take_over() == old && !new.exists());
            drop(open);
        }
        assert!(take_over() == new && oldest.exists());
        assert_eq!(std::fs::read(new.join("profile")).unwrap(), b"a");
        std::fs::create_dir_all(&old).unwrap();
        assert!(take_over() == new && old.exists() && new.join("profile").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_profile_is_kept_and_never_lies_open() {
        let folder = std::env::temp_dir().join(format!("transponder-vault-{}", std::process::id()));
        let file = folder.join("profile");
        assert!(load::<Profile>(&file).unwrap().is_none());
        let mut profile = Profile::default();
        profile.friends.push(Friend { name: "Somebody".into(), id: [5; 32], gives: None, lets: Default::default() });
        profile.recall.push(Part { net: Net::Iff, server: "http://192.0.2.1".into(), callsign: "Ada".into(), choice: Choice::default(), live: true });
        save(&file, &profile).unwrap();
        save(&file, &profile).unwrap();
        let back: Profile = load(&file).unwrap().unwrap();
        assert!(back.secret == profile.secret && back.friends[0].name == "Somebody" && back.recall == profile.recall);
        // One from before 0.6.0 knows nothing of the last state.
        let mut old = serde_json::to_value(&profile).unwrap();
        let nets = old.as_object_mut().unwrap().remove("nets").unwrap();
        assert!(!nets[0]["choice"]["condition"].as_bool().unwrap() && serde_json::from_value::<Profile>(old.clone()).unwrap().recall.is_empty());
        // One from 0.7.0: what it always sent is in the choice, and who hid their callsign is not offered to show it.
        let before = |net: &str, callsign| json!({ "net": net, "server": "http://192.0.2.1", "callsign": "Ada", "choice": { "callsign": callsign, "handle": false, "ship": false, "place": true, "friends": true }, "live": true });
        old["recall"] = json!([before("tacnet", true), before("iff", true), before("stations", false)]);
        let old = serde_json::from_value::<Profile>(old).unwrap().recall.clone();
        assert!(old[0].choice.ship && old[0].choice.condition && old[0].choice.place && old[0].choice.handle && old[0].callsign == "Ada");
        assert!(old[1].choice.handle && !old[1].choice.ship && !old[1].choice.condition && old[1].callsign == "Ada");
        assert!(old[2].callsign.is_empty());
        let raw = std::fs::read(&file).unwrap();
        assert!(!cfg!(windows) || !raw.windows(8).any(|part| part == b"Somebody"));
        std::fs::write(&file, &raw[..raw.len() / 2]).unwrap();
        assert!(load::<Profile>(&file).is_err());
        profile.reroll();
        assert!(profile.friends.is_empty() && profile.secret.is_some() == crate::FRIENDS);
        assert!(profile.secret != back.secret || !crate::FRIENDS);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn every_server_has_its_name_and_its_choice() {
        let mut p = Profile::default();
        let (one, two) = ("https://one.invalid", "https://two.invalid");
        for address in [one, two] { p.trust(&Server { address: address.into(), fingerprint: [1; 32], pass: None }); }
        assert_eq!(p.name(one), "one.invalid");
        p.rename(one, "  Steven's Org Server ").unwrap();
        assert_eq!(p.name(one), "Steven's Org Server");
        for taken in ["steven's org server", "one.invalid", one] { assert!(p.rename(two, taken).is_err(), "{taken}"); }
        // What was switched off on the one before is off on a new one, and nothing more goes out than at every start.
        let less = Choice { place: false, money: true, ..Choice::first(Net::Iff) };
        p.want(one, Net::Iff, less);
        p.begin(two, Some(one));
        assert_eq!((p.wants(one, Net::Iff), p.wants(two, Net::Iff)), (less, Choice { money: false, ..less }));
        p.want(two, Net::Iff, Choice::first(Net::Iff));
        assert_eq!(p.wants(one, Net::Iff), less);
        assert!(p.forget(one) && p.name(one) == "one.invalid" && p.wants(one, Net::Iff) == Choice::first(Net::Iff));
        assert_eq!(p.last.as_deref(), Some(two));
        // The status goes to everybody at first. Who has a choice from before keeps it, also on the next server.
        assert!(Net::ALL.iter().all(|net| p.wants(one, *net).intent) && !p.wants(one, Net::Stations).place);
        p.want(two, Net::Stations, Choice::default());
        p.trust(&Server { address: one.into(), fingerprint: [1; 32], pass: None });
        p.begin(one, Some(two));
        assert!(!p.wants(two, Net::Stations).intent && !p.wants(one, Net::Stations).intent && p.wants(one, Net::Iff).intent);
    }
}

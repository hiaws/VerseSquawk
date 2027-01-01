//! Whether there is a newer release, and its download, but only once somebody wants it. The idea is
//! that of The Star Parable.
//!
//! GitHub answers the address of the latest release with the one that has its version in it. Nothing
//! else is read. The list of checksums in a release has to be signed by its authors, see `signed.rs`.
//! The programs are then downloaded next to the old ones, compared with that list, and started once to
//! see that they work. Only then do they change places. The old ones stay in the folder `old-version`.
//!
//! For Windows, a client is one .zip with all its programs and papers. Everything else is single programs.
//!
//! The server has versions and releases of its own, see `Line`. GitHub calls only a client's release the
//! latest one, so the server looks through the list of tags for its own.
use crate::signed;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::future::Future;
use std::io::{Error, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{self, RootCertStore};
use tokio_rustls::TlsConnector;

pub const MINE: &str = env!("CARGO_PKG_VERSION");
/// For the browser.
pub const PAGE: &str = "https://github.com/hiaws/VerseSquawk/releases/latest";
const RELEASES: &str = "/hiaws/VerseSquawk/releases";
/// GitHub's list of the tags that begin like this, also of those without a release.
const SERVER_TAGS: &str = "/repos/hiaws/VerseSquawk/git/matching-refs/tags/server-v";
const MAX_LIST: u64 = 4 << 20;
/// Where GitHub keeps the files of releases.
const STORE: &str = ".githubusercontent.com";
const SUMS: &str = "SHA256SUMS";
/// The signature for it.
const PROOF: &str = "SHA256SUMS.sig";
/// The client for Windows. All in it is in this folder.
#[cfg(windows)]
const BUNDLE: &str = "Verseband-windows.zip";
#[cfg(windows)]
const INSIDE: &str = "Verseband/";
/// Where one of these is, somebody unpacked the whole .zip. The second one was in it until 0.5.2.
#[cfg(windows)]
const PAPERS: [&str; 2] = ["MANUAL.md", "THIRD-PARTY-LICENCES.txt"];
/// The programs of a player. Those that are there are updated together, as they have to fit.
const CLIENTS: [&str; 2] = ["verseband", "verseband-terminal"];
/// How the names of the programs began until 0.7.0. One from then keeps its file name when it is updated.
const NAME: [&str; 2] = ["verseband", "versesquawk"];
const WORKPLACE: &str = "update-in-progress";
const OLD: &str = "old-version";
const WAITS: &str = ".waits";
/// Between two questions of a server to GitHub.
const AGAIN: Duration = Duration::from_secs(15 * 60);
/// A version that could not be installed is not downloaded again before that.
const REST: Duration = Duration::from_secs(6 * 3600);
const PATIENCE: Duration = Duration::from_secs(20);
const MAX_FILE: u64 = 200 << 20;

/// Which releases a program belongs to. The client's programs come together, and the server alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Client,
    Server,
}

impl Line {
    fn tag(self, version: &str) -> String {
        match self { Line::Client => format!("v{version}"), Line::Server => format!("server-v{version}") }
    }
}

/// One of the programs, for its own command line.
pub struct Program {
    pub name: &'static str,
    pub version: &'static str,
}

/// Where the releases are. In a debug build, tests can put another place there.
struct Site {
    host: String,
    /// Without TLS, only for tests on this computer.
    port: Option<u16>,
    /// Who may sign.
    keys: String,
}

impl Site {
    fn new() -> Site {
        #[cfg(debug_assertions)]
        if let Some(port) = std::env::var("VERSEBAND_TEST_RELEASES").ok().and_then(|port| port.parse().ok()) {
            return Site { host: "127.0.0.1".into(), port: Some(port), keys: std::env::var("VERSEBAND_TEST_KEYS").unwrap_or_default() };
        }
        Site { host: "github.com".into(), port: None, keys: signed::KEYS.into() }
    }

    fn page(&self) -> String {
        match self.port { Some(port) => format!("http://{}:{port}{RELEASES}", self.host), None => format!("https://{}{RELEASES}", self.host) }
    }

    fn list(&self) -> &str {
        if self.port.is_some() { &self.host } else { "api.github.com" }
    }

    /// The host and the path of a file, from the address where GitHub sends us.
    fn store(&self, address: &str) -> Option<(String, String)> {
        let start = match self.port { Some(port) => format!("http://127.0.0.1:{port}/"), None => "https://".into() };
        let rest = address.strip_prefix(&start)?;
        if self.port.is_some() { return Some((self.host.clone(), format!("/{rest}"))) }
        let (host, path) = rest.split_at(rest.find('/')?);
        let plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
        (host.strip_suffix(STORE)?.chars().all(plain) && !path.contains(|c: char| c.is_ascii_control() || c == ' ')).then(|| (host.into(), path.into()))
    }
}

// ---- the version

use crate::fit::Version;

pub(crate) fn numbers(version: &str) -> Option<Version> {
    let parts: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok().filter(|_| part.bytes().all(|b| b.is_ascii_digit()))).collect();
    parts?.try_into().ok()
}

pub(crate) fn in_words([major, minor, patch]: Version) -> String {
    format!("{major}.{minor}.{patch}")
}

/// The version in the address of a release, if it is newer than `known`.
fn newer(page: &str, address: &str, known: &str) -> Option<String> {
    let version = numbers(address.strip_prefix(page)?.strip_prefix("/tag/v")?)?;
    (version > numbers(known)?).then(|| in_words(version))
}

/// Asks GitHub. None if there is no newer client than this one.
pub fn look() -> Result<Option<String>, String> {
    let site = Site::new();
    let head = wait(async { get(&site.host, site.port, &format!("{RELEASES}/latest"), 0, |_| Ok(())).await })?;
    match head {
        Ok(Head { status: 301..=308, location: Some(address), .. }) => Ok(newer(&site.page(), &address, MINE)),
        Ok(_) => Err("GitHub names no release of Verseband.".into()),
        Err(_) => Err(UNREACHABLE.into()),
    }
}

/// The versions in GitHub's list of tags that are newer than `known`, the newest one first.
fn newer_servers(list: &[u8], known: &str) -> Option<Vec<String>> {
    let (list, known): (serde_json::Value, _) = (serde_json::from_slice(list).ok()?, numbers(known)?);
    let tags = list.as_array()?.iter().filter_map(|tag| numbers(tag["ref"].as_str()?.strip_prefix("refs/tags/server-v")?));
    let mut found: Vec<Version> = tags.filter(|version| *version > known).collect();
    found.sort_unstable_by(|a, b| b.cmp(a));
    Some(found.into_iter().map(in_words).collect())
}

/// A tag is there before its release is signed, and a draft may never be. So only one counts that has
/// a signature. Whether that is a good one shows when somebody wants it.
async fn look_for_server(site: &Site, known: &str) -> Result<Option<String>, String> {
    let lost = |_| UNREACHABLE.to_string();
    let mut list = Vec::new();
    let head = get(site.list(), site.port, SERVER_TAGS, MAX_LIST, |piece| { list.extend_from_slice(piece); Ok(()) }).await.map_err(lost)?;
    let versions = newer_servers(&list, known).filter(|_| head.status == 200).ok_or("GitHub does not say which servers there are.")?;
    for version in versions {
        let proof = format!("{RELEASES}/download/{}/{PROOF}", Line::Server.tag(&version));
        match get(&site.host, site.port, &proof, 0, |_| Ok(())).await.map_err(lost)?.status {
            301..=308 => return Ok(Some(version)),
            404 => {}
            _ => return Err(UNREACHABLE.into()),
        }
    }
    Ok(None)
}

// ---- the download

fn wait<T>(work: impl Future<Output = T>) -> Result<T, String> {
    Ok(tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?.block_on(work))
}

const UNREACHABLE: &str = "GitHub could not be reached.";

struct Head {
    status: u16,
    location: Option<String>,
    length: Option<u64>,
    /// In pieces with a length each. GitHub does that with a longer list.
    chunked: bool,
}

/// The body out of its pieces. None if the last one is not there yet.
fn unchunk(mut data: &[u8]) -> std::io::Result<Option<Vec<u8>>> {
    let wrong = || Error::from(ErrorKind::InvalidData);
    let mut body = Vec::new();
    loop {
        let (start, size) = match httparse::parse_chunk_size(data).map_err(|_| wrong())? {
            httparse::Status::Complete(found) => found,
            httparse::Status::Partial => return Ok(None),
        };
        if size == 0 { return Ok(Some(body)) }
        let end = usize::try_from(size).ok().and_then(|size| start.checked_add(size)).ok_or_else(wrong)?;
        let Some(rest) = data.get(end..).filter(|rest| rest.len() >= 2) else { return Ok(None) };
        body.extend_from_slice(&data[start..end]);
        data = rest.strip_prefix(b"\r\n").ok_or_else(wrong)?;
    }
}

trait Both: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin> Both for T {}

/// GitHub's store has several addresses, and some of them drop a connection now and then.
async fn open(host: &str, port: Option<u16>) -> std::io::Result<Box<dyn Both>> {
    let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let config = rustls::ClientConfig::builder_with_provider(crate::relay::provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(Error::other)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let tls = TlsConnector::from(Arc::new(config));
    let mut last = Error::from(ErrorKind::NotConnected);
    for round in 0..3 {
        for address in tokio::net::lookup_host((host, port.unwrap_or(443))).await?.take(8) {
            let connect = async {
                let socket = TcpStream::connect(address).await?;
                if port.is_some() { return Ok(Box::new(socket) as Box<dyn Both>) }
                let name = ServerName::try_from(host.to_string()).map_err(Error::other)?;
                Ok::<_, Error>(Box::new(tls.connect(name, socket).await?) as Box<dyn Both>)
            };
            match timeout(Duration::from_secs(8), connect).await.unwrap_or(Err(ErrorKind::TimedOut.into())) {
                Ok(stream) => return Ok(stream),
                Err(why) => last = why,
            }
        }
        tokio::time::sleep(Duration::from_millis(300 * (round + 1))).await;
    }
    Err(last)
}

/// One question over HTTPS. The body is taken piece by piece, if it is a file of at most `most` bytes.
async fn get(host: &str, port: Option<u16>, path: &str, most: u64, mut take: impl FnMut(&[u8]) -> std::io::Result<()>) -> std::io::Result<Head> {
    let wrong = || Error::from(ErrorKind::InvalidData);
    let mut stream = open(host, port).await?;
    // GitHub wants a name. This one says nothing about the player.
    stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Verseband\r\nAccept: */*\r\nConnection: close\r\n\r\n").as_bytes()).await?;
    stream.flush().await?;
    let (mut bytes, mut piece) = (Vec::new(), vec![0; 64 << 10]);
    let (head, start) = loop {
        let n = timeout(PATIENCE, stream.read(&mut piece)).await??;
        if n == 0 || bytes.len() > 64 << 10 { return Err(wrong()) }
        bytes.extend_from_slice(&piece[..n]);
        let mut headers = [httparse::EMPTY_HEADER; 100];
        let mut answer = httparse::Response::new(&mut headers);
        if let httparse::Status::Complete(start) = answer.parse(&bytes).map_err(|_| wrong())? {
            let text = |name: &str| answer.headers.iter().find(|h| h.name.eq_ignore_ascii_case(name)).and_then(|h| std::str::from_utf8(h.value).ok());
            break (Head { status: answer.code.unwrap_or(0), location: text("location").map(String::from), length: text("content-length").and_then(|n| n.parse().ok()), chunked: text("transfer-encoding").is_some_and(|how| how.eq_ignore_ascii_case("chunked")) }, start);
        }
    };
    if head.status != 200 || most == 0 { return Ok(head) }
    if head.chunked {
        let mut data = bytes.split_off(start);
        loop {
            if let Some(body) = unchunk(&data)? { take(&body)?; return Ok(head) }
            if data.len() as u64 > most { return Err(wrong()) }
            let n = timeout(PATIENCE, stream.read(&mut piece)).await??;
            if n == 0 { return Err(ErrorKind::UnexpectedEof.into()) }
            data.extend_from_slice(&piece[..n]);
        }
    }
    let length = head.length.filter(|length| *length <= most).ok_or_else(wrong)?;
    let mut left = length;
    let mut first = bytes.split_off(start);
    first.truncate(left.min(usize::MAX as u64) as usize);
    left -= first.len() as u64;
    take(&first)?;
    while left > 0 {
        let n = timeout(PATIENCE, stream.read(&mut piece)).await??;
        if n == 0 { return Err(ErrorKind::UnexpectedEof.into()) }
        let n = n.min(left.min(1 << 20) as usize);
        take(&piece[..n])?;
        left -= n as u64;
    }
    Ok(head)
}

/// One file of a release. GitHub sends us on to its store, and only there do we go.
async fn fetch(site: &Site, tag: &str, file: &str, most: u64, take: impl FnMut(&[u8]) -> std::io::Result<()>) -> Result<(), String> {
    let lost = |e: Error| if e.kind() == ErrorKind::Interrupted { CANCELLED.to_string() } else { format!("{file} could not be downloaded.") };
    let head = get(&site.host, site.port, &format!("{RELEASES}/download/{tag}/{file}"), 0, |_| Ok(())).await.map_err(lost)?;
    let address = head.location.filter(|_| (301..=308).contains(&head.status)).ok_or_else(|| format!("The release has no {file}."))?;
    let (host, path) = site.store(&address).ok_or("GitHub sends us to an unknown place.")?;
    match get(&host, site.port, &path, most, take).await.map_err(lost)?.status {
        200 => Ok(()),
        _ => Err(format!("{file} could not be downloaded.")),
    }
}

pub const CANCELLED: &str = "The update was cancelled. Nothing has changed.";

/// The name of a program in the release, and in the folder.
fn asset(program: &str) -> String {
    if cfg!(windows) { format!("{program}.exe") } else { format!("{program}-{}-{}", std::env::consts::OS, std::env::consts::ARCH) }
}

fn local(program: &str) -> String {
    format!("{program}{}", std::env::consts::EXE_SUFFIX)
}

/// What a program of the client is called in this folder.
pub fn name_in(folder: &Path, program: &str) -> String {
    let (new, old) = (local(program), local(&program.replacen(NAME[0], NAME[1], 1)));
    if !folder.join(&new).is_file() && folder.join(&old).is_file() { old } else { new }
}

fn checksum(list: &str, file: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let (sum, name) = line.split_once(char::is_whitespace)?;
        (name.trim_start_matches([' ', '*']).trim_end() == file && sum.len() == 64).then(|| sum.to_ascii_lowercase())
    })
}

/// A new version that is ready to go to its place.
pub struct Package {
    folder: PathBuf,
    /// The names in the folder. The first is the program that runs.
    files: Vec<String>,
    pub version: String,
    line: Line,
}

/// Downloads this version of `program`, which is the one that runs, and of those that belong to it.
/// `say` gets the share that is done, in percent.
pub fn prepare(program: &str, version: &str, cancel: &AtomicBool, say: impl FnMut(u64)) -> Result<Package, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = me.parent().ok_or("The program is in no folder.")?.to_path_buf();
    let line = if CLIENTS.contains(&program) { Line::Client } else { Line::Server };
    let mine = me.file_name().and_then(|name| name.to_str()).ok_or("The program has a strange name.")?.to_string();
    #[cfg(windows)]
    if line == Line::Client {
        let mut package = Package { folder, files: vec![mine], version: version.into(), line };
        let done = package.fill_from_bundle(&Site::new(), &format!("{program}.exe"), cancel, say);
        if done.is_err() { package.forget() }
        return done.map(|()| package);
    }
    let mut wanted = vec![(asset(program), mine)];
    if line == Line::Client {
        let others = CLIENTS.iter().filter(|other| **other != program).map(|other| (asset(other), name_in(&folder, other)));
        wanted.extend(others.filter(|(_, name)| folder.join(name).is_file()));
    }
    let package = Package { folder, files: wanted.iter().map(|(_, name)| name.clone()).collect(), version: version.into(), line };
    let done = package.fill(&Site::new(), &wanted, cancel, say);
    if done.is_err() { package.forget() }
    done.map(|()| package)
}

/// One other file of the client's release, checked in the same way. It waits in the workplace in `folder`, until the
/// package is forgotten.
pub(crate) fn bring(folder: &Path, file: &str, version: &str) -> Result<Package, String> {
    bring_from(&Site::new(), folder, file, version)
}

fn bring_from(site: &Site, folder: &Path, file: &str, version: &str) -> Result<Package, String> {
    let package = Package { folder: folder.into(), files: vec![file.into()], version: version.into(), line: Line::Client };
    let done = package.load(site, &[(file.into(), file.into())], &AtomicBool::new(false), |_| {});
    if done.is_err() { package.forget() }
    done.map(|()| package)
}

impl Package {
    pub(crate) fn workplace(&self) -> PathBuf {
        self.folder.join(WORKPLACE)
    }

    fn fill(&self, site: &Site, wanted: &[(String, String)], cancel: &AtomicBool, say: impl FnMut(u64)) -> Result<(), String> {
        self.load(site, wanted, cancel, say)?;
        self.try_all(self.files.iter(), cancel)
    }

    fn try_all<'a>(&self, programs: impl Iterator<Item = &'a String>, cancel: &AtomicBool) -> Result<(), String> {
        for name in programs {
            try_out(&self.workplace().join(name), &self.version)?;
        }
        if cancel.load(Ordering::SeqCst) { return Err(CANCELLED.into()) }
        Ok(())
    }

    /// `program` is the name in the .zip of the one that runs, which may have another name here.
    #[cfg(windows)]
    fn fill_from_bundle(&mut self, site: &Site, program: &str, cancel: &AtomicBool, say: impl FnMut(u64)) -> Result<(), String> {
        self.load(site, &[(BUNDLE.into(), BUNDLE.into())], cancel, say)?;
        let bundle = self.workplace().join(BUNDLE);
        self.unpack(&bundle, program)?;
        std::fs::remove_file(bundle).map_err(|e| e.to_string())?;
        let programs = self.files.iter().enumerate().filter(|(n, name)| *n == 0 || name.ends_with(".exe"));
        self.try_all(programs.map(|(_, name)| name), cancel)
    }

    /// Takes out all, or if somebody has only some of the files here, the same ones.
    #[cfg(windows)]
    fn unpack(&mut self, bundle: &Path, program: &str) -> Result<(), String> {
        use std::io::Read;
        let broken = || format!("{BUNDLE} cannot be read. Nothing has changed.");
        let mut bundle = zip::ZipArchive::new(std::fs::File::open(bundle).map_err(|e| e.to_string())?).map_err(|_| broken())?;
        let (whole, mut found) = (PAPERS.iter().any(|paper| self.folder.join(paper).is_file()), false);
        for n in 0..bundle.len() {
            let file = bundle.by_index(n).map_err(|_| broken())?;
            if file.is_dir() { continue }
            let path = file.name().map_err(|_| broken())?.replace('\\', "/");
            let plain = |name: &&str| !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
            let name = path.strip_prefix(INSIDE).filter(plain).ok_or_else(broken)?.to_string();
            let to = match CLIENTS.iter().find(|client| local(client) == name) {
                _ if name == program => self.files[0].clone(),
                Some(client) => name_in(&self.folder, client),
                None => name.clone(),
            };
            if name == program { found = true } else if to.eq_ignore_ascii_case(&self.files[0]) || !whole && !self.folder.join(&to).is_file() { continue } else { self.files.push(to.clone()) }
            let mut out = std::fs::File::create(self.workplace().join(to)).map_err(|e| e.to_string())?;
            let size = file.size();
            let copied = std::io::copy(&mut file.take(MAX_FILE), &mut out).map_err(|_| broken())?;
            if copied != size { return Err(broken()) }
            out.sync_all().map_err(|e| e.to_string())?;
        }
        if found { Ok(()) } else { Err(format!("The release has no {program}.")) }
    }

    fn load(&self, site: &Site, wanted: &[(String, String)], cancel: &AtomicBool, mut say: impl FnMut(u64)) -> Result<(), String> {
        self.forget();
        std::fs::create_dir(self.workplace()).map_err(|e| format!("The program may not write to its folder: {e}"))?;
        let tag = self.line.tag(&self.version);
        wait(async {
            let mut list = Vec::new();
            fetch(site, &tag, SUMS, 64 << 10, |piece| { list.extend_from_slice(piece); Ok(()) }).await?;
            let mut proof = Vec::new();
            fetch(site, &tag, PROOF, 8 << 10, |piece| { proof.extend_from_slice(piece); Ok(()) }).await?;
            if !signed::is_from_us(&site.keys, self.line, &self.version, &list, &String::from_utf8_lossy(&proof)) {
                return Err("The release is not signed by the authors of Verseband. Nothing was installed.".into());
            }
            let list = String::from_utf8_lossy(&list).into_owned();
            // All of them are checked before the first is loaded.
            let sums: Vec<String> = wanted.iter().map(|(asset, _)| checksum(&list, asset).ok_or(format!("The release has no {asset}."))).collect::<Result<_, _>>()?;
            for (n, ((asset, name), sum)) in wanted.iter().zip(sums).enumerate() {
                let mut file = std::fs::File::create(self.workplace().join(name)).map_err(|e| e.to_string())?;
                let (mut hash, mut loaded) = (Sha256::new(), 0);
                fetch(site, &tag, asset, MAX_FILE, |piece| {
                    if cancel.load(Ordering::SeqCst) { return Err(ErrorKind::Interrupted.into()) }
                    hash.update(piece);
                    loaded += piece.len() as u64;
                    // The size of one is not known before it comes, and they are all about the same.
                    say((n as u64 * 100 + (loaded >> 17).min(99)) / wanted.len() as u64);
                    file.write_all(piece)
                }).await?;
                file.sync_all().map_err(|e| e.to_string())?;
                if data_encoding::HEXLOWER.encode(&hash.finalize()) != sum {
                    return Err(format!("{asset} is damaged. Try again."));
                }
            }
            Ok(())
        })?
    }

    /// Puts the new programs in the place of the old ones, or changes nothing. Windows and Linux both
    /// allow it while the old ones run.
    pub fn install(self) -> Result<PathBuf, String> {
        let (old, new) = (self.folder.join(OLD), self.workplace());
        let done = self.swap(&old, &new);
        self.forget();
        done.map(|()| self.folder.join(&self.files[0]))
    }

    fn swap(&self, old: &Path, new: &Path) -> Result<(), String> {
        if old.exists() {
            for name in &self.files {
                let _ = std::fs::remove_file(old.join(format!("{name}{WAITS}")));
                match std::fs::remove_file(old.join(name)) {
                    // On Windows, the first server still waits for the one that runs now.
                    Err(e) if e.kind() == ErrorKind::PermissionDenied && self.line == Line::Server && rename(&old.join(name), &old.join(format!("{name}{WAITS}"))).is_ok() => {}
                    Err(e) if e.kind() != ErrorKind::NotFound => return Err(format!("A program of the version before still runs, or {} cannot be written. Close it and try again.", old.display())),
                    _ => {}
                }
            }
        } else {
            std::fs::create_dir(old).map_err(|e| e.to_string())?;
        }
        let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
        for name in &self.files {
            let here = self.folder.join(name);
            let before = here.exists().then(|| (here.clone(), old.join(name))); // a file can be new in this version
            for (from, to) in before.into_iter().chain([(new.join(name), here)]) {
                if let Err(why) = rename(&from, &to) {
                    // Back to where they were, the last one first.
                    let back = moved.iter().rev().all(|(from, to)| rename(to, from).is_ok());
                    return Err(match back {
                        true => format!("The new version could not be put in its place: {why}. Nothing has changed."),
                        false => format!("The update failed halfway: {why}. The version before is in {}.", old.display()),
                    });
                }
                moved.push((from, to));
            }
        }
        Ok(())
    }

    /// Nobody wants it any more.
    pub fn forget(&self) {
        let _ = std::fs::remove_dir_all(self.workplace());
    }
}

/// A virus scanner may still look at a new file.
pub(crate) fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..15 {
        match std::fs::rename(from, to) {
            Err(e) if e.kind() == ErrorKind::PermissionDenied => std::thread::sleep(Duration::from_millis(200)),
            done => return done,
        }
    }
    std::fs::rename(from, to)
}

/// Whether it starts on this computer, and is what it should be.
pub(crate) fn try_out(program: &Path, version: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    run_once(program, &["--version".into()], |said| said.trim_end().ends_with(&format!(" {version}")))
}

/// Runs it to its end, which has to come soon.
fn run_once(program: &Path, args: &[OsString], good: impl Fn(&str) -> bool) -> Result<(), String> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no window
    let failed = || "The new version does not start on this computer. Nothing has changed.".to_string();
    let mut child = command.spawn().map_err(|_| failed())?;
    for _ in 0..200 {
        if child.try_wait().map_err(|_| failed())?.is_some() {
            let said = child.wait_with_output().map_err(|_| failed())?;
            return (said.status.success() && good(&String::from_utf8_lossy(&said.stdout))).then_some(()).ok_or_else(failed);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(failed())
}

/// A server's first argument, by which the version before finds out whether this one starts with its settings, and what
/// it has to say then. Both must stay as they are.
pub const TRIAL: &str = "--try";
pub const TRIAL_GOOD: &str = "ready";

/// Not one that somebody is just working on: a release would take its place.
fn may_replace_itself() -> bool {
    !cfg!(debug_assertions) || std::env::var_os("VERSEBAND_TEST_RELEASES").is_some()
}

/// Goes on as the program that was just installed, with the same arguments. Returns only if that fails.
#[cfg(unix)]
pub fn go_on_as(program: &Path, args: &[OsString]) -> Result<(), String> {
    // It keeps the number of this process. So a container or a service does not even notice.
    Err(format!("The new version does not start: {}", std::os::unix::process::CommandExt::exec(Command::new(program).args(args))))
}

/// Windows cannot put a program in the place of one that runs. So the first one waits for all that follow, and whoever
/// started it still has a program that runs.
#[cfg(windows)]
pub fn go_on_as(program: &Path, args: &[OsString]) -> Result<(), String> {
    const FOLLOWS: &str = "VERSEBAND_SERVER_FOLLOWS";
    const NEXT: i32 = 75;
    if std::env::var_os(FOLLOWS).is_some() { std::process::exit(NEXT) }
    crate::leave_ctrl_c();
    loop {
        let end = Command::new(program).args(args).env(FOLLOWS, "1").status().map_err(|e| format!("The new version does not start: {e}"))?;
        if end.code() != Some(NEXT) { std::process::exit(end.code().unwrap_or(1)) }
    }
}

/// `--version` of a program of the client.
pub fn say_version(program: &'static str) {
    Program { name: program, version: MINE }.say_version()
}

/// `update` of a program of the client.
pub fn in_terminal(program: &'static str) -> Result<(), String> {
    Program { name: program, version: MINE }.update()
}

/// Whether this version could not be installed a short while ago.
fn rests(failed: &Option<(String, Instant)>, version: &str, now: Instant) -> bool {
    failed.as_ref().is_some_and(|(which, at)| which == version && now.saturating_duration_since(*at) < REST)
}

impl Program {
    /// None if there is nothing newer.
    pub fn look(&self) -> Result<Option<String>, String> {
        if CLIENTS.contains(&self.name) { look() } else { wait(look_for_server(&Site::new(), self.version))? }
    }

    /// For the browser: what is new in this version.
    pub fn page(&self, version: &str) -> String {
        let line = if CLIENTS.contains(&self.name) { Line::Client } else { Line::Server };
        format!("https://github.com{RELEASES}/tag/{}", line.tag(version))
    }

    /// For `--version`, by which the version before checks this one. It must stay the last word.
    pub fn say_version(&self) {
        let _ = writeln!(std::io::stdout(), "{} {}", self.name, self.version);
    }

    /// For a server: looks for newer versions as long as it runs. With `install`, it gets them as well and returns
    /// the program that has to go on in place of this one. `args` are those that this one was started with.
    /// The new one has to start with them, else the old one stays.
    pub fn stay_new(&self, install: bool, args: &[OsString]) -> PathBuf {
        let (mut said, mut failed) = (String::new(), None);
        loop {
            if let Some(version) = self.look().ok().flatten().filter(|version| !rests(&failed, version, Instant::now())) {
                let news = format!("Version {version} is out, and this is {}. What is new in it: {}", self.version, self.page(&version));
                let by_hand = format!("To get it, run: {} update\nThen start the server again.", self.name);
                let done = if install && may_replace_itself() { self.replace(&version, args).inspect_err(|_| failed = Some((version.clone(), Instant::now()))) } else { Err(by_hand) };
                let text = match done {
                    Ok(program) => {
                        println!("\n{news}\nIt is installed, and the server starts again with it. The one before is in the folder {OLD}.");
                        return program;
                    }
                    Err(why) => format!("\n{news}\n{why}"),
                };
                if text != said { println!("{text}"); said = text }
            }
            std::thread::sleep(AGAIN);
        }
    }

    fn replace(&self, version: &str, args: &[OsString]) -> Result<PathBuf, String> {
        let package = prepare(self.name, version, &AtomicBool::new(false), |_| {})?;
        let trial: Vec<OsString> = std::iter::once(OsString::from(TRIAL)).chain(args.iter().cloned()).collect();
        if run_once(&package.workplace().join(&package.files[0]), &trial, |said| said.trim_end().ends_with(TRIAL_GOOD)).is_err() {
            package.forget();
            return Err("The new version does not start with the settings of this server, so this one goes on. Ask the authors before you install it by hand.".into());
        }
        package.install()
    }

    /// The command `update` in a terminal.
    pub fn update(&self) -> Result<(), String> {
        let mine = self.version;
        let Some(version) = self.look()? else {
            println!("Version {mine} is the newest one.");
            return Ok(());
        };
        println!("Version {version} is out, and this is {mine}. Downloading it from GitHub.");
        let mut shown = 0;
        let package = prepare(self.name, &version, &AtomicBool::new(false), |percent| if percent >= shown + 20 { shown = percent; println!("{percent} %") })?;
        package.install()?;
        println!("Version {version} is installed. It runs from the next start on. The one before is in the folder {OLD}.");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_version_that_failed_is_not_downloaded_every_time() {
        let now = Instant::now();
        let failed = Some(("0.9.1".to_string(), now));
        assert!(rests(&failed, "0.9.1", now + AGAIN) && rests(&failed, "0.9.1", now + REST - AGAIN));
        assert!(!rests(&failed, "0.9.1", now + REST) && !rests(&failed, "0.9.2", now + AGAIN) && !rests(&None, "0.9.1", now));
    }

    #[test]
    fn only_newer_versions_count() {
        let page = Site { host: "github.com".into(), port: None, keys: String::new() }.page();
        for (latest, expected) in [
            ("0.5.1", Some("0.5.1")), ("0.10.0", Some("0.10.0")), ("1.0.0", Some("1.0.0")), ("0.5.0", None), ("0.4.9", None),
            ("0.6", None), ("0.6.0-beta", None), ("0.6.0/../../evil", None), ("+1.0.0", None), ("99999999999.0.0", None), ("", None),
        ] {
            assert_eq!(newer(&page, &format!("https://github.com/hiaws/VerseSquawk/releases/tag/v{latest}"), "0.5.0").as_deref(), expected, "{latest}");
        }
        assert_eq!(newer(&page, "https://example.com/hiaws/VerseSquawk/releases/tag/v9.0.0", "0.5.0"), None);
        assert!(numbers(MINE).is_some());
    }

    #[test]
    fn the_newest_server_comes_first() {
        let list = br#"[{"ref":"refs/tags/server-v0.6.0"},{"ref":"refs/tags/server-v0.10.0"},{"ref":"refs/tags/server-v0.6.1"},{"ref":"refs/tags/server-v0.7.0-beta"},
            {"ref":"refs/tags/server-v0.8.0/../../v9.0.0"},{"ref":"refs/tags/v9.0.0"},{"ref":7},{"other":"refs/tags/server-v9.0.0"}]"#;
        assert_eq!(newer_servers(list, "0.6.0").unwrap(), ["0.10.0", "0.6.1"]);
        assert_eq!(newer_servers(b"[]", "0.6.0").unwrap(), [""; 0]);
        assert!(newer_servers(br#"{"message":"API rate limit exceeded"}"#, "0.6.0").is_none() && newer_servers(b"", "0.6.0").is_none());
    }

    #[test]
    fn a_server_without_a_signature_is_not_announced() {
        let tags = |versions: &[&str]| ("server-v", format!("[{}]", versions.iter().map(|v| format!(r#"{{"ref":"refs/tags/server-v{v}"}}"#)).collect::<Vec<_>>().join(",")).into_bytes());
        let look = |files| wait(look_for_server(&site(files), "0.6.0")).unwrap();
        let signed = |tag: &'static str| (tag, b"signature".to_vec());
        assert_eq!(look(vec![tags(&["0.6.0", "0.6.1"])]), Ok(None), "only a draft");
        assert_eq!(look(vec![tags(&["0.6.1", "0.6.2"]), signed("server-v0.6.1/SHA256SUMS.sig")]), Ok(Some("0.6.1".into())));
        assert_eq!(look(vec![tags(&["0.6.1", "0.6.2"]), signed("server-v0.6.1/SHA256SUMS.sig"), signed("server-v0.6.2/SHA256SUMS.sig")]), Ok(Some("0.6.2".into())));
        assert_eq!(look(vec![tags(&["0.6.1"]), signed("v0.6.1/SHA256SUMS.sig")]), Ok(None), "that is a client");
        assert!(look(vec![]).is_err());
    }

    #[test]
    fn a_body_in_pieces_is_put_together() {
        let whole = b"4\r\nWiki\r\n6;x=y\r\npedia \r\n0\r\n\r\n";
        assert_eq!(unchunk(whole).unwrap().unwrap(), b"Wikipedia ");
        for end in 0..whole.len() - 4 { assert_eq!(unchunk(&whole[..end]).unwrap(), None, "{end}") }
        assert!(unchunk(b"4\r\nWikiXX0\r\n\r\n").is_err() && unchunk(b"nonsense\r\n").is_err());
        assert!(!matches!(unchunk(b"ffffffffffffffff\r\nx"), Ok(Some(_))));
    }

    #[test]
    fn downloads_only_come_from_github() {
        let site = Site { host: "github.com".into(), port: None, keys: String::new() };
        assert_eq!(site.store("https://release-assets.githubusercontent.com/a/b?c=d"), Some(("release-assets.githubusercontent.com".into(), "/a/b?c=d".into())));
        for bad in ["http://release-assets.githubusercontent.com/a", "https://example.com/a", "https://example.com/.githubusercontent.com/a", "https://example.com#.githubusercontent.com/a",
            "https://someone@example.com:1.githubusercontent.com/a", "https://release-assets.githubusercontent.com", "https://githubusercontent.com.example.com/a", "https://a.githubusercontent.com/a\r\nb", ""] {
            assert_eq!(site.store(bad), None, "{bad}");
        }
    }

    /// Not run by itself, because it asks the real GitHub, for the program where this comes from:
    /// cargo test real_github -- --ignored
    #[test]
    #[ignore]
    fn the_real_github_answers_as_expected() {
        let site = Site { host: "github.com".into(), port: None, keys: String::new() };
        wait(async {
            let head = get("github.com", None, "/hiaws/star-parable/releases/latest", 0, |_| Ok(())).await.unwrap();
            let page = head.location.unwrap();
            let version = newer("https://github.com/hiaws/star-parable/releases", &page, "0.0.1").unwrap();
            let head = get("github.com", None, &format!("/hiaws/star-parable/releases/download/v{version}/StarParable.zip"), 0, |_| Ok(())).await.unwrap();
            let (host, path) = site.store(&head.location.unwrap()).unwrap();
            let (mut bytes, mut start) = (0, Vec::new());
            let head = get(&host, None, &path, MAX_FILE, |piece| { bytes += piece.len() as u64; if start.is_empty() { start = piece.to_vec() } Ok(()) }).await.unwrap();
            assert_eq!((head.status, head.length), (200, Some(bytes)));
            assert!(start.starts_with(b"PK"));
        }).unwrap();
    }

    #[test]
    fn a_checksum_belongs_to_one_file() {
        let list = format!("{}  verseband.exe\n{} *verseband-server.exe\nshort  other\n", "A".repeat(64), "b".repeat(64));
        assert_eq!(checksum(&list, "verseband.exe"), Some("a".repeat(64)));
        assert_eq!(checksum(&list, "verseband-server.exe"), Some("b".repeat(64)));
        assert_eq!((checksum(&list, "band.exe"), checksum(&list, "other")), (None, None));
    }

    /// A stand-in for GitHub, for so many questions.
    fn site(files: Vec<(&'static str, Vec<u8>)>) -> Site {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || for stream in listener.incoming() {
            let (mut stream, mut asked) = (stream.unwrap(), [0; 2000]);
            let n = stream.read(&mut asked).unwrap();
            let path = String::from_utf8_lossy(&asked[..n]).split(' ').nth(1).unwrap().to_string();
            let name = path.rsplit('/').next().unwrap();
            let answer = match files.iter().find(|(file, _)| *file == name || file.contains('/') && path.ends_with(&format!("/{file}"))) {
                Some((_, list)) if path == SERVER_TAGS => [format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n", list.len()).as_bytes(), list, b"\r\n0\r\n\r\n"].concat(),
                Some(_) if path.starts_with(RELEASES) => format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/store/{name}\r\nContent-Length: 0\r\n\r\n").into_bytes(),
                Some((_, bytes)) => [format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", bytes.len()).as_bytes(), bytes].concat(),
                None => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(),
            };
            let _ = stream.write_all(&answer);
        });
        Site { host: "127.0.0.1".into(), port: Some(port), keys: signed::pretend::key(1, true).2 }
    }

    fn package(name: &str) -> (Package, Vec<(String, String)>) {
        let folder = std::env::temp_dir().join(format!("verseband-update-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("one"), "old one").unwrap();
        std::fs::write(folder.join("two"), "old two").unwrap();
        let files = vec!["one".to_string(), "two".to_string()];
        let wanted = files.iter().map(|file| (file.clone(), file.clone())).collect();
        (Package { folder, files, version: "9.0.0".into(), line: Line::Client }, wanted)
    }

    fn sum(bytes: &[u8]) -> String {
        data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
    }

    #[test]
    fn a_damaged_or_missing_file_changes_nothing() {
        let sums = format!("{}  one\n{}  two\n", sum(b"new one"), sum(b"new two")).into_bytes();
        let short = format!("{}  one", sum(b"new one")).into_bytes();
        let sign = |seed, version, list: &[u8]| ("SHA256SUMS.sig", signed::pretend::sign(seed, Some(5), version, list).into_bytes());
        let (list, one, two) = (("SHA256SUMS", sums.clone()), ("one", b"new one".to_vec()), ("two", b"new two".to_vec()));
        let good = sign(1, "9.0.0", &sums);
        for (what, files, problem) in [
            ("damaged", vec![list.clone(), good.clone(), ("one", b"new 0ne".to_vec()), two.clone()], "one is damaged"),
            ("missing", vec![list.clone(), good.clone(), one.clone()], "no two"),
            ("unlisted", vec![("SHA256SUMS", short.clone()), sign(1, "9.0.0", &short), one.clone(), two.clone()], "no two"),
            ("no list", vec![good.clone(), one.clone()], "no SHA256SUMS"),
            ("unsigned", vec![list.clone(), one.clone(), two.clone()], "no SHA256SUMS.sig"),
            ("stranger", vec![list.clone(), sign(2, "9.0.0", &sums), one.clone(), two.clone()], "not signed by"),
            ("a server's", vec![list.clone(), ("SHA256SUMS.sig", signed::pretend::sign_for(Line::Server, 1, Some(5), "9.0.0", &sums).into_bytes()), one.clone(), two.clone()], "not signed by"),
            ("old one", vec![list.clone(), sign(1, "8.0.0", &sums), one.clone(), two.clone()], "not signed by"),
            ("other list", vec![list.clone(), sign(1, "9.0.0", &short), one.clone(), two.clone()], "not signed by"),
            ("no program", vec![list, good, one, two], "does not start"),
        ] {
            let (package, wanted) = package(what);
            let why = package.fill(&site(files), &wanted, &AtomicBool::new(false), |_| {}).unwrap_err();
            assert!(why.contains(problem), "{what}: {why}");
            package.forget();
            assert_eq!(std::fs::read_to_string(package.folder.join("one")).unwrap(), "old one");
            assert_eq!(std::fs::read_dir(&package.folder).unwrap().count(), 2, "{what}");
            std::fs::remove_dir_all(&package.folder).unwrap();
        }
    }

    #[test]
    fn the_server_takes_only_its_own_releases() {
        let sums = format!("{}  one\n{}  two\n", sum(b"new one"), sum(b"new two")).into_bytes();
        for (line, problem) in [(Line::Client, "not signed by"), (Line::Server, "does not start")] {
            let (mut package, wanted) = package("server");
            package.line = Line::Server;
            let proof = signed::pretend::sign_for(line, 1, Some(5), "9.0.0", &sums).into_bytes();
            let files = vec![("server-v9.0.0/SHA256SUMS", sums.clone()), ("SHA256SUMS", sums.clone()), ("SHA256SUMS.sig", proof), ("one", b"new one".to_vec()), ("two", b"new two".to_vec())];
            let why = package.fill(&site(files), &wanted, &AtomicBool::new(false), |_| {}).unwrap_err();
            assert!(why.contains(problem), "{line:?}: {why}");
            std::fs::remove_dir_all(&package.folder).unwrap();
        }
        assert_eq!((Line::Client.tag("1.2.3"), Line::Server.tag("1.2.3")), ("v1.2.3".into(), "server-v1.2.3".into()));
    }

    #[test]
    fn another_file_of_a_release_is_checked_in_the_same_way() {
        let sums = format!("{}  app.zip\n", sum(b"app")).into_bytes();
        let proof = |seed| ("SHA256SUMS.sig", signed::pretend::sign(seed, Some(5), "9.0.0", &sums).into_bytes());
        let list = ("SHA256SUMS", sums.clone());
        let (package, _) = package("app");
        let folder = package.folder.clone();
        let bring = |files| bring_from(&site(files), &folder, "app.zip", "9.0.0").map(|package| std::fs::read(package.workplace().join("app.zip")).unwrap());
        for (files, problem) in [(vec![list.clone(), proof(2), ("app.zip", b"app".to_vec())], "not signed by"), (vec![list.clone(), proof(1), ("app.zip", b"bad".to_vec())], "is damaged"), (vec![list.clone(), proof(1)], "no app.zip")] {
            assert!(bring(files).unwrap_err().contains(problem));
            assert!(!package.workplace().exists(), "{problem}");
        }
        assert_eq!(bring(vec![list.clone(), proof(1), ("app.zip", b"app".to_vec())]).unwrap(), b"app");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_cancelled_one_ends() {
        let (package, wanted) = package("cancelled");
        let sums = format!("{}  one\n{}  two\n", sum(b"new one"), sum(b"new two")).into_bytes();
        let proof = signed::pretend::sign(1, Some(5), "9.0.0", &sums).into_bytes();
        let site = site(vec![("SHA256SUMS", sums), ("SHA256SUMS.sig", proof), ("one", b"new one".to_vec()), ("two", b"new two".to_vec())]);
        assert_eq!(package.fill(&site, &wanted, &AtomicBool::new(true), |_| {}).unwrap_err(), CANCELLED);
        std::fs::remove_dir_all(&package.folder).unwrap();
    }

    #[test]
    fn both_change_places_or_none() {
        let (package, _) = package("swap");
        let folder = package.folder.clone();
        let read = |path: &str| std::fs::read_to_string(folder.join(path)).unwrap();
        // The second new one is missing: the first goes back.
        std::fs::create_dir(package.workplace()).unwrap();
        std::fs::write(package.workplace().join("one"), "new one").unwrap();
        let (old, new) = (folder.join(OLD), package.workplace());
        assert!(package.swap(&old, &new).unwrap_err().contains("Nothing has changed"));
        assert_eq!((read("one"), read("two")), ("old one".into(), "old two".into()));
        std::fs::write(new.join("two"), "new two").unwrap();
        assert_eq!(package.install().unwrap(), folder.join("one"));
        assert_eq!((read("one"), read("two")), ("new one".into(), "new two".into()));
        assert_eq!((read("old-version/one"), read("old-version/two")), ("old one".into(), "old two".into()));
        assert!(!new.exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// On Windows, the first server still runs from the folder of the old ones when the second update comes.
    #[test]
    fn a_server_makes_room_for_the_next_old_one() {
        let (mut package, _) = package("again");
        (package.line, package.files) = (Line::Server, vec!["one".into()]);
        let (folder, old) = (package.folder.clone(), package.folder.join(OLD));
        std::fs::create_dir(&old).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), old.join("one")).unwrap();
        #[cfg(windows)]
        let mut runs = Command::new(old.join("one")).args(["--ignored", "waits_a_moment"]).stdout(Stdio::null()).spawn().unwrap();
        std::fs::create_dir(package.workplace()).unwrap();
        std::fs::write(package.workplace().join("one"), "new one").unwrap();
        package.install().unwrap();
        let read = |path: &str| std::fs::read_to_string(folder.join(path)).unwrap();
        assert_eq!((read("one"), read("old-version/one")), ("new one".into(), "old one".into()));
        assert_eq!(old.join(format!("one{WAITS}")).exists(), cfg!(windows));
        #[cfg(windows)]
        { runs.kill().unwrap(); runs.wait().unwrap(); }
        std::thread::sleep(Duration::from_millis(300));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Only for the test above, which needs a program that runs.
    #[test]
    #[ignore]
    fn waits_a_moment() {
        std::thread::sleep(Duration::from_secs(20));
    }

    /// A .zip like that of a release.
    #[cfg(windows)]
    fn bundle(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[cfg(windows)]
    #[test]
    fn the_client_takes_its_files_out_of_the_zip() {
        let papers: [(&str, &[u8]); 3] = [("Verseband/verseband.exe", b"new window"), ("Verseband/verseband-terminal.exe", b"new terminal"), ("Verseband/LICENSE", b"new words")];
        let good = bundle(&papers);
        for (what, zip, here, expected) in [
            ("alone and renamed", good.clone(), vec!["mine.exe"], Ok(vec!["mine.exe"])),
            ("two of them", good.clone(), vec!["mine.exe", "verseband-terminal.exe"], Ok(vec!["mine.exe", "verseband-terminal.exe"])),
            ("all", good.clone(), vec!["mine.exe", PAPERS[0]], Ok(vec!["mine.exe", "verseband-terminal.exe", "LICENSE"])),
            ("all since 0.5.2", good.clone(), vec!["mine.exe", PAPERS[1]], Ok(vec!["mine.exe", "verseband-terminal.exe", "LICENSE"])),
            ("all since the old name", good.clone(), vec!["mine.exe", "versesquawk-terminal.exe", PAPERS[0]], Ok(vec!["mine.exe", "versesquawk-terminal.exe", "LICENSE"])),
            ("one with the old name", good.clone(), vec!["mine.exe", "versesquawk-terminal.exe"], Ok(vec!["mine.exe", "versesquawk-terminal.exe"])),
            ("way out", bundle(&[papers[0], ("Verseband/../evil.exe", b"evil")]), vec!["mine.exe", PAPERS[0]], Err("cannot be read")),
            ("backslash", bundle(&[papers[0], ("Verseband\\..\\evil.exe", b"evil")]), vec!["mine.exe", PAPERS[0]], Err("cannot be read")),
            ("elsewhere", bundle(&[papers[0], ("evil.exe", b"evil")]), vec!["mine.exe", PAPERS[0]], Err("cannot be read")),
            ("no program", bundle(&papers[1..]), vec!["mine.exe"], Err("no verseband.exe")),
            ("no zip", b"nonsense".to_vec(), vec!["mine.exe"], Err("cannot be read")),
        ] {
            let folder = std::env::temp_dir().join(format!("verseband-bundle-{}-{}", std::process::id(), what.replace(' ', "-")));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir(&folder).unwrap();
            for name in &here { std::fs::write(folder.join(name), "old").unwrap() }
            let mut package = Package { folder: folder.clone(), files: vec!["mine.exe".into()], version: "9.0.0".into(), line: Line::Client };
            std::fs::create_dir(package.workplace()).unwrap();
            let file = folder.join(WORKPLACE).join(BUNDLE);
            std::fs::write(&file, zip).unwrap();
            match (package.unpack(&file, "verseband.exe"), expected) {
                (Ok(()), Ok(names)) => {
                    assert_eq!(package.files, names, "{what}");
                    package.install().unwrap();
                    assert_eq!(std::fs::read_to_string(folder.join("mine.exe")).unwrap(), "new window");
                    assert_eq!(std::fs::read_to_string(folder.join("old-version/mine.exe")).unwrap(), "old");
                    assert_eq!(folder.join("LICENSE").exists(), what.starts_with("all"), "{what}");
                    assert!(!folder.join("old-version/LICENSE").exists() && !folder.join(WORKPLACE).exists() && !folder.join("verseband.exe").exists());
                }
                (Err(why), Err(expected)) => {
                    assert!(why.contains(expected), "{what}: {why}");
                    package.forget();
                    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), here.len(), "{what}");
                }
                (result, _) => panic!("{what}: {result:?}"),
            }
            assert!(!folder.join("evil.exe").exists() && !std::env::temp_dir().join("evil.exe").exists());
            std::fs::remove_dir_all(&folder).unwrap();
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_damaged_or_unsigned_zip_is_never_opened() {
        let zip = bundle(&[("Verseband/one", b"new one")]);
        let sums = format!("{}  {BUNDLE}\n", sum(&zip)).into_bytes();
        let proof = |seed| ("SHA256SUMS.sig", signed::pretend::sign(seed, Some(5), "9.0.0", &sums).into_bytes());
        let mut damaged = zip.clone();
        *damaged.last_mut().unwrap() ^= 1;
        for (what, files, problem) in [
            ("damaged", vec![("SHA256SUMS", sums.clone()), proof(1), (BUNDLE, damaged)], "is damaged"),
            ("stranger", vec![("SHA256SUMS", sums.clone()), proof(2), (BUNDLE, zip.clone())], "not signed by"),
            ("missing", vec![("SHA256SUMS", sums.clone()), proof(1)], "no Verseband-windows.zip"),
            ("no program", vec![("SHA256SUMS", sums.clone()), proof(1), (BUNDLE, zip.clone())], "does not start"),
        ] {
            let (mut package, _) = package(&format!("zip-{what}"));
            package.files.truncate(1);
            let why = package.fill_from_bundle(&site(files), "one", &AtomicBool::new(false), |_| {}).unwrap_err();
            assert!(why.contains(problem), "{what}: {why}");
            package.forget();
            assert_eq!(std::fs::read_to_string(package.folder.join("one")).unwrap(), "old one");
            std::fs::remove_dir_all(&package.folder).unwrap();
        }
    }
}

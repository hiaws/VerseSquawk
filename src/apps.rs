//! The example app that comes with each release: a panel and an overlay, see `examples`. The player gets it with a click,
//! and what comes is checked like an update. It lies in the folder `apps` next to this program.
//!
//! Whoever starts it here needs no API key. It gets one of its own through a pipe that nobody else can read, which can
//! only read, see `api::World::admit`, and ends with the app. The pipe stays open: a line in it brings the app to the
//! front, and its end says that VerseSquawk was closed. Then the app closes, too, as its key opens nothing any more.
use crate::update;
use std::io::{Error, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

/// Its .zip in a release, and the folder in that.
const FILE: &str = "VerseSquawk-examples.zip";
#[cfg(windows)]
const INSIDE: &str = "VerseSquawk-examples/";
const NAME: &str = "examples";
const PROGRAM: [&str; 2] = ["panel", "versesquawk-panel.exe"];
/// Which release it is from.
const VERSION: &str = "version.txt";
/// This and what it does with the pipe is what an app has to know to be started here.
const HOW: &str = "--key-from-stdin";

/// Whether there is one for this computer.
pub const POSSIBLE: bool = cfg!(windows);

/// The folder for apps. It does not have to be there yet.
#[derive(Clone)]
pub struct Shelf(PathBuf);

impl Shelf {
    pub fn new() -> Shelf {
        Shelf(std::env::current_exe().unwrap_or_default().with_file_name("apps"))
    }

    pub fn folder(&self) -> PathBuf {
        self.0.join(NAME)
    }

    fn program(&self) -> PathBuf {
        self.folder().join(PROGRAM[0]).join(PROGRAM[1])
    }

    /// The version that is here, empty if nobody knows. None if there is none.
    pub fn version(&self) -> Option<String> {
        self.program().is_file().then(|| std::fs::read_to_string(self.folder().join(VERSION)).map(|text| text.trim().to_string()).unwrap_or_default())
    }

    /// Downloads the one that fits this program. The one from before stays, as the player may have changed it: this
    /// returns the name of its folder now.
    pub fn get(&self) -> Result<Option<String>, String> {
        let failed = |why: Error| format!("{} cannot be written: {why}", self.0.display());
        std::fs::create_dir_all(&self.0).map_err(failed)?;
        let package = update::bring(&self.0, FILE, update::MINE)?;
        let done = self.put(&package.workplace(), update::MINE, |program| update::try_out(program, update::MINE));
        package.forget();
        done
    }

    fn put(&self, new: &Path, version: &str, works: impl Fn(&Path) -> Result<(), String>) -> Result<Option<String>, String> {
        let failed = |why: Error| format!("It could not be put in its place: {why}. If it is open, close it and try again.");
        let unpacked = new.join(NAME);
        unpack(&new.join(FILE), &unpacked)?;
        works(&unpacked.join(PROGRAM[0]).join(PROGRAM[1]))?;
        std::fs::write(unpacked.join(VERSION), version).map_err(failed)?;
        let (here, before) = (self.folder(), self.version().filter(|version| update::numbers(version).is_some()).unwrap_or("old".into()));
        let old = here.exists().then(|| {
            (1..).map(|n| if n == 1 { format!("{NAME}-{before}") } else { format!("{NAME}-{before}-{n}") }).find(|name| !self.0.join(name).exists())
        }).flatten();
        if let Some(old) = &old { update::rename(&here, &self.0.join(old)).map_err(failed)? }
        if let Err(why) = update::rename(&unpacked, &here) {
            if let Some(old) = &old { let _ = update::rename(&self.0.join(old), &here); }
            return Err(failed(why));
        }
        Ok(old)
    }

    /// With a key that `World::admit` knows, and the file that says where the API is.
    pub fn start(&self, address: &Path, key: &str) -> Result<(Child, Running), String> {
        let failed = |why: Error| format!("It does not start: {why}");
        let program = self.program();
        let mut child = Command::new(&program).arg(HOW).arg("--api-file").arg(address).current_dir(self.folder())
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(failed)?;
        let mut running = Running(child.stdin.take().ok_or_else(|| failed(ErrorKind::BrokenPipe.into()))?);
        if let Err(why) = running.say(key) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(failed(why));
        }
        Ok((child, running))
    }
}

impl Default for Shelf {
    fn default() -> Shelf { Shelf::new() }
}

/// One that was started here. When this is dropped, it closes.
pub struct Running(ChildStdin);

impl Running {
    fn say(&mut self, line: &str) -> std::io::Result<()> {
        self.0.write_all(line.as_bytes())?;
        self.0.write_all(b"\n")?;
        self.0.flush()
    }

    /// To the front.
    pub fn show(&mut self) {
        let _ = self.say("show");
    }
}

#[cfg(not(windows))]
fn unpack(_: &Path, _: &Path) -> Result<(), String> {
    Err("There is no example app for this computer.".into())
}

/// Every name in it has to be a plain one, in at most a few folders.
#[cfg(windows)]
fn unpack(zip: &Path, to: &Path) -> Result<(), String> {
    use std::io::Read;
    const MOST: u64 = 64 << 20;
    let broken = || format!("{FILE} cannot be read. Nothing has changed.");
    let failed = |why: Error| why.to_string();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip).map_err(failed)?).map_err(|_| broken())?;
    for n in 0..zip.len() {
        let file = zip.by_index(n).map_err(|_| broken())?;
        let path = file.name().map_err(|_| broken())?.replace('\\', "/");
        let path = path.strip_prefix(INSIDE).ok_or_else(broken)?.to_string();
        if file.is_dir() || path.is_empty() || path.ends_with('/') { continue }
        let plain = |name: &str| !name.is_empty() && !name.starts_with('.') && !name.ends_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if path.split('/').count() > 5 || !path.split('/').all(plain) { return Err(broken()) }
        let out = to.join(&path);
        std::fs::create_dir_all(out.parent().ok_or_else(broken)?).map_err(failed)?;
        let mut out = std::fs::File::create_new(out).map_err(failed)?;
        let size = file.size();
        if std::io::copy(&mut file.take(MOST), &mut out).map_err(|_| broken())? != size { return Err(broken()) }
        out.sync_all().map_err(failed)?;
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn a_new_one_takes_the_place_and_the_old_one_stays() {
        let shelf = Shelf(std::env::temp_dir().join(format!("versesquawk-apps-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&shelf.0);
        let new = shelf.0.join("new");
        let program = "VerseSquawk-examples/panel/versesquawk-panel.exe";
        let put = |files: &[(&str, &str)], version: &str, works: Result<(), String>| {
            std::fs::create_dir_all(&new).unwrap();
            std::fs::write(new.join(FILE), zip(files)).unwrap();
            let done = shelf.put(&new, version, |_| works.clone());
            std::fs::remove_dir_all(&new).unwrap();
            done
        };
        let read = |path: &str| std::fs::read_to_string(shelf.0.join(path)).unwrap();
        assert_eq!(shelf.version(), None);
        // PowerShell writes the names with backslashes.
        assert_eq!(put(&[(program, "one"), ("VerseSquawk-examples\\panel\\page\\ships\\shapes.js", "page")], "0.8.0", Ok(())), Ok(None));
        assert_eq!((shelf.version().as_deref(), read("examples/panel/page/ships/shapes.js").as_str()), (Some("0.8.0"), "page"));
        // What the player has changed is still there.
        std::fs::write(shelf.0.join("examples/panel/page/ships/shapes.js"), "mine").unwrap();
        assert_eq!(put(&[(program, "two")], "0.9.0", Ok(())), Ok(Some("examples-0.8.0".into())));
        assert_eq!((shelf.version().as_deref(), read("examples-0.8.0/panel/page/ships/shapes.js").as_str()), (Some("0.9.0"), "mine"));
        assert_eq!(put(&[(program, "three")], "0.9.0", Ok(())), Ok(Some("examples-0.9.0".into())));
        assert_eq!(put(&[(program, "four")], "0.9.0", Ok(())), Ok(Some("examples-0.9.0-2".into())));
        // Whatever is wrong with a new one, the old one stays.
        for (what, files, works) in [
            ("does not work", vec![(program, "five")], Err("no".to_string())),
            ("way out", vec![(program, "five"), ("VerseSquawk-examples/../../evil.txt", "evil")], Ok(())),
            ("way out with a backslash", vec![(program, "five"), ("VerseSquawk-examples\\..\\evil.txt", "evil")], Ok(())),
            ("another drive", vec![(program, "five"), ("VerseSquawk-examples/C:/evil.txt", "evil")], Ok(())),
            ("elsewhere", vec![(program, "five"), ("evil.txt", "evil")], Ok(())),
        ] {
            assert!(put(&files, "1.0.0", works).is_err(), "{what}");
            assert_eq!((shelf.version().as_deref(), read("examples/panel/versesquawk-panel.exe").as_str()), (Some("0.9.0"), "four"), "{what}");
        }
        assert_eq!(std::fs::read_dir(&shelf.0).unwrap().count(), 4);
        assert!(!std::env::temp_dir().join("evil.txt").exists());
        std::fs::remove_dir_all(&shelf.0).unwrap();
    }
}

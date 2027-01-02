//! The panel that comes with the window: everybody at a glance, for a second screen, and an overlay, see `examples`. Its
//! program lies next to this one, so an update brings both.
//!
//! Whoever starts it here needs no API key. It gets one of its own through a pipe that nobody else can read, which can
//! only read, see `api::World::admit`, and ends with the panel. The pipe stays open: a line in it shows or hides the
//! panel, and its end says that Verseband was closed. Then the panel closes, too, as its key opens nothing any more.
//! It answers with a line whenever it is seen or not seen any more, as the player can also minimise it.
use std::io::{BufRead, BufReader, Error, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

const PROGRAM: &str = "verseband-panel.exe";
/// This and what it does with the pipe is what an app has to know to be started here.
const HOW: &str = "--key-from-stdin";

/// Whether there is one for this computer.
pub const POSSIBLE: bool = cfg!(windows);

/// Where the panel is. Cargo puts it into a folder of its own, so a program that somebody works on also looks there.
pub fn panel() -> Option<PathBuf> {
    let here = std::env::current_exe().ok()?;
    let more = cfg!(debug_assertions).then(|| here.with_file_name("examples").join(PROGRAM));
    [Some(here.with_file_name(PROGRAM)), more].into_iter().flatten().find(|program| POSSIBLE && program.is_file())
}

/// With a key that `World::admit` knows, and the file that says where the API is.
pub fn start(address: &Path, key: &str) -> Result<(Child, Running, Seen), String> {
    let failed = |why: Error| format!("The panel does not start: {why}");
    let program = panel().ok_or_else(|| format!("The panel is missing: {PROGRAM} has to be in the folder of Verseband. It is in the .zip on the download page."))?;
    let mut child = Command::new(&program).arg(HOW).arg("--api-file").arg(address)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(failed)?;
    let pipes = child.stdin.take().zip(child.stdout.take()).ok_or_else(|| Error::from(ErrorKind::BrokenPipe));
    let started = pipes.and_then(|(to, from)| {
        let mut running = Running(to);
        running.say(key)?;
        Ok((running, Seen(from)))
    });
    match started {
        Ok((running, seen)) => Ok((child, running, seen)),
        Err(why) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(failed(why))
        }
    }
}

/// One that was started here. When this is dropped, it closes.
pub struct Running(ChildStdin);

impl Running {
    fn say(&mut self, line: &str) -> std::io::Result<()> {
        self.0.write_all(line.as_bytes())?;
        self.0.write_all(b"\n")?;
        self.0.flush()
    }

    /// To the front, or away. Hidden, it goes on, and so does the overlay.
    pub fn show(&mut self, yes: bool) {
        let _ = self.say(if yes { "show" } else { "hide" });
    }
}

/// What it says itself.
pub struct Seen(ChildStdout);

impl Seen {
    /// Until it ends: whether the player sees it now.
    pub fn follow(self, mut each: impl FnMut(bool)) {
        for line in BufReader::new(self.0).lines().map_while(Result::ok) {
            match line.trim() { "shown" => each(true), "hidden" => each(false), _ => {} }
        }
    }
}

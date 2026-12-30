//! One Verseband at a time for each folder with settings. Whoever starts it again gets the window that is
//! already there. The file is only there to be locked: the system gives the lock back even after a crash.
use std::fs::{File, TryLockError};
use std::path::Path;
use std::time::{Duration, Instant};

/// While this is alive, the others find the place taken. None if this folder knows no locks: better two windows
/// than none.
pub struct Only(#[allow(dead_code)] Option<File>);

pub enum Claim {
    Mine(Only),
    /// The one who was here has shown itself.
    Shown,
    /// Somebody has the place, but neither answers nor goes.
    Silent,
}

/// The place, if it is free. Else whoever has it is asked to show itself. One that is just closing does not answer,
/// and its place is ours as soon as it is gone.
pub fn claim(home: &Path, patience: Duration) -> Claim {
    let Ok(file) = std::fs::create_dir_all(home).and_then(|()| File::create(home.join("open.lock"))) else { return Claim::Mine(Only(None)) };
    let (bell, until, mut rung) = (Bell::new(home), Instant::now() + patience, false);
    loop {
        match file.try_lock() {
            Ok(()) => return Claim::Mine(Only(Some(file))),
            Err(TryLockError::Error(_)) => return Claim::Mine(Only(None)),
            Err(TryLockError::WouldBlock) => {}
        }
        if !std::mem::replace(&mut rung, true) { bell.ring() }
        if bell.answered(Duration::from_millis(100)) { return Claim::Shown }
        if Instant::now() > until { return Claim::Silent }
    }
}

/// The place, if it is free, without asking for it. None if somebody has it.
pub fn hold(home: &Path) -> Option<Only> {
    let Ok(file) = std::fs::create_dir_all(home).and_then(|()| File::create(home.join("open.lock"))) else { return Some(Only(None)) };
    match file.try_lock() {
        Ok(()) => Some(Only(Some(file))),
        Err(TryLockError::Error(_)) => Some(Only(None)),
        Err(TryLockError::WouldBlock) => None,
    }
}

/// Waits for others who start the program again. `show` says whether the window will show itself.
pub fn listen(home: &Path, show: impl Fn() -> bool + Send + 'static) {
    let bell = Bell::new(home);
    std::thread::spawn(move || while bell.wait() { if show() { bell.answer() } });
}

/// Two signals of Windows with names that only this folder has: "show yourself", and "I did".
#[cfg(windows)]
struct Bell {
    show: isize,
    here: isize,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(security: *const std::ffi::c_void, by_hand: i32, on: i32, name: *const u16) -> isize;
    fn SetEvent(event: isize) -> i32;
    fn WaitForSingleObject(event: isize, ms: u32) -> u32;
    fn CloseHandle(event: *mut std::ffi::c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn AllowSetForegroundWindow(process: u32) -> i32;
}

#[cfg(windows)]
impl Bell {
    fn new(home: &Path) -> Bell {
        use sha2::{Digest, Sha256};
        // However the folder is written, it is the same one.
        let whole = home.canonicalize().unwrap_or_else(|_| home.into()).to_string_lossy().to_lowercase();
        let id = data_encoding::HEXLOWER.encode(&Sha256::digest(whole.as_bytes())[..16]);
        let signal = |what: &str| {
            // The old name stays, so that 0.7.0 also answers.
            let name: Vec<u16> = format!("Local\\VerseSquawk-{id}-{what}\0").encode_utf16().collect();
            // SAFETY: the name ends with a zero and lives until the call returns. The first argument may be null.
            unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) }
        };
        Bell { show: signal("show"), here: signal("here") }
    }

    fn ring(&self) {
        // SAFETY: plain calls. The first lets the other one come to the front, which Windows allows only to the
        // program that the user has just started. A signal that could not be made is 0, and the call then fails.
        unsafe { AllowSetForegroundWindow(u32::MAX); SetEvent(self.show); }
    }

    fn answer(&self) {
        // SAFETY: as above.
        unsafe { SetEvent(self.here); }
    }

    fn answered(&self, patience: Duration) -> bool {
        if self.here == 0 { std::thread::sleep(patience); return false }
        // SAFETY: the signal is ours until `drop`.
        unsafe { WaitForSingleObject(self.here, patience.as_millis() as u32) == 0 }
    }

    /// False if there is nothing to wait for.
    fn wait(&self) -> bool {
        // SAFETY: as above. The number means: without end.
        self.show != 0 && unsafe { WaitForSingleObject(self.show, u32::MAX) == 0 }
    }
}

#[cfg(windows)]
impl Drop for Bell {
    fn drop(&mut self) {
        for signal in [self.show, self.here] {
            // SAFETY: each is closed once, and only if there is one.
            if signal != 0 { unsafe { CloseHandle(signal as *mut std::ffi::c_void); } }
        }
    }
}

/// Elsewhere the second one only stays away.
#[cfg(not(windows))]
struct Bell;

#[cfg(not(windows))]
impl Bell {
    fn new(_: &Path) -> Bell { Bell }
    fn ring(&self) {}
    fn answer(&self) {}
    fn answered(&self, patience: Duration) -> bool { std::thread::sleep(patience); false }
    fn wait(&self) -> bool { false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn only_one_at_a_time_and_the_next_one_when_it_is_gone() {
        let base = std::env::temp_dir().join(format!("verseband-once-{}", std::process::id()));
        let (home, other) = (base.join("one"), base.join("two"));
        let short = Duration::from_millis(300);
        let Claim::Mine(first) = claim(&home, short) else { panic!("the place is free") };
        assert!(matches!(claim(&other, short), Claim::Mine(_)), "another folder has a place of its own");
        assert!(matches!(claim(&home, short), Claim::Silent), "nobody listens yet");
        assert!(hold(&home).is_none() && hold(&base.join("three")).is_some());
        if cfg!(windows) {
            let (asked, closing) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
            let (count, gone) = (asked.clone(), closing.clone());
            listen(&home, move || { count.fetch_add(1, Ordering::SeqCst); gone.load(Ordering::SeqCst) == 0 });
            std::thread::sleep(Duration::from_millis(100));
            let before = asked.load(Ordering::SeqCst); // the one from above may still be heard
            assert!(matches!(claim(&home, Duration::from_secs(5)), Claim::Shown));
            assert_eq!(asked.load(Ordering::SeqCst), before + 1);
            closing.store(1, Ordering::SeqCst);
            assert!(matches!(claim(&home, short), Claim::Silent), "one that closes does not say that it is there");
        }
        // Who waits gets the place as soon as the first one is gone.
        let next = { let home = home.clone(); std::thread::spawn(move || matches!(claim(&home, Duration::from_secs(10)), Claim::Mine(_))) };
        std::thread::sleep(short);
        drop(first);
        assert!(next.join().unwrap());
        let _ = std::fs::remove_dir_all(base);
    }
}

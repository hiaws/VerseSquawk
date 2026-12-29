//! VerseSquawk's own passphrase, for everything that this window asks. The player pastes it once. It is kept only after
//! VerseSquawk has accepted it, encrypted for this Windows user, and the page never gets it back.
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

pub struct Key {
    /// Where it is kept.
    file: PathBuf,
    now: Mutex<Option<String>>,
}

impl Key {
    pub fn new(home: &Path) -> Key {
        let file = home.with_file_name("VerseSquawk Board").join("control.key");
        let now = std::fs::read(&file).ok().and_then(|bytes| secret::unprotect(&bytes)).and_then(|plain| String::from_utf8(plain).ok()).filter(|text| is_passphrase(text));
        Key { file, now: now.into() }
    }

    fn lock(&self) -> MutexGuard<'_, Option<String>> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self) -> Option<String> {
        self.lock().clone()
    }

    /// False if it cannot be kept for the next start.
    pub fn set(&self, new: String) -> bool {
        let folder = self.file.parent().expect("it has a folder");
        let kept = secret::protect(new.as_bytes()).is_some_and(|bytes| std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&self.file, bytes)).is_ok());
        *self.lock() = Some(new);
        kept
    }

    pub fn forget(&self) -> std::io::Result<()> {
        *self.lock() = None;
        std::fs::remove_file(&self.file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
    }
}

/// 32 random bytes in letters. Anything else must not get into a request.
pub fn is_passphrase(text: &str) -> bool {
    text.len() == 43 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

#[cfg(not(windows))]
mod secret {
    /// Not kept where nothing encrypts it.
    pub fn protect(_: &[u8]) -> Option<Vec<u8>> { None }
    pub fn unprotect(_: &[u8]) -> Option<Vec<u8>> { None }
}

/// Windows encrypts it for this Windows user, as VerseSquawk does with its settings.
#[cfg(windows)]
mod secret {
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
        if call(&data, &mut out) == 0 || out.data.is_null() { return None }
        // SAFETY: after a success, `out` points to `length` bytes that are ours until LocalFree.
        unsafe {
            let copy = std::slice::from_raw_parts(out.data, out.length as usize).to_vec();
            LocalFree(out.data.cast());
            Some(copy)
        }
    }

    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        // SAFETY: both blobs live until the call returns, and Windows only reads the first. The others may be null.
        run(plain, |data, out| unsafe { CryptProtectData(data, null(), null(), null(), null(), NO_WINDOW, out) })
    }

    pub fn unprotect(bytes: &[u8]) -> Option<Vec<u8>> {
        // SAFETY: as above.
        run(bytes, |data, out| unsafe { CryptUnprotectData(data, null_mut(), null(), null(), null(), NO_WINDOW, out) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_passphrase_gets_into_a_request() {
        let good = "aB3-_".repeat(9)[..43].to_string();
        assert!(is_passphrase(&good));
        for bad in ["", "short", &format!("{}\r\n", &good[..41]), &format!("{good}x")] { assert!(!is_passphrase(bad), "{bad:?}") }
    }

    #[cfg(windows)]
    #[test]
    fn what_is_kept_cannot_be_read_as_it_is() {
        let kept = secret::protect(b"made-up passphrase").unwrap();
        assert!(!kept.windows(7).any(|part| part == b"made-up"));
        assert_eq!(secret::unprotect(&kept).unwrap(), b"made-up passphrase");
        assert_eq!(secret::unprotect(b"something else"), None);
    }
}

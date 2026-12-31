//! Verseband with Windows. It only opens the window, minimized. What is sent still needs the player's hold.
//!
//! This is the list that the Task Manager shows. The player can switch the entry off there as well, so it is read anew
//! each time, and nothing about it is in our own files.

/// What Windows starts the program with, see `Options` of the window.
pub const AT_LOGIN: &str = "--at-login";

#[cfg(windows)]
pub use list::Startup;

/// Nowhere else yet.
#[cfg(not(windows))]
pub struct Startup;

#[cfg(not(windows))]
impl Startup {
    pub fn new() -> Option<Startup> { None }
    pub fn is_on(&self) -> bool { false }
    pub fn turn(&self, _: bool) -> Result<(), String> { Err("Only on Windows.".into()) }
}

#[cfg(windows)]
mod list {
    use super::AT_LOGIN;
    use std::ffi::c_void;

    /// Longer ones are ignored by Windows, without a word.
    const MOST: usize = 260;
    const NAME: &str = "Verseband";
    const USER: isize = 0x8000_0001_u32 as i32 as isize;
    const TEXT: u32 = 1;
    const GONE: i32 = 2;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(root: isize, key: *const u16, name: *const u16, kinds: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
        fn RegSetKeyValueW(root: isize, key: *const u16, name: *const u16, kind: u32, data: *const c_void, size: u32) -> i32;
        fn RegDeleteKeyValueW(root: isize, key: *const u16, name: *const u16) -> i32;
    }

    pub struct Startup {
        /// What Windows starts, and where it notes what the player has switched off in the Task Manager.
        run: Vec<u16>,
        approved: Vec<u16>,
        command: String,
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    impl Startup {
        pub fn new() -> Option<Startup> {
            // Tests must not touch the player's own list.
            let base = std::env::var("VERSEBAND_TEST_STARTUP").ok().filter(|_| cfg!(debug_assertions));
            let base = base.unwrap_or_else(|| r"Software\Microsoft\Windows\CurrentVersion".into());
            Some(Startup::at(&base, &std::env::current_exe().ok()?.display().to_string()))
        }

        fn at(base: &str, program: &str) -> Startup {
            Startup { run: wide(&format!(r"{base}\Run")), approved: wide(&format!(r"{base}\Explorer\StartupApproved\Run")), command: format!("\"{program}\" {AT_LOGIN}") }
        }

        fn read(&self, key: &[u16]) -> Option<Vec<u8>> {
            let mut data = vec![0u8; 4096];
            let mut size = data.len() as u32;
            // SAFETY: both texts end with a zero, and `data` has room for `size` bytes.
            let result = unsafe { RegGetValueW(USER, key.as_ptr(), wide(NAME).as_ptr(), 0xffff, std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut size) };
            (result == 0).then(|| { data.truncate(size as usize); data })
        }

        fn remove(&self, key: &[u16]) -> Result<(), String> {
            // SAFETY: both texts end with a zero.
            match unsafe { RegDeleteKeyValueW(USER, key.as_ptr(), wide(NAME).as_ptr()) } {
                0 | GONE => Ok(()),
                other => Err(format!("Windows did not allow it ({other}).")),
            }
        }

        /// Whether Windows starts this very program. Not if the entry is from a copy in another folder.
        pub fn is_on(&self) -> bool {
            let entry = self.read(&self.run).map(|data| {
                let text: Vec<u16> = data.chunks_exact(2).map(|two| u16::from_le_bytes([two[0], two[1]])).take_while(|one| *one != 0).collect();
                String::from_utf16_lossy(&text)
            });
            // An odd first byte stands for switched off. Without a note, it is on.
            let off = self.read(&self.approved).is_some_and(|note| note.first().is_some_and(|byte| byte & 1 == 1));
            !off && entry.is_some_and(|entry| entry.to_lowercase() == self.command.to_lowercase())
        }

        pub fn turn(&self, on: bool) -> Result<(), String> {
            if on {
                let text = wide(&self.command);
                if text.len() > MOST { return Err("Windows cannot start a program from a folder with such a long path.".into()) }
                // SAFETY: all texts end with a zero, and the size is that of `text` in bytes.
                let result = unsafe { RegSetKeyValueW(USER, self.run.as_ptr(), wide(NAME).as_ptr(), TEXT, text.as_ptr().cast(), (text.len() * 2) as u32) };
                if result != 0 { return Err(format!("Windows did not allow it ({result}).")) }
            } else {
                self.remove(&self.run)?;
            }
            // Else an entry that was switched off in the Task Manager would stay so.
            self.remove(&self.approved)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[link(name = "advapi32")]
        extern "system" {
            fn RegDeleteTreeW(root: isize, key: *const u16) -> i32;
        }

        #[test]
        fn windows_starts_this_program_only_if_it_is_switched_on() {
            let base = format!(r"Software\Verseband test {}", std::process::id());
            let (own, other) = (Startup::at(&base, r"C:\Some folder\verseband.exe"), Startup::at(&base, r"D:\verseband.exe"));
            assert!(!own.is_on());
            own.turn(false).unwrap();
            own.turn(true).unwrap();
            assert!(own.is_on() && !other.is_on() && own.command == r#""C:\Some folder\verseband.exe" --at-login"#);
            // Switched off in the Task Manager, and on again here.
            let note = |byte: u8| {
                let data = [byte, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
                assert_eq!(unsafe { RegSetKeyValueW(USER, own.approved.as_ptr(), wide(NAME).as_ptr(), 3, data.as_ptr().cast(), 12) }, 0);
            };
            note(3);
            assert!(!own.is_on());
            note(2);
            assert!(own.is_on());
            note(3);
            own.turn(true).unwrap();
            assert!(own.is_on());
            // The copy in the other folder takes over, and there is one entry only.
            other.turn(true).unwrap();
            assert!(other.is_on() && !own.is_on());
            other.turn(false).unwrap();
            assert!(!other.is_on() && own.read(&own.run).is_none());
            assert!(Startup::at(&base, &"x".repeat(300)).turn(true).is_err() && own.read(&own.run).is_none());
            unsafe { RegDeleteTreeW(USER, wide(&base).as_ptr()) };
        }
    }
}

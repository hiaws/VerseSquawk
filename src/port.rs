//! Whose port it is. The passphrase of the game's telemetry must not go to another program that was
//! there first. Windows is only asked which programs listen, and where their .exe files are.
use std::path::Path;

/// Whether only the game in this folder listens there, or without a folder, any StarCitizen.exe. True as
/// well if nobody does: then a connection fails, and nothing is sent.
#[cfg(windows)]
pub fn is_the_games(port: u16, folder: Option<&Path>) -> bool {
    let Ok(folder) = folder.map(Path::canonicalize).transpose() else { return false };
    let is_game = |pid| {
        let exe = ask::exe_path(pid).and_then(|exe| exe.canonicalize().ok());
        exe.is_some_and(|exe| folder.as_ref().is_none_or(|folder| exe.starts_with(folder)) && exe.file_name().is_some_and(|name| name.eq_ignore_ascii_case("StarCitizen.exe")))
    };
    ask::listeners(port).into_iter().all(is_game)
}

#[cfg(not(windows))]
pub fn is_the_games(_: u16, _: Option<&Path>) -> bool {
    true
}

#[cfg(windows)]
mod ask {
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::ptr::null_mut;

    type Handle = *mut c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn QueryFullProcessImageNameW(process: Handle, flags: u32, name: *mut u16, size: *mut u32) -> i32;
    }

    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetExtendedTcpTable(table: *mut c_void, size: *mut u32, order: i32, family: u32, class: u32, reserved: u32) -> u32;
    }

    pub fn exe_path(pid: u32) -> Option<PathBuf> {
        let mut name = vec![0u16; 32_768];
        let mut size = name.len() as u32;
        // SAFETY: `name` has room for `size` characters, and the handle is closed exactly once.
        let found = unsafe {
            let process = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
            if process.is_null() {
                return None;
            }
            let found = QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut size) != 0;
            CloseHandle(process);
            found
        };
        found.then(|| PathBuf::from(OsString::from_wide(&name[..size as usize])))
    }

    /// The programs that listen on this port, on any of this computer's IPv4 addresses.
    pub fn listeners(port: u16) -> Vec<u32> {
        const ROW: usize = 6; // state, address, port, remote address, remote port, process id
        let mut table: Vec<u32> = Vec::new();
        for _ in 0..5 {
            // The table can grow between asking for its size and reading it.
            let mut size = (table.len() * 4) as u32;
            let target = if table.is_empty() { null_mut() } else { table.as_mut_ptr().cast() };
            // SAFETY: `target` is null or has room for `size` bytes.
            // 2 = AF_INET, 3 = TCP_TABLE_OWNER_PID_LISTENER
            let result = unsafe { GetExtendedTcpTable(target, &mut size, 0, 2, 3, 0) };
            if result == 0 && !table.is_empty() {
                let rows = table[1..].chunks_exact(ROW).take(table[0] as usize);
                return rows.filter(|row| u16::from_be(row[2] as u16) == port).map(|row| row[5]).collect();
            }
            table = vec![0; (size as usize).div_ceil(4) + ROW];
        }
        vec![0] // nobody is the program with the number 0, so this counts as somebody else
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn another_program_is_not_the_game() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_eq!(ask::listeners(port), [std::process::id()]);
        let own = std::env::current_exe().unwrap();
        assert_eq!(ask::exe_path(std::process::id()).unwrap().canonicalize().unwrap(), own.canonicalize().unwrap());
        assert!(!is_the_games(port, own.parent()) && !is_the_games(port, None));
        drop(listener);
        assert!(is_the_games(port, own.parent()), "nobody is there");
    }
}

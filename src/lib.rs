//! Shares ship, place and condition with a squad or with friends. Only they can read it: the server between
//! them passes on sealed messages. Unofficial prototype, not made or endorsed by Cloud Imperium.
pub mod ally;
pub mod api;
pub mod backup;
pub mod codes;
pub mod comms;
pub mod control;
pub mod crypto;
pub mod demo;
pub mod drawers;
pub mod friends;
pub mod game;
pub mod hands;
mod gamelog;
mod hpack;
mod http2;
pub mod knock;
pub mod link;
pub mod mcp;
pub mod mirror;
pub mod model;
mod names;
pub mod pace;
mod port;
pub mod readout;
pub mod relay;
pub mod official;
pub mod once;
pub mod roster;
pub mod share;
pub mod sighting;
pub mod signed;
pub mod squad;
pub mod stations;
pub mod switch;
pub mod update;
pub mod vault;
pub mod web;
pub mod wire;

/// Whether this build has a permanent id and a friends list.
pub const FRIENDS: bool = cfg!(feature = "friends");
/// Whether this build can use servers on other computers.
pub const REMOTE_SERVERS: bool = cfg!(feature = "remote-servers");

/// Our licence and those of everything that is built into the programs. tools/licences.py makes it.
pub const LICENCES: &str = include_str!("licences.txt");

/// For the command `licences`. Whoever stops reading halfway causes no error.
pub fn show_licences() {
    let _ = std::io::Write::write_all(&mut std::io::stdout(), LICENCES.as_bytes());
}

/// Makes sure that Ctrl+C arrives. Windows lets a program inherit "ignore Ctrl+C" from the one
/// that started it, and then the player could not stop the sharing with it.
pub fn hear_ctrl_c() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetConsoleCtrlHandler(handler: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
        }
        // SAFETY: without a handler, this only clears the inherited setting.
        unsafe { SetConsoleCtrlHandler(None, 0) };
    }
}

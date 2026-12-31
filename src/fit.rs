//! Which versions work together. Client and server each say what they are and what the oldest version is that
//! they still work with, and each compares that with itself. So the player learns which of the two is too old.
//!
//! It is numbers only, and nobody downloads or installs anything because of them: a server could say what it
//! likes. Versions before this existed say nothing, and count as fitting if they speak the same protocol.
use crate::update;

/// Under this name, a server says its version to everybody and nothing else. It must never change, because
/// it is for those who do not speak its protocol.
pub const ASK: &[u8] = b"versesquawk-about/1"; // the old name stays

pub type Version = [u32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Client,
    Server,
    /// Not built yet. It has its place here so that the message need not change for it.
    Receiver,
}

/// The oldest client, server and receiver that this version works with. A new protocol raises them.
const OLDEST: [Version; 3] = [[0, 7, 0]; 3];

/// What one of them says about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct About {
    pub part: Part,
    pub version: Version,
    oldest: [Version; 3],
    /// What a server can do that not all of them can, one bit each. One that says nothing about it can do none of it,
    /// and gets no message that it does not know, because it would hang up.
    can: u8,
}

/// Who leads a squad can hand that over, and say who is next in line.
pub const HAND_OVER: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Good,
    /// This one has to be at least of that version.
    WeAreOld(Version),
    TheyAreOld(Version),
}

impl About {
    /// `version` is the program's own: a server has another one than the library.
    pub fn new(part: Part, version: &str) -> About {
        About { part, version: update::numbers(version).unwrap_or_default(), oldest: OLDEST, can: if part == Part::Server { HAND_OVER } else { 0 } }
    }

    pub fn client() -> About {
        About::new(Part::Client, update::MINE)
    }

    /// As one that needs newer ones would be. Only tests need that.
    #[doc(hidden)]
    pub fn needing(self, oldest: Version) -> About {
        About { oldest: [oldest; 3], ..self }
    }

    pub fn can(&self, what: u8) -> bool {
        self.can & what == what
    }

    /// As a server before 0.10 that says nothing about it. Only tests need that.
    #[doc(hidden)]
    pub fn unable(self) -> About {
        About { can: 0, ..self }
    }

    pub fn write(&self) -> Vec<u8> {
        let numbers = [self.version].into_iter().chain(self.oldest).flatten().flat_map(u32::to_be_bytes);
        std::iter::once(self.part as u8).chain(numbers).chain([self.can]).collect()
    }

    /// None from one that says nothing, or something that we do not know. A later version may say more.
    pub fn read(said: &[u8]) -> Option<About> {
        let (part, rest) = said.split_first()?;
        let part = [Part::Client, Part::Server, Part::Receiver].into_iter().find(|known| *known as u8 == *part)?;
        let mut numbers = rest.get(..48)?.chunks_exact(4).map(|n| u32::from_be_bytes([n[0], n[1], n[2], n[3]]));
        let mut version = || [0; 3].map(|_: u32| numbers.next().unwrap_or_default());
        Some(About { part, version: version(), oldest: [version(), version(), version()], can: rest.get(48).copied().unwrap_or_default() })
    }

    pub fn fits(&self, other: &About) -> Fit {
        let (ours, theirs) = (other.oldest[self.part as usize], self.oldest[other.part as usize]);
        if self.version < ours { Fit::WeAreOld(ours) } else if other.version < theirs { Fit::TheyAreOld(theirs) } else { Fit::Good }
    }

    pub fn number(&self) -> String {
        update::in_words(self.version)
    }
}

/// For the player: why a server and this client do not work together, and who can do something about it.
pub fn explain(server: Option<&About>) -> String {
    let (me, who) = (About::client(), "this Verseband");
    match server.map(|server| (server.number(), me.fits(server))) {
        Some((_, Fit::WeAreOld(oldest))) => format!("This server needs Verseband {} or newer, and {who} is {}. Update it, then connect again.", update::in_words(oldest), me.number()),
        Some((theirs, Fit::TheyAreOld(oldest))) => format!("The server runs version {theirs}, and {who} needs a server of {} or newer. Whoever runs the server has to update it.", update::in_words(oldest)),
        _ => "Client and server versions are not compatible. Update the older one.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_side_knows_which_one_is_too_old() {
        let (client, server) = (About::new(Part::Client, "0.8.0"), About::new(Part::Server, "0.7.2"));
        assert_eq!((client.fits(&server), server.fits(&client)), (Fit::Good, Fit::Good));
        // The versions of client and server are counted apart: only what each one needs matters.
        let picky = server.needing([0, 9, 0]);
        assert_eq!((client.fits(&picky), picky.fits(&client)), (Fit::WeAreOld([0, 9, 0]), Fit::TheyAreOld([0, 9, 0])));
        let ahead = client.needing([0, 7, 10]);
        assert_eq!((ahead.fits(&server), server.fits(&ahead)), (Fit::TheyAreOld([0, 7, 10]), Fit::WeAreOld([0, 7, 10])));
        assert_eq!(ahead.fits(&About::new(Part::Server, "0.10.0")), Fit::Good);
        assert_eq!(About::new(Part::Receiver, "0.8.0").fits(&client), Fit::Good);
        assert!(OLDEST[0] <= About::client().version, "this client would refuse itself");
    }

    #[test]
    fn what_is_said_arrives_and_nonsense_does_not() {
        let about = About::new(Part::Server, "1.20.300").needing([4, 5, 6]);
        let said = about.write();
        assert_eq!((said.len(), About::read(&said)), (50, Some(about)));
        assert_eq!(About::read(&[&said[..], b"more"].concat()), Some(about), "a later version may say more");
        assert_eq!((About::read(&said[..49]), about.can(HAND_OVER), about.unable().can(HAND_OVER)), (Some(about.unable()), true, false), "0.9.0 ends there");
        for cut in 0..49 { assert_eq!(About::read(&said[..cut]), None) }
        assert_eq!(About::read(&[9; 49]), None);
    }
}

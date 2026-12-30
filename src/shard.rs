//! Whether somebody is on the player's shard, without saying which one that is.
//!
//! Everybody sends a mark, made from the shard's id and from the temporary id under which they send it. Who is
//! on the same shard makes the same mark for them, and sees that it fits. For everybody else it looks like
//! random bytes, and two marks of one shard have nothing in common. Shard ids can be guessed, so whoever gets
//! a mark could try them all. That is slow on purpose, and starts anew on every server.
use crate::codes::Key;
use crate::crypto::slow;
use crate::share;
use crate::sighting::Game;
use hkdf::Hkdf;
use sha2::Sha256;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use zeroize::Zeroizing;

pub const MARK: usize = 8;
pub type Mark = [u8; MARK];

/// The game may say nothing for a moment, such as in a loading screen. After that we are on no shard. If its
/// log says that the player left, at once.
const QUIET: Duration = Duration::from_secs(60);

/// What the marks of one shard on one server are made with.
#[derive(Clone)]
pub struct Shard(Zeroizing<Key>);

impl Shard {
    fn new(server: &Key, id: &str) -> Option<Shard> {
        let mut salt = [0; 16];
        // The old name stays: a new one would be another key.
        Hkdf::<Sha256>::new(Some(b"versesquawk shard"), server).expand(b"salt", &mut salt).ok()?;
        slow(id.as_bytes(), &salt).ok().map(Shard)
    }

    /// The same from a list that all connections share, so that they do not all work it out at once.
    fn of(server: &Key, id: &str) -> Option<Shard> {
        static MADE: Mutex<Vec<(Key, String, Shard)>> = Mutex::new(Vec::new());
        let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((.., shard)) = made.iter().find(|(of, name, _)| of == server && name == id) { return Some(shard.clone()) }
        let shard = Shard::new(server, id)?;
        made.retain(|(_, name, _)| name == id); // the player is on one shard at a time
        made.truncate(7);
        made.push((*server, id.into(), shard.clone()));
        Some(shard)
    }

    /// What somebody with this temporary id sends while they are on this shard.
    pub fn mark(&self, id: &Key) -> Mark {
        let mut mark = [0; MARK];
        Hkdf::<Sha256>::new(None, &*self.0).expand(&[b"mark", &id[..]].concat(), &mut mark).expect("8 bytes are not too many");
        mark
    }

    /// Of no real shard, for the demo.
    pub fn random() -> Shard {
        Shard(Zeroizing::new(crate::crypto::random()))
    }
}

/// Follows the shard that the game says.
#[derive(Default)]
pub struct Follow {
    now: Option<(String, Option<Shard>)>,
    making: Option<(String, JoinHandle<Option<Shard>>)>,
    said: Option<Instant>,
}

impl Follow {
    pub async fn look(&mut self, server: &Key, game: &watch::Receiver<Game>) {
        let seen = share::shard(game);
        if seen.is_some() { self.said = Some(Instant::now()) }
        if seen.is_some() || share::has_left_shard(game) || self.said.is_none_or(|at| at.elapsed() >= QUIET) {
            if self.now.as_ref().is_some_and(|(id, _)| Some(id) != seen.as_ref()) { self.now = None }
            if self.making.as_ref().is_some_and(|(id, _)| Some(id) != seen.as_ref()) { self.making = None }
        }
        if let (Some(id), None, None) = (seen, &self.now, &self.making) {
            let (of, server) = (id.clone(), *server);
            self.making = Some((id, tokio::task::spawn_blocking(move || Shard::of(&server, &of))));
        }
        if let Some((id, task)) = self.making.take_if(|(_, task)| task.is_finished()) { self.now = Some((id, task.await.ok().flatten())) }
    }

    /// It takes a moment. Who goes on air waits for it, so that nobody sees them without a shard first.
    pub fn is_busy(&self) -> bool {
        self.making.is_some()
    }

    /// None on no shard, or if the game does not say it.
    pub fn now(&self) -> Option<&Shard> {
        self.now.as_ref()?.1.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::random;

    #[test]
    fn a_mark_fits_only_on_the_same_shard_and_server_and_for_who_sent_it() {
        let (server, ada, bob) = (random(), random(), random());
        let here = Shard::new(&server, "pub_test_1").unwrap();
        assert_eq!(here.mark(&ada), Shard::of(&server, "pub_test_1").unwrap().mark(&ada));
        assert_ne!(here.mark(&ada), here.mark(&bob), "two on one shard do not look alike");
        for other in [Shard::of(&server, "pub_test_2"), Shard::of(&random(), "pub_test_1")] { assert_ne!(here.mark(&ada), other.unwrap().mark(&ada)) }
    }
}

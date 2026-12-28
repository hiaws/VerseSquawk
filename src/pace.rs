//! When the client says something. The server cannot read anything, so it cannot leave out what is not
//! news. The client has to. See docs/MESSAGES.md.
use crate::model::News;
use std::time::{Duration, Instant};

/// How often it looks whether there is something to say.
pub const LOOK: Duration = Duration::from_millis(250);
/// The shortest time between two messages, for what is urgent and for the rest.
const URGENT: Duration = Duration::from_millis(500);
const NORMAL: Duration = Duration::from_secs(2);
/// After so long the same is said again, as a sign of life.
pub const ALIVE: Duration = Duration::from_secs(15);
/// The marks for friends are long. If several come at once, one set has to do.
const MARKS: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    Nothing,
    State,
    /// The marks for friends, and then the state.
    All,
}

/// One transmission.
#[derive(Default)]
pub struct Pace {
    sent: Option<Instant>,
    marked: Option<Instant>,
    /// Somebody waits for the marks and the state.
    greet: Option<Instant>,
}

impl Pace {
    /// Somebody new is there, or the link is back. The wait is there so that not all answer at once.
    pub fn greet(&mut self, at: Instant) {
        self.greet = Some(self.greet.map_or(at, |before| before.min(at)));
    }

    pub fn due(&self, now: Instant, news: News) -> Due {
        let Some(sent) = self.sent else { return Due::All };
        let since = now.saturating_duration_since(sent);
        if since < URGENT {
            return Due::Nothing;
        }
        if self.greet.is_some_and(|at| at <= now) && self.marked.is_none_or(|at| now.saturating_duration_since(at) >= MARKS) {
            return Due::All;
        }
        let wait = match news { News::Urgent => URGENT, News::Something => NORMAL, News::Nothing => ALIVE };
        if since >= wait { Due::State } else { Due::Nothing }
    }

    pub fn sent(&mut self, now: Instant, due: Due) {
        self.sent = Some(now);
        if due == Due::All {
            (self.marked, self.greet) = (Some(now), None);
        }
    }

    /// How long ago the last state was sent.
    pub fn ago(&self, now: Instant) -> Duration {
        self.sent.map_or(Duration::ZERO, |sent| now.saturating_duration_since(sent))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs for so many seconds, with the news of each look. Returns when something was sent.
    fn run(pace: &mut Pace, start: Instant, seconds: u64, news: impl Fn(u128) -> News) -> Vec<(u128, Due)> {
        let looks = seconds * 1000 / LOOK.as_millis() as u64;
        (0..looks).filter_map(|look| {
            let now = start + LOOK * look as u32;
            let ms = now.duration_since(start).as_millis();
            let due = pace.due(now, news(ms));
            (due != Due::Nothing).then(|| { pace.sent(now, due); (ms, due) })
        }).collect()
    }

    #[test]
    fn without_a_change_there_is_only_the_sign_of_life() {
        let sent = run(&mut Pace::default(), Instant::now(), 60, |_| News::Nothing);
        assert_eq!(sent, [(0, Due::All), (15_000, Due::State), (30_000, Due::State), (45_000, Due::State)]);
    }

    #[test]
    fn what_is_urgent_goes_at_once_and_nothing_floods() {
        let sent = run(&mut Pace::default(), Instant::now(), 12, |ms| if ms == 5_250 { News::Urgent } else { News::Nothing });
        assert_eq!(sent, [(0, Due::All), (5_250, Due::State)]);
        assert_eq!(run(&mut Pace::default(), Instant::now(), 10, |_| News::Urgent).len(), 20, "two a second at most");
        assert_eq!(run(&mut Pace::default(), Instant::now(), 10, |_| News::Something).len(), 5);
    }

    #[test]
    fn who_comes_need_not_wait_for_a_change() {
        let (mut pace, start) = (Pace::default(), Instant::now());
        run(&mut pace, start, 5, |_| News::Nothing);
        pace.greet(start + Duration::from_millis(5_800));
        pace.greet(start + Duration::from_millis(5_900));
        let later = start + Duration::from_secs(5);
        assert_eq!(run(&mut pace, later, 9, |_| News::Nothing), [(1_000, Due::All)], "one answer for both");
    }
}

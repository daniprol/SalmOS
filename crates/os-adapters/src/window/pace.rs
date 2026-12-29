//! When the window draws, and when it tells the OS behind it that time goes by.

use std::time::{Duration, Instant};

/// How long the OS sleeps when it doesn't say how long. Everything urgent calls the waker instead.
const TICK: Duration = Duration::from_millis(250);

pub struct Pace {
    pub next_tick: Instant,
    /// How long the monitor shows a picture.
    frame: Duration,
    drawn: Instant,
    /// Something is different since the last picture.
    is_stale: bool,
}

impl Pace {
    pub fn new(now: Instant) -> Self {
        Pace { next_tick: now, frame: Duration::from_millis(16), drawn: now, is_stale: false }
    }

    /// Follows the monitor, which says how many pictures it shows in 1000 seconds.
    pub fn follow(&mut self, rate: Option<u32>) {
        let frame = rate.filter(|rate| *rate > 0).map(|rate| Duration::from_secs(1000) / rate);
        let (shortest, longest) = (Duration::from_millis(5), Duration::from_millis(33));
        self.frame = frame.unwrap_or(Duration::from_millis(16)).clamp(shortest, longest);
    }

    pub fn needs_picture(&mut self) {
        self.is_stale = true;
    }

    /// When to draw. What happens before that is in the same picture.
    pub fn picture_due(&self) -> Option<Instant> {
        self.is_stale.then(|| self.drawn + self.frame)
    }

    /// A picture is drawn now. Returns whether somebody needed it. If not, the computer lost the last one.
    pub fn draws(&mut self, now: Instant) -> bool {
        self.drawn = now;
        std::mem::take(&mut self.is_stale)
    }

    pub fn ticks(&mut self, now: Instant) {
        self.next_tick = now + TICK;
    }

    /// The next tick is after `wait`, or earlier when it already was.
    pub fn tick_after(&mut self, now: Instant, wait: Duration) {
        self.next_tick = self.next_tick.min(now + wait.min(TICK));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn pictures_come_with_the_monitor() {
        let now = Instant::now();
        let mut pace = Pace::new(now);
        assert_eq!(pace.picture_due(), None);
        pace.needs_picture();
        assert!(pace.draws(now));
        pace.needs_picture();
        pace.needs_picture();
        assert_eq!(pace.picture_due(), Some(now + ms(16)));
        pace.follow(Some(100_000));
        assert_eq!(pace.picture_due(), Some(now + ms(10)));
        assert!(pace.draws(now + ms(10)));
        assert_eq!(pace.picture_due(), None);
        assert!(!pace.draws(now + ms(30)), "nobody asked for this one");
    }

    #[test]
    fn a_monitor_that_says_nonsense_changes_little() {
        let now = Instant::now();
        let mut pace = Pace::new(now);
        pace.draws(now);
        pace.needs_picture();
        for (rate, frame) in [(None, 16), (Some(0), 16), (Some(1), 33), (Some(u32::MAX), 5)] {
            pace.follow(rate);
            assert_eq!(pace.picture_due(), Some(now + ms(frame)));
        }
    }

    #[test]
    fn a_tick_is_never_put_off() {
        let now = Instant::now();
        let mut pace = Pace::new(now);
        pace.ticks(now);
        assert_eq!(pace.next_tick, now + TICK);
        pace.tick_after(now, ms(20));
        // The mouse moves, and each time the answer is the same.
        pace.tick_after(now + ms(10), ms(16));
        pace.tick_after(now + ms(15), Duration::MAX);
        assert_eq!(pace.next_tick, now + ms(20));
    }
}

//! Lines on their way to the server. A few go at once, and then one every two seconds, which is what
//! IRC servers accept.

use std::collections::VecDeque;
use std::time::Duration;

use tokio::time::Instant;

const AT_ONCE: u32 = 5;
const PAUSE: Duration = Duration::from_secs(2);

pub struct Queue {
    waiting: VecDeque<String>,
    /// How many lines may go now.
    free: u32,
    /// When the last free one was counted.
    counted: Instant,
}

impl Queue {
    pub fn new(now: Instant) -> Queue {
        Queue { waiting: VecDeque::new(), free: AT_ONCE, counted: now }
    }

    pub fn push(&mut self, line: String) {
        self.waiting.push_back(line);
    }

    /// The next line, if it may go now.
    pub fn next(&mut self, now: Instant) -> Option<String> {
        while self.free < AT_ONCE && now >= self.counted + PAUSE {
            self.free += 1;
            self.counted += PAUSE;
        }
        if self.free == AT_ONCE {
            self.counted = now;
        }
        if self.free == 0 {
            return None;
        }
        let line = self.waiting.pop_front()?;
        self.free -= 1;
        Some(line)
    }

    /// When to call [`Queue::next`] again. `None` when nothing waits.
    pub fn due(&self) -> Option<Instant> {
        let next = if self.free > 0 { self.counted } else { self.counted + PAUSE };
        (!self.waiting.is_empty()).then_some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_lines_go_at_once_and_the_rest_slowly() {
        let start = Instant::now();
        let mut queue = Queue::new(start);
        (0..7).for_each(|number| queue.push(number.to_string()));
        let sent: Vec<_> = std::iter::from_fn(|| queue.next(start)).collect();
        assert_eq!(sent, ["0", "1", "2", "3", "4"]);
        assert_eq!(queue.due(), Some(start + PAUSE));
        assert_eq!(queue.next(start + PAUSE / 2), None);
        assert_eq!(queue.next(start + PAUSE).as_deref(), Some("5"));
        assert_eq!(queue.next(start + PAUSE), None);
        assert_eq!(queue.next(start + PAUSE * 2).as_deref(), Some("6"));
        assert_eq!(queue.due(), None);

        let later = start + PAUSE * 60;
        (0..9).for_each(|number| queue.push(number.to_string()));
        assert_eq!(std::iter::from_fn(|| queue.next(later)).count(), 5, "a rest saves up no more");
    }
}

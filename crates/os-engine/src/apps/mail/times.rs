//! Moments in words, as short as possible, and the moments that the person can choose for later.

use std::collections::HashMap;

use os_core::{Day, to_translate, tr, tr_with};

use super::calendar::{Local, date_of, minutes_of, read, weekday};
use crate::lua::local_times;

const MINUTE: u64 = 60_000;
const DAY: u64 = 24 * 60 * MINUTE;
/// How many moments it remembers.
const MAX_KNOWN: usize = 5000;
/// When a day begins for whoever wants something in the morning.
const MORNING: u64 = 8 * 60;
const EVENING: u64 = 18 * 60;
const MONTHS: [&str; 12] = [
    to_translate("{day} Jan"),
    to_translate("{day} Feb"),
    to_translate("{day} Mar"),
    to_translate("{day} Apr"),
    to_translate("{day} May"),
    to_translate("{day} Jun"),
    to_translate("{day} Jul"),
    to_translate("{day} Aug"),
    to_translate("{day} Sep"),
    to_translate("{day} Oct"),
    to_translate("{day} Nov"),
    to_translate("{day} Dec"),
];

/// A moment that the person can choose: this many days from today, at this time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Later {
    days: u64,
    minutes: u64,
}

#[derive(Default)]
pub struct Times {
    /// By the minute.
    known: HashMap<u64, Local>,
    pub now_ms: u64,
    now: Local,
}

impl Times {
    pub fn set_now(&mut self, now_ms: u64) {
        if now_ms / MINUTE > self.now_ms / MINUTE {
            self.learn([now_ms]);
            self.now = self.at(now_ms);
        }
        self.now_ms = self.now_ms.max(now_ms);
    }

    /// Asks for the time zone once for many moments, because each question is slow.
    pub fn learn(&mut self, moments: impl IntoIterator<Item = u64>) {
        if self.known.len() > MAX_KNOWN {
            self.known.clear();
        }
        let is_new = |at_ms: &u64| *at_ms > 0 && !self.known.contains_key(&(at_ms / MINUTE));
        let new: Vec<u64> = moments.into_iter().filter(is_new).collect();
        if new.is_empty() {
            return;
        }
        let words = local_times(&new).unwrap_or_default();
        let known =
            new.iter().zip(&words).filter_map(|(at, words)| Some((at / MINUTE, read(words)?)));
        self.known.extend(known);
    }

    fn at(&self, at_ms: u64) -> Local {
        self.known.get(&(at_ms / MINUTE)).copied().unwrap_or_default()
    }

    /// For a narrow column: `14:05` today, `Yesterday`, `24 Dec`, and else `24 Dec 2025`.
    pub fn short(&self, at_ms: u64) -> String {
        let local = self.at(at_ms);
        match self.now.day - local.day {
            _ if local.year == 0 => String::new(),
            0 => clock(local.minutes),
            1 => tr("Yesterday").into(),
            _ => self.date(local),
        }
    }

    /// Such as `Friday, 25 Dec, 19:30`.
    pub fn long(&self, at_ms: u64) -> String {
        let local = self.at(at_ms);
        if local.year == 0 {
            return String::new();
        }
        format!("{}, {}", self.day(at_ms), clock(local.minutes))
    }

    /// Such as `Friday, 25 Dec`, `Today` or `Tomorrow`.
    pub fn day(&self, at_ms: u64) -> String {
        let local = self.at(at_ms);
        match local.day - self.now.day {
            0 => tr("Today").into(),
            1 => tr("Tomorrow").into(),
            -1 => tr("Yesterday").into(),
            _ => format!("{}, {}", weekday(local.day).name(), self.date(local)),
        }
    }

    /// Such as `2026-12-25`, for a table or another app.
    pub fn date_only(&self, at_ms: u64) -> String {
        let Local { year, month, day_of_month, .. } = self.at(at_ms);
        if year == 0 { String::new() } else { format!("{year}-{month:02}-{day_of_month:02}") }
    }

    pub fn clock(&self, at_ms: u64) -> String {
        clock(self.at(at_ms).minutes)
    }

    pub fn is_same_day(&self, one: u64, other: u64) -> bool {
        self.at(one).day == self.at(other).day
    }

    fn date(&self, local: Local) -> String {
        let month = MONTHS.get(local.month.saturating_sub(1)).copied().unwrap_or_default();
        let date = tr_with(month, &[("day", &local.day_of_month)]);
        if local.year == self.now.year { date } else { format!("{date} {}", local.year) }
    }

    /// Such as `24 Dec`, also for yesterday.
    pub fn date_at(&self, at_ms: u64) -> String {
        self.date(self.at(at_ms))
    }

    /// Such as `2026-12-25`.
    pub fn tomorrow(&self) -> String {
        let (year, month, day) = date_of(self.now.day + 1);
        format!("{year}-{month:02}-{day:02}")
    }

    /// The morning of a day after today, such as `2027-01-07`.
    pub fn typed_day(&self, day: &str) -> Option<Later> {
        let day = read(&format!("{} 00:00", day.trim()))?.day;
        let days = u64::try_from(day - self.now.day).ok().filter(|days| *days > 0)?;
        Some(in_the_morning(days))
    }

    /// The usual moments for later, that fit to this one.
    pub fn choices(&self) -> Vec<Later> {
        let today = weekday(self.now.day) as u64;
        let mut choices = Vec::new();
        if self.now.minutes < EVENING - 60 {
            choices.push(Later { days: 0, minutes: EVENING });
        }
        choices.push(TOMORROW);
        // On a Friday, tomorrow is the weekend already.
        let (saturday, monday) = (Day::Saturday as u64, Day::Monday as u64);
        if saturday > today + 1 {
            choices.push(Later { days: saturday - today, minutes: MORNING });
        }
        let to_monday = 7 + monday - today;
        if to_monday > 1 {
            choices.push(Later { days: to_monday, minutes: MORNING });
        }
        choices
    }

    pub fn in_words(&self, later: Later) -> String {
        let day = match later.days {
            0 => tr("Today"),
            1 => tr("Tomorrow"),
            days => weekday(self.now.day + days as i64).name(),
        };
        format!("{day}, {}", clock(later.minutes))
    }

    pub fn moment(&self, later: Later) -> u64 {
        let midnight = self.now_ms / MINUTE - self.now.minutes;
        let at_ms = midnight * MINUTE + later.days * DAY + later.minutes * MINUTE;
        // The clocks can change on the way.
        let there = local_times(&[at_ms]).ok().and_then(|times| read(times.first()?));
        let wrong = there.map_or(0, |there| {
            let wanted = (self.now.day + later.days as i64) * 1440 + later.minutes as i64;
            wanted - (there.day * 1440 + there.minutes as i64)
        });
        at_ms.saturating_add_signed(wrong * MINUTE as i64)
    }

    /// What the person could type: tomorrow at nine.
    pub fn example(&self) -> String {
        format!("{} 09:00", self.tomorrow())
    }

    /// What the person typed: `2026-12-28 09:00`, or only the time. `None` when it is over or no moment.
    pub fn typed(&self, text: &str) -> Option<Later> {
        let text = text.trim();
        let later = match text.split_once(' ') {
            Some(_) => {
                let local = read(text)?;
                let days = u64::try_from(local.day - self.now.day).ok()?;
                Later { days, minutes: local.minutes }
            }
            None => {
                let minutes = minutes_of(text)?;
                Later { days: u64::from(minutes <= self.now.minutes), minutes }
            }
        };
        (later.days > 0 || later.minutes > self.now.minutes).then_some(later)
    }
}

pub fn in_the_morning(days: u64) -> Later {
    Later { days, minutes: MORNING }
}

pub const TOMORROW: Later = Later { days: 1, minutes: MORNING };

fn clock(minutes: u64) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At this local time.
    fn times(now: &str) -> Times {
        let now = read(now).unwrap();
        let ms = (now.day as u64 * 1440 + now.minutes) * MINUTE;
        Times { known: HashMap::from([(ms / MINUTE, now)]), now_ms: ms, now }
    }

    #[test]
    fn the_moments_for_later_fit_to_the_day() {
        let offered = |now: &str| {
            let times = times(now);
            times.choices().into_iter().map(|later| times.in_words(later)).collect::<Vec<_>>()
        };
        assert_eq!(
            offered("2026-12-23 10:00"),
            ["Today, 18:00", "Tomorrow, 08:00", "Saturday, 08:00", "Monday, 08:00"]
        );
        assert_eq!(offered("2026-12-25 19:00"), ["Tomorrow, 08:00", "Monday, 08:00"]);
        assert_eq!(offered("2026-12-27 19:00"), ["Tomorrow, 08:00"]);
    }

    #[test]
    fn a_typed_moment_is_in_the_future() {
        let times = times("2026-12-26 10:00");
        let read = |text| times.typed(text).map(|later| (later.days, later.minutes));
        assert_eq!(read("2027-01-02 09:30"), Some((7, 570)));
        assert_eq!(read("09:00"), Some((1, 540)), "tomorrow");
        assert_eq!(read("11:00"), Some((0, 660)));
        for text in ["2026-12-26 09:00", "2026-12-25 11:00", "soon", "25:00", "2026-13-01 10:00"] {
            assert_eq!(read(text), None, "{text}");
        }
        let day = |text| times.typed_day(text).map(|later| (later.days, later.minutes));
        assert_eq!((day("2027-01-02"), day("2026-12-26"), day("")), (Some((7, 480)), None, None));
        assert_eq!(self::times("2026-12-31 10:00").example(), "2027-01-01 09:00");
    }
}

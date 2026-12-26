//! Moments in words, as short as possible, and the moments that the person can choose for later.

use std::collections::HashMap;

use os_core::{Day, to_translate, tr, tr_with};

use crate::lua::local_times;

const MINUTE: u64 = 60_000;
const DAY: u64 = 24 * 60 * MINUTE;
/// How many moments it remembers.
const MAX_KNOWN: usize = 5000;
/// When a day begins for whoever wants something in the morning.
const MORNING: u64 = 8 * 60;
const EVENING: u64 = 18 * 60;
const DAYS: [Day; 7] = [
    Day::Monday,
    Day::Tuesday,
    Day::Wednesday,
    Day::Thursday,
    Day::Friday,
    Day::Saturday,
    Day::Sunday,
];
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

/// What the calendar and the clock on the wall show at a moment.
#[derive(Clone, Copy, PartialEq, Default)]
struct Local {
    /// Days since 1970.
    day: i64,
    year: i64,
    month: usize,
    day_of_month: u64,
    /// Since midnight.
    minutes: u64,
}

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
        let (year, month, day) = date_of(self.now.day + 1);
        format!("{year}-{month:02}-{day:02} 09:00")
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

pub const TOMORROW: Later = Later { days: 1, minutes: MORNING };

fn clock(minutes: u64) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The first day of 1970 was a Thursday.
fn weekday(day: i64) -> Day {
    DAYS[(day + 3).rem_euclid(7) as usize]
}

/// Reads `2026-12-25 19:30`.
fn read(words: &str) -> Option<Local> {
    let (date, time) = words.trim().split_once(' ')?;
    let mut parts = date.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    let is_real =
        (1970..=9999).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
    is_real.then_some(Local {
        day: days_since_1970(year, month, day),
        year,
        month: month as usize,
        day_of_month: day as u64,
        minutes: minutes_of(time)?,
    })
}

fn minutes_of(time: &str) -> Option<u64> {
    let (hours, minutes) = time.trim().split_once(':')?;
    let (hours, minutes): (u64, u64) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// A year begins in March here, so that the day of the leap year is its last one.
fn days_since_1970(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    year * 365 + year / 4 - year / 100 + year / 400 + day_of_year - 719_468
}

/// The other way round: the year, the month and the day.
fn date_of(day: i64) -> (i64, i64, i64) {
    let day = day + 719_468;
    let era = day.div_euclid(146_097);
    let day = day.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day_of_month = day_of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + i64::from(month <= 2), month, day_of_month)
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
    fn days_are_counted_as_in_a_calendar() {
        assert_eq!(days_since_1970(1970, 1, 1), 0);
        assert_eq!(days_since_1970(2000, 3, 1), 11_017);
        assert_eq!(days_since_1970(2024, 3, 1) - days_since_1970(2024, 2, 28), 2);
        assert_eq!(weekday(days_since_1970(2026, 12, 26)), Day::Saturday);
        for day in (0..60_000).step_by(7) {
            let (year, month, of_month) = date_of(day);
            assert_eq!(days_since_1970(year, month, of_month), day);
        }
        assert_eq!(times("2026-12-31 10:00").example(), "2027-01-01 09:00");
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
    }
}

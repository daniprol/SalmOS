//! Days and times as the numbers that spreadsheets have for them.

/// What a number says when it is a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Day,
    Time,
    DayAndTime,
}

/// The number of 1970-01-01.
const UNIX: i64 = 25_569;
/// Excel believes that 1900 had a 29th of February. Before the 1st of March, its days are others.
const FIRST: i64 = 61;
/// The last day of the year 9999.
const LAST: i64 = 2_958_465;
const SECONDS: i64 = 86_400;

impl Moment {
    /// The format for somebody who types one.
    pub fn format(self) -> &'static str {
        match self {
            Moment::Day => "yyyy-mm-dd",
            Moment::Time => "hh:mm",
            Moment::DayAndTime => "yyyy-mm-dd hh:mm",
        }
    }
}

/// Reads `2026-12-27`, `19:30` or both, also with seconds.
pub fn read(words: &str) -> Option<(f64, Moment)> {
    let (day, time) = match words.split_once([' ', 'T']) {
        Some((day, time)) => (Some(day), Some(time)),
        None if words.contains(':') => (None, Some(words)),
        None => (Some(words), None),
    };
    let days = match day {
        Some(day) => Some(day_in(day)?),
        None => None,
    };
    let seconds = match time {
        Some(time) => Some(seconds_in(time)?),
        None => None,
    };
    let share = |seconds: i64| seconds as f64 / SECONDS as f64;
    match (days, seconds) {
        (Some(days), None) => Some((days as f64, Moment::Day)),
        (Some(days), Some(seconds)) => Some((days as f64 + share(seconds), Moment::DayAndTime)),
        (None, Some(seconds)) => Some((share(seconds), Moment::Time)),
        (None, None) => None,
    }
}

/// The words for a number, or `None` when it is no such moment. They are exact to the second.
pub fn words(number: f64, moment: Moment) -> Option<String> {
    if !(0.0..(LAST + 1) as f64).contains(&number) {
        return None;
    }
    let all = (number * SECONDS as f64).round() as i64;
    let (days, seconds) = (all / SECONDS, all % SECONDS);
    let time = || {
        let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        let short = format!("{hour:02}:{minute:02}");
        if second == 0 { short } else { format!("{short}:{second:02}") }
    };
    if moment == Moment::Time && days == 0 {
        return Some(time());
    }
    let (year, month, day) = date_of((FIRST..=LAST).contains(&days).then_some(days - UNIX)?);
    let date = format!("{year:04}-{month:02}-{day:02}");
    Some(if seconds == 0 { date } else { format!("{date} {}", time()) })
}

fn day_in(words: &str) -> Option<i64> {
    let mut parts = words.split('-');
    let mut next = |digits: usize| {
        let part = parts.next()?;
        let is_whole = part.len() == digits && part.bytes().all(|byte| byte.is_ascii_digit());
        if is_whole { part.parse::<i64>().ok() } else { None }
    };
    let date = (next(4)?, next(2)?, next(2)?);
    let days = days_of(date);
    // The 30th of February would be another day.
    let is_real = parts.next().is_none() && date_of(days) == date;
    let days = days + UNIX;
    (is_real && days >= FIRST).then_some(days)
}

fn seconds_in(words: &str) -> Option<i64> {
    let parts: Vec<&str> = words.split(':').collect();
    let number = |part: &str, most: i64| {
        let is_number = (1..=2).contains(&part.len()) && part.bytes().all(|it| it.is_ascii_digit());
        part.parse().ok().filter(|number: &i64| is_number && *number < most)
    };
    let (hour, minute, second) = match parts[..] {
        [hour, minute] => (hour, minute, "0"),
        [hour, minute, second] => (hour, minute, second),
        _ => return None,
    };
    Some(number(hour, 24)? * 3600 + number(minute, 60)? * 60 + number(second, 60)?)
}

/// Days since 1970-01-01. A year begins in March here, so that the odd day is its last one.
fn days_of((year, month, day): (i64, i64, i64)) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn date_of(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let (era, of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_have_the_numbers_of_other_spreadsheets() {
        let days = [("1900-03-01", 61.0), ("2000-02-29", 36585.0), ("2026-12-27", 46383.0)];
        for (day, number) in days {
            assert_eq!(read(day), Some((number, Moment::Day)));
            assert_eq!(words(number, Moment::Day).unwrap(), day);
        }
        assert_eq!(read("2026-12-27 18:00"), Some((46383.75, Moment::DayAndTime)));
        assert_eq!(read("6:00"), Some((0.25, Moment::Time)));
    }

    #[test]
    fn all_days_of_a_long_time_come_back() {
        for number in (61..150_000).step_by(7) {
            let day = words(number as f64, Moment::Day).unwrap();
            assert_eq!(read(&day), Some((number as f64, Moment::Day)), "{day}");
        }
    }

    #[test]
    fn what_is_no_day_stays_words() {
        for words in
            ["2026-02-30", "2026-13-01", "1899-01-01", "26-12-27", "24:00", "12:60", "12:5:x", "-"]
        {
            assert_eq!(read(words), None, "{words}");
        }
        assert_eq!(words(-1.0, Moment::Day), None);
        assert_eq!(words(1e12, Moment::Day), None);
        assert_eq!(words(f64::NAN, Moment::Day), None);
    }
}

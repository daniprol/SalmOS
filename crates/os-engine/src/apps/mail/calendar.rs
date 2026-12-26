//! Days of the calendar as numbers, and the other way round.

use os_core::Day;

const DAYS: [Day; 7] = [
    Day::Monday,
    Day::Tuesday,
    Day::Wednesday,
    Day::Thursday,
    Day::Friday,
    Day::Saturday,
    Day::Sunday,
];

/// What the calendar and the clock on the wall show at a moment.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Local {
    /// Days since 1970.
    pub day: i64,
    pub year: i64,
    pub month: usize,
    pub day_of_month: u64,
    /// Since midnight.
    pub minutes: u64,
}

/// The first day of 1970 was a Thursday.
pub fn weekday(day: i64) -> Day {
    DAYS[(day + 3).rem_euclid(7) as usize]
}

/// Reads `2026-12-25 19:30`.
pub fn read(words: &str) -> Option<Local> {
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

pub fn minutes_of(time: &str) -> Option<u64> {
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
pub fn date_of(day: i64) -> (i64, i64, i64) {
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
    }
}

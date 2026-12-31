//! Days of the calendar. A date field and a table both count with them.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::language::{to_translate, tr};

const SHORT_MONTHS: [&str; 12] = [
    to_translate("Jan"),
    to_translate("Feb"),
    to_translate("Mar"),
    to_translate("Apr"),
    to_translate("May"),
    to_translate("Jun"),
    to_translate("Jul"),
    to_translate("Aug"),
    to_translate("Sep"),
    to_translate("Oct"),
    to_translate("Nov"),
    to_translate("Dec"),
];
const MONTHS: [&str; 12] = [
    to_translate("January"),
    to_translate("February"),
    to_translate("March"),
    to_translate("April"),
    // The short name of this month is the same word in English.
    to_translate("month|May"),
    to_translate("June"),
    to_translate("July"),
    to_translate("August"),
    to_translate("September"),
    to_translate("October"),
    to_translate("November"),
    to_translate("December"),
];
const WEEKDAYS: [&str; 7] = [
    to_translate("Mon"),
    to_translate("Tue"),
    to_translate("Wed"),
    to_translate("Thu"),
    to_translate("Fri"),
    to_translate("Sat"),
    to_translate("Sun"),
];

/// A day, as the number of days since 1970-01-01. Written, it is `2027-03-01`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Date(pub i64);

impl Date {
    const FIRST: Date = Date::of(1, 1, 1);
    const LAST: Date = Date::of(9999, 12, 31);

    /// A year begins in March here, so that the odd day is its last one.
    pub const fn of(year: i64, month: i64, day: i64) -> Date {
        let year = if month <= 2 { year - 1 } else { year };
        let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
        let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        Date(era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468)
    }

    /// Reads `2027-03-01`. `None` for anything else, and for the 30th of February.
    pub fn read(words: &str) -> Option<Date> {
        let mut parts = words.split('-');
        let mut next = |digits: usize| {
            let part = parts.next()?;
            let is_whole = part.len() == digits && part.bytes().all(|byte| byte.is_ascii_digit());
            if is_whole { part.parse::<i64>().ok() } else { None }
        };
        let (year, month, day) = (next(4)?, next(2)?, next(2)?);
        let date = Date::of(year, month, day);
        let is_real = parts.next().is_none() && date.parts() == (year, month, day);
        (is_real && year > 0).then_some(date)
    }

    /// Reads what a person types, such as `24/12/1990`, `24 Dec` or `2027-03-01`. The day comes
    /// before the month, unless that can't be. What is missing comes from `near`. A year needs all
    /// four digits, so that half of one isn't taken for another.
    pub fn typed(words: &str, near: Date) -> Option<Date> {
        let parts = words.split(|letter: char| !letter.is_alphanumeric());
        // Leaves out short words, such as in `24 de diciembre`.
        let is_word = |part: &&str| !part.bytes().all(|byte| byte.is_ascii_digit());
        let (names, numbers): (Vec<_>, Vec<_>) =
            parts.filter(|part| !part.is_empty()).partition(is_word);
        let name = names.into_iter().find(|name| name.chars().count() > 2);
        let month = match name {
            Some(name) => Some(month_called(name)?),
            None => None,
        };
        let (this_year, this_month, _) = near.parts();
        let this_year = format!("{this_year:04}");
        let is_year = |part: &str| part.len() == 4;
        let (year, month, day) = match (month, &numbers[..]) {
            (Some(month), &[day]) => (this_year.as_str(), month, day),
            (Some(month), &[year, day]) if is_year(year) => (year, month, day),
            (Some(month), &[day, year]) => (year, month, day),
            (None, &[day]) => (this_year.as_str(), this_month, day),
            (None, &[day, month]) => (this_year.as_str(), month.parse().ok()?, day),
            (None, &[year, month, day]) if is_year(year) => (year, month.parse().ok()?, day),
            (None, &[day, month, year]) => (year, month.parse().ok()?, day),
            _ => return None,
        };
        if !is_year(year) {
            return None;
        }
        let day = day.parse::<i64>().ok()?;
        let (month, day) = if month > 12 { (day, month) } else { (month, day) };
        Date::read(&format!("{year}-{month:02}-{day:02}"))
    }

    /// The year, the month and the day, both from 1.
    pub fn parts(self) -> (i64, i64, i64) {
        let days = self.0 + 719_468;
        let (era, of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
        let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year + year / 4 - year / 100);
        let month = (5 * of_year + 2) / 153;
        let day = of_year - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        (year + era * 400 + i64::from(month <= 2), month, day)
    }

    /// How many days after Monday it is.
    pub fn weekday(self) -> i64 {
        (self.0 + 3).rem_euclid(7)
    }

    pub fn plus_days(self, days: i64) -> Date {
        Date(self.0 + days).clamp(Date::FIRST, Date::LAST)
    }

    /// The same day of another month, or its last one where that month is shorter.
    pub fn plus_months(self, months: i64) -> Date {
        let (year, month, day) = self.parts();
        let all = year * 12 + month - 1 + months;
        let start = |all: i64| Date::of(all.div_euclid(12), all.rem_euclid(12) + 1, 1);
        let last = start(all + 1).0 - 1;
        Date((start(all).0 + day - 1).min(last)).clamp(Date::FIRST, Date::LAST)
    }

    pub fn first_of_month(self) -> Date {
        Date(self.0 - self.parts().2 + 1)
    }

    /// Such as `1 Mar 2027`, in the language of the person.
    pub fn short_name(self) -> String {
        let (year, month, day) = self.parts();
        format!("{day} {} {year}", tr(SHORT_MONTHS[month as usize - 1]))
    }

    /// Such as `March 2027`, in the language of the person.
    pub fn month_name(self) -> String {
        let (year, month, _) = self.parts();
        format!("{} {year}", tr(MONTHS[month as usize - 1]))
    }
}

/// The month whose name begins like this, in the language of the person or in English.
pub(crate) fn month_called(start: &str) -> Option<i64> {
    let start = start.to_lowercase();
    let is_it = |name: &str| name.to_lowercase().starts_with(&start);
    let names = |at: usize| [tr(MONTHS[at]), tr(SHORT_MONTHS[at]), SHORT_MONTHS[at]];
    let is_month = |at: &usize| {
        let english = MONTHS[*at].trim_start_matches("month|");
        names(*at).into_iter().any(is_it) || is_it(english)
    };
    (0..12).find(is_month).map(|at| at as i64 + 1)
}

/// The names of the days above a calendar, from Monday on, with two letters each.
pub fn weekday_names() -> [String; 7] {
    WEEKDAYS.map(|name| tr(name).chars().take(2).collect())
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.parts();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(words: &str) -> Date {
        Date::read(words).unwrap()
    }

    #[test]
    fn only_real_days_are_read() {
        for words in ["2026-02-30", "2026-13-01", "26-12-27", "2026-1-1", "0000-01-01", "soon", ""]
        {
            assert_eq!(Date::read(words), None, "{words}");
        }
        for days in (-600_000..2_900_000).step_by(997) {
            assert_eq!(Date::read(&Date(days).to_string()), Some(Date(days)));
        }
    }

    #[test]
    fn a_day_is_read_as_people_type_it() {
        let typed = |words| Date::typed(words, date("2026-12-28")).map(|day| day.to_string());
        for words in ["24/12/1990", "24.12.1990", "12/24/1990", "24 Dec 1990", "1990-12-24"] {
            assert_eq!(typed(words).as_deref(), Some("1990-12-24"), "{words}");
        }
        for words in ["December 24, 1990", "24 de december de 1990", " 24  decem 1990 "] {
            assert_eq!(typed(words).as_deref(), Some("1990-12-24"), "{words}");
        }
        assert_eq!(typed("3/4").as_deref(), Some("2026-04-03"));
        assert_eq!(typed("5").as_deref(), Some("2026-12-05"));
        assert_eq!(typed("1 may").as_deref(), Some("2026-05-01"));
        for words in ["", "/", "24/12/90", "24/12/199", "31/2", "13/13", "0", "24 foo", "1/2/3/4"] {
            assert_eq!(typed(words), None, "{words}");
        }
        assert_eq!(typed("99999999999999999999/1"), None);
    }

    #[test]
    fn a_calendar_counts_like_people() {
        assert_eq!(date("2026-12-28").weekday(), 0);
        assert_eq!(date("1969-12-28").weekday(), 6);
        assert_eq!(date("2027-01-31").plus_months(1), date("2027-02-28"));
        assert_eq!(date("2027-12-31").plus_months(2), date("2028-02-29"));
        assert_eq!(date("2027-01-15").plus_months(-13), date("2025-12-15"));
        assert_eq!(date("2027-01-01").plus_days(-1), date("2026-12-31"));
        assert_eq!(date("9999-12-31").plus_months(1), date("9999-12-31"));
        assert_eq!(date("2027-03-18").first_of_month(), date("2027-03-01"));
        assert_eq!(date("2027-05-01").short_name(), "1 May 2027");
        assert_eq!(date("2027-05-01").month_name(), "May 2027");
        assert_eq!(weekday_names().concat(), "MoTuWeThFrSaSu");
    }
}

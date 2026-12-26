//! When something in a calendar is. Its times are in zones with the names of Windows, of everybody else,
//! or in some that the file describes itself.

use jiff::civil;
use jiff::tz::{Offset, TimeZone};

use super::ical::{Block, Line};
use super::windows_zones::WINDOWS_ZONES;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    pub ms: u64,
    /// Only a day, without a time. Then it is the start of that day where the person is.
    pub is_day: bool,
}

/// The moment in a line such as `DTSTART;TZID=Europe/Madrid:20261224T190000`. `here` is the zone of this
/// computer, for times without one.
pub fn moment(line: &Line, calendar: &Block, here: &TimeZone) -> Option<Moment> {
    let (time, is_day) = civil_time(&line.value)?;
    let zone = if line.value.trim_end().ends_with(['Z', 'z']) {
        TimeZone::UTC
    } else if is_day {
        here.clone()
    } else {
        find(line.parameter("TZID"), calendar).unwrap_or_else(|| here.clone())
    };
    Some(Moment { ms: in_ms(time, zone)?, is_day })
}

/// The end that follows from a start and a duration such as `PT1H30M`.
pub fn after(start: &Line, duration: &str, calendar: &Block, here: &TimeZone) -> Option<u64> {
    let start_ms = moment(start, calendar, here)?.ms;
    let zone = find(start.parameter("TZID"), calendar).unwrap_or_else(|| here.clone());
    let start = jiff::Timestamp::from_millisecond(i64::try_from(start_ms).ok()?).ok()?;
    let duration: jiff::Span = duration.trim().trim_start_matches('+').parse().ok()?;
    let end = start.to_zoned_datetime(zone).checked_add(duration).ok()?;
    u64::try_from(end.timestamp().as_millisecond()).ok().filter(|it| *it >= start_ms)
}

fn in_ms(time: civil::DateTime, zone: TimeZone) -> Option<u64> {
    u64::try_from(time.to_zoned_datetime(zone).ok()?.timestamp().as_millisecond()).ok()
}

/// `20261224T190000Z`, or `20261224` for a day.
fn civil_time(value: &str) -> Option<(civil::DateTime, bool)> {
    let value = value.trim();
    let (day, time) = match value.split_once(['T', 't']) {
        Some((day, time)) => (day, Some(time)),
        None => (value, None),
    };
    let number = |text: &str, from: usize, to: usize| -> Option<i16> {
        let digits = text.get(from..to)?;
        digits.bytes().all(|it| it.is_ascii_digit()).then(|| digits.parse().ok()).flatten()
    };
    let small = |text: &str, from: usize| i8::try_from(number(text, from, from + 2)?).ok();
    let day = civil::Date::new(number(day, 0, 4)?, small(day, 4)?, small(day, 6)?).ok()?;
    let Some(time) = time else { return Some((day.to_datetime(civil::Time::midnight()), true)) };
    let second = small(time, 4).unwrap_or(0).min(59);
    let time = civil::Time::new(small(time, 0)?, small(time, 2)?, second, 0).ok()?;
    Some((day.to_datetime(time), false))
}

fn find(id: &str, calendar: &Block) -> Option<TimeZone> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    let known = TimeZone::get(id).ok().or_else(|| {
        let windows = WINDOWS_ZONES.iter().find(|(it, _)| it.eq_ignore_ascii_case(id));
        windows.and_then(|(_, it)| TimeZone::get(it).ok())
    });
    let described = || {
        let is_same = |it: &&Block| it.text("TZID").trim() == id;
        calendar.inner("VTIMEZONE").find(is_same).and_then(described)
    };
    // Some programs put their own name before it, such as `/mozilla.org/20050126_1/Europe/Berlin`.
    let inside = || {
        let ends = id.match_indices('/').map(|(at, _)| &id[at + 1..]);
        ends.filter(|it| it.contains('/')).find_map(|it| TimeZone::get(it).ok())
    };
    known.or_else(described).or_else(inside).or_else(|| in_name(id))
}

/// The zone that a file describes: an offset, or two and the rules for the days when they change.
fn described(zone: &Block) -> Option<TimeZone> {
    // The last one is the one that counts today.
    let last = |name: &'static str| {
        let parts = zone.inner(name).filter(|it| offset(&it.text("TZOFFSETTO")).is_some());
        parts.max_by_key(|it| it.text("DTSTART"))
    };
    let (standard, summer) = (last("STANDARD"), last("DAYLIGHT"));
    let seconds = |part: &Block| offset(&part.text("TZOFFSETTO"));
    if let (Some(standard), Some(summer)) = (standard, summer)
        && let (Some(to_standard), Some(to_summer)) = (change(standard), change(summer))
    {
        let rules = format!(
            "<STD>{}<DST>{},{to_summer},{to_standard}",
            reversed(seconds(standard)?),
            reversed(seconds(summer)?),
        );
        return TimeZone::posix(&rules).ok();
    }
    let only = standard.or(summer).and_then(seconds)?;
    Offset::from_seconds(only).ok().map(TimeZone::fixed)
}

/// `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU` as `M3.5.0/2:00:00`, in the format of POSIX.
fn change(part: &Block) -> Option<String> {
    let rule = part.text("RRULE").to_uppercase();
    let value = |name: &str| {
        rule.split(';')
            .find_map(|it| it.split_once('=').filter(|(it, _)| *it == name))
            .map(|it| it.1)
    };
    let (start, _) = civil_time(&part.text("DTSTART"))?;
    let month = value("BYMONTH").map_or(Some(start.month()), |it| it.parse().ok())?;
    let by_day = value("BYDAY")?;
    let (week, day) = by_day.split_at_checked(by_day.len().checked_sub(2)?)?;
    let day = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"].iter().position(|it| *it == day)?;
    let week = if week.is_empty() {
        // The first Sunday after the 8th is the second one.
        let first: i8 = value("BYMONTHDAY")?.split(',').next()?.parse().ok()?;
        (first + 6) / 7
    } else {
        week.trim_start_matches('+').parse().ok()?
    };
    let week = if week < 0 { 5 } else { week };
    ((1..=12).contains(&month) && (1..=5).contains(&week))
        .then(|| format!("M{month}.{week}.{day}/{}", start.time().strftime("%H:%M:%S")))
}

/// The seconds of `+0130`.
fn offset(text: &str) -> Option<i32> {
    let text = text.trim();
    let (sign, digits) = match text.split_at_checked(1)? {
        ("-", digits) => (-1, digits),
        ("+", digits) => (1, digits),
        _ => return None,
    };
    let digits = digits.replace(':', "");
    let part = |at: usize| digits.get(at..at + 2).and_then(|it| it.parse::<i32>().ok());
    Some(sign * (part(0)? * 3600 + part(2)? * 60 + part(4).unwrap_or(0)))
}

/// POSIX counts what is missing to UTC.
fn reversed(seconds: i32) -> String {
    let (sign, left) = if seconds > 0 { ('-', seconds) } else { ('+', -seconds) };
    format!("{sign}{:02}:{:02}:{:02}", left / 3600, left / 60 % 60, left % 60)
}

/// `(UTC+01:00) Amsterdam, Berlin`, without a word about the summer.
fn in_name(id: &str) -> Option<TimeZone> {
    let start = id.find("UTC").or_else(|| id.find("GMT"))? + 3;
    let rest: String =
        id[start..].chars().take_while(|it| it.is_ascii_digit() || "+-:".contains(*it)).collect();
    if rest.is_empty() {
        return Some(TimeZone::UTC);
    }
    Offset::from_seconds(offset(&rest)?).ok().map(TimeZone::fixed)
}

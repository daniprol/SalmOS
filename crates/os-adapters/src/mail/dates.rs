//! Days of the calendar, as IMAP and a search write them, in milliseconds since 1970. All in UTC.

use os_core::Date;

const DAY: i64 = 24 * 60 * 60 * 1000;
const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// The start of a day such as `2026-01-31`. A month or a year alone is its first day.
pub fn read_day(text: &str) -> Option<u64> {
    let mut parts = text.split(['-', '/', '.']);
    let year = parts.next()?.parse::<i64>().ok().filter(|year| (1970..=9999).contains(year))?;
    let mut part = |most: i64| match parts.next() {
        Some(part) => part.parse::<i64>().ok().filter(|part| (1..=most).contains(part)),
        None => Some(1),
    };
    let (month, day) = (part(12)?, part(31)?);
    u64::try_from(Date::of(year, month, day).0 * DAY).ok()
}

/// Reads `17-Jul-1996 02:44:25 -0700`.
pub fn read_imap_time(text: &str) -> Option<u64> {
    let mut words = text.split_whitespace();
    let mut date = words.next()?.split('-');
    let day = date.next()?.parse::<i64>().ok()?;
    let month = date.next()?;
    let month = MONTHS.iter().position(|known| known.eq_ignore_ascii_case(month))? as i64 + 1;
    let year = date.next()?.parse::<i64>().ok().filter(|year| (0..=9999).contains(year))?;
    let mut time = words.next()?.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (time.next()??, time.next()??, time.next()??);
    let zone = words.next().unwrap_or("+0000").parse::<i64>().unwrap_or(0);
    let zone = zone / 100 * 60 + zone % 100;
    if [day, hour, minute, second].iter().any(|part| !(0..=61).contains(part)) {
        return None;
    }
    let minutes = hour * 60 + minute - zone;
    let ms = Date::of(year, month, day).0 * DAY + (minutes * 60 + second) * 1000;
    u64::try_from(ms).ok()
}

/// Writes `17-Jul-1996 09:44:25 +0000`.
pub fn write_imap_time(ms: u64) -> String {
    let ms = i64::try_from(ms).unwrap_or(0);
    let (year, month, day) = Date(ms.div_euclid(DAY)).parts();
    let seconds = ms.rem_euclid(DAY) / 1000;
    let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let month = MONTHS[(month - 1).rem_euclid(12) as usize];
    format!("{day:02}-{month}-{year:04} {hour:02}:{minute:02}:{second:02} +0000")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_times_are_read_and_written() {
        assert_eq!(read_day("1970-01-02"), Some(86_400_000));
        assert_eq!(read_day("2026"), read_day("2026-01-01"));
        for wrong in ["", "26-01-01", "2026-13-01", "yesterday", "2026-01-32"] {
            assert_eq!(read_day(wrong), None, "{wrong}");
        }
        let time = read_imap_time(" 1-Mar-2024 01:30:05 +0200").unwrap();
        assert_eq!(write_imap_time(time), "29-Feb-2024 23:30:05 +0000");
        assert_eq!(read_imap_time(&write_imap_time(time)), Some(time));
        assert_eq!(read_imap_time("99-Xxx"), None);
    }
}

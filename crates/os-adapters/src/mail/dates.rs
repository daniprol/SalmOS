//! Days of the calendar, as IMAP and a search write them, in milliseconds since 1970. All in UTC.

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
    u64::try_from(days_since_1970(year, month, day) * DAY).ok()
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
    let ms = days_since_1970(year, month, day) * DAY + (minutes * 60 + second) * 1000;
    u64::try_from(ms).ok()
}

/// Writes `17-Jul-1996 09:44:25 +0000`.
pub fn write_imap_time(ms: u64) -> String {
    let ms = i64::try_from(ms).unwrap_or(0);
    let (year, month, day) = day_of(ms.div_euclid(DAY));
    let seconds = ms.rem_euclid(DAY) / 1000;
    let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let month = MONTHS[(month - 1).rem_euclid(12) as usize];
    format!("{day:02}-{month}-{year:04} {hour:02}:{minute:02}:{second:02} +0000")
}

/// See <https://howardhinnant.github.io/date_algorithms.html>.
fn days_since_1970(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year = year.rem_euclid(400);
    let month = (month + 9) % 12;
    let day = (153 * month + 2) / 5 + day - 1;
    era * 146_097 + year * 365 + year / 4 - year / 100 + day - 719_468
}

fn day_of(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + i64::from(month <= 2), month, day)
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

//! The cities, and the time in them. `data/cities.txt` has one in each line, the largest first.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

const CITIES: &str = include_str!("../data/cities.txt");
const MINUTE_MS: i64 = 60_000;
/// The hours in which one can call somebody.
const AWAKE: std::ops::Range<i8> = 7..23;
/// The longest search for such hours, and its steps, in minutes.
const DAY: i64 = 24 * 60;
const STEP: i64 = 15;

#[derive(Debug, Clone, PartialEq)]
pub struct City {
    pub name: &'static str,
    pub country: &'static str,
    pub latitude: f64,
    pub longitude: f64,
    /// Thousands of people.
    pub people: f64,
    zone: &'static str,
}

/// Minutes from now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: i64,
    pub end: i64,
}

pub fn all() -> impl Iterator<Item = City> {
    CITIES.lines().filter_map(|line| {
        let mut fields = line.split('\t');
        Some(City {
            name: fields.next()?,
            country: fields.next()?,
            latitude: fields.next()?.parse().ok()?,
            longitude: fields.next()?.parse().ok()?,
            people: fields.next()?.parse().ok()?,
            zone: fields.next()?,
        })
    })
}

/// The cities whose name begins with these words, and then those that have them anywhere in it.
pub fn find(words: &str) -> Vec<City> {
    let words = words.trim().to_lowercase();
    if words.is_empty() {
        return Vec::new();
    }
    let fits = |city: &City| city.full_name().to_lowercase().contains(&words);
    let mut found: Vec<City> = all().filter(fits).collect();
    found.sort_by_key(|city| !city.name.to_lowercase().starts_with(&words));
    found.truncate(4);
    found
}

impl City {
    /// The one that is called `Tokyo, Japan`.
    pub fn named(full_name: &str) -> Option<City> {
        let (name, country) = full_name.rsplit_once(", ")?;
        all().find(|city| city.name == name && city.country == country)
    }

    pub fn full_name(&self) -> String {
        format!("{}, {}", self.name, self.country)
    }

    /// The clock and the calendar in this city.
    pub fn time(&self, at_ms: i64) -> ZonedDateTime {
        moment(at_ms).to_zoned_datetime(self.rules())
    }

    fn rules(&self) -> TimeZone {
        TimeZone::get(self.zone).unwrap_or(TimeZone::UTC)
    }
}

pub fn moment(at_ms: i64) -> Timestamp {
    Timestamp::from_millisecond(at_ms).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// `Tomorrow`, seen from another place.
pub fn day_word(there: Date, here: Date) -> &'static str {
    match there.cmp(&here) {
        std::cmp::Ordering::Less => "Yesterday",
        std::cmp::Ordering::Equal => "Today",
        std::cmp::Ordering::Greater => "Tomorrow",
    }
}

pub fn is_awake(time: &ZonedDateTime) -> bool {
    AWAKE.contains(&time.hour())
}

/// The longest time that begins within a day from now, and in which nobody sleeps in these cities.
pub fn awake(cities: &[City], now_ms: u64) -> Option<Span> {
    let first = first_quarter(now_ms);
    let fits = |minutes: i64| {
        let at_ms = now_ms as i64 + minutes * MINUTE_MS;
        !cities.is_empty() && cities.iter().all(|city| is_awake(&city.time(at_ms)))
    };
    let mut best: Option<Span> = None;
    let mut open: Option<i64> = None;
    // A span that begins within a day can end after it.
    for minutes in (first..=first + 2 * DAY).step_by(STEP as usize) {
        match (open, fits(minutes)) {
            (None, true) if minutes < DAY => open = Some(minutes),
            (Some(start), false) => {
                best = longer(best, Span { start, end: minutes });
                open = None;
            }
            (None, _) if minutes >= DAY => break,
            _ => {}
        }
    }
    best
}

fn longer(best: Option<Span>, span: Span) -> Option<Span> {
    let length = |span: &Span| span.end - span.start;
    best.filter(|best| length(best) >= length(&span)).or(Some(span))
}

/// How many minutes it is until the next quarter of an hour.
fn first_quarter(now_ms: u64) -> i64 {
    let minute = now_ms as i64 / MINUTE_MS;
    (-minute).rem_euclid(STEP)
}

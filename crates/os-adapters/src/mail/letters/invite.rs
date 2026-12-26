//! Invitations to meetings, as Google, Outlook and others send them (iTIP, RFC 5546).

use jiff::tz::TimeZone;
use os_core::mail::{Invite, Person};

use super::clean::{clean, clean_line, cut};
use super::ical::{Block, Line, read};
use super::sender::person;
use super::zones::{after, moment};

const MOST_GUESTS: usize = 500;
const DAY: u64 = 24 * 60 * 60 * 1000;

/// The calendar, and the event in it, if it is an invitation or takes one back. `method` is what the
/// letter says about the file.
pub fn find(file: &str, method: &str) -> Option<(Block, Block)> {
    let calendar = read(file);
    let events: Vec<&Block> = calendar.inner("VEVENT").collect();
    // One with a `RECURRENCE-ID` is only an exception in a series.
    let whole = events.iter().find(|it| it.line("RECURRENCE-ID").is_none());
    let event = (*whole.or(events.first())?).clone();
    let named = calendar.text("METHOD");
    let method = if named.trim().is_empty() { method.into() } else { named };
    let has_people = event.line("ORGANIZER").is_some() && event.line("ATTENDEE").is_some();
    let is_invitation = match method.trim().to_uppercase().as_str() {
        "REQUEST" | "CANCEL" => true,
        "" => has_people,
        _ => false,
    };
    is_invitation.then_some((calendar, event))
}

pub fn read_invite(file: &str, method: &str, here: &TimeZone) -> Option<Invite> {
    let (calendar, event) = find(file, method)?;
    let start = event.line("DTSTART")?;
    let starts = moment(start, &calendar, here)?;
    let end = event.line("DTEND").and_then(|it| moment(it, &calendar, here)).map(|it| it.ms);
    let duration = || after(start, &event.text("DURATION"), &calendar, here);
    let least = if starts.is_day { starts.ms + DAY } else { starts.ms };
    let ends_ms = end.or_else(duration).filter(|it| *it >= starts.ms).unwrap_or(least);
    let is_guest =
        |it: &&Line| !matches!(it.parameter("CUTYPE").to_uppercase().as_str(), "ROOM" | "RESOURCE");
    let place = ["LOCATION", "X-GOOGLE-CONFERENCE", "X-MICROSOFT-SKYPETEAMSMEETINGURL"];
    let place = place.iter().map(|it| clean_line(&event.text(it))).find(|it| !it.is_empty());
    let method = calendar.text("METHOD");
    let is_cancelled = |it: &str| it.trim().eq_ignore_ascii_case("CANCELLED");
    Some(Invite {
        title: cut(&clean_line(&event.text("SUMMARY")), 500).into(),
        place: cut(&place.unwrap_or_default(), 1000).into(),
        starts_ms: starts.ms,
        ends_ms,
        all_day: starts.is_day,
        repeats: cut(&clean(&event.text("RRULE")), 500).trim().into(),
        organizer: event.line("ORGANIZER").map(guest).unwrap_or_default(),
        guests: event.all("ATTENDEE").filter(is_guest).take(MOST_GUESTS).map(guest).collect(),
        cancelled: method.trim().eq_ignore_ascii_case("CANCEL")
            || is_cancelled(&event.text("STATUS")),
        answered: None,
    })
}

/// `ORGANIZER;CN=Ana:mailto:ana@a.example`
pub fn guest(line: &Line) -> Person {
    person(Some(line.parameter("CN")), Some(&address(line)))
}

pub fn address(line: &Line) -> String {
    let value = line.value.trim();
    let address = if super::links::starts_with(value, "mailto:") { &value[7..] } else { value };
    if address.contains('@') { address.into() } else { line.parameter("EMAIL").into() }
}

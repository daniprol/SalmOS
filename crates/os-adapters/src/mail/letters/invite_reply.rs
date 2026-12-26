//! The answer to an invitation, for the calendar of the organizer (iTIP, RFC 5546).

use os_core::mail::{Person, Reply};
use os_core::{OsError, fill, tr};

use super::clean::clean_line;
use super::ical::{Block, Line, folded};
use super::{body, invite, read};

pub struct InviteReply {
    pub organizer: Person,
    pub subject: String,
    pub text: String,
    pub calendar: String,
}

/// What a calendar needs to find the event again. All of it stays as it was.
const SAME: [&str; 6] = ["UID", "RECURRENCE-ID", "DTSTART", "DTEND", "DURATION", "SUMMARY"];

pub fn write(
    from: &Person,
    letter: &[u8],
    reply: Reply,
    at_ms: u64,
) -> Result<InviteReply, OsError> {
    let problem = |text: &str| OsError::Web(text.into());
    let calendars = body::parse(letter).map(|it| read::calendars(&it)).unwrap_or_default();
    let found = calendars.iter().find_map(|(file, method)| invite::find(file, method));
    let (calendar, event) =
        found.ok_or_else(|| problem(tr("There is no invitation in this letter")))?;
    let organizer = event.line("ORGANIZER");
    let (Some(organizer), Some(_)) = (organizer, event.line("UID")) else {
        return Err(problem(tr("This invitation doesn't say who gets the answer")));
    };
    let title = clean_line(&event.text("SUMMARY"));
    let name = if from.name.is_empty() { &from.address } else { &from.name };
    let (state, subject, text) = match reply {
        Reply::Yes => ("ACCEPTED", tr("Accepted: {title}"), tr("{name} is coming.")),
        Reply::Maybe => ("TENTATIVE", tr("Maybe: {title}"), tr("{name} is maybe coming.")),
        Reply::No => ("DECLINED", tr("Declined: {title}"), tr("{name} is not coming.")),
    };
    Ok(InviteReply {
        organizer: invite::guest(organizer),
        subject: fill(subject, &[("title", &title)]),
        text: fill(text, &[("name", name)]) + "\n",
        calendar: file(&calendar, &event, organizer, from, state, at_ms),
    })
}

fn file(
    calendar: &Block,
    event: &Block,
    organizer: &Line,
    from: &Person,
    state: &str,
    at_ms: u64,
) -> String {
    let mut lines: Vec<String> = ["BEGIN:VCALENDAR", "PRODID:-//SalmOS//Mail//EN", "VERSION:2.0"]
        .into_iter()
        .chain(["CALSCALE:GREGORIAN", "METHOD:REPLY"])
        .map(String::from)
        .collect();
    let same: Vec<&Line> = SAME.iter().filter_map(|it| event.line(it)).collect();
    // A time in a zone of the file means nothing without it.
    for zone in calendar.inner("VTIMEZONE") {
        if same.iter().any(|it| it.parameter("TZID") == zone.text("TZID")) {
            zone.write(&mut lines);
        }
    }
    lines.push("BEGIN:VEVENT".into());
    lines.extend(same.iter().map(|it| it.raw.clone()));
    lines.push(organizer.raw.clone());
    let sequence = event.text("SEQUENCE");
    let sequence = sequence.trim().parse::<u32>().unwrap_or(0);
    lines.push(format!("SEQUENCE:{sequence}"));
    lines.push(attendee(event, from, state));
    let now = jiff::Timestamp::from_millisecond(i64::try_from(at_ms).unwrap_or_default());
    lines.push(format!("DTSTAMP:{}", now.unwrap_or_default().strftime("%Y%m%dT%H%M%SZ")));
    lines.push("END:VEVENT".into());
    lines.push("END:VCALENDAR".into());
    folded(&lines)
}

/// The person as the invitation wrote them, or as they are now if it went to a list.
fn attendee(event: &Block, from: &Person, state: &str) -> String {
    let is_person = |it: &&Line| invite::address(it).eq_ignore_ascii_case(&from.address);
    let known = event.all("ATTENDEE").find(is_person);
    let address = known.map_or(format!("mailto:{}", from.address), |it| it.value.clone());
    let name = known.map(|it| it.parameter("CN")).filter(|it| !it.is_empty()).unwrap_or(&from.name);
    // Quotes are not allowed in a parameter at all.
    let name: String = clean_line(name).chars().filter(|it| *it != '"').collect();
    let name = if name.is_empty() { name } else { format!(";CN=\"{name}\"") };
    format!("ATTENDEE;PARTSTAT={state}{name}:{address}")
}

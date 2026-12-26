//! Invitations of Google and Outlook, and the answers to them.

use jiff::tz::TimeZone;
use os_core::mail::{Invite, Reply};

use super::super::invite::read_invite;
use super::super::write::answer_invite;
use super::*;

/// 4 January 2027, 9:30 in Madrid.
const START: u64 = 1_799_051_400_000;
const HOUR: u64 = 3_600_000;

fn event(lines: &str) -> Option<Invite> {
    let file = format!("BEGIN:VCALENDAR\nMETHOD:REQUEST\n{lines}\nEND:VCALENDAR");
    read_invite(&file, "", &TimeZone::get("Europe/Madrid").unwrap())
}

#[test]
fn an_invitation_from_google() {
    let read = read(GOOGLE_INVITE);
    let invite = read.letter.invite.unwrap();
    assert_eq!(
        invite,
        Invite {
            title: "Café semanal, con Ana".into(),
            place: "https://meet.example/abc-defg-hij".into(),
            starts_ms: START,
            ends_ms: START + HOUR / 2,
            all_day: false,
            repeats: "FREQ=WEEKLY;BYDAY=MO".into(),
            organizer: person("Iria Vidal", "iria@garden.example"),
            guests: vec![
                person("Iria Vidal", "iria@garden.example"),
                person("", "ana.diaz@gmail.example")
            ],
            cancelled: false,
            answered: None,
        }
    );
    // The same calendar in the text of the letter is no file.
    assert_eq!(read.letter.files.len(), 1);
    assert_eq!(read.text, "Café semanal\nLunes, 4 de enero de 2027");
}

#[test]
fn an_invitation_from_outlook() {
    let invite = read(OUTLOOK_INVITE).letter.invite.unwrap();
    // 14:00 in summer.
    assert_eq!((invite.starts_ms, invite.ends_ms), (1_814_443_200_000, 1_814_448_600_000));
    assert_eq!(
        (invite.title.as_str(), invite.place.as_str()),
        ("Quartalsplanung", "Microsoft Teams-Besprechung")
    );
    assert_eq!(invite.guests, [person("Klein, Marta", "Marta@firma.example")]);
}

#[test]
fn times_in_all_kinds_of_zones() {
    let start =
        |line: &str| event(&format!("BEGIN:VEVENT\n{line}\nEND:VEVENT")).map(|it| it.starts_ms);
    for line in [
        "DTSTART:20270104T083000Z",
        "DTSTART:20270104T093000",
        "DTSTART;TZID=Europe/Madrid:20270104T093000",
        "DTSTART;TZID=\"/mozilla.org/20050126_1/Europe/Berlin\":20270104T093000",
        "DTSTART;TZID=Romance Standard Time:20270104T093000",
        "DTSTART;TZID=India Standard Time:20270104T140000",
        "DTSTART;TZID=\"(UTC+01:00) Amsterdam, Berlin\":20270104T093000",
        "DTSTART;TZID=Nowhere:20270104T093000",
    ] {
        assert_eq!(start(line), Some(START), "{line}");
    }
    for line in ["DTSTART:20271304T093000", "DTSTART:tomorrow", "DTSTART:", "SUMMARY:x"] {
        assert_eq!(start(line), None, "{line}");
    }
}

#[test]
fn a_file_can_describe_its_own_zone() {
    let zone = "BEGIN:VTIMEZONE\nTZID:Custom\nBEGIN:STANDARD\nDTSTART:16010101T030000\nTZOFFSETFROM:-0400\n\
        TZOFFSETTO:-0500\nRRULE:FREQ=YEARLY;BYDAY=1SU;BYMONTH=11\nEND:STANDARD\nBEGIN:DAYLIGHT\n\
        DTSTART:16010101T020000\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\n\
        RRULE:FREQ=YEARLY;BYDAY=2SU;BYMONTH=3\nEND:DAYLIGHT\nEND:VTIMEZONE\n";
    let start = |zone: &str, day: &str| {
        let event = format!("{zone}BEGIN:VEVENT\nDTSTART;TZID=Custom:{day}T120000\nEND:VEVENT");
        super::super::zones::moment(
            &super::super::ical::read(&format!("BEGIN:VCALENDAR\n{event}"))
                .blocks
                .last()
                .unwrap()
                .lines[0],
            &super::super::ical::read(&format!("BEGIN:VCALENDAR\n{event}")),
            &TimeZone::UTC,
        )
        .unwrap()
        .ms
    };
    let noon = |day: &str| start("", day);
    assert_eq!(start(zone, "20270104") - noon("20270104"), 5 * HOUR);
    assert_eq!(start(zone, "20270704") - noon("20270704"), 4 * HOUR);
    let fixed = "BEGIN:VTIMEZONE\nTZID:Custom\nBEGIN:STANDARD\nTZOFFSETTO:+0530\nDTSTART:19700101T000000\n\
        END:STANDARD\nEND:VTIMEZONE\n";
    assert_eq!(noon("20270704") - start(fixed, "20270704"), 5 * HOUR + HOUR / 2);
}

#[test]
fn days_and_durations() {
    let days =
        event("BEGIN:VEVENT\nDTSTART;VALUE=DATE:20270104\nDTEND;VALUE=DATE:20270106\nEND:VEVENT")
            .unwrap();
    let midnight = START - 9 * HOUR - HOUR / 2;
    assert!(days.all_day);
    assert_eq!((days.starts_ms, days.ends_ms), (midnight, midnight + 48 * HOUR));
    let day = event("BEGIN:VEVENT\nDTSTART;VALUE=DATE:20270104\nEND:VEVENT").unwrap();
    assert_eq!(day.ends_ms, midnight + 24 * HOUR);
    let long =
        event("BEGIN:VEVENT\nDTSTART:20270104T083000Z\nDURATION:PT1H30M\nEND:VEVENT").unwrap();
    assert_eq!(long.ends_ms - long.starts_ms, HOUR * 3 / 2);
    let wrong = event("BEGIN:VEVENT\nDTSTART:20270104T083000Z\nDTEND:20260104T083000Z\nEND:VEVENT")
        .unwrap();
    assert_eq!(wrong.ends_ms, wrong.starts_ms);
}

#[test]
fn an_answer_is_no_invitation() {
    for method in ["REPLY", "PUBLISH", "COUNTER"] {
        let file = GOOGLE_INVITE.replace("METHOD:REQUEST", &format!("METHOD:{method}"));
        assert_eq!(read(&file).letter.invite, None, "{method}");
    }
    let cancelled = GOOGLE_INVITE.replace("METHOD:REQUEST", "METHOD:CANCEL");
    assert!(read(&cancelled).letter.invite.unwrap().cancelled);
}

#[test]
fn the_answer_goes_to_the_calendar_of_the_organizer() {
    let mut account = account();
    (account.address, account.name) = ("marta@firma.example".into(), "Marta".into());
    let answer =
        answer_invite(&account, &raw(OUTLOOK_INVITE), Reply::Maybe, START, "r1@firma.example");
    let answer = answer.unwrap();
    assert_eq!(answer.from, "marta@firma.example");
    assert_eq!(answer.to, ["jonas.weber@firma.example"]);
    let read = read_letter(&answer.raw);
    assert_eq!(read.letter.subject, "Maybe: Quartalsplanung");
    assert_eq!(
        (read.text.as_str(), &read.references[..]),
        ("Marta is maybe coming.", &["invite.7@firma.example".to_string()][..])
    );
    let message = super::super::body::parse(&answer.raw).unwrap();
    let calendars = super::super::read::calendars(&message);
    let [(file, method)] = calendars.as_slice() else { panic!("{calendars:?}") };
    assert_eq!(method, "REPLY");
    assert!(file.lines().all(|it| it.len() <= 75) && file.contains("\r\n"));
    let calendar = super::super::ical::read(file);
    assert_eq!(calendar.text("METHOD"), "REPLY");
    assert_eq!(calendar.inner("VTIMEZONE").count(), 1);
    let event = calendar.inner("VEVENT").next().unwrap();
    assert_eq!(event.text("UID"), "040000008200E00074C5B7101A82E008");
    assert_eq!(event.text("SEQUENCE"), "3");
    assert_eq!(event.text("DTSTAMP"), "20270104T083000Z");
    let again = "RECURRENCE-ID;TZID=W. Europe Standard Time:20270701T140000";
    assert_eq!(event.line("RECURRENCE-ID").unwrap().raw, again);
    let people: Vec<&str> = event.all("ATTENDEE").map(|it| it.raw.as_str()).collect();
    assert_eq!(
        people,
        ["ATTENDEE;PARTSTAT=TENTATIVE;CN=\"Klein, Marta\":MAILTO:Marta@firma.example"]
    );
    assert!(event.line("ORGANIZER").is_some());

    let none = answer_invite(&account, &raw(GMAIL), Reply::Yes, START, "r2@firma.example");
    assert_eq!(none.unwrap_err().to_string(), "There is no invitation in this letter");
}

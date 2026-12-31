//! Letters that come back when nobody answers.

use os_core::MailAction;
use os_core::mail::{Draft, MailChange, MailHint, MailNews, MailPlace, Reminder};

use super::imap_server::letter;
use super::*;

const DAY: u64 = 24 * 3_600_000;
const BEN: &str = "Ben <ben@b.example>";

impl Desk {
    /// Sends a letter to Ben that comes back after a week. Returns its conversation.
    fn send_and_wait(&self, draft: Draft) -> i64 {
        let subject = draft.subject.clone();
        let id = self.send(Draft { remind_ms: Some(NOW + 7 * DAY), ..draft }, NOW);
        self.until_told(|news| *news == MailNews::Sent { draft: id });
        self.imap.until(|state| state.folder("Sent").subjects().contains(&subject));
        self.thread(MailPlace::Sent, &subject)
    }

    /// Something from Ben that answers the last letter.
    fn ben_writes(&self, id: &str, folder: &str, days: u64, more: &str) {
        let sent = self.smtp.with(|state| state.letters.last().unwrap().2.clone());
        let named = sent.lines().find_map(|it| it.strip_prefix("Message-ID: ")).unwrap();
        let date = NOW + days * DAY;
        let head = format!("References: {named}\r\nDate: {date}\r\nX-Came: {date}\r\n{more}");
        let raw = letter(id, BEN, "Re: Offer", &head, "Yes");
        self.imap.with(|state| state.folder(folder).add(&raw, &[]));
    }

    fn reminder(&self, thread: i64) -> Option<Reminder> {
        self.letters(thread).iter().find_map(|letter| letter.reminder)
    }

    fn is_back(&self, thread: i64) -> bool {
        self.rows(MailPlace::Inbox).iter().any(|row| row.thread == thread)
    }
}

#[test]
fn a_letter_comes_back_when_nobody_answers() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), |_| {});
    let thread = desk.send_and_wait(desk.write("ben@b.example", "Offer"));
    let at_ms = NOW + 7 * DAY;
    assert_eq!(desk.reminder(thread), Some(Reminder { at_ms, is_back: false }));
    // Until then it is with all that comes back later.
    let row = desk.rows(MailPlace::Snoozed).remove(0);
    assert_eq!((row.thread, row.due_ms, row.hint), (thread, Some(at_ms), None));
    assert_eq!(desk.rows(MailPlace::Sent)[0].due_ms, None);
    assert!(!desk.is_back(thread));

    desk.turn_clock(7 * DAY);
    desk.until(|desk| desk.is_back(thread));
    let row = desk.rows(MailPlace::Inbox).remove(0);
    let own = desk.letters(thread)[0].id;
    assert_eq!(row.hint, Some(MailHint::Remind { letter: own }));
    assert_eq!((row.people[0].address.as_str(), row.at_ms), ("ben@b.example", at_ms));
    assert!(row.unread && desk.unread("INBOX") == 1);
    assert_eq!(desk.reminder(thread), Some(Reminder { at_ms, is_back: true }));
    assert_eq!(desk.rows(MailPlace::Snoozed), []);
    assert_eq!(desk.smtp.with(|state| state.letters.len()), 1, "nothing is sent on its own");
    assert!(!desk.told.lock().unwrap().iter().any(|it| matches!(it, MailNews::New { .. })));

    // The person sends the reminder. The conversation is out of the way again.
    let draft = desk.draft(MailAction::Answer { letter: own, all: true });
    let id = desk.send(Draft { to: "ben@b.example".into(), ..draft }, 0);
    desk.until_told(|news| *news == MailNews::Sent { draft: id });
    assert!(!desk.is_back(thread) && desk.reminder(thread).is_none());
    assert_eq!(desk.letters(thread).len(), 2);
}

#[test]
fn an_answer_ends_the_wait_and_a_machine_does_not() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), |_| {});
    let thread = desk.send_and_wait(desk.write("ben@b.example", "Offer"));
    desk.ben_writes("away@b", "INBOX", 1, "Auto-Submitted: auto-replied\r\n");
    desk.act(MailAction::Refresh);
    desk.until(|desk| desk.letters(thread).len() == 2);
    assert!(desk.reminder(thread).is_some(), "nobody has answered yet");
    // A rule on the server can put the answer into another folder.
    desk.ben_writes("answer@b", "Work", 3, "");
    desk.act(MailAction::Refresh);
    desk.until(|desk| desk.letters(thread).len() == 3);
    assert_eq!((desk.reminder(thread), desk.rows(MailPlace::Snoozed).len()), (None, 0));
}

/// The clock of this computer is some days ahead of the one of the server.
#[test]
fn an_answer_counts_when_the_clock_is_wrong() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), |_| {});
    desk.turn_clock(5 * DAY);
    let draft = Draft { remind_ms: Some(NOW + 9 * DAY), ..desk.write("ben@b.example", "Offer") };
    let id = desk.send(draft, NOW + 5 * DAY);
    desk.until_told(|news| *news == MailNews::Sent { draft: id });
    desk.imap.until(|state| state.folder("Sent").subjects().contains(&"Offer".to_string()));
    let thread = desk.thread(MailPlace::Sent, "Offer");
    assert!(desk.reminder(thread).is_some());
    desk.ben_writes("answer@b", "INBOX", 1, "");
    desk.act(MailAction::Refresh);
    desk.until(|desk| desk.letters(thread).len() == 2);
    assert_eq!(desk.reminder(thread), None);
}

/// The computer was off for a week, and the answer is only on the server.
#[test]
fn it_looks_for_an_answer_before_it_says_that_there_is_none() {
    let folder = tempfile::tempdir().unwrap();
    let first = desk(folder.path(), |_| {});
    let thread = first.send_and_wait(first.write("ben@b.example", "Offer"));
    first.ben_writes("answer@b", "INBOX", 3, "");
    let (imap, smtp, clock) = (first.imap.clone(), first.smtp.clone(), first.clock.clone());
    drop(first);
    clock.fetch_add(8 * DAY, Ordering::SeqCst);
    imap.with(|state| state.password = "another".into());
    let desk = open(folder.path(), imap, smtp);
    desk.clock.store(NOW + 8 * DAY, Ordering::SeqCst);
    desk.until(|desk| matches!(desk.state(), MailState::Refused { .. }));
    assert!(!desk.is_back(thread) && desk.reminder(thread).is_some(), "it doesn't know");
    desk.imap.with(|state| state.password = "secret".into());
    desk.act(MailAction::Refresh);
    desk.until(|desk| desk.letters(thread).len() == 2);
    assert_eq!(desk.reminder(thread), None);
    assert_eq!(desk.rows(MailPlace::Inbox)[0].hint, None);
}

#[test]
fn what_the_person_does_with_it_can_be_taken_back() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), |_| {});
    let thread = desk.send_and_wait(desk.write("ben@b.example", "Offer"));
    let waits = desk.reminder(thread);
    let undo = desk.change(thread, MailChange::StopWaiting).unwrap();
    assert_eq!((desk.reminder(thread), desk.rows(MailPlace::Snoozed).len()), (None, 0));
    desk.act(MailAction::Undo { change: undo });
    assert_eq!((desk.reminder(thread), desk.rows(MailPlace::Snoozed).len()), (waits, 1));

    desk.turn_clock(7 * DAY);
    desk.until(|desk| desk.is_back(thread));
    for change in [MailChange::Archive, MailChange::Snooze(NOW + 9 * DAY), MailChange::Trash] {
        let undo = desk.change_in(Some(MailPlace::Inbox), thread, change.clone()).unwrap();
        assert!(!desk.is_back(thread), "{change:?}");
        desk.act(MailAction::Undo { change: undo });
        assert!(desk.is_back(thread), "{change:?}");
    }
    desk.change(thread, MailChange::Snooze(NOW + 9 * DAY));
    assert_eq!(desk.rows(MailPlace::Snoozed)[0].due_ms, Some(NOW + 9 * DAY));
    desk.imap.with(|state| assert_eq!(state.folder("INBOX").subjects(), Vec::<String>::new()));
    desk.turn_clock(2 * DAY);
    desk.until(|desk| desk.is_back(thread));

    // Whoever throws the letter away doesn't want it back.
    desk.change(thread, MailChange::Trash);
    assert!(!desk.is_back(thread) && desk.rows(MailPlace::Snoozed).is_empty());
}

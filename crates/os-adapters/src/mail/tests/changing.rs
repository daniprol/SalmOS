//! What the person does with conversations, here and on the server.

use os_core::MailAction;
use os_core::mail::{MailChange, MailNews, MailPlace};

use super::imap_server::{ABILITIES, Server, letter};
use super::*;

const ANA: &str = "Ana <ana@a.example>";

fn a_letter(server: &Server) {
    server.with(|state| {
        state.folder("INBOX").add(&letter("1@a", ANA, "Lunch", "", "At one?"), &[]);
        state.folder("INBOX").add(&letter("2@a", ANA, "Other", "", "Two"), &["\\Seen"]);
    });
}

#[test]
fn reading_and_archiving_count_at_once_and_reach_the_server() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), a_letter);
    let thread = desk.thread(MailPlace::Inbox, "Lunch");
    desk.change(thread, MailChange::Read(true));
    let undo = desk.change(thread, MailChange::Archive);
    assert_eq!(desk.subjects(MailPlace::Inbox), ["Other"]);
    assert_eq!(desk.subjects(MailPlace::Archive), ["Lunch"]);
    desk.imap.until(|state| state.folder("Archive").subjects() == ["Lunch"]);
    assert!(desk.imap.with(|state| state.folder("Archive").letters[0].flags == ["\\Seen"]));
    // It is where it was, also after the server did it.
    desk.act(MailAction::Undo { change: undo.unwrap() });
    assert_eq!(desk.rows(MailPlace::Inbox).len(), 2);
    desk.imap.until(|state| state.folder("INBOX").letters.len() == 2);
    desk.act(MailAction::Refresh);
    desk.until_ready();
    assert_eq!(desk.rows(MailPlace::Archive), []);
    assert_eq!(desk.thread(MailPlace::Inbox, "Lunch"), thread);
    assert!(desk.problem(MailAction::Undo { change: undo.unwrap() }).contains("taken back"));
}

#[test]
fn a_server_that_knows_neither_move_nor_new_uids_works_too() {
    let folder = tempfile::tempdir().unwrap();
    let imap = Server::start("IMAP4rev1 AUTH=PLAIN", &[("INBOX", ""), ("Papelera", "")]);
    a_letter(&imap);
    let desk = open(folder.path(), imap, smtp_server::Server::start());
    let account = account(&desk.imap, &desk.smtp);
    desk.act(MailAction::AddAccount { account });
    desk.until_ready();
    let thread = desk.thread(MailPlace::Inbox, "Lunch");
    let undo = desk.change(thread, MailChange::Trash);
    desk.imap.until(|state| {
        state.folder("Papelera").subjects() == ["Lunch"]
            && state.folder("INBOX").subjects() == ["Other"]
    });
    desk.act(MailAction::Undo { change: undo.unwrap() });
    desk.imap.until(|state| {
        state.folder("Papelera").letters.is_empty() && state.folder("INBOX").letters.len() == 2
    });
    // There is no archive yet, so the first one makes it.
    desk.change(thread, MailChange::Archive);
    desk.imap
        .until(|state| state.folders.len() == 3 && state.folder("Archive").subjects() == ["Lunch"]);
}

#[test]
fn without_a_connection_everything_waits_in_order() {
    let folder = tempfile::tempdir().unwrap();
    let first = desk(folder.path(), a_letter);
    let (imap, smtp) = (first.imap.clone(), first.smtp.clone());
    drop(first);
    imap.with(|state| state.password = "another".into());
    let desk = open(folder.path(), imap, smtp);
    let thread = desk.thread(MailPlace::Inbox, "Lunch");
    let star = desk.change(thread, MailChange::Star(true));
    desk.change(thread, MailChange::Move(desk.folder("Work")));
    desk.change(thread, MailChange::Read(true));
    let other = desk.thread(MailPlace::Inbox, "Other");
    let undo = desk.change(other, MailChange::Trash);
    desk.act(MailAction::Undo { change: undo.unwrap() });
    desk.act(MailAction::Undo { change: star.unwrap() });
    desk.imap.with(|state| {
        state.password = "secret".into();
        state.commands.clear();
    });
    desk.act(MailAction::Refresh);
    desk.imap.until(|state| {
        let work = state.folder("Work");
        work.subjects() == ["Lunch"] && work.letters[0].flags == ["\\Seen"]
    });
    desk.until_ready();
    // What was taken back never got there.
    assert!(!desk.imap.with(|state| state.has("Trash\"") && state.has("UID MOVE 2")));
    assert!(!desk.imap.with(|state| state.has("\\Flagged")));
    assert_eq!(desk.subjects(MailPlace::Folder(desk.folder("Work"))), ["Lunch"]);
}

#[test]
fn spam_and_trash_are_apart_and_deleting_is_for_ever() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), a_letter);
    let thread = desk.thread(MailPlace::Inbox, "Lunch");
    let text = desk.problem(MailAction::Change {
        threads: vec![thread],
        change: MailChange::Delete,
        place: None,
        names: vec![],
    });
    assert!(text.contains("trash"), "{text}");
    desk.change(thread, MailChange::Spam);
    desk.imap.until(|state| state.folder("Junk").subjects() == ["Lunch"]);
    assert!(desk.imap.with(|state| state.has("+FLAGS.SILENT ($Junk)")));
    assert_eq!(desk.search(MailPlace::Inbox, "lunch"), []);
    assert_eq!(desk.search(MailPlace::Spam, "lunch").len(), 1);
    desk.change(thread, MailChange::Inbox);
    desk.imap.until(|state| state.folder("INBOX").letters.len() == 2);
    desk.change(thread, MailChange::Trash);
    assert_eq!(desk.change(thread, MailChange::Delete), None);
    assert_eq!(desk.rows(MailPlace::Trash), []);
    desk.imap.until(|state| state.folder("INBOX").letters.len() == 1);
    desk.imap.until(|state| state.has("UID EXPUNGE"));
    assert!(desk.imap.with(|state| state.folder("Trash").letters.is_empty()));
}

#[test]
fn a_snoozed_conversation_comes_back_unread_on_top() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), a_letter);
    let thread = desk.thread(MailPlace::Inbox, "Other");
    desk.change(thread, MailChange::Snooze(NOW + 3_600_000));
    assert_eq!(desk.subjects(MailPlace::Inbox), ["Lunch"]);
    let snoozed = desk.rows(MailPlace::Snoozed);
    assert_eq!(snoozed[0].due_ms, Some(NOW + 3_600_000));
    desk.turn_clock(3_600_000);
    let news = desk.until_told(|news| matches!(news, MailNews::New { .. }));
    assert!(matches!(news, MailNews::New { rows, .. } if rows[0].subject == "Other"));
    let rows = desk.rows(MailPlace::Inbox);
    assert_eq!((rows[0].thread, rows[0].unread, rows[0].due_ms), (thread, true, None));
    // On the server it was in the inbox all the time, and is unread there now too.
    desk.imap.until(|state| state.folder("INBOX").letters[1].flags.is_empty());
    assert!(!desk.imap.with(|state| state.has("MOVE")));
}

#[test]
fn a_change_that_the_server_refuses_is_not_true_here_either() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), a_letter);
    desk.imap.with(|state| state.refuse = Some("UID MOVE".into()));
    let thread = desk.thread(MailPlace::Inbox, "Lunch");
    desk.change(thread, MailChange::Archive);
    desk.until(|desk| desk.rows(MailPlace::Inbox).len() == 2);
    desk.until(|desk| desk.rows(MailPlace::Archive).is_empty());
}

#[test]
fn with_labels_a_letter_is_here_once_and_the_archive_is_all_mail() {
    let folder = tempfile::tempdir().unwrap();
    let folders = [
        ("INBOX", ""),
        ("[Gmail]", "\\Noselect"),
        ("[Gmail]/All Mail", "\\All"),
        ("[Gmail]/Trash", "\\Trash"),
        ("[Gmail]/Starred", "\\Flagged"),
        ("Family", ""),
    ];
    let imap = Server::start(ABILITIES, &folders);
    imap.with(|state| {
        for path in ["INBOX", "[Gmail]/All Mail", "[Gmail]/Starred", "Family"] {
            state.folder(path).add(&letter("1@a", ANA, "Lunch", "", "At one?"), &[]);
        }
        state.folder("[Gmail]/All Mail").add(&letter("2@a", ANA, "Old", "", "x"), &["\\Seen"]);
    });
    let desk = open(folder.path(), imap, smtp_server::Server::start());
    desk.act(MailAction::AddAccount { account: account(&desk.imap, &desk.smtp) });
    desk.until_ready();
    assert_eq!(desk.rows(MailPlace::All).len(), 2);
    assert_eq!(desk.subjects(MailPlace::Archive), ["Old"]);
    let thread = desk.thread(MailPlace::Inbox, "Lunch");
    assert_eq!(desk.letters(thread).len(), 1);
    let undo = desk.change(thread, MailChange::Trash);
    assert_eq!(desk.rows(MailPlace::All).len(), 1);
    assert_eq!(desk.rows(MailPlace::Folder(desk.folder("Family"))), []);
    desk.act(MailAction::Undo { change: undo.unwrap() });
    assert_eq!(desk.rows(MailPlace::Folder(desk.folder("Family"))).len(), 1);
    desk.change(thread, MailChange::Archive);
    // It has another number when the server had moved it already.
    let is_it = |it: &String| it.starts_with("UID MOVE") && it.ends_with("\"[Gmail]/All Mail\"");
    desk.imap.until(|state| state.commands.iter().any(is_it));
    assert_eq!(desk.rows(MailPlace::Archive).len(), 2);
}

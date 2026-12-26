//! Which letter is which: servers that number a folder anew, ids that are not unique, and letters that are
//! only marked as deleted.

use os_core::MailAction;
use os_core::mail::{LetterPart, MailChange, MailPlace};

use super::imap_server::{Server, letter};
use super::*;

const ANA: &str = "Ana <ana@a.example>";
/// Neither UIDPLUS, which tells the new numbers and clears single letters, nor CONDSTORE.
const OLD: &str = "IMAP4rev1 IDLE MOVE SPECIAL-USE AUTH=PLAIN";
const OLDER: &str = "IMAP4rev1 IDLE SPECIAL-USE AUTH=PLAIN";

/// A desk with a server that has only these abilities.
fn old_desk(folder: &Path, abilities: &str, prepare: impl FnOnce(&Server)) -> Desk {
    let imap = Server::start(abilities, &FOLDERS);
    prepare(&imap);
    let desk = open(folder, imap, smtp_server::Server::start());
    desk.act(MailAction::AddAccount { account: account(&desk.imap, &desk.smtp) });
    desk.until_ready();
    desk
}

/// The same letters change their numbers, so that the first one has the number of the second.
fn number_anew(server: &Server, path: &str) {
    server.with(|state| {
        let folder = state.folder(path);
        folder.validity += 1;
        folder.changes += 1;
        folder.letters.swap(0, 1);
        (folder.letters[0].uid, folder.letters[1].uid) = (1, 2);
    });
}

fn two_in_the_trash(server: &Server) {
    server.with(|state| {
        let trash = state.folder("Trash");
        trash.add(&letter("1@a", ANA, "Junk", "", "x"), &["\\Seen"]);
        trash.add(&letter("2@a", ANA, "Precious", "", "x"), &["\\Seen"]);
    });
}

#[test]
fn a_folder_that_was_numbered_anew_loses_the_right_letter() {
    let folder = tempfile::tempdir().unwrap();
    let first = desk(folder.path(), two_in_the_trash);
    let (imap, smtp) = (first.imap.clone(), first.smtp.clone());
    drop(first);
    imap.with(|state| state.password = "another".into());
    let desk = open(folder.path(), imap, smtp);
    desk.change(desk.thread(MailPlace::Trash, "Junk"), MailChange::Delete);
    number_anew(&desk.imap, "Trash");
    desk.imap.with(|state| state.password = "secret".into());
    desk.act(MailAction::Refresh);
    desk.imap.until(|state| state.folder("Trash").letters.len() == 1);
    assert_eq!(desk.imap.with(|state| state.folder("Trash").subjects()), ["Precious"]);
}

#[test]
fn a_letter_gets_its_own_text_after_new_numbers() {
    let folder = tempfile::tempdir().unwrap();
    let imap = Server::start(OLD, &FOLDERS);
    imap.with(|state| {
        for (id, subject) in [("1@a", "One"), ("2@a", "Two")] {
            let raw = letter(id, ANA, subject, "", &format!("text of {subject}"));
            state.folder("Work").add(&raw, &["\\Seen"]);
        }
    });
    let desk = open(folder.path(), imap, smtp_server::Server::start());
    let account = MailAccount { days: 1, ..account(&desk.imap, &desk.smtp) };
    desk.act(MailAction::AddAccount { account });
    desk.until_ready();
    // The server ends all connections before it does this.
    desk.imap.with(|state| state.cut_at = Some("SELECT".into()));
    desk.act(MailAction::Refresh);
    desk.imap.until(|state| state.cut_at.is_none());
    number_anew(&desk.imap, "Work");
    let place = MailPlace::Folder(desk.folder("Work"));
    let letters = desk.letters(desk.thread(place, "One"));
    let LetterPart::Paragraph { words } = &letters[0].parts[0] else { panic!() };
    assert_eq!(words[0].text, "text of One");
}

/// Moved to the trash, and deleted there before the server tells the new number.
#[test]
fn a_short_id_takes_only_its_own_letter() {
    let folder = tempfile::tempdir().unwrap();
    let desk = old_desk(folder.path(), OLD, |server| {
        server.with(|state| {
            state.folder("INBOX").add(&letter("e", ANA, "Evil", "", "x"), &[]);
            let trash = state.folder("Trash");
            trash.add(&letter("precious@a", ANA, "Precious", "", "x"), &[]);
            // It even pretends to be the other one.
            trash.add(&letter("e", ANA, "Other", "", "x"), &[]);
        });
    });
    let thread = desk.thread(MailPlace::Inbox, "Evil");
    desk.change(thread, MailChange::Trash);
    desk.change_in(Some(MailPlace::Trash), thread, MailChange::Delete);
    desk.imap.until(|state| state.has("EXPUNGE") && state.folder("Trash").letters.len() < 3);
    assert_eq!(desk.imap.with(|state| state.folder("Trash").subjects()), ["Precious", "Other"]);
}

#[test]
fn of_two_copies_only_one_is_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let desk = old_desk(folder.path(), OLD, |server| {
        server.with(|state| {
            for path in ["INBOX", "Trash"] {
                state.folder(path).add(&letter("1@a", ANA, "Twice", "", "x"), &[]);
            }
        });
    });
    let thread = desk.thread(MailPlace::Inbox, "Twice");
    desk.change_in(Some(MailPlace::Inbox), thread, MailChange::Trash);
    desk.imap.until(|state| state.folder("Trash").letters.len() == 2);
    desk.change_in(Some(MailPlace::Trash), thread, MailChange::Delete);
    desk.imap.until(|state| state.has("EXPUNGE") && state.folder("Trash").letters.len() < 2);
    assert_eq!(desk.imap.with(|state| state.folder("Trash").letters.len()), 1);
}

#[test]
fn two_letters_with_one_id_are_both_here() {
    let folder = tempfile::tempdir().unwrap();
    let raw = |subject: &str| letter("1@a", ANA, subject, "", subject);
    let desk = desk(folder.path(), |server| {
        server.with(|state| {
            state.folder("INBOX").add(&raw("Scan of Monday"), &["\\Seen"]);
            // The same letter in two folders is still one.
            state.folder("Work").add(&raw("Scan of Monday"), &["\\Seen"]);
        });
    });
    desk.imap.with(|state| state.folder("INBOX").add(&raw("Scan of Tuesday"), &[]));
    desk.act(MailAction::Refresh);
    desk.until(|desk| desk.search(MailPlace::All, "tuesday").len() == 1);
    assert_eq!(desk.rows(MailPlace::All).iter().map(|row| row.letters).sum::<usize>(), 2);
    let thread = desk.thread(MailPlace::Inbox, "Scan of Tuesday");
    desk.change(thread, MailChange::Move(desk.folder("Work")));
    let both = ["Scan of Monday", "Scan of Tuesday"];
    desk.imap.until(|state| state.folder("Work").subjects() == both);
    desk.act(MailAction::Refresh);
    desk.until_ready();
    assert_eq!(desk.rows(MailPlace::All).iter().map(|row| row.letters).sum::<usize>(), 2);
    // A mailing list changes the subject. That is another letter, but the same conversation.
    let list = letter("1@a", ANA, "[Scans] Scan of Monday", "", "x");
    desk.imap.with(|state| state.folder("INBOX").add(&list, &[]));
    desk.until(|desk| desk.rows(MailPlace::Inbox).iter().any(|row| row.letters == 2));
}

#[test]
fn what_others_marked_as_deleted_stays_on_the_server() {
    let folder = tempfile::tempdir().unwrap();
    let desk = old_desk(folder.path(), OLDER, |server| {
        server.with(|state| {
            let inbox = state.folder("INBOX");
            inbox.add(&letter("1@a", ANA, "Marked elsewhere", "", "x"), &["\\Deleted"]);
            inbox.add(&letter("2@a", ANA, "Mine", "", "x"), &[]);
            inbox.add(&letter("3@a", ANA, "Last", "", "x"), &[]);
        });
    });
    assert_eq!(desk.rows(MailPlace::Inbox).len(), 2);
    let thread = desk.thread(MailPlace::Inbox, "Mine");
    desk.change(thread, MailChange::Move(desk.folder("Work")));
    let is_marked = |state: &mut imap_server::State| {
        state.folder("INBOX").letters.iter().any(|it| it.uid == 2 && it.flags == ["\\Deleted"])
    };
    desk.imap.until(is_marked);
    // It is marked there, so it is not shown again.
    desk.act(MailAction::Refresh);
    desk.imap.until(|state| state.folder("Work").subjects() == ["Mine"]);
    // Another program marks one that is here. Nothing else tells it.
    desk.imap.with(|state| state.folder("INBOX").letters[2].flags = vec!["\\Deleted".into()]);
    desk.act(MailAction::Refresh);
    desk.until(|desk| desk.rows(MailPlace::Inbox).is_empty());
    assert_eq!(desk.subjects(MailPlace::Folder(desk.folder("Work"))), ["Mine"]);
    assert_eq!(desk.imap.with(|state| state.folder("INBOX").letters.len()), 3);
    assert!(!desk.imap.with(|state| state.commands.iter().any(|it| it == "EXPUNGE")));
}

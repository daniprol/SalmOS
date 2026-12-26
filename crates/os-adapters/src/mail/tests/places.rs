//! Conversations with letters in several places: what the person sees in a list is what they change.

use os_core::MailAction;
use os_core::mail::{MailChange, MailPlace};

use super::imap_server::letter;
use super::*;

const ANA: &str = "Ana <ana@a.example>";

/// The first letter is in the inbox, and the answer to it in another folder.
fn torn(folder: &Path, other: &str) -> Desk {
    desk(folder, |server| {
        server.with(|state| {
            let first = letter("1@a", ANA, "Lunch", "", "x");
            state.folder("INBOX").add(&first, &["\\Seen"]);
            let second = letter("2@a", ANA, "Re: Lunch", "References: <1@a>\r\n", "Important");
            state.folder(other).add(&second, &[]);
        });
    })
}

fn on_the_server(desk: &Desk, path: &str) -> Vec<String> {
    desk.imap.with(|state| state.folder(path).subjects())
}

#[test]
fn a_letter_in_spam_comes_back_also_when_its_conversation_is_in_the_inbox() {
    for (path, place) in [("Junk", MailPlace::Spam), ("Trash", MailPlace::Trash)] {
        let folder = tempfile::tempdir().unwrap();
        let desk = torn(folder.path(), path);
        let thread = desk.rows(place)[0].thread;
        let undo = desk.change_in(Some(place), thread, MailChange::Inbox);
        assert_eq!(desk.rows(place), []);
        assert_eq!(desk.rows(MailPlace::Inbox)[0].letters, 2);
        desk.imap.until(|state| state.folder("INBOX").letters.len() == 2);
        desk.act(MailAction::Undo { change: undo.unwrap() });
        assert_eq!(desk.rows(place).len(), 1);
    }
}

#[test]
fn moving_from_the_trash_moves_what_is_in_the_trash() {
    let folder = tempfile::tempdir().unwrap();
    let desk = torn(folder.path(), "Trash");
    let thread = desk.rows(MailPlace::Trash)[0].thread;
    let work = desk.folder("Work");
    desk.change_in(Some(MailPlace::Trash), thread, MailChange::Move(work));
    desk.imap.until(|state| state.folder("Work").subjects() == ["Re: Lunch"]);
    assert_eq!(on_the_server(&desk, "INBOX"), ["Lunch"]);
    // From a folder, only what is there goes on.
    let archive = MailChange::Move(desk.folder("Archive"));
    desk.change_in(Some(MailPlace::Folder(work)), thread, archive);
    desk.imap.until(|state| state.folder("Archive").subjects() == ["Re: Lunch"]);
    assert_eq!(on_the_server(&desk, "INBOX"), ["Lunch"]);
}

#[test]
fn what_is_done_in_spam_leaves_the_rest_of_the_conversation_alone() {
    let folder = tempfile::tempdir().unwrap();
    let desk = torn(folder.path(), "Junk");
    let thread = desk.rows(MailPlace::Spam)[0].thread;
    desk.change_in(Some(MailPlace::Spam), thread, MailChange::Read(true));
    desk.change_in(Some(MailPlace::Spam), thread, MailChange::Trash);
    assert_eq!(desk.rows(MailPlace::Spam), []);
    assert!(!desk.rows(MailPlace::Trash)[0].unread);
    assert_eq!(desk.subjects(MailPlace::Inbox), ["Lunch"]);
    desk.change_in(Some(MailPlace::Trash), thread, MailChange::Delete);
    assert_eq!((desk.rows(MailPlace::Trash).len(), desk.rows(MailPlace::All).len()), (0, 1));
    // The other way around too: in the inbox nobody sees what is in spam.
    let folder = tempfile::tempdir().unwrap();
    let desk = torn(folder.path(), "Junk");
    desk.change_in(Some(MailPlace::Inbox), thread, MailChange::Trash);
    assert_eq!((desk.rows(MailPlace::Spam).len(), desk.rows(MailPlace::Trash).len()), (1, 1));
}

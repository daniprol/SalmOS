//! What comes from the server.

use os_core::mail::{LetterPart, MailHint, MailNews, MailPlace, MailState};
use os_core::{MailAction, MailAnswer};

use super::imap_server::{ABILITIES, Server, letter};
use super::*;

const ANA: &str = "Ana <ana@a.example>";
const BEN: &str = "Ben <ben@b.example>";

fn two_letters(server: &Server) {
    server.with(|state| {
        let inbox = state.folder("INBOX");
        inbox.add(&letter("1@a", ANA, "Lunch", "", "At one?"), &["\\Seen"]);
        inbox.add(&letter("2@b", BEN, "Re: Lunch", "References: <1@a>\r\n", "Fine"), &[]);
        inbox.add(&letter("3@a", ANA, "Invoice", "X-File: a.pdf\r\n", "Please pay"), &[]);
    });
}

#[test]
fn the_first_look_brings_all_letters_as_conversations_and_is_no_news() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), two_letters);
    let rows = desk.rows(MailPlace::Inbox);
    assert_eq!(rows.len(), 2);
    let lunch = rows.iter().find(|row| row.subject == "Lunch").unwrap();
    let people: Vec<_> = lunch.people.iter().map(|person| person.name.as_str()).collect();
    assert_eq!((people.as_slice(), lunch.letters), (["Ana", "Ben"].as_slice(), 2));
    assert!(lunch.unread && !lunch.has_files);
    assert_eq!(lunch.start, "Fine");
    assert_eq!(desk.unread("INBOX"), 2);
    let letters = desk.letters(lunch.thread);
    assert_eq!((letters[0].unread, letters[1].unread), (false, true));
    let told = desk.told.lock().unwrap();
    assert!(!told.iter().any(|news| matches!(news, MailNews::New { .. })), "{told:?}");
    assert!(told.contains(&MailNews::Changed));
    // Letters are read without telling it to the server.
    assert!(!desk.imap.with(|state| state.has("BODY[]") || state.has("UID STORE")));
}

#[test]
fn a_new_letter_comes_at_once_and_is_news() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), two_letters);
    desk.imap.until(|state| state.has("IDLE"));
    let code = letter("4@b", BEN, "Your code", "X-Code: 123456\r\n", "It is 123456");
    desk.imap.with(|state| state.folder("INBOX").add(&code, &[]));
    let news = desk.until_told(|news| matches!(news, MailNews::New { .. }));
    let MailNews::New { count: 1, rows } = news else { panic!("{news:?}") };
    assert_eq!((rows[0].subject.as_str(), rows[0].start.as_str()), ("Your code", "It is 123456"));
    // It is from three days ago, so the code is of no use anymore.
    assert_eq!(rows[0].hint, None);
    // A letter that the person moved to the inbox somewhere else is not new.
    let known = letter("4@b", BEN, "Your code", "", "");
    desk.imap.with(|state| state.folder("Junk").add(&letter("5@b", BEN, "Win", "", ""), &[]));
    desk.imap.with(|state| state.folder("Work").add(&known, &[]));
    desk.act(MailAction::Refresh);
    desk.until(|desk| desk.rows(MailPlace::Spam).len() == 1);
    let told = desk.told.lock().unwrap();
    let count = told.iter().filter(|news| matches!(news, MailNews::New { .. })).count();
    assert_eq!(count, 1);
}

#[test]
fn a_code_is_a_hint_for_a_quarter_of_an_hour() {
    let folder = tempfile::tempdir().unwrap();
    let head = format!("Date: {NOW}\r\nX-Code: 99\r\n");
    let desk = desk(folder.path(), |server| {
        // The server got it later than it was written.
        let raw = letter("1@a", ANA, "Code", &head, "x");
        server.with(|state| state.folder("INBOX").add(&raw, &[]));
    });
    desk.clock.store(1_784_282_400_000 + 60_000, std::sync::atomic::Ordering::SeqCst);
    let hint = || desk.rows(MailPlace::Inbox)[0].hint.clone();
    assert_eq!(hint(), Some(MailHint::Code { code: "99".into() }));
    desk.clock.fetch_add(15 * 60_000, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(hint(), None);
    let thread = desk.rows(MailPlace::Inbox)[0].thread;
    let action = Some(os_core::mail::HintAction::Reply);
    desk.act(MailAction::KeepHint { thread, action });
    let reply = os_core::mail::HintAction::Reply;
    assert_eq!(hint(), Some(MailHint::Suggested { action: reply }));
}

#[test]
fn what_changed_elsewhere_changes_here() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), two_letters);
    desk.imap.with(|state| {
        let inbox = state.folder("INBOX");
        inbox.letters[2].flags = vec!["\\Seen".into(), "\\Flagged".into()];
        inbox.letters.remove(1);
        inbox.changes += 2;
    });
    desk.act(MailAction::Refresh);
    desk.until(|desk| desk.subjects(MailPlace::Starred) == ["Invoice"]);
    desk.until(|desk| desk.unread("INBOX") == 0);
    let lunch = desk.thread(MailPlace::Inbox, "Lunch");
    assert_eq!(desk.letters(lunch).len(), 1);
}

#[test]
fn new_numbers_for_a_folder_load_nothing_twice() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), two_letters);
    let invoice = desk.thread(MailPlace::Inbox, "Invoice");
    let before = desk.imap.with(|state| {
        let inbox = state.folder("INBOX");
        inbox.validity = 8;
        inbox.next = 104;
        for letter in &mut inbox.letters {
            letter.uid += 100;
        }
        // One of them is gone.
        inbox.letters.remove(0);
        inbox.changes += 1;
        state.commands.iter().filter(|command| command.contains("BODY.PEEK[]")).count()
    });
    desk.act(MailAction::Refresh);
    desk.until(|desk| {
        desk.rows(MailPlace::Inbox).iter().find(|row| row.subject == "Re: Lunch").is_some()
    });
    assert_eq!(desk.thread(MailPlace::Inbox, "Invoice"), invoice);
    desk.change(invoice, os_core::mail::MailChange::Star(true));
    desk.imap.until(|state| state.has("UID STORE 103 +FLAGS.SILENT (\\Flagged)"));
    let whole = |state: &mut super::imap_server::State| {
        state.commands.iter().filter(|command| command.contains("BODY.PEEK[]")).count()
    };
    assert_eq!(desk.imap.with(whole), before);
}

#[test]
fn a_connection_that_breaks_in_the_middle_goes_on_where_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), |server| {
        two_letters(server);
        server.with(|state| state.cut_at = Some("BODY.PEEK[]".into()));
    });
    assert_eq!(desk.rows(MailPlace::Inbox).len(), 2);
    desk.until(|desk| desk.search(MailPlace::All, "\"please pay\"").len() == 1);
}

#[test]
fn old_letters_get_their_text_when_somebody_opens_them() {
    let folder = tempfile::tempdir().unwrap();
    let imap = Server::start(ABILITIES, &FOLDERS);
    two_letters(&imap);
    let desk = open(folder.path(), imap, smtp_server::Server::start());
    let account = MailAccount { days: 1, ..account(&desk.imap, &desk.smtp) };
    desk.act(MailAction::AddAccount { account });
    desk.until_ready();
    let row = desk.rows(MailPlace::Inbox).into_iter().find(|row| row.subject == "Invoice").unwrap();
    assert_eq!(row.start, "");
    assert!(!desk.imap.with(|state| state.has("BODY.PEEK[]")));
    let letters = desk.letters(row.thread);
    assert!(
        matches!(&letters[0].parts[0], LetterPart::Paragraph { words } if words[0].text == "Please pay")
    );
    assert_eq!((desk.mail.file)(letters[0].id, 0).unwrap().name, "a.pdf");
    let count = desk.imap.with(|state| {
        state.commands.iter().filter(|command| command.contains("BODY.PEEK[]")).count()
    });
    assert_eq!(count, 1);
}

#[test]
fn a_wrong_password_needs_the_person_and_is_never_repeated() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), two_letters);
    let account = account(&desk.imap, &desk.smtp);
    desk.keys.keep(&mail_key("me"), "secret-wrong").unwrap();
    let problem = desk.problem(MailAction::AddAccount { account });
    assert!(problem.contains("Check the address and the password"), "{problem}");
    assert!(!problem.contains("secret"), "{problem}");
    desk.act(MailAction::RemoveAccount { account: "me".into() });
    assert_eq!(desk.keys.names().unwrap(), Vec::<String>::new());
    assert_eq!(desk.rows(MailPlace::Inbox), []);
    assert_eq!(
        desk.act(MailAction::Accounts),
        MailAnswer::Accounts { accounts: Vec::new(), not_sent: 0 }
    );
    let bytes = std::fs::read(folder.path().join("mail.db")).unwrap();
    assert!(!bytes.windows(7).any(|part| part == b"Invoice"));
}

#[test]
fn a_restart_shows_everything_without_a_server() {
    let folder = tempfile::tempdir().unwrap();
    let first = desk(folder.path(), two_letters);
    let (imap, smtp) = (first.imap.clone(), first.smtp.clone());
    drop(first);
    imap.with(|state| state.password = "another".into());
    let desk = open(folder.path(), imap, smtp);
    assert_eq!(desk.rows(MailPlace::Inbox).len(), 2);
    desk.until(|desk| matches!(desk.state(), MailState::Refused { .. }));
    #[cfg(unix)]
    for name in ["mail.db", "mail.db-wal", "mail.db-shm"] {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(folder.path().join(name)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{name}");
    }
}

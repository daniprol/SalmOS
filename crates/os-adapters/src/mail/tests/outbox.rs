//! Letters on their way: what the person does in the meantime, what the server says no to, and the end of
//! SalmOS.

use os_core::mail::{Draft, MailNews, MailPlace, Reply};
use os_core::{MailAction, MailAnswer};

use super::imap_server::letter;
use super::*;
use crate::mail::engine::Engine;
use crate::mail::store::{Store, accounts, run};

const DAY: u64 = 24 * 3_600_000;

impl Desk {
    fn not_sent(&self) -> usize {
        match self.act(MailAction::Accounts) {
            MailAnswer::Accounts { not_sent, .. } => not_sent,
            other => panic!("{other:?}"),
        }
    }

    /// The subjects of all letters that somebody got.
    fn sent(&self) -> Vec<String> {
        subjects(&self.smtp)
    }
}

fn subjects(smtp: &smtp_server::Server) -> Vec<String> {
    let subject =
        |text: &str| text.lines().find_map(|it| it.strip_prefix("Subject: ").map(String::from));
    smtp.with(|state| state.letters.iter().filter_map(|(_, _, text)| subject(text)).collect())
}

/// The outbox connects while the person takes the letter back, changes it, and sends it tomorrow.
#[test]
fn an_older_version_never_leaves() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), |_| {});
    let (came, go) = desk.smtp.hold();
    let id = desk.send(desk.write("ben@b.example", "Old"), NOW);
    came.recv().unwrap();
    let draft = desk.draft(MailAction::Unsend { draft: id });
    desk.send(Draft { subject: "New".into(), ..draft }, NOW + DAY);
    go.send(()).unwrap();
    // This one goes after it.
    let other = desk.send(desk.write("ben@b.example", "Other"), NOW);
    desk.until_told(|news| *news == MailNews::Sent { draft: other });
    assert_eq!(desk.sent(), ["Other"]);
    assert_eq!(desk.subjects(MailPlace::Outbox), ["New"]);
    // The same when the server says no to the old one.
    let (came, go) = desk.smtp.hold();
    let id = desk.send(desk.write("nobody@b.example", "Old"), NOW);
    came.recv().unwrap();
    let no = ("nobody@b.example".to_string(), "550 no such user");
    desk.smtp.with(|state| state.refuse = Some(no));
    let draft = desk.draft(MailAction::Unsend { draft: id });
    desk.send(Draft { to: "ben@b.example".into(), ..draft }, NOW + DAY);
    go.send(()).unwrap();
    let last = desk.send(desk.write("ben@b.example", "Last"), NOW);
    desk.until_told(|news| *news == MailNews::Sent { draft: last });
    assert_eq!((desk.rows(MailPlace::Outbox).len(), desk.not_sent()), (2, 0));
}

#[test]
fn without_a_folder_for_it_a_sent_letter_makes_one() {
    let folder = tempfile::tempdir().unwrap();
    let imap = Server::start(ABILITIES, &[("INBOX", "")]);
    let desk = open(folder.path(), imap, smtp_server::Server::start());
    desk.act(MailAction::AddAccount { account: account(&desk.imap, &desk.smtp) });
    desk.until_ready();
    desk.send(desk.write("ben@b.example", "Hi"), NOW);
    desk.until_told(|news| matches!(news, MailNews::Sent { .. }));
    assert_eq!(desk.subjects(MailPlace::Sent), ["Hi"]);
    let has_it = |state: &mut imap_server::State| {
        state.folders.len() == 2 && state.folder("Sent").subjects() == ["Hi"]
    };
    desk.imap.until(has_it);
}

/// The first letter can leave before anybody knows the folders of the server.
#[test]
fn a_folder_that_the_server_has_already_is_not_made() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("mail.db")).unwrap();
    let imap = Server::start(ABILITIES, &[("INBOX", ""), ("Gesendet", "\\Sent")]);
    let smtp = smtp_server::Server::start();
    store.write(|db| accounts::put(db, &account(&imap, &smtp))).unwrap();
    drop(store);
    imap.with(|state| state.password = "another".into());
    let desk = open(folder.path(), imap, smtp);
    desk.send(desk.write("ben@b.example", "Hi"), NOW);
    desk.until_told(|news| matches!(news, MailNews::Sent { .. }));
    assert_eq!(desk.subjects(MailPlace::Sent), ["Hi"]);
    desk.imap.with(|state| state.password = "secret".into());
    desk.act(MailAction::Refresh);
    desk.imap.until(|state| state.folder("Gesendet").subjects() == ["Hi"]);
    desk.until_ready();
    assert_eq!(desk.subjects(MailPlace::Sent), ["Hi"]);
    assert_eq!(desk.imap.with(|state| state.folders.len()), 2);
}

#[test]
fn a_letter_that_came_back_is_marked_until_somebody_changes_it() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), |_| {});
    let nobody = "nobody@b.example".to_string();
    desk.smtp.with(|state| state.refuse = Some((nobody, "550 no such user")));
    assert_eq!(desk.not_sent(), 0);
    let id = desk.send(desk.write("nobody@b.example", "Hi"), NOW);
    desk.until_told(|news| matches!(news, MailNews::NotSent { .. }));
    let told = || {
        let told = desk.told.lock().unwrap();
        told.iter().filter(|news| **news == MailNews::Accounts).count()
    };
    desk.until(|desk| desk.not_sent() == 1);
    let problem = desk.rows(MailPlace::Drafts)[0].problem.clone();
    assert!(problem.contains("no such user"), "{problem}");
    // Opening and closing it changes nothing.
    let draft = desk.draft(MailAction::OpenDraft { draft: id });
    let draft = desk.draft(MailAction::KeepDraft { draft });
    assert_eq!((draft.problem.as_str(), desk.not_sent()), (problem.as_str(), 1));
    desk.act(MailAction::Refresh);
    desk.until_ready();
    let before = told();
    let draft = Draft { to: "ben@b.example".into(), ..draft };
    assert_eq!(desk.draft(MailAction::KeepDraft { draft }).problem, "");
    assert_eq!((desk.rows(MailPlace::Drafts)[0].problem.as_str(), desk.not_sent()), ("", 0));
    desk.until(|_| told() > before);
}

#[test]
fn a_letter_that_is_tried_again_says_why() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), |_| {});
    desk.smtp.with(|state| state.is_closed = true);
    let id = desk.send(desk.write("ben@b.example", "Hi"), NOW);
    desk.until(|desk| !desk.rows(MailPlace::Outbox)[0].problem.is_empty());
    assert_eq!(desk.not_sent(), 0);
    let draft = desk.draft(MailAction::Unsend { draft: id });
    assert_eq!((desk.rows(MailPlace::Drafts)[0].problem.as_str(), desk.not_sent()), ("", 0));
    desk.send(draft, NOW + DAY);
    assert_eq!(desk.rows(MailPlace::Outbox)[0].problem, "");
}

#[test]
fn an_answer_to_an_invitation_that_was_interrupted_can_be_given_again() {
    let folder = tempfile::tempdir().unwrap();
    let raw = letter("1@a", "Ana <ana@a.example>", "Lunch", "X-Invite: Lunch\r\n", "At one?");
    let first = desk(folder.path(), |server| {
        server.with(|state| state.folder("INBOX").add(&raw, &[]));
    });
    let thread = first.thread(MailPlace::Inbox, "Lunch");
    first.smtp.with(|state| state.is_closed = true);
    let letter = first.letters(thread)[0].id;
    first.act(MailAction::AnswerInvite { letter, reply: Reply::Yes });
    first.until(|desk| !desk.rows(MailPlace::Outbox)[0].problem.is_empty());
    let (imap, smtp) = (first.imap.clone(), first.smtp.clone());
    drop(first);
    // The power went out in the moment in which the server got it.
    let store = Store::open(&folder.path().join("mail.db")).unwrap();
    store.write(|db| run(db, "UPDATE drafts SET state = 'sending'", [])).unwrap();
    drop(store);
    let desk = open(folder.path(), imap, smtp);
    desk.until_told(|news| matches!(news, MailNews::NotSent { .. }));
    let invite = desk.letters(thread)[0].invite.clone();
    assert_eq!(invite.unwrap().answered, None);
    assert_eq!((desk.rows(MailPlace::Outbox).len(), desk.not_sent()), (0, 0));
}

#[test]
fn letters_that_wait_only_for_second_thoughts_leave_at_the_end() {
    let folder = tempfile::tempdir().unwrap();
    let first = desk(folder.path(), |_| {});
    let (imap, smtp) = (first.imap.clone(), first.smtp.clone());
    // The outbox is in the middle of the first one.
    let (came, go) = smtp.hold();
    first.send(first.write("ben@b.example", "Now"), NOW);
    came.recv().unwrap();
    first.send(first.write("ben@b.example", "Soon"), NOW + 10_000);
    first.send(first.write("ben@b.example", "Tomorrow"), NOW + DAY);
    let end = std::thread::spawn(move || drop(first));
    go.send(()).unwrap();
    end.join().unwrap();
    assert_eq!(subjects(&smtp), ["Now", "Soon"]);
    let desk = open(folder.path(), imap, smtp);
    assert_eq!(desk.subjects(MailPlace::Outbox), ["Tomorrow"]);
    assert_eq!(desk.subjects(MailPlace::Sent).len(), 2);
}

#[test]
fn a_server_that_says_nothing_holds_nobody_up_and_the_letter_stays() {
    let folder = tempfile::tempdir().unwrap();
    let first = desk(folder.path(), |_| {});
    let id = first.send(first.write("ben@b.example", "Hi"), NOW + DAY);
    let (imap, smtp, keys) = (first.imap.clone(), first.smtp.clone(), first.keys.clone());
    drop(first);
    let store = Store::open(&folder.path().join("mail.db")).unwrap();
    let soon = NOW as i64 + 10_000;
    store.write(|db| run(db, "UPDATE drafts SET at_ms = ?1, next_ms = ?1", [soon])).unwrap();
    let tokens = Tokens::new(keys.clone(), "http://127.0.0.1:1".into());
    let engine = Engine::new(store, keys, tokens, None, Arc::new(|| NOW), Arc::new(|_| Ok(())));
    let engine = Arc::new(engine);
    crate::mail::outbox::start(&engine);
    let (came, go) = smtp.hold();
    let ending = engine.clone();
    let end = std::thread::spawn(move || ending.stop(Duration::from_millis(300)));
    came.recv().unwrap();
    end.join().unwrap();
    drop((engine, go));
    assert_eq!(subjects(&smtp), Vec::<String>::new());
    let desk = open(folder.path(), imap, smtp);
    assert_eq!(desk.rows(MailPlace::Outbox)[0].thread, id);
    desk.turn_clock(10_000);
    desk.until_told(|news| *news == MailNews::Sent { draft: id });
    assert_eq!(desk.sent(), ["Hi"]);
}

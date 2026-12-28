//! Drafts, the outbox and what comes back.

use os_core::mail::{Draft, HintAction, MailNews, MailPlace, Reply};
use os_core::{MailAction, MailAnswer, MailFile};

use super::imap_server::letter;
use super::*;

const ANA: &str = "Ana <ana@a.example>";

impl Desk {
    pub fn draft(&self, action: MailAction) -> Draft {
        match self.act(action) {
            MailAnswer::Draft { draft } => draft,
            other => panic!("{other:?}"),
        }
    }

    pub fn write(&self, to: &str, subject: &str) -> Draft {
        let (to, subject, body) = (to.into(), subject.into(), "Hello".into());
        Draft { account: "me".into(), to, subject, body, ..Draft::default() }
    }

    /// Puts a letter into the outbox and returns its number there.
    pub fn send(&self, draft: Draft, at_ms: u64) -> i64 {
        match self.act(MailAction::Send { draft, at_ms }) {
            MailAnswer::Sending { draft, .. } => draft,
            other => panic!("{other:?}"),
        }
    }
}

fn a_letter(server: &Server) {
    let raw = letter("1@a", ANA, "Lunch", "X-Invite: Lunch\r\n", "At one?");
    server.with(|state| state.folder("INBOX").add(&raw, &[]));
}

#[test]
fn a_letter_leaves_when_its_time_has_come_and_can_come_back_until_then() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), a_letter);
    let id = desk.send(desk.write("ben@b.example", "Hi"), NOW + 10_000);
    let row = &desk.rows(MailPlace::Outbox)[0];
    assert_eq!((row.thread, row.due_ms), (id, Some(NOW + 10_000)));
    let draft = desk.draft(MailAction::Unsend { draft: id });
    assert_eq!((draft.body.as_str(), desk.rows(MailPlace::Outbox).len()), ("Hello", 0));
    assert_eq!(desk.rows(MailPlace::Drafts)[0].thread, id);
    desk.send(draft, NOW + 10_000);
    assert_eq!(desk.smtp.with(|state| state.letters.len()), 0);
    desk.turn_clock(10_000);
    desk.until_told(|news| *news == MailNews::Sent { draft: id });
    let sent = desk.smtp.with(|state| state.letters.clone());
    assert_eq!((sent.len(), sent[0].1.as_slice()), (1, ["ben@b.example".to_string()].as_slice()));
    assert_eq!(desk.rows(MailPlace::Drafts), []);
    let row = &desk.rows(MailPlace::Sent)[0];
    assert_eq!((row.subject.as_str(), row.people[0].address.as_str()), ("Hi", "ben@b.example"));
    desk.imap.until(|state| state.folder("Sent").subjects() == ["Hi"]);
    // The copy of the server is the same letter.
    desk.act(MailAction::Refresh);
    desk.until_ready();
    assert_eq!(desk.rows(MailPlace::Sent).len(), 1);
    let found = desk.act(MailAction::FindPeople { words: "be".into() });
    assert!(
        matches!(found, MailAnswer::People { people, .. } if people[0].address == "ben@b.example")
    );
}

#[test]
fn an_answer_belongs_to_its_conversation_and_marks_it() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), a_letter);
    let thread = desk.thread(MailPlace::Inbox, "Lunch");
    let letter = desk.letters(thread)[0].id;
    let draft = desk.draft(MailAction::Answer { letter, all: false });
    assert_eq!((draft.to.as_str(), draft.subject.as_str()), ("ana@a.example", "Re: Lunch"));
    (desk.mail.attach)(draft.id, MailFile { name: "a.txt".into(), bytes: vec![1, 2] }).unwrap();
    let draft = desk.draft(MailAction::KeepDraft { draft: Draft { body: "Yes".into(), ..draft } });
    assert_eq!((draft.files[0].name.as_str(), draft.files[0].size), ("a.txt", 2));
    desk.send(draft, NOW);
    desk.until_told(|news| matches!(news, MailNews::Sent { .. }));
    let row = desk.rows(MailPlace::Inbox).remove(0);
    assert_eq!((row.thread, row.letters, row.answered), (thread, 2, true));
    assert!(desk.smtp.with(|state| state.letters[0].2.contains("X-File: a.txt")));
    desk.imap.until(|state| state.folder("INBOX").letters[0].flags == ["\\Answered"]);
    let draft = desk.draft(MailAction::Forward { letter });
    assert_eq!((draft.subject.as_str(), draft.forwards), ("Fwd: Lunch", Some(letter)));
}

#[test]
fn a_refused_receiver_brings_the_letter_back_and_nobody_gets_it() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), a_letter);
    let nobody = "nobody@b.example".to_string();
    desk.smtp.with(|state| state.refuse = Some((nobody, "550 no such user")));
    let draft = desk.write("ben@b.example, nobody@b.example", "Hi");
    let id = desk.send(draft, NOW);
    let news = desk.until_told(|news| matches!(news, MailNews::NotSent { .. }));
    let MailNews::NotSent { problem, .. } = news else { panic!() };
    assert!(problem.contains("nobody@b.example") && problem.contains("no such user"), "{problem}");
    assert_eq!(desk.draft(MailAction::OpenDraft { draft: id }).problem, problem);
    assert_eq!(desk.smtp.with(|state| state.letters.len()), 0);
    for (to, words) in [("", "Enter an address"), ("ben", "no address")] {
        let problem = desk.problem(MailAction::Send { draft: desk.write(to, "x"), at_ms: NOW });
        assert!(problem.contains(words), "{problem}");
    }
}

#[test]
fn a_letter_that_may_have_left_is_never_sent_again() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), a_letter);
    desk.smtp.with(|state| state.is_silent = true);
    let id = desk.send(desk.write("ben@b.example", "Hi"), NOW);
    let news = desk.until_told(|news| matches!(news, MailNews::NotSent { .. }));
    assert!(
        matches!(news, MailNews::NotSent { draft, problem } if draft == id && problem.contains("nobody knows"))
    );
    desk.turn_clock(24 * 3_600_000);
    desk.until_ready();
    assert_eq!(desk.smtp.with(|state| state.letters.len()), 1);
    assert_eq!(desk.rows(MailPlace::Drafts).len(), 1);
}

#[test]
fn without_a_server_a_letter_waits_and_survives_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let first = desk(folder.path(), a_letter);
    first.smtp.with(|state| state.is_closed = true);
    let id = first.send(first.write("ben@b.example", "Hi"), NOW);
    let has_problem =
        |desk: &Desk| !desk.draft(MailAction::OpenDraft { draft: id }).problem.is_empty();
    first.until(has_problem);
    assert_eq!(first.rows(MailPlace::Outbox).len(), 1);
    let (imap, smtp) = (first.imap.clone(), first.smtp.clone());
    drop(first);
    smtp.with(|state| state.is_closed = false);
    // The first connection to the other server shows that there is no reason to wait.
    let desk = open(folder.path(), imap, smtp);
    desk.until_told(|news| *news == MailNews::Sent { draft: id });
    assert_eq!(desk.smtp.with(|state| state.letters.len()), 1);
}

#[test]
fn an_invitation_is_answered_once() {
    let folder = tempfile::tempdir().unwrap();
    let desk = desk(folder.path(), a_letter);
    let row = desk.rows(MailPlace::Inbox).remove(0);
    let letter = desk.letters(row.thread)[0].id;
    assert_eq!(row.hint, Some(os_core::mail::MailHint::Invite { letter }));
    desk.act(MailAction::AnswerInvite { letter, reply: Reply::Maybe });
    let answered = desk.letters(row.thread)[0].invite.clone().unwrap().answered;
    assert_eq!(answered, Some(Reply::Maybe));
    desk.until_told(|news| matches!(news, MailNews::Sent { .. }));
    assert!(desk.smtp.with(|state| state.letters[0].2.contains("Subject: Maybe: Lunch")));
    let action = Some(HintAction::Archive);
    desk.act(MailAction::KeepHint { thread: row.thread, action: None });
    assert_eq!(desk.rows(MailPlace::Inbox)[0].hint, None);
    desk.act(MailAction::KeepHint { thread: row.thread, action });
}

#[test]
fn only_the_big_servers_keep_what_is_sent_on_their_own() {
    let saves_sent = |host: &str| {
        let outgoing = MailServer { host: host.into(), ..MailServer::default() };
        crate::mail::saves_sent(&MailAccount { outgoing, ..MailAccount::default() })
    };
    assert!(saves_sent("smtp.gmail.com") && saves_sent("SMTP.Office365.com"));
    assert!(saves_sent("gmail.com"));
    assert!(!saves_sent("mail.notgmail.com") && !saves_sent("smtp.here.example"));
}

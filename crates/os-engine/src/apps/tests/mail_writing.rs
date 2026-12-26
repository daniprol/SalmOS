//! Writing letters in Mail: nothing that somebody wrote is lost, and nothing leaves by accident.

use os_core::MailAction;
use os_core::mail::{Draft, MailNews};

use super::mail_post::*;
use super::*;

/// The bodies of the drafts that the engine should keep.
fn kept(asked: Vec<MailAction>) -> Vec<String> {
    let body = |action| match action {
        MailAction::KeepDraft { draft } => Some(draft.body),
        _ => None,
    };
    asked.into_iter().filter_map(body).collect()
}

/// The letters that should leave, and when.
fn sent(asked: Vec<MailAction>) -> Vec<(Draft, u64)> {
    let letter = |action| match action {
        MailAction::Send { draft, at_ms } => Some((draft, at_ms)),
        _ => None,
    };
    asked.into_iter().filter_map(letter).collect()
}

impl Post {
    /// A new letter to Ana that could leave.
    fn letter(&mut self, body: &str) {
        self.click("write");
        self.write("to", "ana@example.org");
        self.write("subject", "Boat");
        self.write("body", body);
    }
}

#[test]
fn a_letter_is_kept_while_the_person_writes() {
    let mut post = post();
    post.letter("Hello Ana");
    assert_eq!(kept(post.asked()), ["", "", "Hello Ana"]);
    let drafts = post.office().drafts.clone();
    assert_eq!(drafts.len(), 1, "always the same one");
    assert_eq!((drafts[0].account.as_str(), drafts[0].by_agent), ("me-home-example", false));
    post.click("close_draft");
    post.choose("place", "Drafts");
    assert_eq!(post.subjects(), ["Boat"]);
    post.open(0);
    assert_eq!(post.value("body"), "Hello Ana");
}

#[test]
fn only_one_save_is_on_its_way_and_the_last_words_win() {
    let mut post = post();
    post.hold("keep_draft");
    post.click("write");
    for body in ["H", "He", "Hello"] {
        post.write("body", body);
    }
    assert_eq!(kept(post.asked()), ["H"]);
    post.let_go("keep_draft", 0);
    assert_eq!(kept(post.asked()), ["Hello"], "what came in between is not needed");
    post.let_go("keep_draft", 0);
    assert_eq!((kept(post.asked()).len(), post.drafts()), (0, vec!["Hello".into()]));
}

#[test]
fn a_letter_that_closes_during_a_save_is_kept_to_the_last_word() {
    let mut post = post();
    post.hold("keep_draft");
    post.click("write");
    post.write("body", "Hel");
    post.write("body", "Hello Ana");
    post.click("close_draft");
    post.let_all_go();
    assert_eq!(post.drafts(), ["Hello Ana"]);
}

#[test]
fn an_empty_letter_leaves_nothing_behind() {
    let mut post = post();
    post.click("write");
    post.click("close_draft");
    assert_eq!(post.did(), []);
    post.click("write");
    post.write("body", "x");
    post.write("body", "");
    post.choose("place", "Archive");
    assert_eq!(post.drafts(), [""; 0]);
}

#[test]
fn a_letter_leaves_after_some_seconds_and_can_come_back() {
    let mut post = post();
    post.letter("Hello Ana");
    post.asked();
    post.click("send");
    let now = post.desk.now.get();
    let (draft, at_ms) = sent(post.asked()).remove(0);
    assert_eq!((draft.to.as_str(), draft.body.as_str()), ("ana@example.org", "Hello Ana"));
    assert_eq!(at_ms, now + 10_000);
    assert!(!post.has("body"));
    post.sees("Sending…");
    post.key("z");
    post.sees("It was not sent");
    assert_eq!(post.value("body"), "Hello Ana");
    assert!(post.office().outbox.is_empty());

    post.click("send");
    let draft = post.office().outbox[0].id;
    post.news(MailNews::Sent { draft });
    post.sees("Sent");
    assert!(!post.has("undo"), "now it is too late");
}

#[test]
fn a_letter_waits_in_the_outbox_until_its_time() {
    let mut post = post();
    post.letter("Good morning");
    post.asked();
    post.choose("send_later", "Tomorrow, 08:00");
    let (now, at_ms) = (post.desk.now.get(), sent(post.asked()).remove(0).1);
    assert!(at_ms > now + 10_000 && at_ms < now + 48 * 3_600_000);
    post.sees("It leaves: Tomorrow, 08:00");
    post.choose("place", "Outbox");
    post.asked();
    post.open(0);
    assert_eq!(post.did(), [], "a look doesn't stop it");
    post.click("undo");
    assert_eq!(post.value("body"), "Good morning");
}

#[test]
fn what_could_be_forgotten_is_asked_once() {
    let mut post = post();
    post.click("write");
    post.write("body", "The plan is attached");
    for _ in 0..2 {
        post.click("send");
        post.sees("Who should get it?");
    }
    post.write("to", "ana@example.org");
    post.click("send");
    post.sees("You write about a file, but there is none.");
    assert_eq!(sent(post.asked()), []);
    post.write("body", "Here it is");
    assert!(!post.text().contains("Send anyway"), "the doubt was about the old text");
    post.click("send");
    post.sees("It has no subject.");
    assert_eq!(sent(post.asked()), []);
    post.click("send");
    assert_eq!(sent(post.asked()).len(), 1);
}

#[test]
fn ctrl_enter_sends_and_asks_first_like_the_button() {
    let mut post = post();
    post.letter("The plan is attached");
    for text in ["The plan is attached!", "The plan is attached!"] {
        assert_eq!(sent(post.asked()), []);
        post.act("body", Interaction::Submit(text.into()));
    }
    let sent = sent(post.asked());
    assert_eq!(sent[0].0.body, "The plan is attached!");
}

#[test]
fn send_anyway_remembers_the_time() {
    let mut post = post();
    post.click("write");
    post.write("to", "ana@example.org");
    post.write("body", "Hello Ana");
    post.choose("send_later", "Tomorrow, 08:00");
    post.sees("It has no subject.");
    post.asked();
    post.click("send");
    let at_ms = sent(post.asked())[0].1;
    assert!(at_ms > post.desk.now.get() + 60_000, "not in a few seconds");
    post.sees("It leaves: ");
}

#[test]
fn a_letter_that_can_not_leave_comes_back_with_the_reason() {
    let mut post = post();
    post.letter("Hello Ana");
    post.office().fails.push("send");
    post.click("send");
    assert_eq!(post.value("body"), "Hello Ana");
    post.sees("The disk is full");
    post.click("send");
    let draft = post.office().outbox[0].id;
    post.news(MailNews::NotSent { draft, problem: "no such person".into() });
    post.sees("A letter was not sent: no such person. It is in Drafts");
}

#[test]
fn an_answer_stands_beside_the_letter() {
    let mut post = post();
    post.open(0);
    post.asked();
    post.key("r");
    assert_eq!(post.did(), [MailAction::Answer { letter: 1, all: false }]);
    assert_eq!(
        (post.value("to"), post.value("subject")),
        ("ana@example.org".into(), "Re: Lunch".into())
    );
    post.sees("Are you free at noon?");
    // Nobody wrote anything in it.
    post.click("close_draft");
    assert_eq!(post.drafts(), [""; 0]);

    post.key("a");
    assert_eq!(post.value("cc"), "bea@example.org");
    post.write("body", "Yes!");
    post.click("send");
    assert_eq!(sent(post.asked())[0].0.answers, Some(1));
    post.key("f");
    assert_eq!(post.value("subject"), "Fwd: Lunch");
}

#[test]
fn a_few_letters_of_a_name_find_the_person() {
    let mut post = post();
    post.click("write");
    post.write("to", "e");
    assert_eq!(post.desk.items(MAIL, "people"), ["Ana Lopez", "Bea"]);
    post.act("to", Interaction::Key("down"));
    post.act("to", Interaction::Key("tab"));
    assert_eq!(post.value("to"), "Bea <bea@example.org>, ");
    post.write("to", "Bea <bea@example.org>, lop");
    post.act("people", Interaction::Pick(0));
    assert_eq!(post.value("to"), "Bea <bea@example.org>, Ana Lopez <ana@example.org>, ");
    assert!(!post.has("people"));
}

#[test]
fn people_for_an_older_text_are_not_offered() {
    let mut post = post();
    post.click("write");
    post.hold("find_people");
    post.write("to", "an");
    post.write("to", "be");
    post.let_go("find_people", 0);
    assert!(!post.has("people"));
    post.let_go("find_people", 0);
    assert_eq!(post.desk.items(MAIL, "people"), ["Bea"]);
}

#[test]
fn a_file_goes_into_the_letter_as_soon_as_that_is_kept() {
    let mut post = post();
    post.click("write");
    post.click("attach");
    post.write("find_file", "plan");
    post.choose("file", "plan.txt");
    let kept = post.did();
    assert!(matches!(&kept[..], [MailAction::KeepDraft { .. }, MailAction::AttachFile { .. }]));
    post.sees("plan.txt");
    post.write("body", "It is attached");
    post.write("to", "ana@example.org");
    post.write("subject", "Plan");
    assert_eq!(post.office().drafts[0].files.len(), 1, "a save doesn't lose it");
    post.click("detach:0");
    assert!(matches!(&post.did()[..], [.., MailAction::DetachFile { file: 0, .. }]));
}

#[test]
fn a_letter_that_was_thrown_away_can_come_back() {
    let mut post = post();
    post.letter("Hello Ana");
    post.click("throw_away");
    post.sees("Thrown away");
    assert_eq!(post.drafts(), [""; 0]);
    post.key("z");
    assert_eq!((post.value("body"), post.drafts()), ("Hello Ana".into(), vec!["Hello Ana".into()]));
}

#[test]
fn a_letter_that_leaves_before_its_first_save_is_not_a_draft_too() {
    let mut post = post();
    post.hold("keep_draft");
    post.letter("Hello Ana");
    post.click("send");
    post.let_all_go();
    assert_eq!((post.drafts().len(), post.office().outbox.len()), (0, 1));
}

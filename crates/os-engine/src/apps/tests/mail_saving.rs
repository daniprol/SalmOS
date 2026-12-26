//! Words that a person wrote in Mail and that must not get lost: saves that fail or come late, and letters
//! that leave the screen.

use os_core::MailAction;

use super::mail_post::*;
use super::*;

impl Post {
    /// The bodies of all drafts that the engine has.
    pub fn drafts(&self) -> Vec<String> {
        self.office().drafts.iter().map(|draft| draft.body.clone()).collect()
    }

    fn answer(&mut self, body: &str) {
        self.open(0);
        self.key("r");
        self.write("body", body);
    }

    /// The person closes the window.
    fn close(&mut self) {
        let close = Message::new(Actor::Human, MAIL, "os.close", json!({}));
        self.desk.os.dispatch(close).unwrap();
        self.wait();
    }

    fn is_open(&self) -> bool {
        self.desk.os.app(MAIL).is_some()
    }
}

#[test]
fn an_answer_that_was_kept_stays_when_somebody_only_looks_at_it() {
    let mut post = post();
    post.answer("My long answer");
    post.click("close_draft");
    post.choose("place", "Drafts");
    post.open(0);
    assert_eq!(post.value("body"), "My long answer");
    post.click("close_draft");
    assert_eq!(post.drafts(), ["My long answer"]);
}

#[test]
fn an_answer_that_comes_back_stays_when_it_is_closed() {
    // From the outbox, after a failed send, and after it was thrown away.
    for way in ["take back", "fail", "throw away"] {
        let mut post = post();
        post.answer("My long answer");
        match way {
            "throw away" => post.click("throw_away"),
            "fail" => {
                post.office().fails.push("send");
                post.click("send");
            }
            _ => post.click("send"),
        }
        if way != "fail" {
            post.key("z");
        }
        assert_eq!(post.value("body"), "My long answer", "{way}");
        post.click("close_draft");
        assert_eq!(post.drafts(), ["My long answer"], "{way}");
    }
}

#[test]
fn closing_saves_again_what_could_not_be_saved() {
    let mut post = post();
    post.click("write");
    post.write("body", "Hel");
    post.office().fails.push("keep_draft");
    post.write("body", "Hello Ana");
    post.sees("The disk is full");
    post.click("close_draft");
    assert_eq!(post.drafts(), ["Hello Ana"]);
}

#[test]
fn q_puts_the_letter_away_with_its_last_words() {
    let mut post = post();
    post.hold("keep_draft");
    post.click("write");
    post.write("body", "Hel");
    post.write("body", "Hello Ana");
    post.key("q");
    assert!(!post.has("body"));
    post.let_all_go();
    assert_eq!(post.drafts(), ["Hello Ana"]);
}

#[test]
fn a_window_that_closes_waits_for_the_last_words() {
    let mut post = post();
    post.click("write");
    post.hold("keep_draft");
    post.write("body", "Hel");
    post.write("body", "Hello Ana");
    post.close();
    assert!(post.is_open(), "it waits");
    post.let_all_go();
    assert!(!post.is_open());
    assert_eq!(post.drafts(), ["Hello Ana"]);
}

#[test]
fn a_window_that_can_not_save_closes_with_the_second_click() {
    let mut post = post();
    post.click("write");
    post.office().fails.extend(["keep_draft"; 2]);
    post.write("body", "Hello Ana");
    post.close();
    assert!(post.is_open(), "the words are only here");
    post.sees("The disk is full");
    assert_eq!(post.value("body"), "Hello Ana");
    // The words get a last chance, and the person doesn't have to wait.
    post.hold("keep_draft");
    post.close();
    assert!(!post.is_open());
    assert_eq!(post.drafts(), ["Hello Ana"]);
}

#[test]
fn a_window_that_waits_stays_when_the_person_goes_on() {
    let mut post = post();
    post.click("write");
    post.hold("keep_draft");
    post.write("body", "Hel");
    post.close();
    // The answer to the save is not here yet when they click again.
    post.click("write");
    post.let_all_go();
    assert!(post.is_open());
    assert_eq!(post.drafts(), ["Hel"]);
}

#[test]
fn two_new_letters_stay_apart_when_their_saves_answer_in_any_order() {
    let mut post = post();
    post.hold("keep_draft");
    post.click("write");
    post.write("body", "First");
    post.click("close_draft");
    post.click("write");
    post.write("body", "Second");
    post.let_go("keep_draft", 1);
    post.let_go("keep_draft", 0);
    post.write("body", "Second, longer");
    post.let_all_go();
    assert_eq!(post.drafts(), ["First", "Second, longer"]);
}

#[test]
fn a_letter_that_was_thrown_away_takes_no_other_with_it() {
    let mut post = post();
    post.hold("keep_draft");
    post.click("write");
    post.write("body", "First");
    post.click("throw_away");
    post.click("write");
    post.write("body", "Second");
    post.let_go("keep_draft", 1);
    post.let_all_go();
    assert_eq!(post.drafts(), ["Second"]);
}

#[test]
fn a_save_that_answers_late_does_not_hide_the_way_back() {
    for fails in [false, true] {
        let mut post = post();
        post.click("write");
        post.write("to", "ana@example.org");
        post.write("subject", "Boat");
        post.write("body", "Hello");
        post.hold("keep_draft");
        if fails {
            post.office().fails.push("keep_draft");
        }
        post.write("body", "Hello Ana");
        post.click("send");
        post.let_all_go();
        post.sees("Sending…");
        assert!(!post.has("body"));
        post.click("undo");
        assert_eq!(post.value("body"), "Hello Ana");
    }
}

#[test]
fn undoing_a_change_before_the_first_save_makes_no_second_letter() {
    let mut post = post();
    post.hold("keep_draft");
    post.click("write");
    post.write("body", "Mine");
    post.agent("change_draft", json!({ "body": "The agent's" }));
    post.let_all_go();
    post.click("undo");
    assert_eq!(post.drafts(), ["Mine"]);
    let kept = post.did().into_iter().filter(|it| matches!(it, MailAction::KeepDraft { .. }));
    assert_eq!(kept.count(), 3, "one after the other");
}

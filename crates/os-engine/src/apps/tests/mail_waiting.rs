//! "If nobody answers": the menu beside Send, and a letter that is back.

use os_core::MailAction;
use os_core::mail::{Draft, Letter, MailHint, MailNews, MailRow, Person, Reminder};

use super::mail_letters::{person, text_part};
use super::mail_office::{Office, START};
use super::mail_post::*;
use super::*;
use crate::runtime::test_app::SharedStore;

const DAY: u64 = 24 * 3_600_000;

fn ben() -> Person {
    person("Ben Kahn", "ben@work.example")
}

/// The person wrote to Ben two weeks ago, and he has not answered.
fn unanswered(office: &mut Office) {
    office.add(3, "Offer", vec![text_part("What would it cost?")]);
    let reminder = Some(Reminder { at_ms: START - DAY, is_back: true });
    let letter = office.letter(3);
    *letter = Letter {
        from: person("", "me@home.example"),
        to: vec![ben()],
        at_ms: START - 14 * DAY,
        reminder,
        ..letter.clone()
    };
    let row = office.row(3);
    *row = MailRow {
        people: vec![ben()],
        unread: true,
        hint: Some(MailHint::Remind { letter: 3 }),
        ..row.clone()
    };
}

fn waiting() -> Post {
    post_with(&SharedStore::default(), None, unanswered)
}

fn menu(post: &mut Post) -> String {
    match post.desk.window(MAIL).find("if_silent") {
        Some(UiNode::Menu { label, .. }) => label.clone(),
        other => panic!("{other:?}"),
    }
}

fn sent(post: &mut Post) -> Vec<Draft> {
    let sent = |it| if let MailAction::Send { draft, .. } = it { Some(draft) } else { None };
    post.asked().into_iter().filter_map(sent).collect()
}

fn begin(post: &mut Post) {
    post.click("write");
    post.write("to", "ben@work.example");
    post.write("subject", "Offer");
    post.write("body", "What would it cost?");
}

#[test]
fn a_letter_leaves_with_the_day_when_it_comes_back() {
    let mut post = post();
    begin(&mut post);
    assert_eq!(menu(&mut post), "If nobody answers");
    post.choose("if_silent", "In a week");
    let label = menu(&mut post);
    assert!(label.starts_with("Comes back: "), "{label}");
    post.sees("If nobody has answered by then");
    post.click("send");
    let at_ms = sent(&mut post)[0].remind_ms.unwrap();
    let days = (at_ms - START) as f64 / DAY as f64;
    assert!((6.0..8.0).contains(&days), "{days}");

    begin(&mut post);
    post.choose("if_silent", "In 3 days");
    post.choose("if_silent", "Don't bring it back");
    assert_eq!(menu(&mut post), "If nobody answers");
    post.click("send");
    assert_eq!(sent(&mut post)[0].remind_ms, None);
}

#[test]
fn any_day_after_the_letter_leaves_is_fine() {
    let mut post = post();
    begin(&mut post);
    post.choose("if_silent", "Choose a day…");
    post.write("typed_day", "2026-12-24");
    assert!(!post.has("typed_day"));
    post.choose("send_later", "Another time…");
    post.write("typed_time", "2026-12-28 09:00");
    post.click("typed_time:set");
    post.sees("It would come back before anybody can answer. Choose a later day.");
    post.click("send");
    assert_eq!(sent(&mut post), [], "it can't leave like this");
    post.choose("if_silent", "In two weeks");
    post.click("send");
    assert_eq!(sent(&mut post).len(), 1);
}

#[test]
fn whoever_opens_a_letter_that_is_back_has_the_reminder_ready() {
    let mut post = waiting();
    let row = post.feed().1.remove(2);
    assert_eq!((row.title.as_str(), row.hint.as_str()), ("Ben Kahn", "Write a reminder"));
    post.open(2);
    post.sees("Nobody has answered since ");
    let body = post.value("body");
    assert!(body.contains("I have not heard from you yet"), "{body}");
    assert!(!post.has("remind"), "it is there already");
    assert_eq!(sent(&mut post), [], "only the person sends it");
    assert_eq!(post.office().drafts.len(), 1);

    // Without a change it is no draft that somebody has to clean up.
    post.click("close_draft");
    assert_eq!(post.office().drafts.len(), 0);
    post.click("remind");
    assert_eq!(post.value("body"), body);
    post.click("send");
    assert_eq!(sent(&mut post)[0].body, body);
}

#[test]
fn going_through_the_list_with_keys_opens_no_reminder() {
    let mut post = waiting();
    post.open(1);
    post.key("j");
    post.sees("Nobody has answered since ");
    assert!(post.has("remind") && !post.has("body"));
    // Whoever only answers gets an empty letter.
    post.key("a");
    assert_eq!(post.value("body"), "");
}

#[test]
fn the_person_can_stop_waiting() {
    let mut post = waiting();
    let at_ms = START + 3 * DAY;
    post.office().letter(3).reminder = Some(Reminder { at_ms, is_back: false });
    post.office().row(3).hint = None;
    post.news(MailNews::Changed);
    post.open(2);
    post.sees("If nobody answers, it comes back: ");
    assert!(!post.has("remind") && !post.has("body"));
    post.click("stop_waiting");
    post.sees("It doesn't come back anymore");
    post.news(MailNews::Changed);
    assert!(!post.has("stop_waiting"));
}

#[test]
fn an_agent_can_choose_the_day_and_the_person_sees_it() {
    let mut post = post();
    let letter =
        json!({ "to": "ben@work.example", "body": "Hi", "if_nobody_answers": "2026-12-30" });
    post.agent("write_draft", letter);
    let label = menu(&mut post);
    assert!(label.contains("30 Dec"), "{label}");
    post.agent("change_draft", json!({ "body": "Hello" }));
    assert_eq!(menu(&mut post), label, "the day stays");
    post.agent("change_draft", json!({ "if_nobody_answers": "" }));
    assert_eq!(menu(&mut post), "If nobody answers");
    post.agent("change_draft", json!({ "if_nobody_answers": "soon" }));
    assert!(post.error().contains("has to be a day after today"));
    post.click("os.dismiss_error");

    // What an agent reads is not what the person reads, so nothing begins.
    let mut post = waiting();
    post.agent("read", json!({ "thread": 3 }));
    assert!(!post.has("body") && post.office().drafts.is_empty());
}

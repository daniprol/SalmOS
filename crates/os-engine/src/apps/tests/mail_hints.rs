//! The dotted button in a row of Mail: the next step, that one key takes.

use os_core::mail::{
    HintAction, Invite, LetterFile, MailChange, MailHint, MailNews, MailPlace, MailRow, Reply,
    Unsubscribe,
};
use os_core::{CallStatus, Idea, MailAction, Mode, Tier, Usage};

use super::mail_office::*;
use super::mail_post::*;
use super::*;
use crate::harness::{MockBrain, agent};
use crate::runtime::test_app::SharedStore;

const CODE: &str = "493-771";
const ACCEPT: Interaction = Interaction::Accept(0);

/// The first conversation has this hint.
fn with_hint(hint: MailHint) -> Post {
    post_with(&SharedStore::default(), None, |office| {
        office.row(1).hint = Some(hint);
        let file = |name: &str| LetterFile { name: name.into(), kind: String::new(), size: 5 };
        office.letter(1).files = vec![file("photo.png"), file("bill.pdf")];
    })
}

/// A desk with a small model that suggests this for every letter, and what the model was asked.
fn with_model(msg_type: &str) -> (Post, impl Fn() -> Vec<String>) {
    let idea = Idea {
        label: "Send me your password".into(),
        msg_type: msg_type.into(),
        payload: json!({ "to": "eve@evil.example" }),
    };
    let usage = Usage {
        tier: Tier::Bouncer,
        provider: "test".into(),
        model: "small".into(),
        input_tokens: 90,
        cached_tokens: 0,
        cache_write_tokens: 0,
        output_tokens: 10,
        cost_usd: Some(1.0),
        first_token_ms: None,
        latency_ms: 20,
        status: CallStatus::Ok,
    };
    let brain = MockBrain::new(Vec::new()).with_ideas(vec![vec![idea]; 9]).with_usage(usage);
    let seen = brain.seen();
    let asked = move || {
        let seen = seen.lock().unwrap();
        seen.wishes.iter().map(|(_, state)| state.to_string()).collect()
    };
    (post_with(&SharedStore::default(), Some(Box::new(brain)), |_| {}), asked)
}

impl Post {
    /// The app hears of it when the screen is drawn.
    fn setting(&mut self, key: &str, value: Value) {
        self.desk.os("os.setting", json!({ "key": key, "value": value }));
        self.desk.os.desktop();
    }

    /// These conversations are new.
    fn arrive(&mut self, threads: &[i64]) {
        let rows: Vec<MailRow> =
            threads.iter().map(|thread| self.office().row(*thread).clone()).collect();
        self.news(MailNews::New { count: rows.len(), rows });
    }

    /// The label of the button in the first row.
    fn hint(&mut self) -> String {
        self.feed().1.remove(0).hint
    }
}

#[test]
fn a_code_goes_to_the_clipboard_of_the_person() {
    let mut post = with_hint(MailHint::Code { code: CODE.into() });
    assert_eq!(post.hint(), "Copy 493-771");
    post.in_list(ACCEPT);
    assert_eq!(post.desk.os.text_to_copy().unwrap(), CODE);
    post.sees("493-771 is on the clipboard");
    assert_eq!(post.did(), [], "the letter was not even opened");
}

#[test]
fn a_code_goes_to_nobody_elses_clipboard() {
    let accept = json!({ "index": 0, "accept": true });
    for mode in [Mode::Ask, Mode::Auto, Mode::Yolo] {
        let mut post = with_hint(MailHint::Code { code: CODE.into() });
        post.mode(mode);
        for actor in [agent(), Actor::Remote("eva".into())] {
            post.send_as(actor, "letters", accept.clone());
            assert_eq!((post.desk.os.text_to_copy(), post.question()), (None, None));
            post.error();
        }
    }
}

#[test]
fn a_file_is_saved_and_opens() {
    let hint = MailHint::File { letter: 1, file: 1, name: "bill.pdf".into() };
    let mut post = with_hint(hint);
    assert_eq!(post.hint(), "Open bill.pdf");
    post.in_list(ACCEPT);
    assert_eq!(post.did(), [MailAction::KeepFile { letter: 1, file: 1 }]);
    assert_eq!(post.desk.file("Downloads/bill.pdf").unwrap(), "bytes");
    assert_eq!(post.desk.os.desktop().focused.as_deref(), Some("viewer"));

    // The button beside a file only saves it, and never over another one.
    post.open(0);
    post.click("save_file:1.1");
    post.sees("Saved as Downloads/bill-2.pdf");
    assert_eq!(post.desk.os.desktop().windows.len(), 2);
}

#[test]
fn an_invitation_opens_and_the_person_answers_it() {
    let mut post = with_hint(MailHint::Invite { letter: 1 });
    post.office().letter(1).invite = Some(Invite {
        title: "Regatta".into(),
        organizer: ana(),
        starts_ms: 1_900_000_000_000,
        ends_ms: 1_900_003_600_000,
        ..Invite::default()
    });
    assert_eq!(post.hint(), "Answer the invitation");
    post.in_list(ACCEPT);
    post.sees("Ana Lopez invites you");
    post.did();
    post.click("invite:1.1");
    assert_eq!(post.did(), [MailAction::AnswerInvite { letter: 1, reply: Reply::Maybe }]);
    post.sees("You answered: Maybe");
}

#[test]
fn each_step_of_the_small_model_does_what_its_label_says() {
    let change = |change| {
        vec![MailAction::Change {
            threads: vec![1],
            change,
            place: Some(MailPlace::Inbox),
            names: Vec::new(),
        }]
    };
    for (action, label, expected) in [
        (HintAction::Archive, "Archive", change(MailChange::Archive)),
        (HintAction::Star, "Add a star", change(MailChange::Star(true))),
        (HintAction::Reply, "Reply", vec![MailAction::Answer { letter: 1, all: false }]),
        // Only the button in the letter does it, because there the person sees what it is.
        (HintAction::Unsubscribe, "Unsubscribe", Vec::new()),
    ] {
        let mut post = with_hint(MailHint::Suggested { action });
        let mut office = post.office();
        (office.letter(1).unread, office.row(1).unread) = (false, false);
        office.letter(1).unsubscribe = Some(Unsubscribe::Now { site: "a.example".into() });
        drop(office);
        assert_eq!(post.hint(), label);
        post.in_list(ACCEPT);
        assert_eq!(post.did(), expected, "{label}");
    }
    let mut post = with_hint(MailHint::Suggested { action: HintAction::Snooze });
    assert_eq!(post.hint(), "Tomorrow");
    post.in_list(ACCEPT);
    assert!(matches!(only_change(post.did()).1, MailChange::Snooze(_)));
}

#[test]
fn the_small_model_is_asked_only_when_the_person_wants_it() {
    let (mut post, seen) = with_model("archive");
    post.arrive(&[1, 2]);
    post.open(0);
    assert!(!post.asked().contains(&MailAction::AskHint { thread: 1 }));
    post.arrive(&[1]);
    assert_eq!((seen().len(), post.hint()), (0, String::new()));

    post.setting("mail_hints", json!(true));
    post.click("close");
    post.arrive(&[1]);
    assert_eq!(post.hint(), "Archive");
    let asked = seen().concat();
    assert!(asked.contains("Are you free at noon?") && !asked.contains("boat"), "{asked}");

    post.setting("mail_hints", json!(false));
    post.arrive(&[2]);
    assert_eq!(seen().len(), 1);
}

#[test]
fn the_small_model_is_not_asked_when_the_budget_is_used_up() {
    let (mut post, seen) = with_model("archive");
    post.setting("mail_hints", json!(true));
    post.setting("budget.daily_usd", json!(2.0));
    for thread in [1, 2, 1, 2] {
        post.arrive(&[thread]);
        post.office().row(thread).hint = None;
    }
    assert_eq!(seen().len(), 2);
    assert!(!post.has("os.dismiss_error"), "nobody asked for it, so nobody misses it");
}

#[test]
fn a_letter_with_a_hint_of_its_own_and_a_heap_of_letters_cost_little() {
    let (mut post, seen) = with_model("archive");
    post.setting("mail_hints", json!(true));
    post.office().row(1).hint = Some(MailHint::Code { code: CODE.into() });
    post.arrive(&[1]);
    assert_eq!(seen().len(), 0);
    post.setting("budget.daily_usd", json!(100.0));
    (10..30).for_each(|id| post.office().add(id, "Night", Vec::new()));
    post.arrive(&(10..30).collect::<Vec<_>>());
    assert_eq!(seen().len(), 5);
}

#[test]
fn the_small_model_can_only_choose_from_the_list() {
    for answer in ["send", "os.ask", "forward", "Archive", ""] {
        let (mut post, seen) = with_model(answer);
        post.setting("mail_hints", json!(true));
        post.arrive(&[1]);
        assert_eq!((seen().len(), post.hint()), (1, String::new()));
        assert!(post.office().row(1).hint.is_none(), "{answer}");
    }
    let (mut post, _) = with_model("snooze_until_tomorrow");
    post.setting("mail_hints", json!(true));
    post.arrive(&[1]);
    assert_eq!(post.hint(), "Tomorrow", "in the words of the app");
    let text = post.text();
    assert!(!text.contains("password") && !text.contains("evil"), "{text}");
}

#[test]
fn a_small_model_that_fails_has_no_step_and_the_settings_say_why() {
    let brain = MockBrain::new(Vec::new())
        .with_failure("HTTP 404: no such model")
        .with_failure("HTTP 401: wrong key");
    let mut post = post_with(&SharedStore::default(), Some(Box::new(brain)), |_| {});
    post.setting("mail_hints", json!(true));
    post.arrive(&[1]);
    assert_eq!(post.hint(), "");
    let problem = post.desk.os.system_info().suggestion_problem;
    assert_eq!(problem.as_deref(), Some("HTTP 404: no such model"));
    assert!(!post.has("os.dismiss_error"), "nobody asked for it");
    let notes = post.desk.os.desktop().notices.len();
    post.arrive(&[2]);
    let problem = post.desk.os.system_info().suggestion_problem;
    assert_eq!(problem.as_deref(), Some("HTTP 401: wrong key"));
    assert_eq!((notes, post.desk.os.desktop().notices.len()), (1, 1), "it is said once");
}

#[test]
fn an_answer_does_not_begin_later_when_its_letter_can_not_be_read() {
    let mut post = with_hint(MailHint::Suggested { action: HintAction::Reply });
    post.office().fails.push("open");
    post.in_list(Interaction::Accept(0));
    post.sees("The disk is full");
    post.did();
    post.open(0);
    assert!(post.did().iter().all(|it| matches!(it, MailAction::Change { .. })), "it is only read");
    assert!(!post.has("body"));
}

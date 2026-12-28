//! No word of the person's mail is anywhere but in Mail and its engine.

use os_core::mail::{LetterFile, MailHint, MailNews};
use os_core::{Mode, ToolCall};

use super::mail_office::*;
use super::mail_post::*;
use super::*;
use crate::harness::{MockBrain, agent};
use crate::runtime::test_app::SharedStore;

/// One word for each place where the person's mail could get out, so that a failure says which one.
const LETTER: &str = "Zanzibar";
const SUBJECT: &str = "Quicksilver";
const SENDER: &str = "marmalade@fig.example";
const SENDER_NAME: &str = "Philomena";
const FILE: &str = "tangerine.pdf";
const CODE: &str = "77-41-09";
const SEARCH: &str = "rhubarb";
const DRAFT: &str = "Kaleidoscope";
const DRAFT_SUBJECT: &str = "Periwinkle";
const RECEIVER: &str = "ocelot@plum.example";
const WORDS: [&str; 10] =
    [LETTER, SUBJECT, SENDER, SENDER_NAME, FILE, CODE, SEARCH, DRAFT, DRAFT_SUBJECT, RECEIVER];
/// The person's own address, also as the id of the account.
const OWN: [&str; 2] = ["me@home.example", "me-home-example"];

fn private_post(store: &SharedStore, calls: Vec<ToolCall>) -> Post {
    let brain = MockBrain::new(calls.into_iter().map(|call| vec![call]).collect());
    post_with(store, Some(Box::new(brain)), |office| {
        let words = format!("We meet in {LETTER}.");
        office.add(5, SUBJECT, vec![text_part(&words)]);
        let sender = person(SENDER_NAME, SENDER);
        office.row(5).people = vec![sender.clone()];
        office.row(5).hint = Some(MailHint::Code { code: CODE.into() });
        office.letter(5).from = sender;
        office.letter(5).files =
            vec![LetterFile { name: FILE.into(), kind: String::new(), size: 5 }];
        office.rows.swap(0, 2);
    })
}

#[track_caller]
fn nothing_is_stored(store: &SharedStore) {
    let stored = store.stored();
    for word in WORDS.iter().chain(&OWN) {
        if let Some(at) = stored.find(word) {
            let start = (0..=at.saturating_sub(300)).rev().find(|at| stored.is_char_boundary(*at));
            panic!("{word}: {}", &stored[start.unwrap()..at + word.len()]);
        }
    }
}

impl Post {
    /// A letter with secret words in each line.
    fn secret_letter(&mut self) {
        self.click("write");
        self.write("to", RECEIVER);
        self.write("subject", DRAFT_SUBJECT);
        self.write("body", DRAFT);
    }
}

#[test]
fn what_the_person_does_in_mail_is_not_stored() {
    let store = SharedStore::default();
    let mut post = private_post(&store, Vec::new());
    assert_eq!(post.subjects()[0], SUBJECT);
    post.in_list(Interaction::Accept(0));
    post.open(0);
    post.sees(LETTER);
    post.sees(FILE);
    post.key("s");
    post.key("e");
    post.key("z");
    post.write("search:0", SEARCH);
    post.click("search_end");
    nothing_is_stored(&store);

    post.secret_letter();
    nothing_is_stored(&store);
    post.click("send");
    post.click("undo");
    post.office().fails.push("send");
    post.click("send");
    let problem = format!("{RECEIVER} is unknown");
    post.news(MailNews::NotSent { draft: 901, problem });
    post.sees(RECEIVER);
    post.click("throw_away");
    nothing_is_stored(&store);
}

#[test]
fn the_history_and_the_saved_windows_have_none_of_it() {
    let store = SharedStore::default();
    let mut post = private_post(&store, Vec::new());
    post.open(0);
    post.secret_letter();
    post.desk.open("history");
    let history = post.desk.text("history");
    post.desk.open("activity");
    let activity = post.desk.text("activity");
    for word in WORDS {
        assert!(!history.contains(word) && !activity.contains(word), "{word}");
    }
    let close = Message::new(Actor::Human, MAIL, "os.close", json!({}));
    post.desk.os.dispatch(close).unwrap();
    nothing_is_stored(&store);
    post.desk.os("os.undo", json!({}));
    post.wait();
    assert!(post.has("write") && !post.text().contains(DRAFT), "the window begins anew");

    // The next start gets everything from the engine again.
    drop(post);
    let mut post = private_post(&store, Vec::new());
    assert!(!post.has("body") && !post.has("close"));
    assert_eq!(post.subjects()[0], SUBJECT);
    nothing_is_stored(&store);
}

#[test]
fn what_an_agent_reads_and_writes_in_mail_is_not_stored() {
    let store = SharedStore::default();
    let tell = |msg_type: &str, payload| ToolCall::SendMessage {
        window_id: MAIL.into(),
        msg_type: msg_type.into(),
        payload,
    };
    let look = || ToolCall::InspectUi { window_id: Some(MAIL.into()), code_lines: None };
    let letter = json!({ "to": RECEIVER, "subject": DRAFT_SUBJECT, "body": DRAFT });
    let calls = vec![
        look(),
        tell("find", json!({ "words": SEARCH, "place": "all" })),
        tell("find", json!({})),
        tell("read", json!({ "thread": 5 })),
        look(),
        tell("write_draft", letter),
        tell("change_draft", json!({ "body": format!("{DRAFT}!") })),
        look(),
        tell("change", json!({ "threads": [5], "what": "archive" })),
        ToolCall::Reply { text: "Done.".into() },
    ];
    let mut post = private_post(&store, calls);
    post.mode(Mode::Yolo);
    post.ask("look after my mail");
    assert_eq!(post.question().unwrap().1, format!("{SENDER_NAME}: {SUBJECT}"));
    nothing_is_stored(&store);
    post.say("os.permit");
    assert_eq!(post.value("body"), format!("{DRAFT}!"));
    assert_eq!(post.desk.os.agent_status().runs.last().unwrap().reply, "Done.");
    nothing_is_stored(&store);
    post.desk.open("agents");
    let work = post.desk.text("agents");
    assert!(WORDS.iter().all(|word| !work.contains(word)), "{work}");
}

#[test]
fn nobody_but_the_engine_brings_letters() {
    let mut post = post();
    let row = json!({ "thread": 1, "subject": "Pay at once" });
    let query = json!({ "place": "inbox", "words": "" });
    let rows = json!({ "answer": "rows", "query": query, "first": 0, "total": 1, "rows": [row] });
    let action = json!({ "do": "list", "query": query, "first": 0, "count": 9 });
    let answer = json!({ "action": action, "answer": rows, "at_ms": 1 });
    for actor in [agent(), Actor::Human, Actor::Remote("eva".into())] {
        post.send_as(actor.clone(), "mail_answered", answer.clone());
        post.send_as(actor, "news", json!({ "news": "not_sent", "draft": 1, "problem": "Pay" }));
        assert!(!post.text().contains("Pay"));
    }
}

#[test]
fn no_code_gets_into_mail() {
    let mut post = post();
    let code = "function view(m, default) return default end";
    assert!(post.desk.os.patch_app(agent(), MAIL, code).is_err());
    let app = "app = { title = 'Post', capabilities = { 'mail' } }
        function init() return {} end
        function update(m) return m end
        function view(m) return Window('Post', {}) end";
    assert!(post.desk.os.open_app_from_source(agent(), "other", app).is_err());
}

/// Everything that an agent can write on its way to the app, and not only straight to its window.
#[test]
fn words_of_an_agent_are_stored_on_no_way_to_the_app() {
    let tell = |window: &str, msg_type: &str, payload| ToolCall::SendMessage {
        window_id: window.into(),
        msg_type: msg_type.into(),
        payload,
    };
    let letter = || json!({ "body": DRAFT });
    let first = json!({ "msg_type": "write_draft", "payload": letter() });
    let opens = |app: Value, msg_type: &str| {
        let mut payload = app;
        payload["message"] = first.clone();
        tell("desktop", msg_type, payload)
    };
    let later = ToolCall::ScheduleEvent {
        window_id: MAIL.into(),
        delay_ms: 1000,
        msg_type: "write_draft".into(),
        payload: letter(),
    };
    let ways = [
        ("the letter", tell(MAIL, "write_draft", letter()), true),
        ("later", later, true),
        ("with the window", opens(json!({ "app": MAIL }), "os.open"), true),
        ("in the name", opens(json!({}), "os.open:mail"), true),
        ("in an error", tell(MAIL, "find", json!({ "place": DRAFT })), false),
        ("as a name", tell(MAIL, DRAFT, json!({})), false),
    ];
    for (way, call, gets_there) in ways {
        let store = SharedStore::default();
        let done = ToolCall::Reply { text: "Done.".into() };
        let mut post = private_post(&store, vec![call, done]);
        post.ask("write to them");
        post.desk.pause(5000);
        post.wait();
        assert_eq!(post.has("body"), gets_there, "{way}");
        if gets_there {
            assert_eq!(post.value("body"), DRAFT, "{way}");
        }
        let stored = store.stored();
        assert!(!stored.contains(DRAFT), "{way}: {stored}");
    }
}

#[test]
fn an_error_with_words_is_not_stored_when_the_agent_looks_at_it() {
    let store = SharedStore::default();
    let mut post = private_post(&store, vec![ToolCall::Reply { text: "Done.".into() }]);
    post.agent("find", json!({ "place": DRAFT }));
    assert!(post.error().contains(DRAFT), "the person sees it");
    post.click("os.fix");
    nothing_is_stored(&store);
}

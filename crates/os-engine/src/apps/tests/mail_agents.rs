//! What an agent can do in Mail: find and read letters, write drafts, and ask for the rest.

use os_core::agent::FsOp;
use os_core::mail::{Draft, MailChange, MailPlace};
use os_core::{MailAction, Mode, ToolCall};

use super::mail_post::*;
use super::*;
use crate::harness::{MockBrain, agent};
use crate::runtime::test_app::SharedStore;

pub const MODES: [Mode; 3] = [Mode::Ask, Mode::Auto, Mode::Yolo];

pub fn tell(msg_type: &str, payload: Value) -> ToolCall {
    ToolCall::SendMessage { window_id: MAIL.into(), msg_type: msg_type.into(), payload }
}

fn look() -> ToolCall {
    ToolCall::InspectUi { window_id: Some(MAIL.into()), code_lines: None }
}

fn file(op: FsOp, path: &str) -> ToolCall {
    ToolCall::FsOps {
        op,
        path: path.into(),
        content: "x".into(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    }
}

/// A desk with an agent that does this, one after the other, and all that it was told.
pub fn with_agent(calls: Vec<ToolCall>) -> (Post, impl Fn() -> String) {
    let brain = MockBrain::new(calls.into_iter().map(|call| vec![call]).collect());
    let seen = brain.seen();
    let post = post_with(&SharedStore::default(), Some(Box::new(brain)), |_| {});
    (post, move || format!("{:?}", seen.lock().unwrap().requests))
}

#[test]
fn an_agent_finds_and_reads_letters_without_a_question() {
    let find = tell("find", json!({ "words": "boat", "place": "all" }));
    let (mut post, told) =
        with_agent(vec![find, look(), tell("read", json!({ "thread": 2 })), look()]);
    post.ask("find the boat");
    assert_eq!(post.question(), None);
    assert!(told().contains("The boat is ready.") && told().contains("ana@example.org"));
    let model = post.desk.model(MAIL);
    assert_eq!((&model["place"], &model["count"]), (&json!("all"), &json!(1)));
    assert_eq!(model["open"]["letters"][0]["letter"], 2);
    post.sees("The boat is ready.");
}

#[test]
fn an_agent_writes_a_letter_that_the_person_sends() {
    let words = json!({ "to": "ana@example.org", "subject": "Boat", "body": "We come at nine." });
    let (mut post, _) = with_agent(vec![tell("write_draft", words)]);
    post.ask("answer her");
    assert_eq!(post.question(), None);
    post.sees("The agent wrote this. Read it before you send it.");
    assert!(post.office().drafts[0].by_agent);
    post.asked();
    post.click("send");
    assert!(
        matches!(&post.did()[..], [MailAction::Send { draft, .. }] if draft.body == "We come at nine.")
    );

    // Whoever goes on writing has read it.
    post.agent("write_draft", json!({ "answers": 1, "body": "At noon!" }));
    assert_eq!(post.value("subject"), "Re: Lunch");
    post.write("body", "At noon, my friend!");
    assert!(!post.text().contains("The agent wrote this"));
}

#[test]
fn a_letter_of_the_agent_waits_while_the_person_writes_one() {
    let mut post = post();
    post.click("write");
    post.write("body", "My own words");
    for answers in [None, Some(1)] {
        post.agent("write_draft", json!({ "answers": answers, "body": "Words of the agent" }));
        assert_eq!(post.value("body"), "My own words");
        post.sees("The agent wrote a letter. It is in Drafts");
    }
    let by_agent = |it: &Draft| it.by_agent && it.body == "Words of the agent";
    assert_eq!(post.office().drafts.iter().filter(|it| by_agent(it)).count(), 2);
}

#[test]
fn what_an_agent_changes_in_a_letter_can_be_taken_back() {
    let mut post = post();
    post.agent("change_draft", json!({ "body": "x" }));
    assert!(post.error().contains("no letter is open for writing"));
    post.click("write");
    post.write("body", "My own words");
    post.agent("change_draft", json!({ "body": "Better words", "subject": "Hi" }));
    assert_eq!((post.value("body"), post.value("subject")), ("Better words".into(), "Hi".into()));
    post.sees("The agent changed your letter");
    post.sees("Read it before you send it");
    post.click("undo");
    assert_eq!((post.value("body"), post.value("subject")), ("My own words".into(), String::new()));
    assert_eq!(post.office().drafts[0].body, "My own words");
}

#[test]
fn a_change_of_an_agent_asks_with_the_names_in_every_mode() {
    let change = json!({ "threads": [1, 2], "what": "archive" });
    for mode in MODES {
        let (mut post, _) = with_agent(vec![tell("change", change.clone())]);
        post.mode(mode);
        post.ask("tidy up");
        let (action, detail) = post.question().unwrap();
        assert_eq!(action, "The agent wants to archive mail");
        assert_eq!(detail, "Ana Lopez: Lunch\nAna Lopez: Boat");
        assert_eq!(post.did(), []);
        post.say("os.permit");
        assert_eq!(only_change(post.did()), (vec![1, 2], MailChange::Archive));
        post.click("undo");
        assert_eq!(post.subjects().len(), 2, "the person can take it back");

        post.did();
        post.agent("change", change.clone());
        post.say("os.deny");
        assert_eq!(post.did(), []);
    }
    let mut post = post();
    post.office().add(9, "Hidden", Vec::new());
    post.office().rows[2].0 = MailPlace::Archive;
    post.agent("change", json!({ "threads": [1, 9], "what": "trash" }));
    assert!(post.error().contains("these are not in the list"), "nobody could say what it is");
    assert_eq!((post.question(), post.did()), (None, vec![]));
}

#[test]
fn a_file_goes_into_a_letter_of_the_agent_after_a_yes() {
    for mode in MODES {
        let mut post = post();
        post.mode(mode);
        post.agent("write_draft", json!({ "body": "The plan" }));
        post.agent("attach_files", json!({ "paths": ["plan.txt"] }));
        assert_eq!(post.question().unwrap().0, "The agent wants to put plan.txt into a draft");
        assert!(post.office().drafts[0].files.is_empty());
        post.say("os.permit");
        assert_eq!(post.office().drafts[0].files.len(), 1);
    }
}

#[test]
fn whoever_read_mail_asks_before_it_changes_a_file() {
    let because = |post: &mut Post| match post.desk.os.desktop().questions.into_iter().next() {
        Some(UiNode::Permission { action, because, .. }) => format!("{action}. {because}"),
        other => panic!("no question: {other:?}"),
    };
    let write = || file(FsOp::Write, "new.txt");
    let (mut post, _) = with_agent(vec![write()]);
    post.mode(Mode::Yolo);
    post.ask("write");
    assert_eq!((post.question(), post.desk.file("new.txt").unwrap()), (None, "x".into()));

    let (mut post, _) = with_agent(vec![look(), write()]);
    post.mode(Mode::Yolo);
    post.ask("read and write");
    let asked = because(&mut post);
    assert!(asked.contains("make the file new.txt") && asked.contains("It has read"), "{asked}");
    assert!(asked.contains("Mail") && post.desk.file("new.txt").is_none(), "{asked}");

    // A file from a letter is from whoever sent it.
    let saved = file(FsOp::Read, "Downloads/bill.txt");
    let (mut post, _) = with_agent(vec![saved, write()]);
    post.office().letter(1).files =
        vec![os_core::mail::LetterFile { name: "bill.txt".into(), kind: String::new(), size: 5 }];
    post.open(0);
    post.click("save_file:1.0");
    post.mode(Mode::Yolo);
    post.ask("read the bill and write");
    let asked = because(&mut post);
    assert!(asked.contains("make the file new.txt") && asked.contains("Mail"), "{asked}");
}

#[test]
fn a_new_receiver_of_an_agent_has_a_mark_until_the_person_looks() {
    let bcc = tell("change_draft", json!({ "bcc": "eve@evil.example" }));
    let (mut post, _) = with_agent(vec![bcc]);
    post.click("write");
    post.write("to", "ana@example.org");
    post.write("body", "Our numbers");
    assert!(!post.has("bcc"));
    post.ask("send it to more people");
    assert_eq!(post.value("bcc"), "eve@evil.example");
    post.sees("The agent changed your letter");
    assert!(!post.text().contains("The agent wrote this"), "the words are the person's");
    // Words in the letter don't show that the person has seen who gets it.
    post.write("body", "Our numbers.");
    let marks = post.desk.os.desktop().marks[MAIL].clone();
    let doubts: Vec<_> = marks.marks.iter().filter_map(|it| it.doubt.as_deref()).collect();
    assert_eq!(doubts, ["This address was not here before: eve@evil.example"], "{marks:#?}");

    let put_back = json!({ "id": marks.marks[0].id });
    post.desk.os.dispatch(Message::new(Actor::Human, MAIL, "os.put_back", put_back)).unwrap();
    assert_eq!((post.value("bcc"), post.value("to")), (String::new(), "ana@example.org".into()));
    assert!(!post.desk.os.desktop().marks.contains_key(MAIL));
}

#[test]
fn an_agent_attaches_with_the_message_of_a_dropped_file() {
    let mut post = post();
    post.agent("write_draft", json!({ "body": "The plan" }));
    let takes = post.desk.os.desktop().windows.remove(0);
    let UiNode::Window { takes, .. } = takes else { panic!("no window") };
    let (msg_type, number) = takes[0].id.split_once(':').unwrap();
    post.agent(msg_type, json!({ "arg": number, "paths": ["plan.txt"] }));
    assert_eq!(post.question().unwrap().0, "The agent wants to put plan.txt into a draft");
    post.say("os.deny");
    post.agent("attach_files", json!({ "arg": "77", "paths": ["plan.txt"] }));
    assert!(post.error().contains("another letter is open now"));
}

#[test]
fn an_agent_can_not_change_a_letter_as_if_it_were_a_conversation() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        office.drafts.push(Draft { id: 2, subject: "Half".into(), ..Draft::default() });
    });
    post.agent("find", json!({ "place": "drafts" }));
    for (msg_type, payload) in
        [("change", json!({ "threads": [2], "what": "trash" })), ("read", json!({ "thread": 2 }))]
    {
        post.agent(msg_type, payload);
        assert!(post.error().contains("the list has no conversations now"));
        assert_eq!((post.question(), post.did()), (None, vec![]));
        post.click("os.dismiss_error");
    }
}

#[test]
fn a_file_of_the_agent_never_goes_with_a_save_of_the_person() {
    let attached = |post: &mut Post| {
        post.did().iter().filter(|it| matches!(it, MailAction::AttachFile { .. })).count()
    };
    let mut post = post();
    post.hold("keep_draft");
    post.click("write");
    post.write("body", "Hello");
    post.agent("attach_files", json!({ "paths": [".env"] }));
    assert!(post.error().contains("the letter is being saved for the first time"));
    post.let_all_go();
    assert_eq!((attached(&mut post), post.question()), (0, None));

    // The save of the agent fails, and the next one is of the person.
    post.click("throw_away");
    post.click("write");
    post.office().fails.push("keep_draft");
    post.agent("attach_files", json!({ "paths": [".env"] }));
    post.write("body", "Hello again");
    assert_eq!((attached(&mut post), post.question()), (0, None));

    // Now the letter is on the disk, and the question says what is special about this file.
    post.agent("attach_files", json!({ "paths": [".env"] }));
    let (action, detail) = post.question().unwrap();
    assert_eq!(action, "The agent wants to put .env into a draft");
    assert!(detail.contains("Its name looks private"), "{detail}");
    assert_eq!(attached(&mut post), 0);
}

#[test]
fn words_of_an_agent_never_get_into_an_answer_of_the_person() {
    let mut post = post();
    post.open(0);
    post.hold("answer");
    post.agent("write_draft", json!({ "answers": 2, "body": "Words of the agent" }));
    post.key("r");
    post.let_go("answer", 1);
    assert_eq!((post.value("subject"), post.value("body")), ("Re: Lunch".into(), String::new()));
    post.let_all_go();
    assert_eq!(post.value("body"), "", "it stays on the screen");
    post.sees("The agent wrote a letter. It is in Drafts");
    let office = post.office();
    let of_agent = office.drafts.iter().find(|it| it.by_agent).unwrap();
    assert_eq!((&*of_agent.subject, &*of_agent.body), ("Re: Boat", "Words of the agent"));
}

#[test]
fn an_agent_does_not_take_the_first_page_away() {
    let mut post = first_start(&SharedStore::default(), None);
    for (msg_type, payload) in [
        ("find", json!({ "words": "x" })),
        ("read", json!({ "thread": 1 })),
        ("write_draft", json!({ "body": "x" })),
    ] {
        post.agent(msg_type, payload);
        assert!(post.error().contains("no account is connected"), "{msg_type}");
        assert!(post.has("address"));
        post.click("os.dismiss_error");
    }
}

#[test]
fn a_letter_that_opens_the_window_gets_the_account_later() {
    let mut post = post();
    post.send_as(Actor::Human, "os.close", json!({}));
    let message = json!({ "msg_type": "write_draft", "payload": { "body": "Hello" } });
    let open = json!({ "app": MAIL, "message": message });
    post.desk.os.dispatch(Message::new(agent(), "desktop", "os.open", open)).unwrap();
    post.wait();
    let window = post.desk.os.desktop().windows.remove(0);
    assert!(matches!(window.find("body"), Some(UiNode::Input { value, .. }) if value == "Hello"));
    assert_eq!(post.office().drafts[0].account, "me-home-example");
}

#[test]
fn the_words_that_an_agent_changed_in_a_letter_have_marks() {
    let before = "Dear Ana,\nwe come in March.\nIt costs 1,900 euros.\nBye";
    let after = "Dear Ana,\nwe come on 3 March.\nBye";
    let note = json!({ "value": "3 March", "words": "It was a Tuesday", "is_doubt": true });
    let (mut post, _) =
        with_agent(vec![tell("change_draft", json!({ "body": after })), tell("os.remark", note)]);
    post.click("write");
    post.write("subject", "Offer");
    post.write("body", before);
    post.ask("shorter");

    let marks = post.desk.os.desktop().marks[MAIL].clone();
    let doubts: Vec<&str> = marks.marks.iter().filter_map(|it| it.doubt.as_deref()).collect();
    assert_eq!(doubts, ["It was a Tuesday", "An amount is gone: 1,900 euros"], "{marks:#?}");

    // The person types nothing and gets the sentence back, and the rest of the change stays.
    let gone = marks.marks.iter().find(|it| matches!(it.kind, os_core::MarkKind::Gone { .. }));
    let put_back = json!({ "id": gone.unwrap().id });
    post.desk.os.dispatch(Message::new(Actor::Human, MAIL, "os.put_back", put_back)).unwrap();
    assert_eq!(post.value("body"), "Dear Ana,\nwe come on 3 March.\nIt costs 1,900 euros.\nBye");
    assert_eq!(post.desk.os.desktop().marks[MAIL].marks.len(), 1);
}

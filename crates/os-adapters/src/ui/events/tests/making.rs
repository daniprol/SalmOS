//! Making an app from a finished request, in the agent box.

use os_core::{Outcome, Run, RunStep, StepKind, StepState};

use super::asking::run;
use super::*;
use crate::ui::agent_box::{MAKE_APP, MAKE_SKILL, MAKING, SEE_BUILD, UNDO, WORK_STEPS};
use crate::ui::view_state::DESKTOP;

/// The agent wrote a file for it.
fn worked(id: &str) -> Run {
    let step = RunStep {
        kind: StepKind::File,
        label: "Wrote a.txt".into(),
        state: StepState::Done,
        at_ms: 1,
        took_ms: None,
        input: String::new(),
        output: String::new(),
    };
    Run { steps: vec![step], ..run(id, "It is 42", Outcome::Done) }
}

/// Somebody who can make an app from what the agent just did.
fn person() -> Person {
    let mut person = notes_and_files();
    person.controller.show_found(Vec::new(), &person.desktop);
    person.agent_says(run("1", "", Outcome::Working));
    person.agent_says(worked("1"));
    person
}

#[test]
fn one_question_and_then_the_app_is_ordered() {
    let mut person = person();
    assert_sent(&person.clicks(DESKTOP, MAKE_APP), &[]);
    assert!(person.has(MAKING) && !person.has(UNDO) && person.view().is_asking());
    assert_sent(&person.types("the month"), &[]);
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"desktop os.build {"goal":"the month","run":"1"}"#]);
    assert!(person.box_is_open() && !person.has(MAKING) && !person.has(MAKE_APP));
    assert_eq!(person.draft(), "");
    // The next words are a request again.
    person.types("hello");
    assert_sent(&person.presses(Key::Enter), &[r#"notes os.ask {"prompt":"hello"}"#]);
}

#[test]
fn the_question_needs_no_answer() {
    let mut person = person();
    person.clicks(DESKTOP, MAKE_APP);
    assert_sent(&person.presses(Key::Enter), &[r#"desktop os.build {"run":"1"}"#]);
}

#[test]
fn escape_and_the_cross_lead_back_to_the_answer() {
    let mut person = person();
    person.clicks(DESKTOP, MAKE_APP);
    assert_sent(&person.presses(Key::Escape), &[]);
    assert!(person.has(MAKE_APP) && !person.has(MAKING));
    person.clicks(DESKTOP, MAKE_APP);
    person.clicks(DESKTOP, MAKING);
    assert!(person.has(MAKE_APP) && !person.has(MAKING));
}

#[test]
fn another_answer_waits_until_the_question_is_over() {
    let mut person = person();
    person.clicks(DESKTOP, MAKE_APP);
    person.agent_says(run("2", "Something else", Outcome::Done));
    assert!(person.has(MAKING));
    person.presses(Key::Enter);
    assert_eq!(person.view().agent_box.answer.as_deref(), Some("2"));
}

#[test]
fn the_button_is_there_only_when_it_makes_sense() {
    let mut person = person();
    person.agent_says(run("1", "42", Outcome::Done));
    assert!(!person.has(MAKE_APP), "it only answered");

    person.agent_says(Run { build: Some("sums".into()), ..worked("1") });
    assert!(!person.has(MAKE_APP));
    let show = r#"{"msg_type":"show","payload":{"build":"sums"}}"#;
    let open = format!(r#"desktop os.open {{"app":"agents","message":{show},"reuse":true}}"#);
    assert_sent(&person.clicks(DESKTOP, SEE_BUILD), &[&open]);

    let mut guest = notes_and_files();
    guest.agent_says(run("1", "", Outcome::Working));
    guest.agent_says(worked("1"));
    assert!(guest.has(UNDO) && !guest.has(MAKE_APP), "the files are the host's");
}

#[test]
fn the_work_on_an_app_leads_to_its_page() {
    let mut person = person();
    person.agent_says(Run { conversation: "build:sums".into(), ..run("2", "", Outcome::Working) });
    let sent = person.clicks(DESKTOP, WORK_STEPS);
    assert!(format!("{sent:?}").contains("sums"), "{sent:?}");
}

#[test]
fn a_skill_is_asked_for_in_the_same_conversation() {
    let mut person = person();
    let sent = person.clicks(DESKTOP, MAKE_SKILL);
    assert_eq!(sent.len(), 1);
    assert!((&sent[0].window_id[..], &sent[0].msg_type[..]) == ("notes", "os.ask"), "{sent:?}");
    let prompt = sent[0].text("prompt").unwrap();
    assert!(prompt.starts_with("/make-a-skill Make a skill from"), "{prompt}");
}

#[test]
fn a_button_can_start_a_request_with_a_skill_and_with_nothing_else() {
    let buttons = json!([
        { "type": "button", "id": "use_skill:weekly-report", "label": "Use it" },
        { "type": "button", "id": "use_skill:buy this", "label": "Trick" },
    ]);
    let mut person = super::person(vec![window("drawer", [60, 40, 300, 180], buttons)]);
    assert_sent(&person.clicks("drawer", "use_skill:buy this"), &[]);
    assert!(!person.box_is_open());
    assert_sent(&person.clicks("drawer", "use_skill:weekly-report"), &[]);
    assert!(person.box_is_open());
    assert_eq!(person.draft(), "/weekly-report ");
    person.types("for May");
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"desktop os.ask {"prompt":"/weekly-report for May"}"#]);
}

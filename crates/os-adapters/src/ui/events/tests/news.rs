//! Several agents at once: whose answer and whose question the box shows.

use os_core::{Mode, Outcome, Run, RunStep, StepKind, StepState};

use super::asking::run;
use super::*;
use crate::ui::agent_box::{CLOSE_ANSWER, GROW, RETRY, SEE_BUILD, STOP, WORK_STEPS};
use crate::ui::card::BOX_DENY;
use crate::ui::view_state::DESKTOP;

/// A request about the window `files`, which is behind `notes`.
fn about_files(id: &str, reply: &str, outcome: Outcome) -> Run {
    let (place, title) = ("files".to_string(), "Files".into());
    Run {
        conversation: place.clone(),
        window_id: place,
        window_title: title,
        ..run(id, reply, outcome)
    }
}

fn question(id: &str, run: &str) -> UiNode {
    node(json!({
        "type": "permission", "id": id, "actor": "agent:salmos", "run": run,
        "action": format!("Do {id}?"), "because": "", "detail": "", "lasting": ""
    }))
}

impl Person {
    fn goes_to(&mut self, window: &str) {
        self.desktop.focused = Some(window.into());
        self.view();
    }

    fn has_unread(&mut self, window: &str) -> bool {
        self.view().unread.iter().any(|unread| unread.window == window)
    }
}

#[test]
fn an_answer_from_another_window_waits_while_the_person_talks_about_this_one() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.agent_says(run("1", "Here.", Outcome::Done));
    person.clicks(DESKTOP, GROW);
    person.agent_says(about_files("2", "There.", Outcome::Done));
    assert!(person.finds("Here.").is_some() && person.finds("There.").is_none());
    assert!(person.has_unread("files"));
    person.goes_to("files");
    assert!(person.finds("There.").is_some() && !person.has_unread("files"));
}

#[test]
fn an_answer_from_another_window_says_where_it_is_from() {
    let mut person = notes_and_files();
    person.agent_says(run("1", "", Outcome::Working));
    person.agent_says(about_files("2", "", Outcome::Working));
    // The one that began first is not the first one that ends.
    person.agent_says(about_files("2", "There.", Outcome::Done));
    assert!(person.finds("There.").is_some() && person.finds("Files: “request 2”").is_some());
    person.clicks(DESKTOP, CLOSE_ANSWER);
    person.agent_says(run("1", "Here.", Outcome::Done));
    assert!(person.finds("Here.").is_some() && person.finds("Notes: “request 1”").is_none());
}

#[test]
fn an_answer_that_is_about_no_window_comes_when_the_box_is_free() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.types("half a question");
    let scheduled = Run { conversation: "schedule:1".into(), ..run("1", "Done.", Outcome::Done) };
    person.agent_says(scheduled);
    assert!(person.finds("Done.").is_none());
    person.presses(Key::Escape);
    assert!(person.finds("Done.").is_some());
}

#[test]
fn an_app_that_is_ready_has_a_button_that_shows_it() {
    let mut person = notes_and_files();
    let build = |outcome| Run {
        conversation: "build:trips".into(),
        window_title: "Trips".into(),
        ..run("1", "It is ready.", outcome)
    };
    person.agent_says(run("0", "I started.", Outcome::Done));
    person.agent_says(build(Outcome::Working));
    person.agent_says(build(Outcome::Failed("No connection".into())));
    assert!(person.finds("Trips: “request 1”").is_some());
    assert!(!person.has(RETRY), "the build has its own way to go on");
    let show = r#"{"msg_type":"show","payload":{"build":"trips"}}"#;
    let open = format!(r#"desktop os.open {{"app":"agents","message":{show},"reuse":true}}"#);
    assert_sent(&person.clicks(DESKTOP, SEE_BUILD), &[&open]);
    assert!(!person.box_is_open(), "it would cover what it shows");
}

#[test]
fn the_box_of_a_window_that_tries_an_app_has_the_conversation_about_the_app() {
    let mut person = notes_and_files();
    person.desktop.windows.push(node(json!({
        "type": "window", "id": "trial-trips", "title": "Trips", "children": []
    })));
    person.desktop.trials = vec!["trial-trips".into()];
    person.goes_to("trial-trips");
    let build = |outcome| Run {
        conversation: "build:trips".into(),
        window_id: "build:trips".into(),
        ..run("1", "Now with a map.", outcome)
    };
    person.agent_says(build(Outcome::Working));
    assert_eq!(person.see(|_, _, layout| layout.worked_on.join(" ")), "trial-trips");
    person.opens_the_box();
    person.agent_says(build(Outcome::Done));
    person.clicks(DESKTOP, GROW);
    assert!(person.finds("request 1").is_some() && person.finds("Now with a map.").is_some());
}

#[test]
fn a_question_from_another_window_leaves_the_answer_where_it_is() {
    let mut person = notes_and_files();
    person.agent_says(about_files("1", "", Outcome::Working));
    person.desktop.questions = vec![question("7", "1")];
    person.agent_says(run("2", "Half an ans", Outcome::Working));
    assert!(person.finds("Half an ans").is_some() && person.finds("Do 7?").is_some());
    assert!(person.finds("For “request 1” in Files").is_some());
    person.agent_says(run("2", "Half an answer.", Outcome::Done));
    assert!(person.finds("Half an answer.").is_some() && person.finds("Do 7?").is_some());
}

#[test]
fn the_question_about_the_window_in_front_comes_first() {
    let mut person = notes_and_files();
    person.agent_says(about_files("1", "", Outcome::Working));
    person.agent_says(run("2", "", Outcome::Working));
    person.desktop.questions = vec![question("7", "1"), question("8", "2")];
    assert!(person.finds("Do 8?").is_some() && person.finds("Do 7?").is_none());
    person.waits();
    assert_sent(&person.clicks(DESKTOP, BOX_DENY), &[r#"desktop os.deny {"arg":"8"}"#]);
    person.goes_to("files");
    assert!(person.finds("Do 7?").is_some());
    assert_sent(&person.clicks(DESKTOP, BOX_DENY), &[]);
}

#[test]
fn the_work_of_this_window_comes_first_and_every_window_shows_its_agent() {
    let step = |label: &str| {
        let (kind, state) = (StepKind::File, StepState::Running);
        let (input, output) = (String::new(), String::new());
        vec![RunStep { kind, label: label.into(), state, at_ms: 0, took_ms: None, input, output }]
    };
    let mut person = notes_and_files();
    person.opens_the_box();
    person.agent_says(Run { steps: step("Reading a"), ..about_files("1", "", Outcome::Working) });
    assert!(person.finds("Files: Reading a").is_some());
    person.agent_says(Run { steps: step("Reading b"), ..run("2", "", Outcome::Working) });
    assert!(person.finds("Reading b, 1 more at work").is_some());
    assert_sent(&person.clicks(DESKTOP, STOP), &["notes os.cancel {}"]);
    assert!(person.has(WORK_STEPS));
    person.desktop.questions = vec![question("7", "1")];
    let marked = person.see(|_, _, layout| layout.worked_on.join(" "));
    assert_eq!(marked, "files notes");
}

#[test]
fn a_round_that_nobody_asked_for_opens_no_box() {
    let mut person = notes_and_files();
    let round = Run {
        conversation: "matter:3".into(),
        mode: Some(Mode::Ask),
        ..run("1", "They offer 300", Outcome::Done)
    };
    person.agent_says(Run { outcome: Outcome::Working, ..round.clone() });
    person.agent_says(round);
    assert!(!person.controller.view.agent_box.open);
}

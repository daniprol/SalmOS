//! The agent box and the Ask button.

use os_core::{Fill, NeededService, NeededState, Outcome, Run, RunStep, StepKind, StepState};

use super::*;
use crate::ui::agent_box::{
    ASK, CLOSE_ANSWER, COPY_CELLS, POINT, RETRY, SAVE, SETUP, SHOW_CHANGES, STEPS, STOP, UNDO,
    WIDGET, WINDOW, WORK_STEPS,
};
use crate::ui::view_state::{BOX_INPUT, DESKTOP};

pub(super) fn run(id: &str, reply: &str, outcome: Outcome) -> Run {
    Run {
        id: id.into(),
        conversation: "notes".into(),
        window_id: "notes".into(),
        window_title: "Notes".into(),
        request: format!("request {id}"),
        reply: reply.into(),
        outcome,
        can_undo: true,
        ..Run::default()
    }
}

impl Person {
    pub(super) fn opens_the_box(&mut self) {
        assert_sent(&self.presses_ctrl(Key::Char('k')), &[]);
        assert!(self.view().is_asking());
    }

    pub(super) fn box_is_open(&mut self) -> bool {
        self.view().agent_box.open
    }

    pub(super) fn draft(&mut self) -> String {
        self.view().agent_box.draft.clone()
    }

    /// The conversation changes, and this screen sees it.
    pub(super) fn agent_says(&mut self, run: Run) {
        self.view();
        self.desktop.agent.runs.retain(|it| it.id != run.id);
        self.desktop.agent.runs.push(run);
        self.view();
    }

    pub(super) fn has(&mut self, button: &str) -> bool {
        self.see(|_, _, layout| layout.find(DESKTOP, button).is_some())
    }
}

#[test]
fn the_key_opens_and_closes_it_and_the_request_is_about_the_front_window() {
    let mut person = notes_and_files();
    person.opens_the_box();
    assert_sent(&person.presses(Key::Enter), &[]);
    assert_sent(&person.types("add tags"), &[]);
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"notes os.ask {"prompt":"add tags"}"#]);
    assert_eq!(person.draft(), "");
    assert!(person.view().is_asking(), "the next request can be written at once");
    person.presses_ctrl(Key::Char('k'));
    assert!(!person.box_is_open());
    assert_eq!(person.view().focus, Some(key("notes", "body")));
}

#[test]
fn without_a_window_the_agent_is_asked_about_the_desktop() {
    let mut person = person(Vec::new());
    person.opens_the_box();
    person.types("make a timer");
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"desktop os.ask {"prompt":"make a timer"}"#]);
}

#[test]
fn escape_closes_it_and_keeps_the_words() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.types("tidy up");
    assert_sent(&person.presses(Key::Escape), &[]);
    assert!(!person.box_is_open());
    assert_eq!(person.view().focus, Some(key("notes", "body")));
    person.opens_the_box();
    assert_eq!(person.draft(), "tidy up");
}

#[test]
fn the_taskbar_button_opens_it_and_a_click_elsewhere_closes_an_empty_one() {
    let mut person = notes_and_files();
    assert_sent(&person.clicks(DESKTOP, ASK), &[]);
    assert!(person.view().is_asking());
    assert_sent(&person.clicks(DESKTOP, BOX_INPUT), &[]);
    assert!(person.view().is_asking(), "it is above the windows");
    assert_sent(&person.clicks("notes", "pinned"), &[r#"notes pinned {"checked":false}"#]);
    assert!(!person.box_is_open());
    person.clicks(DESKTOP, ASK);
    person.clicks(DESKTOP, ASK);
    assert!(!person.box_is_open());
}

#[test]
fn with_words_in_it_it_stays_and_follows_the_front_window() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.types("sort by name");
    person.clicks("files", "delete:3");
    person.desktop.focused = Some("files".into());
    assert!(person.box_is_open());
    person.clicks(DESKTOP, BOX_INPUT);
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"files os.ask {"prompt":"sort by name"}"#]);
}

#[test]
fn a_request_can_leave_the_window_out() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.clicks(DESKTOP, WINDOW);
    person.clicks(DESKTOP, BOX_INPUT);
    person.types("x");
    assert_sent(&person.presses(Key::Enter), &[r#"desktop os.ask {"prompt":"x"}"#]);
    person.clicks(DESKTOP, WINDOW);
    person.presses(Key::Backspace);
    person.types("y");
    assert_sent(&person.presses(Key::Enter), &[r#"desktop os.ask {"prompt":"y"}"#]);
}

#[test]
fn alt_click_points_at_a_widget_and_the_request_goes_out_with_it() {
    let mut person = notes_and_files();
    assert_sent(&person.alt_clicks("files", "delete:3"), &["files os.focus {}"]);
    person.desktop.focused = Some("files".into());
    assert_eq!(person.view().pointed, Some(key("files", "delete:3")));
    assert!(person.has(WIDGET));
    person.types("make it red");
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"files os.ask {"prompt":"make it red","target":"delete:3"}"#]);
    assert_eq!(person.view().pointed, None);
}

#[test]
fn the_target_button_points_with_the_next_click() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.clicks(DESKTOP, POINT);
    let (x, y) = person.middle_of("notes", "title");
    person.moves(x, y);
    assert_eq!(person.view().pointed, Some(key("notes", "title")));
    assert_sent(&person.clicks_at(x, y), &[]);
    assert!(person.view().is_asking());
    person.types("bigger");
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"notes os.ask {"prompt":"bigger","target":"title"}"#]);
}

#[test]
fn up_and_down_bring_back_earlier_requests() {
    let mut person = notes_and_files();
    person.agent_says(run("1", "", Outcome::Done));
    person.agent_says(run("2", "", Outcome::Done));
    person.opens_the_box();
    person.presses(Key::Up);
    assert_eq!(person.draft(), "request 2");
    person.presses(Key::Up);
    person.presses(Key::Up);
    assert_eq!(person.draft(), "request 1");
    person.presses(Key::Down);
    person.presses(Key::Down);
    assert_eq!(person.draft(), "");
}

#[test]
fn an_answer_opens_the_box_without_taking_the_keyboard() {
    let mut person = notes_and_files();
    person.agent_says(run("1", "You owe Eva 12 euros.", Outcome::Done));
    assert!(person.box_is_open());
    assert_eq!(person.view().focus, Some(key("notes", "body")));
    person.now_ms += 60_000;
    assert!(person.box_is_open(), "words stay until the person closes them");
    person.clicks(DESKTOP, CLOSE_ANSWER);
    assert!(!person.box_is_open());
}

#[test]
fn done_goes_away_by_itself_and_can_be_undone_until_then() {
    let mut person = notes_and_files();
    person.agent_says(run("1", "", Outcome::Done));
    let sent = person.clicks(DESKTOP, UNDO);
    assert_sent(&sent, &[r#"desktop os.undo_run {"arg":"1"}"#]);
    assert!(!person.box_is_open());
    person.agent_says(run("2", "", Outcome::Done));
    assert!(person.box_is_open());
    person.now_ms += 60_000;
    assert!(!person.box_is_open());
}

#[test]
fn what_the_agent_changed_can_be_looked_at_before_undo() {
    let mut person = notes_and_files();
    person.agent_says(run("1", "Done.", Outcome::Done));
    assert!(!person.has(SHOW_CHANGES), "there is no text to compare");
    let changed = Run { changed: Some((4, 6)), ..run("2", "Done.", Outcome::Done) };
    person.agent_says(changed);
    let sent = person.clicks(DESKTOP, SHOW_CHANGES);
    let show = r#"{"msg_type":"show","payload":{"from":4,"run":"2","to":6}}"#;
    let open = format!(r#"desktop os.open {{"app":"history","message":{show},"reuse":true}}"#);
    assert_sent(&sent, &[&open]);
    assert!(person.has(UNDO), "the answer stays, so that undo is still there");
}

#[test]
fn cells_that_were_dragged_can_be_copied_instead_or_tried_again() {
    let mut person = notes_and_files();
    person.controller.view.agent_box.can_search = true;
    let fill = |from: Option<&str>| Fill {
        id: "table".into(),
        path: "a.csv".into(),
        at: "B2:B7".into(),
        from: from.map(String::from),
    };
    person.agent_says(Run { fill: Some(fill(None)), ..run("1", "Done.", Outcome::Done) });
    assert!(!person.has(COPY_CELLS), "nobody dragged anything");
    let dragged = fill(Some("B2:B4"));
    person.agent_says(Run { fill: Some(dragged.clone()), ..run("2", "Done.", Outcome::Done) });
    let sent = person.clicks(DESKTOP, COPY_CELLS);
    let payload = r#""from":"B2:B4","id":"table""#;
    let copies =
        format!(r#"{{"at":"B2:B7","copy":true,{payload},"instead_of":"2","path":"a.csv"}}"#);
    assert_sent(&sent, &[&format!("notes os.fill {copies}")]);
    assert!(!person.box_is_open());

    let failed = Outcome::Failed("No connection.".into());
    person.agent_says(Run { fill: Some(dragged), ..run("3", "", failed) });
    let sent = person.clicks(DESKTOP, RETRY);
    assert_sent(&sent, &[&format!(r#"notes os.fill {{"at":"B2:B7",{payload},"path":"a.csv"}}"#)]);
}

#[test]
fn a_failed_request_can_be_tried_again_and_a_long_answer_kept() {
    let mut person = notes_and_files();
    person.agent_says(run("1", "", Outcome::Failed("No connection.".into())));
    let sent = person.clicks(DESKTOP, RETRY);
    assert_sent(&sent, &[r#"notes os.ask {"prompt":"request 1"}"#]);

    person.agent_says(run("2", "a\nb", Outcome::Done));
    assert!(!person.has(SAVE));
    person.agent_says(run("3", "a\nb\nc\nd", Outcome::Done));
    let sent = person.clicks(DESKTOP, SAVE);
    let note = r#"{"body":"a\nb\nc\nd","title":"request 3"}"#;
    let open = format!(
        r#"desktop os.open {{"app":"notes","message":{{"msg_type":"write","payload":{note}}},"reuse":true}}"#
    );
    assert_sent(&sent, &[&open]);
}

#[test]
fn an_answer_shows_while_the_agent_writes_it() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.agent_says(run("1", "It is in", Outcome::Working));
    assert!(person.finds("It is in").is_some());
    assert!(!person.has(CLOSE_ANSWER) && !person.has(UNDO) && person.has(STOP));
    person.agent_says(run("1", "It is in a.txt.", Outcome::Done));
    assert!(person.finds("It is in a.txt.").is_some() && person.has(CLOSE_ANSWER));
}

#[test]
fn while_it_thinks_the_box_says_what_it_did_before() {
    let step = |kind, label: &str, state| RunStep {
        kind,
        label: label.into(),
        state,
        at_ms: 0,
        took_ms: None,
        input: String::new(),
        output: String::new(),
    };
    let mut person = notes_and_files();
    person.opens_the_box();
    let thinks = step(StepKind::Think, "Thinking", StepState::Running);
    let mut working = Run { steps: vec![thinks.clone()], ..run("1", "", Outcome::Working) };
    person.agent_says(working.clone());
    assert!(person.finds("Thinking").is_some());
    working.steps = vec![step(StepKind::Look, "Read a.txt", StepState::Done), thinks];
    person.agent_says(working);
    assert!(person.finds("Read a.txt, thinking").is_some());
}

#[test]
fn long_work_opens_in_agents() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.agent_says(run("1", "", Outcome::Working));
    person.agent_says(run("2", "", Outcome::Working));
    assert!(person.finds("Working on Notes, 1 more at work").is_some());
    let shows = |id: &str| {
        format!(
            "desktop os.open {}",
            json!({ "app": "agents", "reuse": true,
                "message": { "msg_type": "show", "payload": { "run": id } } })
        )
    };
    assert_sent(&person.clicks(DESKTOP, WORK_STEPS), &[&shows("1")]);

    person.agent_says(run("1", "", Outcome::Stopped));
    person.agent_says(run("2", "Here.", Outcome::Done));
    assert!(!person.has(STEPS), "a short one has nothing more to show");
    person.agent_says(Run { parent: Some("4".into()), ..run("3", "", Outcome::Done) });
    assert!(person.finds("Here.").is_some(), "what a helper says is not for the person");
    person.agent_says(run("4", "There.", Outcome::Done));
    assert_sent(&person.clicks(DESKTOP, STEPS), &[&shows("4")]);
}

#[test]
fn work_can_be_stopped_with_the_button_or_with_escape() {
    let mut person = notes_and_files();
    person.agent_says(run("1", "", Outcome::Working));
    assert!(!person.box_is_open(), "work does not open the box");
    person.opens_the_box();
    assert_sent(&person.clicks(DESKTOP, STOP), &["notes os.cancel {}"]);
    person.clicks(DESKTOP, BOX_INPUT);
    assert_sent(&person.presses(Key::Escape), &["notes os.cancel {}"]);
    person.types("next");
    assert_sent(&person.presses(Key::Escape), &[]);
    assert!(!person.box_is_open());
}

#[test]
fn escape_does_not_stop_an_agent_that_works_on_something_else() {
    let mut person = notes_and_files();
    let other = Run { conversation: "files".into(), window_id: "files".into(), ..Run::default() };
    person.agent_says(Run { id: "1".into(), outcome: Outcome::Working, ..other });
    person.opens_the_box();
    assert!(person.has(STOP), "the button stops it, because the line says what it is");
    assert_sent(&person.presses(Key::Escape), &[]);
    assert!(!person.box_is_open());
}

#[test]
fn undo_in_the_box_is_about_its_words() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.types("add tags");
    assert_sent(&person.presses_ctrl(Key::Char('z')), &[]);
    assert_eq!(person.draft(), "");
    assert_sent(&person.presses_ctrl(Key::Char('z')), &[]);
    assert_eq!(person.draft(), "add tags");
    person.presses(Key::Enter);
    assert_sent(&person.presses_ctrl(Key::Char('z')), &["desktop os.undo {}"]);
}

#[test]
fn without_an_agent_the_box_says_how_to_get_one() {
    let mut person = notes_and_files();
    person.desktop.agent.connected = false;
    assert_sent(&person.presses_ctrl(Key::Char('k')), &[]);
    assert!(person.box_is_open() && !person.has(BOX_INPUT));
    let sent = person.clicks(DESKTOP, SETUP);
    assert_eq!(sent[0].msg_type, "os.open");
    assert_eq!(sent[0].text("app"), Some("settings"));
    assert!(!person.box_is_open());
}

#[test]
fn opening_an_app_puts_an_empty_box_away() {
    let new = |id: &str| window(id, [100, 100, 200, 100], json!([]));
    let mut person = notes_and_files();
    person.opens_the_box();
    person.desktop.windows.push(new("clock"));
    person.desktop.focused = Some("clock".into());
    assert!(!person.box_is_open());

    person.opens_the_box();
    person.agent_says(run("1", "", Outcome::Working));
    person.desktop.windows.push(new("made by the agent"));
    assert!(person.box_is_open());
    assert!(person.controller.is_waiting(), "the dots move");
}

#[test]
fn an_answer_in_the_terminal_does_not_open_the_box() {
    let mut person = notes_and_files();
    let shown = |id: &str, can_undo| Run {
        shown_in_window: true,
        can_undo,
        ..run(id, "Two files.", Outcome::Done)
    };
    person.agent_says(shown("1", false));
    assert!(!person.box_is_open());
    person.agent_says(shown("2", true));
    assert!(person.box_is_open() && person.has(UNDO), "what changed can be undone here");
}

#[test]
fn another_computer_gets_nothing_that_was_typed_for_this_one() {
    let mut person = notes_and_files();
    person.opens_the_box();
    person.types("delete the old ones");
    person.desktop.device = "other".into();
    person.desktop.agent.runs.push(run("theirs", "done yesterday", Outcome::Done));
    assert!(!person.box_is_open(), "an old answer there is no news");
    assert_eq!(person.draft(), "");
    person.agent_says(run("next", "done now", Outcome::Done));
    assert!(person.box_is_open());
}

#[test]
fn a_service_that_the_agent_lacks_is_one_click_away() {
    let needing = |state| {
        let needs = Some(NeededService { service: "linear".into(), name: "Linear".into(), state });
        Run { needs, ..run("a", "Connect it, please.", Outcome::Done) }
    };
    let pages = [
        (
            NeededState::SignInAgain,
            "box.sign_in:linear",
            r#"desktop os.sign_in {"service":"linear"}"#,
        ),
        (
            NeededState::NotConnected,
            "box.connect:linear",
            r#"desktop os.open {"app":"drawer","message":{"msg_type":"connection","payload":{"arg":"linear"}},"reuse":true}"#,
        ),
    ];
    for (state, button, message) in pages {
        let mut person = notes_and_files();
        person.controller.view.agent_box.can_search = true;
        person.agent_says(needing(state));
        assert!(person.has(button), "{state:?}");
        assert_sent(&person.clicks(DESKTOP, button), &[message]);
    }
}

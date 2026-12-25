//! The agent box and the Ask button.

use os_core::ui::{Exchange, Outcome};

use super::*;
use crate::ui::agent_box::{
    ACCEPT_SUGGESTION, ASK, CLOSE_ANSWER, POINT, RETRY, SAVE, SETUP, SHOW_CHANGES, STOP, UNDO,
    WIDGET, WINDOW,
};
use crate::ui::view_state::{BOX_INPUT, DESKTOP};

pub(super) fn exchange(id: &str, reply: &str, outcome: Outcome) -> Exchange {
    Exchange {
        id: id.into(),
        window_id: "notes".into(),
        window_title: "Notes".into(),
        request: format!("request {id}"),
        steps: Vec::new(),
        reply: reply.into(),
        outcome,
        shown_in_window: false,
        undo_to: Some(4),
        compare_to: None,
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

    fn draft(&mut self) -> String {
        self.view().agent_box.draft.clone()
    }

    /// The conversation changes, and this screen sees it.
    pub(super) fn agent_says(&mut self, exchange: Exchange) {
        self.view();
        self.desktop.agent.exchanges.retain(|it| it.id != exchange.id);
        self.desktop.agent.exchanges.push(exchange);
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
    person.agent_says(exchange("1", "", Outcome::Done));
    person.agent_says(exchange("2", "", Outcome::Done));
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
    person.agent_says(exchange("1", "You owe Eva 12 euros.", Outcome::Done));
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
    person.agent_says(exchange("1", "", Outcome::Done));
    let sent = person.clicks(DESKTOP, UNDO);
    assert_sent(&sent, &[r#"desktop os.travel {"position":4}"#]);
    assert!(!person.box_is_open());
    person.agent_says(exchange("2", "", Outcome::Done));
    assert!(person.box_is_open());
    person.now_ms += 60_000;
    assert!(!person.box_is_open());
}

#[test]
fn what_the_agent_changed_can_be_looked_at_before_undo() {
    let mut person = notes_and_files();
    person.agent_says(exchange("1", "Done.", Outcome::Done));
    assert!(!person.has(SHOW_CHANGES), "there is no text to compare");
    let changed = Exchange { compare_to: Some(6), ..exchange("2", "Done.", Outcome::Done) };
    person.agent_says(changed);
    let sent = person.clicks(DESKTOP, SHOW_CHANGES);
    let show = r#"{"msg_type":"show","payload":{"from":4,"to":6}}"#;
    let open = format!(r#"desktop os.open {{"app":"history","message":{show},"reuse":true}}"#);
    assert_sent(&sent, &[&open]);
    assert!(person.has(UNDO), "the answer stays, so that undo is still there");
}

#[test]
fn a_failed_request_can_be_tried_again_and_a_long_answer_kept() {
    let mut person = notes_and_files();
    person.agent_says(exchange("1", "", Outcome::Failed("No connection.".into())));
    let sent = person.clicks(DESKTOP, RETRY);
    assert_sent(&sent, &[r#"notes os.ask {"prompt":"request 1"}"#]);

    person.agent_says(exchange("2", "a\nb", Outcome::Done));
    assert!(!person.has(SAVE));
    person.agent_says(exchange("3", "a\nb\nc\nd", Outcome::Done));
    let sent = person.clicks(DESKTOP, SAVE);
    let note = r#"{"body":"a\nb\nc\nd","title":"request 3"}"#;
    let open = format!(
        r#"desktop os.open {{"app":"notes","message":{{"msg_type":"write","payload":{note}}},"reuse":true}}"#
    );
    assert_sent(&sent, &[&open]);
}

#[test]
fn work_can_be_stopped_with_the_button_or_with_escape() {
    let mut person = notes_and_files();
    person.agent_says(exchange("1", "", Outcome::Working));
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
fn tab_accepts_the_suggestion_from_the_box_too() {
    let hint = json!([
        { "type": "input", "id": "line" },
        { "type": "button", "id": ACCEPT_SUGGESTION, "label": "Add milk", "kind": "ghost" }
    ]);
    let mut person = person(vec![window("todo", [50, 50, 200, 100], hint)]);
    person.opens_the_box();
    assert_sent(&person.presses(Key::Tab), &["todo os.accept_ghost {}"]);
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
    person.agent_says(exchange("1", "", Outcome::Working));
    person.desktop.windows.push(new("made by the agent"));
    assert!(person.box_is_open());
    assert!(person.controller.is_waiting(), "the dots move");
}

#[test]
fn an_answer_in_the_terminal_does_not_open_the_box() {
    let mut person = notes_and_files();
    let shown = |id: &str, undo_to| Exchange {
        shown_in_window: true,
        undo_to,
        ..exchange(id, "Two files.", Outcome::Done)
    };
    person.agent_says(shown("1", None));
    assert!(!person.box_is_open());
    person.agent_says(shown("2", Some(3)));
    assert!(person.box_is_open() && person.has(UNDO), "what changed can be undone here");
}

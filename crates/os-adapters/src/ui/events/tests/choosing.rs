//! Changing the mode of a conversation in the agent box.

use os_core::{Conversation, Mode, Outcome, yolo_warning};

use super::asking::run;
use super::*;
use crate::ui::mode::{BOX_NO_YOLO, BOX_START_YOLO, BOX_UNDO_YOLO, MODE};
use crate::ui::view_state::DESKTOP;

const AUTO: &str = "box.mode:auto";
const YOLO: &str = "box.mode:yolo";

/// Somebody at this computer, where the OS knows modes, with the box open about Notes.
fn person_with_modes() -> Person {
    let mut person = notes_and_files();
    person.has_mode(DESKTOP, Mode::Ask);
    person.controller.view.agent_box.can_search = true;
    person.opens_the_box();
    person
}

impl Person {
    fn has_mode(&mut self, id: &str, mode: Mode) {
        let conversations = &mut self.desktop.agent.conversations;
        conversations.retain(|it| it.id != id);
        conversations.push(Conversation { id: id.into(), mode, ..Conversation::default() });
    }
}

#[test]
fn the_choice_is_about_the_conversation_with_the_window() {
    let mut person = person_with_modes();
    person.clicks(DESKTOP, MODE);
    let sent = person.clicks(DESKTOP, AUTO);
    assert_sent(&sent, &[r#"desktop os.mode {"id":"notes","mode":"auto"}"#]);
    assert!(!person.has(AUTO), "the choice is over");

    person.has_mode("notes", Mode::Auto);
    person.clicks(DESKTOP, MODE);
    assert_sent(&person.clicks(DESKTOP, AUTO), &[]);
}

#[test]
fn the_box_in_the_window_of_a_work_is_about_that_work() {
    let mut person = person_with_modes();
    let work =
        Conversation { id: "matter:3".into(), window: "notes".into(), ..Conversation::default() };
    person.desktop.agent.conversations.push(work);
    person.clicks(DESKTOP, MODE);
    let sent = person.clicks(DESKTOP, AUTO);
    assert_sent(&sent, &[r#"desktop os.mode {"id":"matter:3","mode":"auto"}"#]);
}

#[test]
fn the_arrows_go_through_the_modes() {
    let mut person = person_with_modes();
    person.agent_says(run("1", "", Outcome::Done));
    person.clicks(DESKTOP, MODE);
    person.presses(Key::Down);
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"desktop os.mode {"id":"notes","mode":"auto"}"#]);
    person.types("next");
    assert_eq!(person.draft(), "next");

    person.clicks(DESKTOP, MODE);
    (0..3).for_each(|_| drop(person.presses(Key::Up)));
    assert!(!person.has(BOX_START_YOLO));
    assert_sent(&person.presses(Key::Enter), &[]);
    assert!(person.has(BOX_START_YOLO), "from the first one up are the last ones");
}

#[test]
fn yolo_begins_only_after_the_whole_warning() {
    let mut person = person_with_modes();
    person.clicks(DESKTOP, MODE);
    assert_sent(&person.clicks(DESKTOP, YOLO), &[]);
    for sentence in yolo_warning(false) {
        assert!(person.finds(sentence).is_some_and(|(_, shows)| shows), "{sentence}");
    }
    assert_sent(&person.clicks(DESKTOP, BOX_START_YOLO), &[]);
    assert!(person.has(BOX_START_YOLO), "nobody can read that fast");
    person.waits();
    let sent = person.clicks(DESKTOP, BOX_START_YOLO);
    let yolo = r#"desktop os.mode {"id":"notes","mode":"yolo","understood":true}"#;
    assert_sent(&sent, &[yolo]);
    assert!(!person.has(BOX_START_YOLO));
}

#[test]
fn the_warning_can_be_left() {
    let mut person = person_with_modes();
    for button in [Some(BOX_NO_YOLO), None] {
        person.clicks(DESKTOP, MODE);
        person.clicks(DESKTOP, YOLO);
        person.waits();
        let sent = match button {
            Some(button) => person.clicks(DESKTOP, button),
            None => person.presses(Key::Escape),
        };
        assert_sent(&sent, &[]);
        assert!(!person.has(BOX_START_YOLO) && person.box_is_open());
    }
}

#[test]
fn another_window_in_front_ends_the_choice() {
    let mut person = person_with_modes();
    person.clicks(DESKTOP, MODE);
    person.clicks(DESKTOP, YOLO);
    person.waits();
    person.desktop.focused = Some("files".into());
    assert!(!person.has(BOX_START_YOLO));
}

#[test]
fn the_taskbar_shows_yolo_and_the_choice_can_take_it_back() {
    let mut person = person_with_modes();
    person.has_mode("notes", Mode::Yolo);
    assert_eq!(person.ask_label(), "YOLO");
    person.agent_says(run("1", "", Outcome::Working));
    assert_eq!(person.ask_label(), "Working");
    person.clicks(DESKTOP, MODE);
    assert!(!person.has(BOX_UNDO_YOLO), "nothing has changed yet");
    person.presses(Key::Escape);

    // Going back to Ask doesn't take away the way back.
    person.has_mode("notes", Mode::Ask);
    person.desktop.agent.conversations.last_mut().unwrap().can_undo_yolo = true;
    person.clicks(DESKTOP, MODE);
    let sent = person.clicks(DESKTOP, BOX_UNDO_YOLO);
    assert_sent(&sent, &[r#"desktop os.undo_run {"conversation":"notes"}"#]);
}

#[test]
fn a_guest_sees_the_mode_and_cannot_change_it() {
    let mut person = person_with_modes();
    person.controller.view.agent_box.can_search = false;
    person.clicks(DESKTOP, MODE);
    assert!(person.has(MODE) && !person.has(AUTO));
}

#[test]
fn without_modes_there_is_no_choice() {
    let mut person = notes_and_files();
    person.opens_the_box();
    assert!(!person.has(MODE));
}

//! Private files in the original apps: the person opens them, an agent asks first, however it gets the
//! app to open them.

use super::*;
use crate::harness::agent;

impl Desk {
    fn agent(&mut self, window: &str, msg_type: &str, payload: Value) {
        self.os.dispatch(Message::new(agent(), window, msg_type, payload)).unwrap();
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    fn is_asking(&mut self) -> bool {
        self.asked().is_some()
    }

    fn asked(&mut self) -> Option<String> {
        match self.os.desktop().questions.into_iter().next()? {
            UiNode::Permission { action, .. } => Some(action),
            _ => None,
        }
    }
}

#[test]
fn notes_asks_before_it_opens_a_private_file_for_the_agent() {
    let mut desk = desk(&[(".env", "KEY=abc")]);
    desk.open("notes");
    desk.agent("notes", "open_file", json!({ "path": ".env" }));
    assert_eq!(desk.asked().unwrap(), "The agent wants to read .env");
    let text = desk.text("notes");
    assert!(desk.is_asking() && !text.contains("abc"), "{text}");
}

#[test]
fn a_private_file_does_not_come_in_after_a_note_was_saved() {
    let mut desk = desk(&[(".env", "KEY=abc")]);
    desk.open("notes");
    // Notes saves what is on the page first, and opens the file when the OS says that it did.
    desk.agent("notes", "title", json!({ "value": "x" }));
    desk.agent("notes", "open_file", json!({ "path": ".env" }));
    let text = desk.text("notes");
    assert!(desk.is_asking() && !text.contains("abc"), "{text}");
}

#[test]
fn files_asks_before_it_shows_a_private_folder_to_the_agent() {
    let mut desk = desk(&[(".ssh/id_rsa", "abc")]);
    desk.open("files");
    desk.agent("files", "show", json!({ "path": ".ssh", "is_dir": true }));
    assert!(desk.asked().unwrap().ends_with("wants to look into the folder .ssh"));
    assert!(desk.is_asking() && !desk.text("files").contains("id_rsa"));
}

#[test]
fn files_asks_before_it_selects_a_private_file_for_the_agent() {
    let mut desk = desk(&[("id_rsa", "abc")]);
    desk.open("files");
    // The folder may be listed, and then Files reads what is selected.
    desk.agent("files", "show", json!({ "path": "id_rsa" }));
    assert!(desk.is_asking() && !desk.text("files").contains("abc"));
}

#[test]
fn the_search_of_the_agent_shows_no_lines_of_private_files() {
    let mut desk = desk(&[(".env", "KEY=milk"), ("a.txt", "oat milk")]);
    desk.open("files");
    desk.click("files", "search");
    desk.agent("files", "find", json!({ "value": "milk" }));
    let text = desk.text("files");
    assert!(text.contains("oat milk") && !text.contains("KEY="), "{text}");
}

#[test]
fn the_person_opens_a_private_file_and_sees_what_changes_in_it() {
    let mut desk = desk(&[(".env", "KEY=abc")]);
    desk.open("notes");
    desk.os
        .dispatch(Message::new(Actor::Human, "notes", "open_file", json!({ "path": ".env" })))
        .unwrap();
    assert!(!desk.is_asking() && desk.text("notes").contains("KEY=abc"));
    std::fs::write(desk.home.path().join(".env"), "KEY=other").unwrap();
    desk.os.files_changed();
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    assert!(!desk.is_asking() && desk.text("notes").contains("KEY=other"));
}

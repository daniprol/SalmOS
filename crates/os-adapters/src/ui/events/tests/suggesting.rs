//! Ideas in the agent box: asking for them, choosing one, and what they are about.

use os_core::{Ideas, IdeasState, OfferedIdea, Outcome};

use super::asking::run;
use super::*;
use crate::ui::agent_box::{GO_ON, IDEA, IDEAS, numbered};
use crate::ui::view_state::DESKTOP;

const SUGGEST: &str = "ctrl+shift+space";

impl Person {
    fn wants_ideas(&mut self) -> Vec<Message> {
        self.holds(SUGGEST)
    }

    /// The answer of the model. An idea with a request is one for the agent.
    fn gets(&mut self, window_id: &str, ideas: &[(&str, &str)]) {
        let offered = |(label, request): &(&str, &str)| OfferedIdea {
            label: label.to_string(),
            request: request.to_string(),
        };
        let state = IdeasState::Found(ideas.iter().map(offered).collect());
        let window_id = window_id.into();
        self.desktop.agent.ideas = Some(Ideas { window_id, for_selection: false, state });
    }

    fn sees_ideas(&mut self) -> usize {
        (0..9).filter(|index| self.has(&numbered(IDEA, *index))).count()
    }
}

const TWO: [(&str, &str); 2] = [("Add a title", ""), ("Sum it up", "Add a short summary")];

#[test]
fn the_keyboard_asks_for_ideas_and_chooses_one() {
    let mut person = notes_and_files();
    assert_sent(&person.wants_ideas(), &["notes os.suggest {}"]);
    assert!(person.box_is_open());
    assert_sent(&person.presses(Key::Enter), &[]);
    person.gets("notes", &TWO);
    assert_eq!(person.sees_ideas(), 2);
    for key in [Key::Down, Key::Down, Key::Up] {
        assert_sent(&person.presses(key), &[]);
    }
    assert_sent(&person.presses(Key::Enter), &[r#"notes os.accept_idea {"index":0}"#]);
    assert!(!person.box_is_open(), "it is done, so there is nothing to see here");

    person.wants_ideas();
    person.presses(Key::Down);
    assert_sent(&person.presses(Key::Enter), &[r#"notes os.accept_idea {"index":1}"#]);
    assert!(person.box_is_open(), "the box shows what the agent does");
    assert_eq!(person.sees_ideas(), 0);
}

#[test]
fn the_mouse_asks_and_chooses_too() {
    let mut person = notes_and_files();
    person.opens_the_box();
    assert_sent(&person.clicks(DESKTOP, IDEAS), &["notes os.suggest {}"]);
    person.gets("notes", &TWO);
    let sent = person.clicks(DESKTOP, &numbered(IDEA, 1));
    assert_sent(&sent, &[r#"notes os.accept_idea {"index":1}"#]);
}

#[test]
fn escape_closes_the_ideas_and_does_not_stop_the_agent() {
    let mut person = notes_and_files();
    person.agent_says(run("1", "", Outcome::Working));
    person.wants_ideas();
    person.gets("notes", &TWO);
    assert_sent(&person.presses(Key::Escape), &[]);
    assert!(!person.box_is_open());
    person.opens_the_box();
    assert_eq!(person.sees_ideas(), 0, "nobody asked for them now");
}

#[test]
fn who_types_wants_something_else() {
    let mut person = notes_and_files();
    person.wants_ideas();
    person.gets("notes", &TWO);
    person.types("add tags");
    assert_eq!(person.sees_ideas(), 0);
    assert_sent(&person.presses(Key::Enter), &[r#"notes os.ask {"prompt":"add tags"}"#]);
}

#[test]
fn ideas_for_another_window_are_not_shown() {
    let mut person = notes_and_files();
    person.wants_ideas();
    person.gets("files", &TWO);
    assert_eq!(person.sees_ideas(), 0);
    assert_sent(&person.presses(Key::Enter), &[]);
}

#[test]
fn ideas_are_about_what_is_selected() {
    let mut person = notes_and_files();
    person.clicks("notes", "title");
    person.presses_ctrl(Key::Char('a'));
    let about = [r#"notes os.suggest {"selected":"Salmon"}"#];
    assert_sent(&person.wants_ideas(), &about);
    // The keyboard is in the box now, and it is still about the same text.
    assert_sent(&person.wants_ideas(), &about);
    person.presses(Key::Escape);
    person.clicks("notes", "body");
    assert_sent(&person.wants_ideas(), &["notes os.suggest {}"]);
}

#[test]
fn nobody_asks_a_model_when_there_is_none() {
    let mut person = notes_and_files();
    person.desktop.agent.connected = false;
    assert_sent(&person.wants_ideas(), &[]);
    assert!(person.box_is_open(), "it says how to get one");
}

#[test]
fn enter_in_the_empty_box_goes_on_with_what_the_person_did() {
    let mut person = notes_and_files();
    person.controller.view.agent_box.can_search = true;
    person.opens_the_box();
    assert!(!person.has(GO_ON));
    assert_sent(&person.presses(Key::Enter), &[]);

    person.desktop.agent.can_go_on = Some("notes".into());
    assert!(person.has(GO_ON));
    assert_sent(&person.presses(Key::Enter), &[r#"notes os.ask {"go_on":true}"#]);
    assert!(person.box_is_open());
    assert_sent(&person.clicks(DESKTOP, GO_ON), &[r#"notes os.ask {"go_on":true}"#]);
    person.agent_says(run("1", "", Outcome::Working));
    assert!(!person.has(GO_ON), "one after the other");
}

#[test]
fn nobody_is_asked_to_go_on_who_wants_something_else() {
    let mut person = notes_and_files();
    person.desktop.agent.can_go_on = Some("notes".into());
    person.opens_the_box();
    assert!(!person.has(GO_ON), "not on a guest's screen");
    person.controller.view.agent_box.can_search = true;
    assert!(person.has(GO_ON));
    person.types("x");
    assert!(!person.has(GO_ON));
    person.presses(Key::Backspace);
    person.wants_ideas();
    assert!(!person.has(GO_ON));
    person.presses(Key::Escape);
    person.desktop.agent.can_go_on = Some("files".into());
    person.opens_the_box();
    assert!(!person.has(GO_ON), "it is another window");
}

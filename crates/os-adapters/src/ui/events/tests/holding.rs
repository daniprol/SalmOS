//! Files that the person holds over the screen, drops and pastes.

use os_core::{Held, Target};

use super::*;
use crate::ui::view_state::DESKTOP;

fn pdf() -> Vec<Held> {
    vec![Held { name: "a.pdf".into(), is_dir: false }]
}

impl Person {
    /// Returns the words on the label.
    fn holds_files(&mut self, at: Option<(i32, i32)>) -> [String; 2] {
        self.see(|controller, desktop, layout| {
            controller.hold_files(pdf(), at, desktop, layout);
            controller.view.held.clone().unwrap().words
        })
    }

    fn would_paste(&mut self) -> Option<Target> {
        self.see(|controller, desktop, _| controller.paste_target(desktop))
    }
}

#[test]
fn the_label_says_what_happens_where_the_files_are_held() {
    let mut person = notes_and_files();
    if let UiNode::Window { takes, .. } = &mut person.desktop.windows[0] {
        *takes =
            serde_json::from_value(json!([{ "id": "add", "label": "Add it", "endings": ["*"] }]))
                .unwrap();
    }
    let id = person.desktop.windows[0].id().unwrap().to_string();
    let title = match &person.desktop.windows[0] {
        UiNode::Window { title, .. } => title.clone(),
        _ => unreachable!(),
    };
    let rect = person.see(|_, _, layout| layout.windows[0][0].rect);
    let at = (rect.x + 5, rect.y + 5);
    assert_eq!(person.holds_files(Some(at)), ["Add it".to_string(), format!("a.pdf · {title}")]);
    assert_eq!(person.controller.let_go_of_files(), Some(Target::Window(id)));
    assert_eq!(person.controller.let_go_of_files(), None, "only once");
}

#[test]
fn files_from_here_do_not_go_to_another_computer() {
    let mut person = notes_and_files();
    person.desktop.device = "Laptop".into();
    let [words, _] = person.holds_files(None);
    assert!(words.contains("other computer"), "{words}");
    assert_eq!(person.controller.let_go_of_files(), None);
    assert_eq!(person.would_paste(), None);
}

#[test]
fn a_paste_goes_where_the_keyboard_is() {
    let mut person = notes_and_files();
    let front = person.desktop.focused.clone().unwrap();
    assert_eq!(person.would_paste(), Some(Target::Window(front)));
    person.desktop.agent.connected = true;
    person.presses_ctrl(Key::Char('k'));
    assert_eq!(person.would_paste(), Some(Target::Agent));
}

#[test]
fn files_for_the_agent_go_along_with_the_next_question_only() {
    let mut person = notes_and_files();
    person.desktop.agent.connected = true;
    let paths = vec!["Downloads/a.pdf".to_string(), "Downloads/b.pdf".to_string()];
    person.see(|controller, desktop, _| controller.give_files(paths.clone(), desktop));
    assert!(person.view().is_asking(), "the box opens for them");
    let first = person.see(|_, _, layout| layout.find(DESKTOP, "box.file:0").is_some());
    assert!(first, "each has a button that takes it away");
    person.clicks(DESKTOP, "box.file:0");
    person.types("what is it");
    let sent = person.presses(Key::Enter);
    assert_eq!(sent[0].payload["files"], json!(["Downloads/b.pdf"]));
    person.types("and now");
    assert!(person.presses(Key::Enter)[0].payload.get("files").is_none());
}

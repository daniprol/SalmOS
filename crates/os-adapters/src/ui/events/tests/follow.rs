use os_look::widgets::Act;

use super::*;
use crate::ui::layout::Parts;
use crate::ui::view_state::WINDOW_BODY;

#[test]
fn a_window_in_front_gets_the_keyboard_where_there_is_something_to_write() {
    let mut person = notes_and_files();
    assert_eq!(person.view().focus, Some(key("notes", "body")), "the title is written already");
    assert_eq!(person.view().caret.position, 0);
    person.desktop.focused = Some("files".into());
    assert_eq!(person.view().focus, None, "it has no input");
    person.app_sets("notes", "title", "");
    person.desktop.focused = Some("notes".into());
    assert_eq!(person.view().focus, Some(key("notes", "title")));
}

#[test]
fn a_click_in_a_window_behind_keeps_its_focus_when_the_window_arrives_in_front() {
    let mut person = notes_and_files();
    person.clicks("files", "files");
    assert_eq!(person.view().focus, Some(key("files", "files")));
    person.desktop.focused = Some("files".into());
    assert_eq!(person.view().focus, Some(key("files", "files")));
}

#[test]
fn everything_about_a_closed_window_is_forgotten() {
    let mut person = notes_and_files();
    person.clicks("notes", "pinned");
    person.presses_mouse(340, 50);
    person.moves(360, 60);
    person.desktop.windows.pop();
    person.desktop.focused = Some("files".into());
    let mouse = person.controller.mouse;
    let caret = person.view().caret;
    assert_eq!(*person.view(), ViewState { caret, ..ViewState::default() });
    assert_sent(&person.releases_mouse(mouse.0, mouse.1), &[]);
}

#[test]
fn a_widget_that_disappears_loses_focus_and_its_menu() {
    let mut person = notes_and_files();
    person.clicks("notes", "size");
    assert!(person.view().open.is_some());
    person.desktop.windows[1] = window("notes", [300, 40, 240, 260], json!([]));
    assert_eq!((person.view().open.clone(), person.view().focus.clone()), (None, None));
}

#[test]
fn a_question_closes_menus_and_gives_the_focus_back() {
    let mut person = notes_and_files();
    person.clicks("notes", "body");
    person.clicks("", "system");
    person.asked("7");
    assert_eq!((person.view().open.clone(), person.view().focus.clone()), (None, None));
    person.asked("8");
    person.desktop.questions = Vec::new();
    assert_eq!(person.view().focus, Some(key("notes", "body")));
}

#[test]
fn a_minimized_window_comes_back_with_its_scroll_position() {
    let mut person = notes_and_files();
    person.desktop.windows.rotate_left(1);
    person.desktop.focused = Some("files".into());
    let (x, y) = person.middle_of("files", "files");
    person.moves(x, y);
    person.does(Input::Wheel { dy: 33 });

    let minimize = person.look_at(&key("files", WINDOW_BODY), |frame| match &frame.parts {
        Parts::Window(part) => {
            part.buttons.iter().find(|(act, _)| *act == Act::Minimize).unwrap().1
        }
        _ => panic!("not a window"),
    });
    assert_sent(&person.clicks_at(minimize.x + 3, minimize.y + 3), &["files os.minimize {}"]);
    let window = person.desktop.windows.pop().unwrap();
    person.desktop.focused = Some("notes".into());
    person.now_ms += 60_000;
    person.view();
    person.desktop.windows.push(window);
    assert_eq!(person.view().scroll_offset("files", "files"), 33);

    person.desktop.windows.pop();
    assert!(person.view().scroll.is_empty(), "it was closed, not minimized");
}

#[test]
fn an_input_for_a_new_name_gets_the_keyboard_with_its_text_selected() {
    let mut person = notes_and_files();
    let rename = |person: &mut Person, value: Option<&str>| {
        let input =
            |value| json!({ "type": "input", "id": "name", "value": value, "select_all": true });
        let cancel = json!({ "type": "button", "id": "cancel", "label": "Cancel" });
        let children: Vec<Value> = value.into_iter().map(input).chain([cancel]).collect();
        person.desktop.windows[1] = window("notes", [300, 40, 240, 260], json!(children));
    };
    rename(&mut person, None);
    assert_eq!(person.view().focus, None);
    rename(&mut person, Some("old.txt"));
    assert_eq!(person.view().focus, Some(key("notes", "name")));
    assert_eq!(person.view().caret.anchor, 0);
    assert_sent(&person.types("n"), &[r#"notes name {"value":"n"}"#]);

    assert_sent(&person.presses(Key::Escape), &["notes cancel {}"]);

    // Only once: the person can go elsewhere.
    person.controller.view.focus = None;
    assert_eq!(person.view().focus, None);
    rename(&mut person, None);
    person.view();
    person.presses_ctrl(Key::Char('k'));
    rename(&mut person, Some("old.txt"));
    assert!(person.view().is_asking(), "the person writes to the agent");
    assert_ne!(person.view().focus, Some(key("notes", "name")));
}

use super::*;
use crate::ui::layout::ALLOW;
use crate::ui::view_state::MAGIC_BAR;

#[test]
fn shortcuts_work_everywhere() {
    let mut person = notes_and_files();
    person.clicks("notes", "title");
    assert_sent(&person.presses_ctrl(Key::Char('z')), &["desktop os.undo {}"]);
    assert_sent(&person.presses_ctrl(Key::Char('y')), &["desktop os.redo {}"]);
    let mods = Mods { ctrl: true, shift: true, alt: false };
    let redo = person.does(Input::Key { key: Key::Char('z'), mods });
    assert_sent(&redo, &["desktop os.redo {}"]);
    assert_sent(&person.presses_ctrl(Key::Char('w')), &["notes os.close {}"]);
    assert_sent(&person.presses_ctrl(Key::Tab), &["files os.focus {}"]);
    assert_sent(&person.presses(Key::F6), &["files os.focus {}"]);
    assert_sent(&person.presses_ctrl(Key::Char('k')), &[]);
    assert_eq!(person.view().focus, Some(key("notes", MAGIC_BAR)));
}

#[test]
fn tab_visits_every_widget_and_shift_tab_goes_back() {
    let mut person = notes_and_files();
    person.clicks("notes", "save");
    let mut visited = Vec::new();
    for _ in 0..7 {
        person.presses(Key::Tab);
        visited.push(person.view().focus.clone().unwrap().widget);
    }
    assert_eq!(visited, [MAGIC_BAR, "title", "body", "pinned", "size", "tabs", "save"]);
    person.presses_shift(Key::Tab);
    assert_eq!(person.view().focus, Some(key("notes", "tabs")));
}

#[test]
fn tab_accepts_a_suggestion_and_escape_refuses_it() {
    let hint = json!([
        { "type": "input", "id": "line" },
        { "type": "button", "id": "os.accept_ghost", "label": "Add milk", "kind": "ghost" }
    ]);
    let mut person = person(vec![window("todo", [50, 50, 200, 100], hint)]);
    assert_sent(&person.presses(Key::Tab), &["todo os.accept_ghost {}"]);
    assert_sent(&person.presses(Key::Escape), &["todo os.dismiss_ghost {}"]);
}

#[test]
fn space_and_enter_use_the_focused_widget() {
    let mut person = notes_and_files();
    person.clicks("notes", "save");
    assert_sent(&person.presses(Key::Enter), &["notes save {}"]);
    assert_sent(&person.types(" "), &["notes save {}"]);
    person.clicks("notes", "pinned");
    assert_sent(&person.types(" "), &[r#"notes pinned {"checked":false}"#]);
    assert_sent(&person.types("x"), &[]);
}

#[test]
fn arrows_choose_rows_and_tabs_and_scroll_to_them() {
    let mut person = notes_and_files();
    person.desktop.focused = Some("files".into());
    person.clicks("files", "files");
    assert_sent(&person.presses(Key::Down), &[r#"files files {"index":1}"#]);
    assert_sent(&person.presses(Key::Up), &[r#"files files {"index":0}"#]);
    assert_sent(&person.presses(Key::Enter), &[r#"files files {"index":0,"open":true}"#]);
    assert_sent(&person.presses(Key::End), &[r#"files files {"index":29}"#]);
    let area = person.look_at(&key("files", "files"), |list| list.scroll_area().unwrap().clone());
    assert_eq!(area.offset, area.max);

    let mut person = notes_and_files();
    person.presses_shift(Key::Tab);
    person.presses_shift(Key::Tab);
    person.presses_shift(Key::Tab);
    assert_sent(&person.presses(Key::Right), &[r#"notes tabs {"index":1}"#]);
    assert_sent(&person.presses(Key::Left), &[]);
}

#[test]
fn the_menu_bar_works_without_a_mouse() {
    let mut person = notes_and_files();
    person.presses(Key::F10);
    person.presses(Key::Down);
    assert_eq!(person.view().popup_item, Some(2), "the dividing line is skipped");
    assert_sent(&person.presses(Key::Enter), &[r#"os_bar system {"index":2}"#]);

    person.presses(Key::F10);
    person.presses(Key::Left);
    person.presses(Key::Up);
    assert_eq!(person.view().open, Some(key("", "theme")));
    assert_sent(&person.presses(Key::Enter), &[r#"os_bar theme {"index":1}"#]);

    person.presses(Key::F10);
    assert_sent(&person.presses(Key::Escape), &[]);
    assert_eq!(person.view().open, None);
}

#[test]
fn a_select_works_without_a_mouse() {
    let mut person = notes_and_files();
    person.clicks("notes", "pinned");
    person.presses(Key::Tab);
    person.types(" ");
    person.presses(Key::Down);
    assert_sent(&person.presses(Key::Enter), &[r#"notes size {"index":1}"#]);
}

#[test]
fn icons_work_without_a_mouse() {
    let mut person = person(Vec::new());
    person.presses(Key::Tab);
    person.presses(Key::Down);
    assert_sent(&person.presses(Key::Enter), &[r#"desktop os.open {"arg":"files"}"#]);
}

#[test]
fn a_question_takes_the_keyboard_and_starts_on_deny() {
    let mut person = notes_and_files();
    person.asked("7");
    person.waits();
    assert_sent(&person.presses_ctrl(Key::Char('w')), &[]);
    assert_sent(&person.types("abc"), &[]);
    assert_sent(&person.presses(Key::Enter), &[r#"desktop os.deny {"arg":"7"}"#]);
    person.presses(Key::Tab);
    assert_eq!(person.view().focus, Some(key("7", ALLOW)));
    assert_sent(&person.types(" "), &[r#"desktop os.permit {"arg":"7"}"#]);
    assert_sent(&person.presses(Key::Escape), &[r#"desktop os.deny {"arg":"7"}"#]);
    person.presses(Key::Tab);
    assert_sent(&person.presses(Key::Enter), &[r#"desktop os.deny {"arg":"7"}"#]);
}

#[test]
fn a_guest_waits_for_an_answer_and_cannot_give_one() {
    let mut guest = notes_and_files();
    guest.asked("");
    guest.waits();
    for key in [Key::Escape, Key::Enter, Key::Tab, Key::Enter] {
        assert_sent(&guest.presses(key), &[]);
    }
    assert_sent(&guest.clicks("notes", "save"), &[]);
}

#[test]
fn only_the_buttons_of_a_question_work_and_not_before_it_can_be_read() {
    let mut person = notes_and_files();
    person.asked("7");
    assert_sent(&person.clicks("7", ALLOW), &[]);
    assert_sent(&person.presses(Key::Enter), &[]);
    person.waits();
    assert_sent(&person.clicks("7", ALLOW), &[r#"desktop os.permit {"arg":"7"}"#]);
    assert_sent(&person.clicks("notes", "save"), &[]);
    person.asked("8");
    assert_sent(&person.clicks("8", ALLOW), &[]);
}

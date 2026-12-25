//! The magic bar of the desktop.

use super::*;
use crate::ui::view_state::{DESKTOP, MAGIC_BAR};

fn presses_ctrl_shift_k(person: &mut Person) -> Vec<Message> {
    let mods = Mods { ctrl: true, shift: true, alt: false };
    person.does(Input::Key { key: Key::Char('k'), mods })
}

#[test]
fn without_a_window_the_agent_is_asked_about_the_desktop() {
    let mut person = person(Vec::new());
    person.presses_ctrl(Key::Char('k'));
    person.types("make a timer");
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"desktop os.ask {"prompt":"make a timer"}"#]);
    assert!(!person.view().is_asking());
}

#[test]
fn escape_gives_the_keyboard_back_to_the_window_and_keeps_the_draft() {
    let mut person = notes_and_files();
    presses_ctrl_shift_k(&mut person);
    person.types("tidy up");
    person.desktop.focused = Some("files".into());
    assert!(person.view().is_asking(), "a new window in front does not interrupt");
    person.desktop.focused = Some("notes".into());
    assert_sent(&person.presses(Key::Escape), &[]);
    assert_eq!(person.view().focus, Some(key("notes", "body")));
    assert_eq!(person.reads(DESKTOP, MAGIC_BAR), "tidy up");
}

#[test]
fn the_mouse_opens_it_and_a_click_elsewhere_closes_it() {
    let mut person = notes_and_files();
    let closed = person.rect(DESKTOP, MAGIC_BAR);
    assert_sent(&person.clicks(DESKTOP, MAGIC_BAR), &[]);
    assert!(person.view().is_asking());
    let open = person.rect(DESKTOP, MAGIC_BAR);
    assert!(open.w > closed.w && open.y < closed.y);
    person.clicks_at(open.x + 40, open.y + 12);
    assert!(person.view().is_asking(), "it is above the windows");
    assert_sent(&person.clicks("notes", "save"), &["notes save {}"]);
    assert!(!person.view().is_asking());
}

#[test]
fn a_window_never_covers_a_part_of_it() {
    let mut person = person(vec![window("low", [200, 300, 200, 100], json!([]))]);
    let is_there =
        |person: &mut Person| person.see(|_, _, layout| layout.find(DESKTOP, MAGIC_BAR).is_some());
    assert!(!is_there(&mut person));
    presses_ctrl_shift_k(&mut person);
    assert!(is_there(&mut person), "open, it is above the window");
}

#[test]
fn a_menu_can_open_it() {
    let mut person = person(Vec::new());
    person.presses(Key::F10);
    person.presses(Key::Up);
    assert_sent(&person.presses(Key::Enter), &[]);
    assert!(person.view().is_asking());
}

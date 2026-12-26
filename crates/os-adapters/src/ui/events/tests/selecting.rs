//! Selecting several rows.

use super::context::{app_selects, file_manager};
use super::*;

const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false, meta: false };
const SHIFT: Mods = Mods { ctrl: false, shift: true, alt: false, meta: false };

impl Person {
    fn clicks_one_of(&mut self, index: usize, mods: Mods) -> Vec<Message> {
        self.waits();
        let (x, y) = self.row("files", index);
        let mut messages = self.does(Input::MouseDown { x, y, mods });
        messages.extend(self.releases_mouse(x, y));
        messages
    }

    /// The rows that the person sees as selected.
    fn selected(&mut self) -> Vec<usize> {
        let list = key("files", "files");
        self.see(|_, desktop, _| {
            find::selected_rows(find::node(desktop, &list).unwrap()).unwrap().to_vec()
        })
    }
}

fn chose(index: usize, rows: &[usize]) -> String {
    let rows: Vec<String> = rows.iter().map(usize::to_string).collect();
    format!(r#"files files {{"index":{index},"selected":[{}]}}"#, rows.join(","))
}

#[test]
fn clicks_with_ctrl_and_shift_select_several_rows() {
    let mut person = file_manager();
    let both = Mods { shift: true, ..CTRL };
    // The app never answers here, and still no step gets lost.
    for (index, mods, rows) in [
        (2, Mods::default(), &[2][..]),
        (4, SHIFT, &[2, 3, 4]),
        (1, SHIFT, &[1, 2]),
        (5, CTRL, &[1, 2, 5]),
        (7, both, &[1, 2, 5, 6, 7]),
        (2, CTRL, &[1, 5, 6, 7]),
        (0, Mods::default(), &[0]),
    ] {
        // Fast enough that the app may be late.
        person.now_ms -= person.now_ms.min(400);
        assert_sent(&person.clicks_one_of(index, mods), &[&chose(index, rows)]);
        assert_eq!(person.selected(), rows);
    }
}

#[test]
fn a_late_app_wins_in_the_end() {
    let mut person = file_manager();
    person.clicks_one_of(2, Mods::default());
    person.clicks_one_of(3, CTRL);
    app_selects(&mut person, &[2]);
    assert_eq!(person.selected(), [2, 3]);
    app_selects(&mut person, &[2, 3]);
    assert_eq!(person.selected(), [2, 3]);
    assert!(!person.controller.is_choosing());
    // Something that we never sent, and an app that says nothing.
    app_selects(&mut person, &[6]);
    assert_eq!(person.selected(), [6]);
    person.clicks_one_of(1, Mods::default());
    assert_eq!(person.selected(), [1]);
    person.now_ms += 2000;
    assert_eq!(person.selected(), [6]);
}

#[test]
fn a_click_on_one_of_several_rows_chooses_it_when_the_mouse_is_let_go() {
    let mut person = file_manager();
    app_selects(&mut person, &[1, 2, 3]);
    let (x, y) = person.row("files", 2);
    assert!(person.presses_mouse(x, y).is_empty());
    assert_eq!(person.selected(), [1, 2, 3]);
    assert_sent(&person.releases_mouse(x, y), &[&chose(2, &[2])]);
    // A double click still opens.
    let sent = person.presses_mouse(x, y);
    assert_sent(&sent, &[r#"files files {"index":2,"open":true}"#]);
}

#[test]
fn keys_select_rows_too() {
    let mut person = file_manager();
    person.clicks_one_of(2, Mods::default());
    app_selects(&mut person, &[2]);
    assert_sent(&person.presses_shift(Key::Down), &[&chose(3, &[2, 3])]);
    assert_sent(&person.presses_shift(Key::Down), &[&chose(4, &[2, 3, 4])]);
    assert_sent(&person.presses_shift(Key::Up), &[&chose(3, &[2, 3])]);
    assert_sent(&person.presses_shift(Key::Home), &[&chose(0, &[0, 1, 2])]);
    assert_sent(&person.presses(Key::Down), &[&chose(1, &[1])]);
    assert_sent(&person.presses(Key::Enter), &[r#"files files {"index":1,"open":true}"#]);
    let all: Vec<usize> = (0..8).collect();
    assert_sent(&person.presses_ctrl(Key::Char('a')), &[&chose(1, &all)]);
    assert_sent(&person.presses(Key::Escape), &[r#"files files {"selected":[]}"#]);
    assert!(person.presses(Key::Escape).is_empty());
}

#[test]
fn ctrl_a_in_an_input_is_about_its_text() {
    let mut person = file_manager();
    person.clicks("files", "search");
    assert!(person.presses_ctrl(Key::Char('a')).is_empty());
    assert!(person.selected().is_empty());
    assert_eq!(person.view().caret.anchor, 0);
    // Without an input it is for the list.
    person.presses(Key::Escape);
    let all: Vec<usize> = (0..8).collect();
    assert_sent(&person.presses_ctrl(Key::Char('a')), &[&chose(0, &all)]);
}

#[test]
fn a_click_beside_the_rows_selects_nothing() {
    let mut person = file_manager();
    app_selects(&mut person, &[1, 2]);
    let list = person.rect("files", "files");
    let (x, y) = (list.x + 20, list.bottom() - 6);
    assert!(person.does(Input::MouseDown { x, y, mods: CTRL }).is_empty());
    person.waits();
    assert_sent(&person.clicks_at(x, y), &[r#"files files {"selected":[]}"#]);
    assert!(person.clicks_at(x, y).is_empty());
}

#[test]
fn the_keyboard_is_for_the_rows_when_nothing_else_has_it() {
    let mut person = file_manager();
    app_selects(&mut person, &[2]);
    person.controller.view.focus = None;
    assert_sent(&person.presses(Key::Down), &[&chose(3, &[3])]);
    assert_sent(&person.presses(Key::Enter), &[r#"files files {"index":3,"open":true}"#]);
}

#[test]
fn after_a_click_on_a_button_ctrl_a_still_selects_everything() {
    let mut person = file_manager();
    person.controller.view.focus = Some(key("files", "new"));
    let all: Vec<usize> = (0..8).collect();
    assert_sent(&person.presses_ctrl(Key::Char('a')), &[&chose(0, &all)]);
}

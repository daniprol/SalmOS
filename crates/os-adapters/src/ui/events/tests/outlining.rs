//! The outlines around what an agent changed, over time.

use os_core::{Outlined, OutlinedPart};

use super::*;
use crate::ui::layout::CHANGED_MARK;

fn change(person: &mut Person, turn: u64) {
    let part = OutlinedPart { path: vec![5], column: None };
    let outlined = Outlined { turn, words: vec!["1 new".into()], parts: vec![part] };
    person.desktop.outlined.insert("notes".into(), outlined);
}

/// An agent changes Notes while the person looks at it.
fn changed() -> Person {
    let mut person = notes_and_files();
    person.view();
    person.now_ms = 10_000;
    change(&mut person, 1);
    assert_eq!(strength(&mut person), Some(0.0));
    person
}

fn strength(person: &mut Person) -> Option<f32> {
    person.view().outlined.get("notes").copied()
}

fn due(person: &mut Person) -> Option<u64> {
    person.view();
    person.controller.outline_due_ms().map(|due| due - person.now_ms)
}

#[test]
fn they_come_and_go_and_the_screen_rests_while_nothing_changes() {
    let mut person = changed();
    assert_eq!(due(&mut person), Some(33));
    person.now_ms += 90;
    assert!(strength(&mut person).is_some_and(|it| it > 0.5 && it < 1.0));
    person.now_ms += 90;
    assert_eq!((strength(&mut person), due(&mut person)), (Some(1.0), Some(2200)));
    person.now_ms += 2300;
    assert!(strength(&mut person).is_some_and(|it| it > 0.0 && it < 1.0));
    assert_eq!(due(&mut person), Some(33));
    person.now_ms += 400;
    assert_eq!((strength(&mut person), due(&mut person)), (None, None));
    change(&mut person, 2);
    assert_eq!(strength(&mut person), Some(0.0));
}

#[test]
fn a_screen_that_comes_later_shows_nothing() {
    let mut person = notes_and_files();
    change(&mut person, 7);
    assert_eq!((strength(&mut person), due(&mut person)), (None, None));
    // The person looks at another computer of theirs, and there it is no news either.
    person.desktop.device = "laptop".into();
    change(&mut person, 9);
    assert_eq!(strength(&mut person), None);
    change(&mut person, 10);
    assert_eq!(strength(&mut person), Some(0.0));
}

#[test]
fn whoever_uses_the_window_has_seen_them() {
    let mut person = changed();
    person.now_ms += 500;
    person.moves(400, 300);
    person.clicks_at(100, 200);
    assert_eq!(strength(&mut person), Some(1.0), "that was another window");
    person.desktop.focused = Some("notes".into());
    person.clicks("notes", "body");
    person.now_ms += 100;
    assert!(strength(&mut person).is_some_and(|it| it < 1.0));
    person.now_ms += 400;
    assert_eq!(strength(&mut person), None);

    change(&mut person, 2);
    strength(&mut person);
    person.now_ms += 500;
    person.types("a");
    person.now_ms += 460;
    assert_eq!(strength(&mut person), None);
}

#[test]
fn a_window_that_closes_takes_them_along() {
    let mut person = changed();
    person.desktop.windows.pop();
    assert_eq!(strength(&mut person), None);
}

#[test]
fn an_app_without_the_mark_has_one_meanwhile_that_does_nothing() {
    let mut person = changed();
    person.now_ms += 500;
    let (x, y) = person.middle_of("notes", CHANGED_MARK);
    assert_sent(&person.clicks_at(x, y), &[]);
    person.now_ms += 5_000;
    assert!(!person.see(|_, _, layout| layout.find("notes", CHANGED_MARK).is_some()));
}

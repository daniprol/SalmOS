//! Tips of buttons, with a clock that the test turns.

use super::*;

/// A toolbar with two buttons, of which the second one is disabled.
fn toolbar() -> Person {
    let button = |id: &str, disabled: bool| {
        json!({ "type": "button", "id": id, "label": "", "icon": "trash", "tip": id,
                "disabled": disabled })
    };
    let row = json!([{ "type": "row", "children": [button("new", false), button("gone", true)] },
                     { "type": "button", "id": "plain", "label": "Plain" }]);
    person(vec![window("w", [200, 100, 200, 120], row)])
}

impl Person {
    fn rests_on(&mut self, widget: &str) {
        let (x, y) = self.middle_of("w", widget);
        self.moves(x, y);
    }

    /// The tip that shows some time later.
    fn sees_tip_after(&mut self, ms: u64) -> Option<String> {
        self.now_ms += ms;
        self.see(|_, _, layout| layout.tooltip.as_ref().map(|tooltip| tooltip.text.clone()))
    }
}

#[test]
fn a_tip_shows_after_the_mouse_has_rested_and_the_window_knows_when() {
    let mut person = toolbar();
    person.rests_on("new");
    let due = person.controller.tip_due_ms().unwrap();
    assert_eq!(due, person.now_ms + 600);
    assert!(person.controller.is_waiting());
    assert_eq!(person.sees_tip_after(599), None);
    assert_eq!(person.sees_tip_after(1).as_deref(), Some("new"));
    assert!(!person.controller.is_waiting(), "nothing more will change by itself");
    let (x, y) = person.controller.mouse();
    person.moves(x + 1, y);
    assert_eq!(person.sees_tip_after(0).as_deref(), Some("new"), "still on the button");
}

#[test]
fn a_moving_mouse_does_not_rest() {
    let mut person = toolbar();
    person.rests_on("new");
    assert_eq!(person.sees_tip_after(500), None);
    let (x, y) = person.controller.mouse();
    person.moves(x + 1, y);
    assert_eq!(person.sees_tip_after(500), None);
    assert_eq!(person.sees_tip_after(100).as_deref(), Some("new"));
}

#[test]
fn disabled_buttons_have_tips_and_buttons_without_words_for_it_have_none() {
    let mut person = toolbar();
    person.rests_on("gone");
    assert_eq!(person.sees_tip_after(600).as_deref(), Some("gone"));
    person.rests_on("new");
    assert_eq!(person.sees_tip_after(0), None, "every button has its own 600 ms");
    person.rests_on("plain");
    assert_eq!(person.controller.tip_due_ms(), None);
    assert_eq!(person.sees_tip_after(1000), None);
}

#[test]
fn whatever_the_person_does_hides_the_tip_until_the_mouse_comes_back() {
    let press = |x, y| Input::MouseDown { x, y, mods: Mods::default() };
    let mut person = toolbar();
    let (x, y) = person.middle_of("w", "new");
    let key = Input::Key { key: Key::Down, mods: Mods::default() };
    for input in [press(x, y), key, Input::Text("a".into()), Input::Wheel { dy: 3 }] {
        person.rests_on("new");
        assert!(person.sees_tip_after(600).is_some());
        person.does(input.clone());
        assert_eq!(person.sees_tip_after(0), None, "{input:?}");
        person.does(Input::MouseUp { x, y });
        person.moves(x + 1, y);
        assert_eq!(person.sees_tip_after(2000), None, "{input:?}");
        person.moves(1, 390);
    }
    person.rests_on("new");
    assert!(person.sees_tip_after(600).is_some());
    person.does(Input::MouseLeave);
    assert_eq!(person.sees_tip_after(2000), None);
}

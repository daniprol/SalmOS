//! Who decides what a scrolling widget shows when its content changes.

use super::*;

/// A window with `lines` lines of output.
fn output(lines: usize, follow: bool) -> UiNode {
    let text = vec!["line"; lines].join("\n");
    let children = json!([{ "type": "scroll", "id": "output", "follow": follow, "children": [
        { "type": "text", "content": text, "style": "mono" }
    ]}]);
    window("log", [60, 40, 200, 180], children)
}

impl Person {
    /// The app shows this many lines. Returns how far the text is scrolled, and how far it can be.
    fn sees_lines(&mut self, lines: usize, follow: bool) -> (i32, i32) {
        self.desktop.windows = vec![output(lines, follow)];
        self.look_at(&key("log", "output"), |placed| {
            let area = placed.scroll_area().unwrap();
            (area.offset, area.max)
        })
    }

    fn turns_wheel(&mut self, dy: i32) {
        let (x, y) = self.middle_of("log", "output");
        self.moves(x, y);
        self.does(Input::Wheel { dy });
    }
}

#[test]
fn a_log_shows_its_end_until_the_person_scrolls_up() {
    let mut person = person(vec![output(1, true)]);
    let (offset, max) = person.sees_lines(50, true);
    assert!(max > 0 && offset == max);

    person.turns_wheel(-30);
    assert_eq!(person.sees_lines(60, true).0, max - 30, "nobody pulls them down");
    person.turns_wheel(9999);
    let (offset, max) = person.sees_lines(70, true);
    assert_eq!(offset, max, "back at the end it follows again");

    person.turns_wheel(-30);
    person.sees_lines(1, true);
    person.moves(0, 0);
    let (offset, max) = person.sees_lines(50, true);
    assert_eq!(offset, max, "a cleared log starts again");
}

#[test]
fn a_text_starts_at_the_top_and_stays_at_its_end_once_the_person_went_there() {
    let mut person = person(vec![output(1, false)]);
    person.turns_wheel(30);
    assert_eq!(person.sees_lines(50, false).0, 0);
    person.turns_wheel(9999);
    let (offset, max) = person.sees_lines(60, false);
    assert_eq!(offset, max);
}

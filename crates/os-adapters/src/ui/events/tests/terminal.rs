//! A person at a terminal.

use super::*;
use crate::ui::layout::{Parts, TerminalPart};

/// A window that is only a terminal, with this output, in front of the others.
fn terminal(lines: &[&str], value: &str) -> UiNode {
    let lines: Vec<_> = lines.iter().map(|line| json!({ "text": line })).collect();
    let tree = json!([{
        "type": "terminal", "id": "line", "prompt": "~ $", "value": value, "lines": lines
    }]);
    window("term", [100, 60, 300, 200], tree)
}

fn at_terminal(lines: &[&str], value: &str) -> Person {
    person(vec![window("other", [0, 0, 90, 60], json!([])), terminal(lines, value)])
}

fn line() -> WidgetKey {
    key("term", "line")
}

impl Person {
    fn sees_terminal<T>(&mut self, look: impl FnOnce(&TerminalPart) -> T) -> T {
        self.look_at(&line(), |placed| match &placed.parts {
            Parts::Terminal(part) => look(part),
            _ => panic!("not a terminal"),
        })
    }

    /// The part of the terminal's text that is on this screen, as it is typed.
    fn sees_typed(&mut self) -> String {
        self.sees_terminal(|part| part.text[part.typed_at..].to_string())
    }

    fn sees_selected(&mut self) -> String {
        self.sees_terminal(|part| part.text[part.selection.clone()].to_string())
    }

    /// Where the first letter of a word in the output is.
    fn place_of(&mut self, word: &str) -> (i32, i32) {
        self.sees_terminal(|part| {
            let at = part.text.find(word).unwrap();
            let mut rows = part.shown_rows();
            let (row, y) = rows.find(|(row, _)| row.range.contains(&at)).unwrap();
            (part.x_of(row, at) as i32, y + 4)
        })
    }

    fn sets(&mut self, change: impl FnOnce(&mut UiNode)) {
        let UiNode::Window { children, .. } = self.desktop.windows.last_mut().unwrap() else {
            panic!()
        };
        change(&mut children[0]);
    }

    fn fails(&mut self, failed: bool) {
        self.sets(|node| {
            let UiNode::Terminal { fix, .. } = node else { panic!() };
            *fix = failed;
        });
    }
}

#[test]
fn typing_works_at_once_and_after_everything_that_took_the_keyboard() {
    let mut person = at_terminal(&["hello"], "");
    let sent = person.types("ls");
    assert_sent(&sent, &[r#"term line {"value":"l"}"#, r#"term line {"value":"ls"}"#]);
    person.app_echoes(&sent);

    person.presses_ctrl(Key::Char('k'));
    assert_sent(&person.types("x"), &[]);
    person.presses(Key::Escape);
    assert_eq!(person.view().focus, Some(line()), "after the agent box");
    person.presses(Key::Escape);
    assert_eq!(person.view().focus, Some(line()), "after Escape");
    person.clicks_at(600, 300);
    assert_sent(&person.types("!"), &[r#"term line {"value":"ls!"}"#]);

    person.desktop.focused = Some("other".into());
    person.presses(Key::Escape);
    assert_eq!(person.view().focus, None, "the front window has no terminal");
    person.desktop.focused = Some("term".into());
    assert_eq!(person.view().focus, Some(line()));
}

#[test]
fn enter_runs_the_line_and_the_next_letter_starts_a_new_one() {
    let mut person = at_terminal(&[], "");
    person.types("ls");
    assert_sent(
        &person.presses(Key::Enter),
        &[r#"term line {"cols":32,"rows":7,"submit":true,"value":"ls"}"#],
    );
    // A host far away has not answered yet.
    assert_sent(&person.types("p"), &[r#"term line {"value":"p"}"#]);
    assert_eq!(person.sees_typed(), "p");
    for value in ["l", "ls", "", "p"] {
        person.app_sets("term", "line", value);
        assert_eq!(person.sees_typed(), "p");
    }
    assert!(!person.controller.is_waiting());
}

#[test]
fn enter_while_a_command_runs_leaves_the_line() {
    let mut person = at_terminal(&[], "");
    person.sets(|node| {
        let UiNode::Terminal { busy, .. } = node else { panic!() };
        *busy = true;
    });
    let sent = person.types("ls");
    person.app_echoes(&sent);
    assert_eq!(person.presses(Key::Enter).len(), 1);
    assert_eq!(person.sees_typed(), "ls");
}

#[test]
fn the_keys_of_a_terminal() {
    let mut person = at_terminal(&["output"], "ls -la");
    assert_sent(&person.presses(Key::Up), &[r#"term line {"key":"up"}"#]);
    assert_sent(&person.presses(Key::Down), &[r#"term line {"key":"down"}"#]);
    assert_sent(&person.presses_ctrl(Key::Char('l')), &[r#"term line {"key":"clear"}"#]);
    assert_sent(&person.presses_ctrl(Key::Char('c')), &[r#"term line {"key":"stop"}"#]);
    person.presses(Key::Home);
    assert_sent(&person.presses(Key::Delete), &[r#"term line {"value":"s -la"}"#]);
    person.presses(Key::End);
    assert_sent(&person.presses(Key::Backspace), &[r#"term line {"value":"s -l"}"#]);
    // The line that comes back is another one, and typing goes on at its end.
    person.presses(Key::Home);
    person.presses(Key::Up);
    person.app_sets("term", "line", "make");
    assert_sent(&person.types("!"), &[r#"term line {"value":"make!"}"#]);
}

#[test]
fn ctrl_c_copies_what_is_selected_and_only_then_stops() {
    let mut person = at_terminal(&["one two", "three"], "");
    let (from, to) = (person.place_of("two"), person.place_of("ree"));
    assert_sent(&person.drags(from, to), &[]);
    assert_eq!(person.sees_selected(), "two\nth");
    assert_eq!(person.view().focus, Some(line()));
    assert_sent(&person.presses_ctrl(Key::Char('c')), &[]);
    assert_eq!(person.sees_selected(), "");
    assert_sent(&person.presses_ctrl(Key::Char('v')), &[r#"term line {"value":"two\nth"}"#]);

    let word = person.place_of("three");
    person.clicks_at(word.0, word.1);
    person.clicks_at(word.0, word.1);
    assert_eq!(person.sees_selected(), "three");
    let both = Mods { ctrl: true, shift: true, ..Mods::default() };
    assert_sent(&person.does(Input::Key { key: Key::Char('c'), mods: both }), &[]);
    assert_eq!(person.sees_selected(), "three", "it stays");
    assert_eq!(person.controller.clipboard, "three");
    person.presses(Key::Escape);
    assert_eq!(person.sees_selected(), "");
    assert_sent(&person.does(Input::Key { key: Key::Char('c'), mods: both }), &[]);
    assert_eq!(person.controller.clipboard, "three", "nothing is selected");
    assert_sent(&person.presses_ctrl(Key::Char('c')), &[r#"term line {"key":"stop"}"#]);
}

#[test]
fn the_mouse_moves_the_caret_in_the_typed_line_and_typing_replaces_what_it_selects() {
    let mut person = at_terminal(&["output"], "make all");
    let place = person.place_of("all");
    person.clicks_at(place.0, place.1);
    assert_sent(&person.types("b"), &[r#"term line {"value":"make ball"}"#]);
    let end = person.place_of("ke b");
    let start = person.place_of(" $ ma");
    person.drags(start, end);
    assert_eq!(person.sees_selected(), " $ ma", "the prompt can only be copied");

    let from = person.place_of("ball");
    person.drags(from, (from.0 + 100, from.1));
    assert_eq!(person.sees_selected(), "ball");
    assert_sent(&person.types("x"), &[r#"term line {"value":"make x"}"#]);
    assert_eq!(person.sees_selected(), "");
}

#[test]
fn pasted_lines_wait_for_enter() {
    let mut person = at_terminal(&[], "");
    person.controller.clipboard = "cd notes\r\n\tls\r\n\r\n".into();
    let pasted = r#"term line {"value":"cd notes\n    ls"}"#;
    assert_sent(&person.presses_ctrl(Key::Char('v')), &[pasted]);
    let run = r#"term line {"cols":32,"rows":7,"submit":true,"value":"cd notes\n    ls"}"#;
    assert_sent(&person.presses(Key::Enter), &[run]);
}

#[test]
fn the_output_follows_its_end_until_the_person_reads_above() {
    let many = |count: usize| -> Vec<String> { (0..count).map(|n| format!("row {n}")).collect() };
    let show = |person: &mut Person, count: usize| {
        let lines = many(count);
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        *person.desktop.windows.last_mut().unwrap() = terminal(&lines, "");
    };
    let first = |person: &mut Person| person.sees_terminal(|part| part.shown.start);
    let last = |person: &mut Person| person.sees_terminal(|part| part.rows.len() - part.shown.end);
    let mut person = at_terminal(&[], "");
    show(&mut person, 60);
    person.moves(1, 1);
    show(&mut person, 90);
    assert_eq!(last(&mut person), 0);

    person.presses(Key::PageUp);
    let above = first(&mut person);
    assert!(last(&mut person) > 5);
    show(&mut person, 120);
    assert_eq!(first(&mut person), above, "nobody pulls them down");
    let (x, y) = person.middle_of("term", "line");
    person.moves(x, y);
    let row = person.sees_terminal(|part| part.line_h);
    person.does(Input::Wheel { dy: -4 * row });
    assert_eq!(first(&mut person), above - 4);
    let sent = person.types("l");
    assert_eq!(last(&mut person), 0, "typing shows the line");

    person.app_echoes(&sent);
    person.does(Input::Wheel { dy: -44 });
    person.does(Input::Wheel { dy: 999 });
    show(&mut person, 150);
    assert_eq!(last(&mut person), 0, "at its end it follows again");
}

#[test]
fn the_fix_button_works_with_the_mouse_and_the_keyboard() {
    let mut person = at_terminal(&["failed with code 1"], "");
    person.fails(true);
    assert_sent(&person.clicks("term", "os.fix"), &["term os.fix {}"]);
    assert_sent(&person.types("l"), &[r#"term line {"value":"l"}"#]);

    person.presses(Key::Tab);
    assert_eq!(person.view().focus, Some(key("term", "os.fix")));
    assert_sent(&person.presses(Key::Enter), &["term os.fix {}"]);
    person.fails(false);
    assert_eq!(person.view().focus, Some(line()), "the button is gone");
}

#[test]
fn a_right_click_copies_from_the_output_and_pastes_into_the_line() {
    let mut person = at_terminal(&["salmon soup"], "");
    let at = person.place_of("salmon");
    let soup = person.place_of("soup");
    person.right_clicks_at(at);
    assert_eq!(person.menu()[..3], ["(Copy)", "Paste", "Select everything"]);
    person.presses(Key::Escape);
    person.drags(at, (soup.0 - 4, soup.1));
    assert_eq!(person.sees_selected(), "salmon");
    person.right_clicks_at(at);
    assert_sent(&person.chooses("Copy"), &[]);
    assert_eq!(person.controller.clipboard, "salmon");
    person.right_clicks_at(at);
    assert_sent(&person.chooses("Paste"), &[]);
    assert!(person.controller.takes_paste());
    assert_sent(&person.does(Input::paste()), &[r#"term line {"value":"salmon"}"#]);
}

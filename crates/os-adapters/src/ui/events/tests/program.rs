//! A person uses a program that runs in a terminal.

use super::*;
use crate::ui::layout::Parts;

fn at_program(lines: &[&str]) -> Person {
    let lines: Vec<_> = lines.iter().map(|line| json!({ "text": line })).collect();
    let tree = json!([{
        "type": "terminal", "id": "line", "prompt": "~ $", "value": "", "lines": lines,
        "busy": true, "program": true, "cursor": { "line": 0, "letter": 0 }
    }]);
    person(vec![window("term", [100, 60, 300, 200], tree)])
}

/// What went to the program, without the size.
#[track_caller]
fn keys(messages: &[Message]) -> Vec<String> {
    let mut messages = messages.to_vec();
    for message in &mut messages {
        assert!(message.payload["cols"].is_u64() && message.payload["rows"].is_u64());
        message.payload.as_object_mut().unwrap().retain(|name, _| name != "cols" && name != "rows");
    }
    short(&messages)
}

#[test]
fn a_program_gets_the_keys_and_nobody_else_does() {
    let mut person = at_program(&["Password:"]);
    assert_eq!(
        keys(&person.types("a ")),
        [r#"term os.type {"text":"a"}"#, r#"term os.type {"text":" "}"#,]
    );
    for (key, name) in [
        (Key::Enter, "enter"),
        (Key::Tab, "tab"),
        (Key::Escape, "escape"),
        (Key::Up, "up"),
        (Key::PageUp, "page_up"),
        (Key::F(1), "f1"),
        (Key::F(10), "f10"),
    ] {
        assert_eq!(keys(&person.presses(key)), [format!(r#"term os.type {{"key":"{name}"}}"#)]);
    }
    assert_eq!(keys(&person.presses_shift(Key::Tab)), [r#"term os.type {"key":"back_tab"}"#]);
    for letter in ['c', 'z', 'w', 'l', 'd'] {
        let expected = format!(r#"term os.type {{"key":"ctrl+{letter}"}}"#);
        assert_eq!(keys(&person.presses_ctrl(Key::Char(letter))), [expected]);
    }
    assert_eq!(keys(&person.holds("alt+b")), [r#"term os.type {"key":"alt+b"}"#]);
}

#[test]
fn some_keys_always_belong_to_salmos() {
    let mut person = at_program(&["editing"]);
    person.presses_ctrl(Key::Char('k'));
    assert!(person.view().is_asking());
    assert_sent(&person.types("x"), &[]);
    person.presses(Key::Escape);
    person.presses(Key::F(11));
    assert!(person.view().full_screen);
    assert_sent(&person.holds("alt+left"), &[r#"term os.snap {"side":"left"}"#]);
    assert_sent(
        &person.holds("ctrl+shift+a"),
        &[r#"desktop os.open {"app":"drawer","reuse":true}"#],
    );
    person.asked("q1");
    assert_sent(&person.types("y"), &[]);
}

#[test]
fn a_selection_is_copied_and_pasted_as_one_piece() {
    let mut person = at_program(&["copy this"]);
    let (x, y) = person.look_at(&key("term", "line"), |placed| match &placed.parts {
        Parts::Terminal(part) => (part.x + 1, part.y + 4),
        _ => panic!("not a terminal"),
    });
    person.does(Input::MouseDown { x, y, mods: Mods::default() });
    person.does(Input::MouseMove { x: x + 200, y });
    person.does(Input::MouseUp { x: x + 200, y });
    assert_sent(&person.presses_ctrl(Key::Char('c')), &[]);
    let pasted = person.presses_ctrl(Key::Char('v'));
    assert_eq!(keys(&pasted), [r#"term os.type {"paste":"copy this"}"#]);
    assert_eq!(keys(&person.presses_ctrl(Key::Char('c'))), [r#"term os.type {"key":"ctrl+c"}"#]);
}

#[test]
fn a_program_hears_once_that_its_window_has_another_size() {
    let mut person = at_program(&["top"]);
    let sent = person.types("x");
    let UiNode::Window { w, h, .. } = &mut person.desktop.windows[0] else { panic!() };
    (*w, *h) = (400, 300);
    let told = person.does(Input::MouseMove { x: 5, y: 5 });
    assert_eq!(keys(&told), [r#"term os.type {"text":""}"#]);
    assert!(told[0].index("cols") > sent[0].index("cols"));
    assert!(told[0].index("rows") > sent[0].index("rows"));
    assert_sent(&person.does(Input::MouseMove { x: 6, y: 6 }), &[]);
}

#[test]
fn page_up_goes_through_earlier_output_when_there_is_more_than_fits() {
    let lines: Vec<String> = (0..60).map(|line| line.to_string()).collect();
    let mut person = at_program(&lines.iter().map(String::as_str).collect::<Vec<_>>());
    assert_sent(&person.presses(Key::PageUp), &[]);
    assert!(person.view().scroll.contains_key(&key("term", "line")));
}

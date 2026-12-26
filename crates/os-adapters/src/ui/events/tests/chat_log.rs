//! A person reads a conversation, and writes in the line below it.

use super::*;
use crate::ui::layout::{ChatPart, Parts};

/// `ana` says something with an address, and then nobody but `bea`, many times.
fn talk(more: usize, draft: &str) -> Person {
    let mut lines = vec![json!({
        "time": "14:02", "who": "ana", "text": "see a.example/b ok",
        "marks": [{ "from": 4, "to": 15, "look": "link" }]
    })];
    lines.extend((0..more).map(|_| json!({ "time": "14:03", "who": "bea", "text": "yes" })));
    let tree = json!([
        { "type": "chat_log", "id": "log", "lines": lines },
        { "type": "input", "id": "say", "value": draft, "keys": true },
        { "type": "button", "id": "other", "label": "Other" }
    ]);
    person(vec![window("chat", [40, 40, 320, 220], tree)])
}

impl Person {
    fn sees_log<T>(&mut self, look: impl FnOnce(&ChatPart) -> T) -> T {
        self.look_at(&key("chat", "log"), |placed| match &placed.parts {
            Parts::ChatLog(part) => look(part),
            _ => panic!("no conversation"),
        })
    }

    /// The middle of the letter that a word in the words starts with.
    fn letter(&mut self, word: &str) -> (i32, i32) {
        self.sees_log(|part| {
            let at = part.text.find(word).unwrap();
            let row = part.rows.iter().find(|row| row.words.contains(&at)).unwrap();
            (part.x_of(row, at) as i32 + 1, row.y + part.line_h / 2)
        })
    }
}

#[test]
fn a_click_on_a_name_or_an_address_tells_the_app() {
    let mut person = talk(0, "");
    let (x, y) = person.letter("a.example");
    assert_sent(&person.clicks_at(x, y), &[r#"chat log {"link":"a.example/b"}"#]);
    let names_x = person.sees_log(|part| part.words_x - 12);
    assert_sent(&person.clicks_at(names_x, y), &[r#"chat log {"who":"ana"}"#]);
    let (x, y) = person.letter("see");
    assert_eq!(person.clicks_at(x, y), []);
}

#[test]
fn what_was_said_can_be_copied_while_the_person_writes() {
    let mut person = talk(1, "hello");
    person.clicks("chat", "say");
    let (from, to) = (person.letter("see"), person.letter("yes"));
    assert_eq!(person.drags((from.0 - 3, from.1), (to.0 + 60, to.1)), []);
    assert_eq!(person.presses_ctrl(Key::Char('c')), []);
    assert_eq!(person.controller.clipboard, "see a.example/b ok\n14:03 <bea> yes");
    assert_eq!(person.presses(Key::Escape), []);
    assert!(person.view().selected.is_none());
    // The line still has the keyboard.
    assert_sent(&person.types("!"), &[r#"chat say {"value":"hello!"}"#]);
}

#[test]
fn the_line_has_the_keyboard_at_once_and_its_own_keys() {
    let mut person = talk(0, "");
    assert_sent(&person.types("b"), &[r#"chat say {"value":"b"}"#]);
    person.app_sets("chat", "say", "b");
    assert_sent(&person.presses(Key::Tab), &[r#"chat say {"key":"tab"}"#]);
    person.app_sets("chat", "say", "bea: ");
    assert_sent(
        &person.types("hi"),
        &[r#"chat say {"value":"bea: h"}"#, r#"chat say {"value":"bea: hi"}"#],
    );
    assert_sent(&person.presses(Key::Up), &[r#"chat say {"key":"up"}"#]);
    assert_sent(&person.presses(Key::Down), &[r#"chat say {"key":"down"}"#]);

    // In an empty line Tab goes on, as everywhere.
    person.app_sets("chat", "say", "");
    assert_eq!(person.presses(Key::Tab), []);
    assert_eq!(person.view().focus, Some(key("chat", "other")));
}

#[test]
fn it_shows_the_end_until_the_person_scrolls_up() {
    let mut person = talk(40, "");
    let end = |person: &mut Person| {
        person.sees_log(|part| part.scroll.as_ref().map(|area| area.max - area.offset).unwrap())
    };
    assert_eq!(end(&mut person), 0);
    person.clicks("chat", "say");
    assert_eq!(person.presses(Key::PageUp), []);
    let above = end(&mut person);
    assert!(above > 0);
    let UiNode::Window { children, .. } = &mut person.desktop.windows[0] else { panic!() };
    let UiNode::ChatLog { lines, .. } = &mut children[0] else { panic!() };
    lines.push(lines[1].clone());
    assert!(end(&mut person) > above, "new words don't pull the person down");
    person.presses(Key::PageDown);
    person.presses(Key::PageDown);
    assert_eq!(end(&mut person), 0);
}

#[test]
fn the_menu_copies_what_was_said_and_pastes_into_the_line() {
    let mut person = talk(1, "");
    let at = person.letter("see");
    person.right_clicks_at(at);
    assert_eq!(person.menu()[..3], ["(Copy)", "Paste", "Select everything"]);
    person.chooses("Select everything");
    person.right_clicks_at(at);
    person.chooses("Copy");
    let said = "14:02 <ana> see a.example/b ok\n14:03 <bea> yes";
    assert_eq!(person.controller.clipboard, said);
    person.controller.clipboard = "hi".into();
    person.right_clicks_at(at);
    person.chooses("Paste");
    assert!(person.controller.takes_paste());
    assert_sent(&person.does(Input::paste()), &[r#"chat say {"value":"hi"}"#]);
}

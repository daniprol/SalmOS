//! A person writes in a document. The test plays the OS, which can be slow, and other people.

mod rich;

use os_core::document::{lines_of, text_of};
use os_core::{Changed, Line, Seen, Selection, Spot, Step};

use super::*;
use crate::ui::layout::{DocumentPart, Parts};

fn doc() -> WidgetKey {
    key("code", "doc")
}

/// `lines` are those from `first` on, of `total`.
fn long_document(first: usize, lines: Vec<Line>, total: usize) -> Person {
    let seen = Seen { first, lines, total, version: 1, ..Seen::default() };
    let document = json!([{ "type": "document", "id": "doc", "path": "a.rs", "seen": seen }]);
    person(vec![window("code", [40, 40, 400, 300], document)])
}

fn document(text: &str) -> Person {
    let lines = lines_of(text);
    let total = lines.len();
    long_document(0, lines, total)
}

impl Person {
    fn seen_mut(&mut self) -> &mut Seen {
        find::document_mut(&mut self.desktop.windows[0], "doc").unwrap()
    }

    /// The OS gets these messages now, and everybody else has made their changes before.
    fn os_hears(&mut self, messages: &[Message]) {
        for message in messages.iter().filter(|message| message.msg_type == "os.edit") {
            let steps: Vec<Step> =
                serde_json::from_value(message.payload["steps"].clone()).unwrap();
            steps.iter().for_each(|step| self.changes(step));
        }
    }

    fn changes(&mut self, step: &Step) {
        let seen = self.seen_mut();
        assert!(seen.apply(step), "{step:?}");
        seen.version += 1;
    }

    /// The text on the screen with `|` for the caret and `[` for the other end of the selection.
    fn page(&mut self) -> String {
        self.see(|controller, desktop, _| {
            let Some(UiNode::Document { seen: Some(seen), .. }) = find::node(desktop, &doc())
            else {
                panic!("no document")
            };
            let Selection { from, to } = controller.view.document("code", "doc").selection;
            let mut signs = vec![(to, '|')];
            if from != to {
                signs.push((from, '['));
            }
            signs.sort_by_key(|(spot, _)| std::cmp::Reverse(*spot));
            let mut lines = seen.lines.clone();
            for (spot, sign) in signs {
                let line = &mut lines[spot.line - seen.first];
                let (mut start, end) = line.split_at(spot.letter);
                start.append(Line::from(&*sign.to_string()));
                start.append(end);
                *line = start;
            }
            text_of(&lines)
        })
    }

    fn part<T>(&mut self, look: impl FnOnce(&DocumentPart) -> T) -> T {
        self.look_at(&doc(), |placed| match &placed.parts {
            Parts::Document(part) => look(part),
            _ => panic!("no document"),
        })
    }

    fn types_text(&mut self, text: &str) -> Vec<Message> {
        self.does(Input::Text(text.into()))
    }

    /// Where a letter is on the screen.
    fn letter_at(&mut self, line: usize, letter: usize) -> (i32, i32) {
        self.part(|part| {
            let row = part.rows.iter().find(|row| row.line == line).unwrap();
            let letters = row.letters.as_ref().unwrap();
            let x = row.rect.x as f32 + letters.x_at(letters.byte_of(letter)) + 1.0;
            (x as i32, row.rect.y + row.rect.h / 2)
        })
    }
}

fn types_of(messages: &[Message]) -> Vec<&str> {
    messages.iter().map(|message| message.msg_type.as_str()).collect()
}

#[test]
fn letters_show_at_once_and_go_to_the_os_as_steps() {
    let mut ana = document("one\ntwo");
    let first = ana.types_text("x");
    assert_eq!(types_of(&first), ["os.edit"]);
    assert_eq!(first[0].payload["version"], 1);
    assert_eq!(first[0].payload["selection"]["to"], json!({ "line": 0, "letter": 1 }));
    let second = ana.types_text("y");
    assert_eq!(ana.page(), "xy|one\ntwo", "the OS has said nothing yet");
    ana.os_hears(&first);
    assert_eq!(ana.page(), "xy|one\ntwo", "it has only the first letter");
    ana.os_hears(&second);
    assert_eq!(ana.page(), "xy|one\ntwo");
    assert!(!ana.see(|controller, _, _| controller.is_waiting()));
}

#[test]
fn what_the_os_refuses_goes_away_after_a_moment() {
    let mut ana = document("one");
    ana.types_text("x");
    ana.now_ms += PATIENCE_MS;
    assert_eq!(ana.page().replace('|', ""), "one");
}

#[test]
fn the_caret_stays_at_its_letter_when_others_write() {
    let mut ana = document("one\ntwo\nthree");
    ana.presses(Key::Down);
    ana.presses(Key::End);
    let lines = |texts: &[&str]| texts.iter().map(|text| Line::from(*text)).collect();
    ana.changes(&Step::Lines { at: 0, old: vec![], new: lines(&["new", "lines"]) });
    assert_eq!(ana.page(), "new\nlines\none\ntwo|\nthree");
    ana.changes(&Step::Lines { at: 3, old: lines(&["two"]), new: lines(&["and two"]) });
    assert_eq!(ana.page(), "new\nlines\none\nand two|\nthree");
}

#[test]
fn undo_leads_to_what_it_changed() {
    let mut ana = document("one\ntwo\nthree");
    let messages =
        ana.does(Input::Key { key: Key::Char('z'), mods: Mods { ctrl: true, ..Mods::default() } });
    assert_eq!(types_of(&messages), ["os.undo"]);
    let line = |text: &str| vec![Line::from(text)];
    ana.changes(&Step::Lines { at: 2, old: line("three"), new: line("thirty-three") });
    assert_eq!(ana.page(), "one\ntwo\nthirty-th|ree");
    // Only once: the next change is by somebody else.
    ana.changes(&Step::Lines { at: 0, old: line("one"), new: line("1") });
    assert_eq!(ana.page(), "1\ntwo\nthirty-th|ree");
}

#[test]
fn arrows_go_through_the_rows_and_keep_their_column() {
    let mut ana = document("a long line\n\nanother line");
    for _ in 0..4 {
        ana.presses(Key::Right);
    }
    ana.presses(Key::Down);
    assert_eq!(ana.page(), "a long line\n|\nanother line");
    ana.presses_shift(Key::Down);
    assert_eq!(ana.page(), "a long line\n[\nanot|her line");
    ana.presses(Key::Down);
    assert_eq!(ana.page(), "a long line\n\nanother line|");
    ana.presses_ctrl(Key::Home);
    ana.presses(Key::Up);
    assert_eq!(ana.page(), "|a long line\n\nanother line");
}

#[test]
fn the_mouse_places_the_caret_and_selects() {
    let mut ana = document("fn main() {\n    done();\n}");
    let (x, y) = ana.letter_at(0, 5);
    ana.clicks_at(x, y);
    assert_eq!(ana.page(), "fn ma|in() {\n    done();\n}");
    ana.clicks_at(x, y);
    assert_eq!(ana.page(), "fn [main|() {\n    done();\n}");
    ana.waits();
    let to = ana.letter_at(1, 8);
    ana.presses_mouse(x, y);
    ana.moves(to.0, to.1);
    let told = ana.releases_mouse(to.0, to.1);
    assert_eq!(ana.page(), "fn ma[in() {\n    done|();\n}");
    assert_eq!(types_of(&told), ["os.look"]);
    assert_eq!(told[0].payload["selection"]["to"], json!({ "line": 1, "letter": 8 }));
    let number = ana.part(|part| (part.numbers.x + 4, part.rows[1].rect.y + 3));
    ana.clicks_at(number.0, number.1);
    assert_eq!(ana.page(), "fn main() {\n[    done();\n|}");
}

#[test]
fn cut_and_paste_move_whole_lines() {
    let mut ana = document("one\ntwo\nthree");
    ana.presses_ctrl(Key::Char('x'));
    assert_eq!(ana.page(), "|two\nthree");
    ana.presses(Key::Down);
    ana.presses_ctrl(Key::Char('v'));
    assert_eq!(ana.page(), "two\none\n|three");
    ana.presses_ctrl(Key::Char('a'));
    ana.presses_ctrl(Key::Char('c'));
    assert_eq!(ana.see(|controller, _, _| controller.clipboard.clone()), "two\none\nthree");
    ana.types_text("x");
    assert_eq!(ana.page(), "x|");
}

#[test]
fn the_menu_has_the_same_commands() {
    let mut ana = document("one two");
    let (x, y) = ana.letter_at(0, 5);
    ana.does(Input::RightClick { x, y });
    let count = ana.see(|_, _, layout| layout.popup.as_ref().unwrap().items.len());
    assert!(count >= 4);
    let (x, y) = ana.popup_item(3);
    ana.clicks_at(x, y);
    assert_eq!(ana.page(), "[one two|");
}

fn numbered(range: std::ops::Range<usize>) -> Vec<Line> {
    range.map(|number| Line::from(&*format!("line {number}"))).collect()
}

#[test]
fn a_long_document_asks_for_the_lines_that_show() {
    let mut ana = long_document(0, numbered(0..100), 50_000);
    let (x, y) = ana.middle_of("code", "doc");
    ana.does(Input::MouseMove { x, y });
    assert_eq!(ana.does(Input::Wheel { dy: 100 }), []);
    let asked = ana.presses_ctrl(Key::End);
    assert_eq!(types_of(&asked), ["os.look"]);
    let payload = &asked[0].payload;
    assert_eq!(payload["selection"]["to"]["line"], 49_999);
    let first = payload["first"].as_u64().unwrap() as usize;
    let end = first + payload["count"].as_u64().unwrap() as usize;
    assert_eq!(end, 50_000);
    assert_eq!(ana.does(Input::News), [], "the same lines only once");
    let seen = ana.seen_mut();
    (seen.first, seen.lines) = (first, numbered(first..end));
    ana.part(|part| {
        assert_eq!(part.lines().end, 50_000);
        assert!(part.caret.is_some());
        assert!(part.rows.iter().all(|row| row.letters.is_some()));
    });
}

#[test]
fn a_selection_beyond_the_known_lines_is_for_the_os() {
    let mut ana = long_document(0, numbered(0..100), 50_000);
    ana.presses_ctrl(Key::Char('a'));
    let copied = ana.presses_ctrl(Key::Char('c'));
    assert_eq!(types_of(&copied), ["os.copy_lines"]);
    let typed = ana.types_text("x");
    assert_eq!(types_of(&typed), ["os.edit"]);
    assert_eq!(typed[0].payload["put"]["text"], "x");
}

#[test]
fn each_document_in_a_widget_keeps_its_place() {
    let mut ana = document("one\ntwo");
    ana.presses(Key::Down);
    let show = |ana: &mut Person, name: &str, show: Option<Selection>| {
        if let UiNode::Window { children, .. } = &mut ana.desktop.windows[0]
            && let UiNode::Document { path, show: it, .. } = &mut children[0]
        {
            (*path, *it) = (name.into(), show);
        }
    };
    show(&mut ana, "b.rs", Some(Selection::caret(Spot { line: 0, letter: 2 })));
    assert_eq!(ana.page(), "on|e\ntwo");
    show(&mut ana, "a.rs", None);
    assert_eq!(ana.page(), "one\n|two");
}

/// An editor with a tree at the left, a document, and a menu with keys.
fn editor() -> Person {
    let seen = Seen { lines: lines_of("one\ntwo"), total: 2, version: 1, ..Seen::default() };
    let children = json!([
        { "type": "input", "id": "words", "value": "", "select_all": true },
        { "type": "list", "id": "tree", "items": ["src", "a.rs"], "depths": [0, 1] },
        { "type": "document", "id": "doc", "path": "a.rs", "seen": seen },
    ]);
    let mut editor = window("code", [40, 40, 400, 400], children);
    if let UiNode::Window { menus, .. } = &mut editor {
        let items = json!([
            { "id": "find", "label": "Find", "keys": "ctrl+f" },
            { "id": "next", "label": "Next", "keys": "f3" },
            { "id": "note", "label": "Note", "keys": "n" },
        ]);
        *menus = serde_json::from_value(json!([{ "of": "", "items": items }])).unwrap();
    }
    person(vec![editor])
}

#[test]
fn keys_that_write_nothing_reach_the_menu_from_a_text() {
    let mut ana = editor();
    ana.types_text("");
    assert_sent(&ana.presses_ctrl(Key::Char('f')), &["code find {}"]);
    assert_sent(&ana.presses(Key::F(3)), &["code next {}"]);
    assert_eq!(types_of(&ana.types_text("n")), ["os.edit"], "a letter is a letter");
    // The same in an input.
    ana.clicks("code", "words");
    assert_sent(&ana.presses_ctrl(Key::Char('f')), &["code find {}"]);
    assert_sent(&ana.types("n"), &[r#"code words {"value":"n"}"#]);
}

#[test]
fn one_click_opens_an_item_of_a_tree_and_the_arrows_only_choose() {
    let mut ana = editor();
    let item = ana.see(|_, _, layout| {
        let Parts::Rows(part) = &layout.find("code", "tree").unwrap().parts else { panic!() };
        part.rows[1].1
    });
    let (x, y) = (item.x + item.w / 2, item.y + item.h / 2);
    assert_sent(&ana.presses_mouse(x, y), &[r#"code tree {"index":1,"open":true}"#]);
    ana.releases_mouse(x, y);
    assert_sent(&ana.presses(Key::Down), &[r#"code tree {"index":0}"#]);
}

#[test]
fn going_to_a_line_brings_the_keyboard_there_unless_somebody_writes_elsewhere() {
    let mut ana = editor();
    let show = |ana: &mut Person, line: usize| {
        if let UiNode::Window { children, .. } = &mut ana.desktop.windows[0]
            && let Some(UiNode::Document { show, .. }) = children.last_mut()
        {
            *show = Some(Selection::caret(Spot { line, letter: 0 }));
        }
    };
    ana.clicks("code", "words");
    show(&mut ana, 1);
    assert_eq!(types_of(&ana.types("n")), ["words", "os.look"]);
    // The input is closed.
    if let UiNode::Window { children, .. } = &mut ana.desktop.windows[0] {
        children.remove(0);
    }
    assert_eq!(types_of(&ana.presses(Key::Enter)), ["os.edit"]);
    assert_eq!(ana.page(), "one\n\n|two");
    // A file can have fewer lines than somebody thinks. Then it is the last one.
    show(&mut ana, 0);
    assert_eq!(ana.page(), "|one\n\ntwo");
    show(&mut ana, 99);
    assert_eq!(ana.page(), "one\n\n|two");
}

#[test]
fn lines_that_are_gone_stand_between_the_others_and_nobody_can_write_in_them() {
    let mut ana = document("one\ntwo\nthree");
    let row_h = ana.part(|part| part.row_h);
    let old = |lines: &[&str]| lines.iter().map(|line| String::from(*line)).collect();
    ana.seen_mut().changes = vec![
        Changed { at: 1, count: 1, old: old(&["2", "2b"]) },
        Changed { at: 3, count: 0, old: old(&["four"]) },
    ];
    let y = ana.part(|part| part.rows.iter().map(|row| row.rect.y).collect::<Vec<_>>());
    assert_eq!([y[1] - y[0], y[2] - y[1]], [row_h * 3, row_h]);
    let gone = ana.part(|part| part.gone.iter().map(|row| row.rect.y).collect::<Vec<_>>());
    assert_eq!(gone, [y[0] + row_h, y[0] + row_h * 2, y[2] + row_h]);

    // The arrow keys go past them.
    ana.types_text("");
    ana.presses(Key::Down);
    assert_eq!(ana.page(), "one\n|two\nthree");
    ana.types_text("x");
    assert_eq!(ana.page(), "one\nx|two\nthree");
}

#[test]
fn a_right_click_on_a_wrong_word_offers_others_and_to_keep_it() {
    let mut person = document("The cta sat");
    let at = person.letter_at(0, 5);
    person.right_clicks_at(at);
    assert_eq!(person.menu()[0], "(Cut)");
    // The OS says now what is wrong with the word, and a moment later what it could be.
    let word = |suggestions: Value| {
        let from = json!({ "line": 0, "letter": 4 });
        let word = json!({ "from": from, "to": 7, "word": "cta", "suggestions": suggestions });
        Some(serde_json::from_value(word).unwrap())
    };
    person.seen_mut().word = word(Value::Null);
    assert_eq!(person.menu()[..3], ["(Looking for suggestions…)", "Add to my words", "-"]);
    person.seen_mut().word = word(json!(["cat", "act"]));
    assert_eq!(person.menu()[..4], ["cat", "act", "Add to my words", "-"]);
    let sent = person.chooses("cat");
    assert_eq!(sent.last().unwrap().msg_type, "os.edit");
    person.os_hears(&sent);
    assert_eq!(person.page(), "The cat| sat");

    person.seen_mut().word = word(json!([]));
    let at = person.letter_at(0, 5);
    person.right_clicks_at(at);
    assert_eq!(person.menu()[0], "(No suggestions)");
    let sent = person.chooses("Add to my words");
    assert_eq!((&*sent[0].msg_type, &sent[0].payload["word"]), ("os.learn_word", &json!("cta")));

    // Somewhere else, the menu is not about it.
    let at = person.letter_at(0, 9);
    person.right_clicks_at(at);
    assert_eq!(person.menu()[0], "(Cut)");
}

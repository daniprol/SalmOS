//! The keys, the clicks and the wheel on a feed, and the rows that it asks for.

use super::*;
use crate::ui::layout::{FeedPart, FeedSpot, Parts};

const CTRL: Mods = Mods { ctrl: true, alt: false, shift: false, meta: false };
const SHIFT: Mods = Mods { ctrl: false, alt: false, shift: true, meta: false };

/// Letters with a number as the title, and what else the app says about the feed.
pub fn feed(numbers: impl IntoIterator<Item = usize>, more: Value) -> Value {
    let letter = |number| json!({ "title": format!("letter {number}"), "line": "Hello" });
    let rows: Vec<_> = numbers.into_iter().map(letter).collect();
    let mut feed =
        json!({ "type": "feed", "id": "letters:inbox", "total": rows.len(), "rows": rows });
    feed.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    feed
}

/// A window with a search field, a feed and a button.
pub fn mail(feed: Value) -> UiNode {
    let search = json!({ "type": "input", "id": "search", "value": "" });
    let button = json!({ "type": "button", "id": "reload", "label": "Reload" });
    window("mail", [40, 30, 360, 390], json!([search, feed, button]))
}

pub fn inbox() -> WidgetKey {
    key("mail", "letters:inbox")
}

/// Somebody at 100 letters, of which one is chosen and has a suggestion.
fn reader(selected: Option<usize>) -> Person {
    let mut letters = feed(0..100, json!({ "selected_index": selected }));
    letters["rows"][2]["hint"] = "Archive".into();
    person(vec![mail(letters)])
}

impl Person {
    pub fn feed(&mut self) -> FeedPart {
        self.look_at(&inbox(), |placed| match &placed.parts {
            Parts::Feed(part) => part.clone(),
            _ => panic!("no feed"),
        })
    }

    /// The numbers of the first and the last row that show completely.
    fn whole_rows(&mut self) -> (usize, usize) {
        let part = self.feed();
        let is_whole = |rect: Rect| rect.y >= part.view.y && rect.bottom() <= part.view.bottom();
        let mut whole = part.lines.iter().filter(|it| is_whole(it.rect)).map(|it| it.index);
        let first = whole.next().unwrap();
        (first, whole.next_back().unwrap_or(first))
    }

    pub fn app_shows(&mut self, feed: Value) {
        self.desktop.windows = vec![mail(feed)];
    }

    fn turns_wheel_on_feed(&mut self, dy: i32) -> Vec<Message> {
        let (x, y) = self.middle_of("mail", "letters:inbox");
        self.does(Input::MouseMove { x, y });
        self.does(Input::Wheel { dy })
    }

    /// A click on a part of a row, after the time for a double click.
    fn clicks_row(&mut self, index: usize, spot: FeedSpot, mods: Mods) -> Vec<Message> {
        self.waits();
        let part = self.feed();
        let line = part.lines.iter().find(|line| line.index == index).unwrap();
        let rect = match spot {
            FeedSpot::Row => line.title,
            FeedSpot::Sign => line.sign,
            FeedSpot::Hint => line.hint.unwrap(),
        };
        let (x, y) = (rect.x + rect.w / 2, rect.y + rect.h / 2);
        self.does(Input::MouseMove { x, y });
        let mut messages = self.does(Input::MouseDown { x, y, mods });
        messages.extend(self.releases_mouse(x, y));
        messages
    }
}

/// The payload of each message, which has to be for the feed.
#[track_caller]
pub fn assert_feed_sent(messages: &[Message], expected: &[Value]) {
    let with_arg = expected.iter().map(|payload| {
        let mut payload = payload.clone();
        payload["arg"] = "inbox".into();
        payload
    });
    let payloads: Vec<_> = messages.iter().map(|message| message.payload.clone()).collect();
    assert_eq!(payloads, with_arg.collect::<Vec<_>>());
    assert!(messages.iter().all(|it| it.msg_type == "letters" && it.window_id == "mail"));
}

#[test]
fn a_feed_has_the_keyboard_when_its_window_opens() {
    let mut person = reader(Some(2));
    assert_eq!(person.view().focus, Some(inbox()));
    let editor = json!({ "type": "input", "id": "answer", "rows": 5 });
    let page = window("mail", [40, 30, 360, 390], json!([feed(0..3, json!({})), editor]));
    let mut writer = super::person(vec![page]);
    assert_eq!(writer.view().focus, Some(key("mail", "answer")), "who writes wants to write");
}

#[test]
fn the_arrow_keys_choose_a_row() {
    let page = reader(None).feed().page();
    for (selected, key, expected) in [
        (Some(5), Key::Up, 4),
        (Some(0), Key::Up, 0),
        (Some(5), Key::Down, 6),
        (Some(99), Key::Down, 99),
        (Some(20), Key::PageUp, 20 - page),
        (Some(20), Key::PageDown, 20 + page),
        (Some(98), Key::PageDown, 99),
        (Some(20), Key::Home, 0),
        (Some(20), Key::End, 99),
        (None, Key::Down, 0),
        (None, Key::End, 99),
    ] {
        let mut person = reader(selected);
        let sent = person.presses(key);
        assert_feed_sent(&sent, &[json!({ "index": expected })]);
        let (first, last) = person.whole_rows();
        assert!((first..=last).contains(&expected), "{key:?}: {expected} in {first}..={last}");
    }
}

#[test]
fn enter_space_tab_and_delete_are_for_the_chosen_row() {
    assert_feed_sent(&reader(Some(2)).presses(Key::Enter), &[json!({ "index": 2, "open": true })]);
    assert_feed_sent(&reader(Some(2)).types(" "), &[json!({ "index": 2, "mark": true })]);
    assert_feed_sent(&reader(Some(2)).presses(Key::Tab), &[json!({ "index": 2, "accept": true })]);
    assert_feed_sent(&reader(Some(2)).presses(Key::Delete), &[json!({ "key": "delete" })]);
    for key in [Key::Enter, Key::Left, Key::Backspace] {
        assert_feed_sent(&reader(None).presses(key), &[]);
    }
    assert_feed_sent(&reader(None).types(" "), &[]);
}

#[test]
fn tab_goes_to_the_next_widget_when_there_is_no_suggestion() {
    let mut person = reader(Some(3));
    assert_sent(&person.presses(Key::Tab), &[]);
    assert_eq!(person.view().focus, Some(key("mail", "reload")));
    person.presses_shift(Key::Tab);
    assert_eq!(person.view().focus, Some(inbox()));

    let mut person = reader(Some(2));
    assert_sent(&person.presses_shift(Key::Tab), &[]);
    assert_eq!(person.view().focus, Some(key("mail", "search")), "backwards nothing is accepted");
}

#[test]
fn letters_are_commands_and_never_jump_to_an_input() {
    let mut person = reader(Some(2));
    let expected = ["e", "U", "7", "#", "!", "/", "é"].map(|letter| json!({ "key": letter }));
    assert_feed_sent(&person.types("eU7#!/é"), &expected);
    assert_eq!(person.view().focus, Some(inbox()));

    // After a click on a button they are still for the feed.
    person.clicks("mail", "reload");
    assert_feed_sent(&person.types("j"), &[json!({ "key": "j" })]);
    person.clicks("mail", "reload");
    assert_feed_sent(&person.presses(Key::Down), &[json!({ "index": 3 })]);

    // Who clicks on the search field writes there.
    person.clicks("mail", "search");
    assert_sent(&person.types("e"), &[r#"mail search {"value":"e"}"#]);
}

#[test]
fn shortcuts_with_ctrl_are_not_for_the_feed() {
    let mut person = reader(Some(2));
    for key in [Key::Char('e'), Key::Down, Key::Delete] {
        let sent = person.presses_ctrl(key);
        assert!(sent.iter().all(|message| message.msg_type != "letters"), "{key:?}: {sent:?}");
    }
}

#[test]
fn a_click_chooses_marks_opens_or_accepts() {
    let mut person = reader(Some(2));
    let sent = person.clicks_row(1, FeedSpot::Row, Mods::default());
    assert_feed_sent(&sent, &[json!({ "index": 1 })]);
    let sent = person.clicks_row(1, FeedSpot::Sign, Mods::default());
    assert_feed_sent(&sent, &[json!({ "index": 1, "mark": true })]);
    let sent = person.clicks_row(1, FeedSpot::Row, CTRL);
    assert_feed_sent(&sent, &[json!({ "index": 1, "mark": true })]);
    let sent = person.clicks_row(2, FeedSpot::Hint, Mods::default());
    assert_feed_sent(&sent, &[json!({ "index": 2, "accept": true })]);

    person.waits();
    let title = person.feed().lines[1].title;
    let (x, y) = (title.x + 9, title.y + 5);
    assert_feed_sent(&person.clicks_at(x, y), &[json!({ "index": 1 })]);
    assert_feed_sent(&person.clicks_at(x, y), &[json!({ "index": 1, "open": true })]);
}

#[test]
fn a_right_click_chooses_one_row_for_the_menu() {
    let mut letters = feed(0..10, json!({ "selected_index": 1, "total": 12 }));
    letters["rows"][3]["marked"] = true.into();
    letters["rows"][4]["marked"] = true.into();
    let mut person = person(vec![mail(letters)]);
    let row = |person: &mut Person, index: usize| {
        let line = person.feed().lines.into_iter().find(|line| line.index == index).unwrap();
        (line.rect.x + line.rect.w / 2, line.rect.y + line.rect.h / 2)
    };
    let at = row(&mut person, 2);
    assert_sent(&person.right_clicks_at(at), &[]);
    person.presses(Key::Escape);
    let UiNode::Window { menus, .. } = &mut person.desktop.windows[0] else { panic!() };
    *menus = serde_json::from_value(json!([
        { "of": "letters:inbox", "items": [{ "id": "archive", "label": "Archive", "keys": "e" }] }
    ]))
    .unwrap();
    let sent = person.right_clicks_at(at);
    assert_sent(&sent, &[r#"mail letters {"arg":"inbox","index":2,"selected":[2]}"#]);
    assert_eq!(person.menu()[0], "Archive");
    assert_sent(&person.chooses("Archive"), &["mail archive {}"]);
    // Its menu is about both.
    let at = row(&mut person, 3);
    assert_sent(&person.right_clicks_at(at), &[]);
    assert_eq!(person.menu()[0], "Archive");
    person.presses(Key::Escape);
    // The key still belongs to the feed.
    assert_sent(&person.types("e"), &[r#"mail letters {"arg":"inbox","key":"e"}"#]);
}

#[test]
fn a_double_click_on_a_suggestion_accepts_it_once() {
    let mut person = reader(None);
    let hint = person.feed().lines[2].hint.unwrap();
    let (x, y) = (hint.x + 9, hint.y + 5);
    assert_feed_sent(&person.clicks_at(x, y), &[json!({ "index": 2, "accept": true })]);
    assert_feed_sent(&person.clicks_at(x, y), &[]);
}

#[test]
fn shift_and_a_click_marks_the_rows_up_to_there() {
    let mut letters = feed(0..100, json!({ "selected_index": 4 }));
    letters["rows"][2]["marked"] = true.into();
    let mut person = person(vec![mail(letters)]);
    let mark = |index: usize| json!({ "index": index, "mark": true });
    let sent = person.clicks_row(1, FeedSpot::Row, SHIFT);
    assert_feed_sent(&sent, &[mark(1), mark(3), mark(4)]);

    // The chosen row is not here, so nobody knows which of those between are marked.
    person.app_shows(feed(0..20, json!({ "total": 100, "selected_index": 50 })));
    person.controller.view.feeds.clear();
    person.turns_wheel_on_feed(-9999);
    let sent = person.clicks_row(1, FeedSpot::Row, SHIFT);
    assert_feed_sent(&sent, &[mark(1)]);
}

#[test]
fn the_box_for_marking_appears_below_the_mouse() {
    let mut person = reader(None);
    let line = person.feed().lines[1].clone();
    person.moves(line.sign.x + 3, line.sign.y + 9);
    let view = person.view();
    assert_eq!((view.hovered_item, view.hovered_spot), (Some(1), Some(FeedSpot::Sign)));
    person.moves(line.title.x + 3, line.title.y + 3);
    assert_eq!(person.view().hovered_spot, Some(FeedSpot::Row));
    person.moves(1, 1);
    assert_eq!(person.view().hovered_spot, None);
}

#[test]
fn a_feed_asks_for_missing_rows_once() {
    let some = |numbers: std::ops::Range<usize>| {
        let first = numbers.start;
        feed(numbers, json!({ "first": first, "total": 100_000 }))
    };
    let mut person = person(vec![mail(some(0..0))]);
    let sent = person.does(Input::News);
    let shown = person.feed().lines.len();
    assert_feed_sent(&sent, &[json!({ "first": 0, "count": shown * 3 })]);
    assert_sent(&person.does(Input::News), &[]);

    person.app_shows(some(0..shown * 3));
    assert_sent(&person.does(Input::News), &[]);
    person.app_shows(some(0..shown));
    assert_eq!(person.does(Input::News).len(), 1, "it has other rows, so it can ask again");

    // Far down it asks for a screen before and two after.
    person.app_shows(some(0..60));
    person.does(Input::News);
    let row_h = person.feed().row_h;
    let sent = person.turns_wheel_on_feed(row_h * 5000);
    let lines = person.feed().lines;
    let (first, shown) = (lines[0].index, lines.len());
    assert!((4990..=5000).contains(&first) && lines.iter().all(|line| line.known.is_none()));
    assert_feed_sent(&sent, &[json!({ "first": first - shown, "count": shown * 4 })]);
    assert_sent(&person.turns_wheel_on_feed(1), &[]);

    // At the end there is nothing after.
    let sent = person.turns_wheel_on_feed(9_000_000);
    let last = &sent[0].payload;
    assert_eq!(last["first"].as_u64().unwrap() + last["count"].as_u64().unwrap(), 100_000);
}

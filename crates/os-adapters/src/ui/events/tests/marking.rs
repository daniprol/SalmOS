//! Clicks on the marks of what an agent did.

use os_core::{AgentMark, MarkKind, MarkPlace, MarkSource, WindowMarks};

use super::*;
use crate::ui::context_menu::Does;
use crate::ui::layout::{CHANGED_MARK, Parts};

/// The agent wrote file 1, and is not sure of file 25, which is out of view.
fn marked() -> Person {
    let mut person = notes_and_files();
    person.desktop.focused = Some("files".into());
    person.desktop.windows.reverse();
    let mark = |id, row, kind| AgentMark {
        id,
        place: MarkPlace { path: vec![0], rows: Some((row, 1)), part: None },
        kind,
        doubt: None,
        source: None,
        can_put_back: true,
    };
    let source = MarkSource { path: "in/a.pdf".into(), page: Some(2), words: "file".into() };
    let doubt = Some("It can be another one".into());
    let marks = vec![
        mark(1, 0, MarkKind::New),
        mark(2, 1, MarkKind::Changed { old: "file one".into() }),
        AgentMark { doubt, source: Some(source), ..mark(3, 25, MarkKind::New) },
    ];
    let words = vec!["1 to look at".into()];
    person.desktop.marks.insert("files".into(), WindowMarks { words, marks });
    person
}

fn offers(person: &mut Person) -> Vec<Does> {
    let items = |layout: &ScreenLayout| {
        let popup = layout.popup.as_ref();
        popup.map(|it| it.items.iter().map(|item| item.does.clone()).collect())
    };
    person.see(|_, _, layout| items(layout)).unwrap_or_default()
}

fn row(person: &mut Person, row: usize) -> (i32, i32) {
    person.look_at(&key("files", "files"), |placed| {
        let Parts::Rows(part) = &placed.parts else { panic!("not a list") };
        let place = part.rows[row].1;
        (place.x + 20, place.y + place.h / 2)
    })
}

fn chooses(person: &mut Person, does: &Does) -> Vec<Message> {
    let at = offers(person).iter().position(|it| it == does).unwrap();
    let (x, y) = person.popup_item(at);
    person.clicks_at(x, y)
}

#[test]
fn a_click_on_a_mark_says_what_was_there_and_does_what_it_always_does() {
    let mut person = marked();
    let (x, y) = row(&mut person, 0);
    assert_eq!(person.clicks_at(x, y).len(), 1);
    assert_eq!(offers(&mut person), [], "that it is new can be seen");
    person.waits();
    let (x, y) = row(&mut person, 1);
    assert_eq!(person.clicks_at(x, y).len(), 1);
    assert_eq!(offers(&mut person), [Does::PutBack(2)]);
    let words = person.see(|_, _, layout| layout.popup.as_ref()?.card.clone()).unwrap().lines;
    assert_eq!(words.last().unwrap().words, "file one");
    let [message] = &chooses(&mut person, &Does::PutBack(2))[..] else { panic!("one message") };
    assert_eq!((&*message.window_id, &*message.msg_type), ("files", "os.put_back"));
    assert_eq!(message.payload, json!({ "id": 2 }));
    assert_eq!(offers(&mut person), []);
}

#[test]
fn the_star_goes_to_the_place_that_needs_a_look() {
    let mut person = marked();
    assert_eq!(person.clicks("files", CHANGED_MARK), []);
    let all = [Does::OpenSource("in/a.pdf".into()), Does::PutBack(3), Does::IsRight(Some(3))];
    assert_eq!(offers(&mut person), all);
    let is_seen = person
        .see(|_, _, layout| layout.marks.iter().any(|it| it.mark.id == 3 && !it.areas.is_empty()));
    assert!(is_seen, "the list scrolled there");
    let sent = chooses(&mut person, &all[2]);
    assert_eq!((&*sent[0].msg_type, &sent[0].payload), ("os.is_right", &json!({ "id": 3 })));

    // Without a doubt, from one to the next.
    let marks = &mut person.desktop.marks.get_mut("files").unwrap().marks;
    marks.pop();
    person.waits();
    person.clicks("files", CHANGED_MARK);
    assert_eq!(offers(&mut person), [Does::PutBack(1)]);
    person.waits();
    person.clicks("files", CHANGED_MARK);
    assert_eq!(offers(&mut person), [Does::PutBack(2)]);
}

#[test]
fn the_card_is_in_nobodys_way() {
    let mut person = marked();
    let (x, y) = row(&mut person, 1);
    person.clicks_at(x, y);
    assert_eq!(person.presses(Key::Down).len(), 1, "the arrow is for the list");
    assert_eq!(offers(&mut person), []);
    person.waits();
    person.clicks_at(x, y);
    assert!(!offers(&mut person).is_empty());
    assert_eq!(person.presses(Key::Escape), []);
    assert_eq!(offers(&mut person), []);
    // It goes away together with its mark.
    person.waits();
    person.clicks_at(x, y);
    person.desktop.marks.clear();
    assert_eq!(offers(&mut person), []);
}

#[test]
fn a_right_click_offers_it_too_and_the_title_removes_all() {
    let mut person = marked();
    let (x, y) = row(&mut person, 0);
    person.does(Input::RightClick { x, y });
    assert_eq!(offers(&mut person)[0], Does::PutBack(1));
    person.presses(Key::Escape);
    let title = person.rect("files", CHANGED_MARK);
    person.does(Input::RightClick { x: title.x + 2, y: title.y + 2 });
    let sent = chooses(&mut person, &Does::IsRight(None));
    assert_eq!((&*sent[0].msg_type, &sent[0].payload), ("os.is_right", &json!({})));
}

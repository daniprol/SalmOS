//! What the person reads in a feed stays where it is, whatever the app changes.

use super::feed::{feed, inbox, mail};
use super::*;
use crate::ui::layout::FeedPlace;

/// The title of the first row that shows, and how much of it is above the edge.
fn top(person: &mut Person) -> (String, i32) {
    person.look_at(&inbox(), |placed| {
        let UiNode::Feed { rows, .. } = &*placed.node else { panic!("no feed") };
        let crate::ui::layout::Parts::Feed(part) = &placed.parts else { panic!("no feed") };
        let line = &part.lines[0];
        (rows[line.known.unwrap()].title.clone(), part.view.y - line.rect.y)
    })
}

fn is_at(person: &mut Person, number: usize, above: i32) {
    assert_eq!(top(person), (format!("letter {number}"), above));
}

/// Somebody who scrolled down to a letter, and a little bit further.
fn reader_at(row: usize, letters: Value) -> Person {
    let mut person = person(vec![mail(letters)]);
    person.view();
    person.controller.view.feeds.insert(inbox(), FeedPlace { row, above: 7, show: None });
    person
}

#[test]
fn new_letters_move_nothing_for_who_reads_further_down() {
    let mut person = reader_at(30, feed(10..110, json!({})));
    is_at(&mut person, 40, 7);
    person.app_shows(feed(8..110, json!({})));
    is_at(&mut person, 40, 7);
    // One further up is deleted, and then the one at the top of the screen.
    person.app_shows(feed((8..110).filter(|it| *it != 20), json!({})));
    is_at(&mut person, 40, 7);
    person.app_shows(feed((8..110).filter(|it| ![20, 40].contains(it)), json!({})));
    is_at(&mut person, 41, 7);
    // Only a part of the list is there, and another one after that.
    person.app_shows(feed(30..90, json!({ "first": 21, "total": 101 })));
    is_at(&mut person, 41, 7);
}

#[test]
fn at_the_top_a_new_letter_shows() {
    let mut person = person(vec![mail(feed(10..110, json!({ "selected_index": 0 })))]);
    is_at(&mut person, 10, 0);
    person.app_shows(feed(9..110, json!({ "selected_index": 1 })));
    is_at(&mut person, 9, 0);
}

#[test]
fn letters_with_the_same_words_are_told_apart_by_their_neighbours() {
    let numbers =
        |new: usize| (0..new).map(|_| 7).chain((0..100).map(|it| if it % 3 == 0 { 7 } else { it }));
    let mut person = reader_at(30, feed(numbers(0), json!({})));
    is_at(&mut person, 7, 7);
    person.app_shows(feed(numbers(2), json!({})));
    person.view();
    assert_eq!(person.controller.view.feeds[&inbox()].row, 32);
}

#[test]
fn rows_that_are_loaded_further_down_move_nothing() {
    let part = |rows: std::ops::Range<usize>| {
        let first = rows.start;
        feed(rows, json!({ "first": first, "total": 500 }))
    };
    let mut person = reader_at(30, part(0..60));
    is_at(&mut person, 30, 7);
    person.app_shows(part(33..90));
    person.view();
    let place = person.controller.view.feeds[&inbox()];
    assert_eq!((place.row, place.above), (30, 7));
}

#[test]
fn another_list_starts_at_its_top() {
    let mut person = reader_at(30, feed(0..100, json!({})));
    is_at(&mut person, 30, 7);
    person.app_shows(feed(500..600, json!({})));
    is_at(&mut person, 500, 0);
    person.controller.view.feeds.insert(inbox(), FeedPlace { row: 30, above: 0, show: None });
    person.app_shows(feed(0..0, json!({})));
    person.view();
    person.app_shows(feed(500..600, json!({})));
    is_at(&mut person, 500, 0);
}

#[test]
fn a_chosen_row_comes_into_view_once() {
    let mut person = reader_at(0, feed(0..100, json!({ "selected_index": 0 })));
    person.app_shows(feed(0..100, json!({ "selected_index": 50 })));
    person.does(Input::News);
    let shows = |person: &mut Person, row: usize| {
        let part = person.feed();
        let line = part.lines.iter().find(|line| line.index == row);
        line.is_some_and(|line| {
            line.rect.y >= part.view.y && line.rect.bottom() <= part.view.bottom()
        })
    };
    assert!(shows(&mut person, 50));
    let (x, y) = person.middle_of("mail", "letters:inbox");
    person.does(Input::MouseMove { x, y });
    person.does(Input::Wheel { dy: -5000 });
    is_at(&mut person, 0, 0);
    // The same choice again, or the same letter one further down, is no news.
    person.app_shows(feed(0..99, json!({ "selected_index": 50 })));
    is_at(&mut person, 0, 0);
    person.app_shows(feed((200..201).chain(0..99), json!({ "selected_index": 51 })));
    is_at(&mut person, 200, 0);
    person.app_shows(feed((200..201).chain(0..99), json!({ "selected_index": 52 })));
    assert!(shows(&mut person, 52));
}

#[test]
fn a_letter_that_disappears_between_the_chosen_one_and_the_top_moves_nothing() {
    let mut person = reader_at(0, feed(0..100, json!({ "selected_index": 10 })));
    person.controller.view.feeds.insert(inbox(), FeedPlace { row: 30, above: 7, show: None });
    person.app_shows(feed((0..100).filter(|it| *it != 20), json!({ "selected_index": 10 })));
    is_at(&mut person, 30, 7);
    // The chosen one is gone, and the app chose the next.
    person.app_shows(feed(
        (0..100).filter(|it| ![10, 20].contains(it)),
        json!({ "selected_index": 10 }),
    ));
    is_at(&mut person, 30, 7);
}

#[test]
fn resizing_keeps_the_first_row() {
    let mut person = reader_at(30, feed(0..100, json!({})));
    for (w, h) in [(600, 390), (200, 250), (360, 390)] {
        let UiNode::Window { w: width, h: height, .. } = &mut person.desktop.windows[0] else {
            panic!()
        };
        (*width, *height) = (w, h);
        is_at(&mut person, 30, 7);
    }
}

#[test]
fn each_list_keeps_its_place_and_a_closed_window_none() {
    let mut person = reader_at(30, feed(0..100, json!({})));
    is_at(&mut person, 30, 7);
    person.desktop.windows.clear();
    person.desktop.focused = None;
    assert!(person.view().feeds.is_empty());
    assert!(person.controller.seen_feeds.is_empty());
}

#[test]
fn an_input_that_appears_beside_a_feed_gets_the_keyboard() {
    let mut person = person(vec![mail(feed(0..9, json!({ "selected_index": 1 })))]);
    assert_eq!(person.view().focus, Some(inbox()));
    let page =
        |input: Value| window("mail", [40, 30, 360, 390], json!([feed(0..9, json!({})), input]));
    person.desktop.windows = vec![page(json!({ "type": "input", "id": "find", "value": "" }))];
    assert_eq!(person.view().focus, Some(key("mail", "find")));
    // Who already writes stays there.
    person.desktop.windows = vec![page(json!({ "type": "row", "children": [
        { "type": "input", "id": "find", "value": "" }, { "type": "input", "id": "to", "value": "" }
    ] }))];
    assert_eq!(person.view().focus, Some(key("mail", "find")));
}

//! Dragging rows and icons.

use super::context::{app_selects, file_manager};
use super::*;
use crate::ui::layout::CarriedPart;
use crate::ui::view_state::{Cargo, Carried};

fn target(person: &mut Person) -> Option<(WidgetKey, usize)> {
    match &person.view().carried.as_ref()?.what {
        Cargo::Rows { target, .. } => target.clone(),
        Cargo::Icon { .. } => None,
    }
}

#[test]
fn selected_rows_are_dropped_on_a_row_that_takes_them() {
    let mut person = file_manager();
    app_selects(&mut person, &[3, 4]);
    let (from, folder, bin) =
        (person.row("files", 4), person.row("files", 1), person.row("places", 1));
    assert!(person.presses_mouse(from.0, from.1).is_empty());
    person.moves(folder.0, folder.1);
    assert_eq!(target(&mut person), Some((key("files", "files"), 1)));
    person.see(|_, _, layout| match &layout.carried {
        Some(CarriedPart::Rows { label, count, .. }) => {
            assert_eq!((&**label, *count), ("file 4", 2))
        }
        other => panic!("{other:?}"),
    });
    person.moves(bin.0, bin.1);
    let sent = person.releases_mouse(bin.0, bin.1);
    assert_sent(&sent, &[r#"files places {"dropped":"files","index":1}"#]);
    assert_eq!(person.view().carried, None);

    // Any other row, a selected folder and other places take nothing.
    let other = person.row("files", 5);
    assert!(person.drags(from, other).is_empty());
    assert!(person.drags(from, (20, 400)).is_empty());
    app_selects(&mut person, &[1, 4]);
    assert!(person.drags(from, folder).is_empty());
}

#[test]
fn a_row_that_is_not_selected_is_selected_first() {
    let mut person = file_manager();
    let (from, to) = (person.row("files", 4), person.row("files", 0));
    let sent = person.presses_mouse(from.0, from.1);
    assert_sent(&sent, &[r#"files files {"index":4,"selected":[4]}"#]);
    person.moves(to.0, to.1);
    let sent = person.releases_mouse(to.0, to.1);
    assert_sent(&sent, &[r#"files files {"dropped":"files","index":0}"#]);
}

#[test]
fn escape_a_question_and_another_selection_end_a_drag() {
    let mut person = file_manager();
    let (from, to) = (person.row("files", 4), person.row("files", 0));
    let start = |person: &mut Person| {
        app_selects(person, &[4]);
        person.waits();
        person.presses_mouse(from.0, from.1);
        person.moves(to.0, to.1);
        assert!(person.view().carried.is_some());
    };
    start(&mut person);
    assert!(person.presses(Key::Escape).is_empty());
    assert_eq!(person.view().carried, None);
    assert!(person.releases_mouse(to.0, to.1).is_empty());

    start(&mut person);
    app_selects(&mut person, &[2]);
    assert_eq!(person.view().carried, None);
    assert!(person.releases_mouse(to.0, to.1).is_empty());

    start(&mut person);
    person.asked("q1");
    assert_eq!(person.view().carried, None);
}

fn icons(person: &mut Person) -> Vec<String> {
    person.see(|_, desktop, _| {
        desktop.icons.iter().filter_map(UiNode::id).map(String::from).collect()
    })
}

#[test]
fn an_icon_moves_to_another_place() {
    let mut person = person(vec![]);
    let (from, to) = (person.middle_of("", "os.open:notes"), person.middle_of("", "os.open:files"));
    let sent = person.drags(from, (to.0 + 40, to.1 + 9));
    assert_sent(&sent, &[r#"desktop os.pin {"arg":"os.open:notes","at":1}"#]);
    // It stays there until the desktop agrees, or doesn't.
    assert_eq!(icons(&mut person), ["os.open:files", "os.open:notes"]);
    person.now_ms += 2000;
    assert_eq!(icons(&mut person), ["os.open:notes", "os.open:files"]);

    // Back at its place there is nothing to say, and a double click still opens.
    assert!(person.drags(from, (from.0 + 5, from.1)).is_empty());
    person.waits();
    assert!(person.clicks_at(from.0, from.1).is_empty());
    let sent = person.clicks_at(from.0, from.1);
    assert_sent(&sent, &[r#"desktop os.open {"arg":"notes"}"#]);
    assert_eq!(person.view().focus, None, "Delete is for what opens now, not for the icon");
}

#[test]
fn an_icon_can_not_be_put_on_a_window() {
    let mut person = file_manager();
    let from = person.middle_of("", "os.open:notes");
    person.presses_mouse(from.0, from.1);
    person.moves(300, 300);
    let carried = person.view().carried.clone();
    assert!(matches!(carried, Some(Carried { what: Cargo::Icon { to: None, .. }, .. })));
    assert!(person.releases_mouse(300, 300).is_empty());
}

#[test]
fn arrow_keys_go_from_column_to_column() {
    let mut person = person(vec![]);
    person.desktop.icons = (0..27)
        .map(|at| {
            let id = format!("os.open_path:/a/{at}.md");
            node(json!({ "type": "icon", "id": id, "name": "file", "label": "a.md" }))
        })
        .collect();
    let slots = person.see(|_, _, layout| layout.icon_slots.clone());
    let in_column = slots.iter().filter(|slot| slot.x == slots[0].x).count();
    assert!(in_column > 1 && slots.last().unwrap().right() <= 640);
    let (x, y) = person.middle_of("", "os.open_path:/a/1.md");
    person.clicks_at(x, y);
    let mut goes = |key: Key| {
        person.presses(key);
        let focus = person.view().focus.clone().unwrap().widget;
        focus
            .trim_start_matches("os.open_path:/a/")
            .trim_end_matches(".md")
            .parse::<usize>()
            .unwrap()
    };
    assert_eq!(goes(Key::Down), 2);
    assert_eq!(goes(Key::Right), 2 + in_column);
    assert_eq!(goes(Key::Left), 2);
    assert_eq!(goes(Key::Left), 2);
    assert_eq!(goes(Key::Up), 1);
    let last = (0..27).map(|_| goes(Key::Right)).last().unwrap();
    assert!(last / in_column == 26 / in_column);
}

//! The mark in the title of an app that an agent changed, and Keep beside Undo.

use os_core::{Outcome, Run};

use super::asking::run;
use super::*;
use crate::ui::agent_box::{KEEP, UNDO};
use crate::ui::layout::{CHANGED_MARK, Parts};
use crate::ui::view_state::DESKTOP;

/// An agent changed Notes, and says that it is done.
fn person(can_keep: bool, is_kept: bool) -> Person {
    let mut person = notes_and_files();
    person.desktop.changed.insert("notes".into(), "Changed by the agent".into());
    person.controller.show_found(Vec::new(), &person.desktop);
    person.agent_says(run("1", "", Outcome::Working));
    person.agent_says(Run { can_keep, is_kept, ..run("1", "", Outcome::Done) });
    person
}

#[test]
fn keep_is_beside_undo_and_the_answer_stays_until_it_says_that_it_is_kept() {
    let mut person = person(true, false);
    let (undo, keep) = (person.rect(DESKTOP, UNDO), person.rect(DESKTOP, KEEP));
    assert!(keep.x > undo.right() && keep.y == undo.y);
    person.now_ms += 5_000;
    let sent = person.clicks(DESKTOP, KEEP);
    assert_sent(&sent, &[r#"desktop os.keep_changes {"run":"1"}"#]);
    person.agent_says(Run { is_kept: true, ..run("1", "", Outcome::Done) });
    person.now_ms += 5_000;
    assert!(person.box_is_open());
    assert_sent(&person.clicks(DESKTOP, KEEP), &[]);
    assert!(person.has(UNDO));
    person.now_ms += 60_000;
    assert!(!person.box_is_open());
}

#[test]
fn without_a_change_to_keep_or_for_a_guest_there_is_no_keep() {
    assert!(!person(false, false).has(KEEP));
    let mut guest = notes_and_files();
    guest.agent_says(Run { can_keep: true, ..run("1", "", Outcome::Done) });
    assert!(guest.has(UNDO) && !guest.has(KEEP));
}

#[test]
fn the_mark_has_a_tip_and_the_title_works_as_before() {
    let mut person = person(false, false);
    let (x, y) = person.middle_of("notes", CHANGED_MARK);
    person.moves(x, y);
    person.now_ms += 600;
    let tip = person.see(|_, _, layout| layout.tooltip.as_ref().map(|tip| tip.text.clone()));
    assert_eq!(tip.as_deref(), Some("Changed by the agent"));
    assert_sent(&person.clicks_at(x, y), &["notes os.show_changes {}"]);

    // Not a double click.
    person.now_ms += 5_000;
    let before = person.see(|_, _, layout| layout.windows[1][0].rect);
    let sent = person.drags((x, y), (x - 20, y + 30));
    let moved = format!(r#"notes os.move {{"x":{},"y":{}}}"#, before.x - 20, before.y + 30);
    assert_sent(&sent, &[&moved]);
    person.right_clicks_at((x - 20, y + 30));
    assert!(person.menu().contains(&"Close".to_string()));
    let files = person.see(|_, _, layout| layout.find("files", CHANGED_MARK).is_some());
    assert!(!files, "only Notes was changed");
}

#[test]
fn the_mark_is_between_the_words_and_the_buttons_in_every_theme() {
    let long = "A title that is much too long for a window as small as this one";
    for theme in &Themes::built_in().all() {
        for (title, w) in [("Notes", 480), (long, 240), (long, 480)] {
            let mut desktop = person(false, false).desktop;
            let mut notes = window("notes", [300, 40, w, 200], json!([]));
            if let UiNode::Window { title: words, .. } = &mut notes {
                *words = title.into();
            }
            desktop.windows = vec![notes];
            let layout = layout_desktop(&desktop, theme, &ViewState::default(), 1280, 720);
            let what = format!("{} {title} {w}", theme.id);
            let mark = layout.find("notes", CHANGED_MARK).expect(&what).rect;
            let Parts::Window(part) = &layout.windows[0][0].parts else { panic!("{what}") };
            assert!(mark.w >= 12 && mark.intersect(part.title_bar) == mark, "{what}: {mark:?}");
            for (act, button) in &part.boxes.buttons {
                let button = Rect::from(*button);
                assert!(mark.intersect(button).w <= 0, "{what}: {act:?} {mark:?} {button:?}");
            }
        }
    }
}

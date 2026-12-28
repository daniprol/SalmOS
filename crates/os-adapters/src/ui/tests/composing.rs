//! What an input method, such as one for Japanese, shows before it is sure.

use super::*;
use crate::ui::events::{Controller, Input};

fn picture(view: &ViewState) -> Picture {
    Picture::new(&desktop_with(vec![notes()]), "win95", view, (W, H), 1)
}

#[test]
fn unfinished_letters_stand_at_the_caret_and_not_in_the_text() {
    let desktop = desktop_with(vec![notes()]);
    let mut ana = Controller::default();
    ana.view.focus = Some(key("notes", "title"));
    let caret = picture(&ana.view).sheet.caret.expect("the window has to know where");
    let title = Rect::new(56, 88, 188, 23);
    assert_eq!(caret.intersect(title), caret);

    let layout = layout_desktop(&desktop, &theme("win95"), &ana.view, W, H);
    let before = picture(&ana.view);
    let sent = ana.handle(Input::Composing("にほ".into()), &desktop, &layout, 0);
    assert_eq!(sent, [], "the app hears about it when it is finished");
    let shown = picture(&ana.view);
    assert_eq!(shown.sheet.caret, Some(caret));
    let changed = |other: &Picture| other.sheet.pixels() != before.sheet.pixels();
    assert!(changed(&shown));

    ana.handle(Input::Composing(String::new()), &desktop, &layout, 0);
    assert!(!changed(&picture(&ana.view)));
}

#[test]
fn without_a_caret_there_is_no_place_for_them() {
    let view = ViewState { composing: "にほ".into(), ..ViewState::default() };
    let shown = picture(&view);
    assert_eq!(shown.sheet.caret, None);
    assert_eq!(shown.sheet.pixels(), picture(&ViewState::default()).sheet.pixels());
}

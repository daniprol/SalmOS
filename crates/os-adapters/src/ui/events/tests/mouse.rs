use super::*;
use crate::ui::events::windows::TITLE_LEFT;
use crate::ui::layout::{DISMISS, Parts};
use crate::ui::view_state::{Caret, WINDOW_BODY};

/// The height of the sign on a trial at the usual size.
const TRIAL_H: i32 = 28;

#[test]
fn a_button_fires_when_let_go_and_only_on_itself() {
    let mut person = notes_and_files();
    let (x, y) = person.middle_of("notes", "save");
    assert_sent(&person.presses_mouse(x, y), &[]);
    assert_eq!(person.view().pressed, Some(key("notes", "save")));
    person.moves(x, y + 40);
    assert_eq!(person.view().pressed, None);
    assert_sent(&person.releases_mouse(x, y + 40), &[]);
    assert_sent(&person.clicks_at(x, y), &["notes save {}"]);
}

#[test]
fn a_click_on_a_window_behind_focuses_it_and_still_counts() {
    let mut person = notes_and_files();
    let messages = person.clicks("files", "delete:3");
    assert_sent(&messages, &["files os.focus {}", r#"files delete {"arg":"3"}"#]);
}

#[test]
fn title_buttons_close_minimize_and_zoom() {
    let mut person = notes_and_files();
    let buttons = person.look_at(&key("notes", WINDOW_BODY), |frame| match &frame.parts {
        Parts::Window(part) => part.buttons.clone(),
        _ => panic!("not a window"),
    });
    let mut sent = Vec::new();
    for button in buttons {
        sent.extend(person.clicks_at(button.1.x + 3, button.1.y + 3));
    }
    assert_sent(&sent, &["notes os.close {}", "notes os.zoom {}", "notes os.minimize {}"]);
}

#[test]
fn dragging_a_title_bar_sends_one_move_at_the_end() {
    let mut person = notes_and_files();
    assert_sent(&person.presses_mouse(340, 50), &[]);
    person.moves(341, 51);
    assert_eq!(person.view().dragging, None, "a shaky click is not a drag");
    person.moves(300, 70);
    person.moves(320, 80);
    assert_eq!(person.rect("notes", "save").w, 75, "the content is not laid out again");
    let dragged = Some(("notes".to_string(), Rect::new(280, 70, 240, 340)));
    assert_eq!(person.view().dragging, dragged);
    assert_sent(&person.releases_mouse(320, 80), &[r#"notes os.move {"x":280,"y":70}"#]);

    // Until the desktop agrees, the window does not jump back.
    assert_eq!(person.view().dragging, dragged);
    person.desktop.windows[1] = window("notes", [280, 70, 240, 340], json!([]));
    assert_eq!(person.view().dragging, None);
}

#[test]
fn a_window_goes_back_when_the_desktop_does_not_move_it() {
    let mut person = notes_and_files();
    person.drags((340, 50), (320, 80));
    assert!(person.controller.is_waiting());
    person.now_ms += PATIENCE_MS;
    assert_eq!(person.view().dragging, None);
    assert!(!person.controller.is_waiting());
}

#[test]
fn a_window_stays_on_the_screen_and_is_never_tiny() {
    let mut person = notes_and_files();
    let up = person.drags((340, 50), (340, -50));
    assert_sent(&up, &[r#"notes os.move {"x":300,"y":0}"#]);
    person.drags((340, 10), (340, 430));
    assert_eq!(person.rect("notes", WINDOW_BODY).y, 412 - TITLE_LEFT);
    let mut person = notes_and_files();
    let corner = person.drags((537, 377), (310, 410));
    assert_sent(&corner, &[r#"notes os.resize {"h":373,"w":200}"#]);
}

#[test]
fn the_sign_on_a_trial_takes_no_space_from_the_app() {
    let mut person = notes_and_files();
    let (body, title) = (person.rect("notes", WINDOW_BODY), person.rect("notes", "title"));
    person.desktop.trials = vec!["notes".into()];
    let frame = person.rect("notes", WINDOW_BODY);
    assert_eq!((frame.y, frame.h), (body.y, body.h + TRIAL_H));
    let moved = person.rect("notes", "title");
    assert_eq!((moved.y, moved.h), (title.y + TRIAL_H, title.h));
    let corner = person.drags((537, 377 + TRIAL_H), (517, 367 + TRIAL_H));
    assert_sent(&corner, &[r#"notes os.resize {"h":330,"w":220}"#]);
}

#[test]
fn a_link_of_a_sign_goes_to_the_window() {
    let mut person = notes_and_files();
    let title = person.rect("notes", "title");
    let sign = json!({
        "icon": "users", "text": "Marta can use this window",
        "links": [{ "type": "link", "id": "os.unshare", "label": "Stop" }]
    });
    person.desktop.signs.insert("notes".into(), serde_json::from_value(sign).unwrap());
    let link = person.rect("notes", "os.unshare");
    assert!(link.bottom() <= title.y + TRIAL_H && link.right() <= 540);
    assert_sent(&person.clicks("notes", "os.unshare"), &["notes os.unshare {}"]);
}

#[test]
fn a_double_click_on_the_title_bar_zooms() {
    let mut person = notes_and_files();
    assert_sent(&person.clicks_at(340, 50), &[]);
    assert_sent(&person.clicks_at(341, 50), &["notes os.zoom {}"]);
    assert_sent(&person.clicks_at(341, 50), &[]);
    person.waits();
    assert_sent(&person.clicks_at(341, 50), &[]);
}

#[test]
fn icons_are_chosen_with_one_click_and_opened_with_two() {
    let mut person = notes_and_files();
    assert_sent(&person.clicks("", "os.open:files"), &[]);
    assert_eq!(person.view().focus, Some(key("", "os.open:files")));
    let opened = person.clicks("", "os.open:files");
    assert_sent(&opened, &[r#"desktop os.open {"arg":"files"}"#]);
    assert_sent(&person.clicks_at(20, 360), &[]);
    assert_eq!(person.view().focus, None);
}

#[test]
fn a_list_picks_with_one_click_and_opens_with_two() {
    let mut person = notes_and_files();
    person.desktop.focused = Some("files".into());
    let at = person.rect("files", "files");
    let (x, y) = (at.x + 10, at.y + 2 + 18 + 4);
    assert_sent(&person.clicks_at(x, y), &[r#"files files {"index":1}"#]);
    assert_sent(&person.clicks_at(x, y), &[r#"files files {"index":1,"open":true}"#]);
}

#[test]
fn checkboxes_and_tabs_say_what_was_chosen() {
    let mut person = notes_and_files();
    assert_sent(&person.clicks("notes", "pinned"), &[r#"notes pinned {"checked":false}"#]);
    let tab = person.look_at(&key("notes", "tabs"), |placed| match &placed.parts {
        Parts::Tabs(part) => part.tabs[1],
        _ => panic!("no tabs"),
    });
    assert_sent(&person.clicks_at(tab.x + 3, tab.y + 5), &[r#"notes tabs {"index":1}"#]);
}

#[test]
fn a_menu_works_with_two_clicks() {
    let mut person = notes_and_files();
    person.clicks("", "system");
    assert_eq!(person.view().open, Some(key("", "system")));
    let (x, divider) = person.popup_item(1);
    assert_sent(&person.clicks_at(x, divider), &[]);
    assert_eq!(person.view().open, Some(key("", "system")));
    let (x, quit) = person.popup_item(2);
    assert_sent(&person.clicks_at(x, quit), &[r#"os_bar system {"index":2}"#]);
    assert_eq!(person.view().open, None);
}

#[test]
fn a_menu_works_with_press_drag_and_release_and_slides_to_the_next() {
    let mut person = notes_and_files();
    let (x, y) = person.middle_of("", "system");
    person.presses_mouse(x, y);
    let (x, y) = person.middle_of("", "theme");
    person.moves(x, y);
    assert_eq!(person.view().open, Some(key("", "theme")));
    let (x, y) = person.popup_item(1);
    person.moves(x, y);
    assert_eq!(person.view().popup_item, Some(1));
    assert_sent(&person.releases_mouse(x, y), &[r#"os_bar theme {"index":1}"#]);

    person.clicks("", "theme");
    person.drags((600, 350), (610, 360));
    assert_eq!(person.view().open, None);
}

#[test]
fn a_select_opens_and_picks() {
    let mut person = notes_and_files();
    person.clicks("notes", "size");
    let at = person.rect("notes", "size");
    let sent = person.clicks_at(at.x + 5, at.bottom() + 4 + 20 + 4);
    assert_sent(&sent, &[r#"notes size {"index":1}"#]);
}

#[test]
fn the_wheel_and_the_scroll_bar_move_a_list() {
    let mut person = notes_and_files();
    let files = key("files", "files");
    let (x, y) = person.middle_of("files", "files");
    person.moves(x, y);
    person.does(Input::Wheel { dy: 33 });
    let offset = |person: &mut Person| {
        person.look_at(&key("files", "files"), |placed| placed.scroll_area().unwrap().offset)
    };
    assert_eq!(offset(&mut person), 33);
    let area = person.look_at(&files, |placed| placed.scroll_area().unwrap().clone());
    let bar_x = area.bar.x + 3;
    person.clicks_at(bar_x, area.bar.y + 3);
    assert_eq!(offset(&mut person), 11);
    person.clicks_at(bar_x, area.bar.bottom() - 3);
    assert_eq!(offset(&mut person), 33);
    let thumb = person.look_at(&files, |placed| placed.scroll_area().unwrap().thumb);
    person.drags((bar_x, thumb.y + 4), (bar_x, 400));
    assert_eq!(offset(&mut person), area.max);
    person.does(Input::Wheel { dy: -9999 });
    assert_eq!(person.controller.view.scroll[&files], area.max, "the mouse is somewhere else");
}

#[test]
fn a_click_places_the_caret_and_a_drag_selects() {
    let mut person = notes_and_files();
    let at = person.rect("notes", "title");
    person.drags((at.x + 5, at.y + 6), (at.right() - 5, at.y + 6));
    assert_eq!(person.view().caret, Caret { position: 6, anchor: 0, scrolled_away: false });
    assert_sent(&person.types("X"), &[r#"notes title {"value":"X"}"#]);
}

#[test]
fn a_double_click_selects_a_word() {
    let mut person = notes_and_files();
    person.app_sets("notes", "title", "Fresh salmon today");
    let at = person.rect("notes", "title");
    let (x, y) = (at.x + 5 + 50, at.y + 6);
    person.clicks_at(x, y);
    person.clicks_at(x, y);
    person.presses_ctrl(Key::Char('c'));
    person.presses(Key::End);
    let sent = person.presses_ctrl(Key::Char('v'));
    assert_sent(&sent, &[r#"notes title {"value":"Fresh salmon todaysalmon"}"#]);
}

#[test]
fn a_quiet_button_shows_only_in_the_row_under_the_mouse_or_with_the_keyboard() {
    let row = |n: usize| {
        json!({ "type": "row", "children": [
            { "type": "checkbox", "id": format!("toggle:{n}"), "label": "Milk" },
            { "type": "text", "content": "" },
            { "type": "button", "id": format!("remove:{n}"), "label": "", "icon": "close", "kind": "quiet" }
        ] })
    };
    let tasks = json!([{ "type": "scroll", "id": "tasks", "children": [row(1), row(2)] }]);
    let mut person = person(vec![window("todo", [50, 50, 200, 200], tasks)]);
    let shown = |person: &mut Person| {
        let view = person.view();
        ["remove:1", "remove:2"].map(|id| view.is_near("todo", id))
    };
    assert_eq!(shown(&mut person), [false, false]);
    let (x, y) = person.middle_of("todo", "toggle:2");
    person.moves(x, y);
    assert_eq!(shown(&mut person), [false, true]);
    person.does(Input::MouseLeave);
    assert_eq!(shown(&mut person), [false, false]);

    person.controller.view.focus = Some(key("todo", "remove:1"));
    assert_eq!(shown(&mut person), [true, false]);
    assert_sent(&person.clicks("todo", "remove:2"), &[r#"todo remove {"arg":"2"}"#]);
}

#[test]
fn the_cross_of_a_notice_sends_it_away_and_leaves_the_windows_alone() {
    let mut person = notes_and_files();
    let notice = json!({
        "window": "files", "app": "Files", "icon": "folder", "title": "Done", "text": "All copied", "at_ms": 5
    });
    person.desktop.notices.push(serde_json::from_value(notice).unwrap());
    assert_sent(&person.clicks("files", DISMISS), &["files os.dismiss_notice {}"]);
}

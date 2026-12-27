//! The menu after a right click, and the keys of its items.

use os_core::{ASK_VIEW, IconName, MenuItem, TITLE_MENU, WidgetMenu};

use super::*;
use crate::ui::context_menu::Does;

/// A list and a table of files with menus, a search field, and the window `notes` behind it.
pub fn file_manager() -> Person {
    let names: Vec<String> = (0..8).map(|i| format!("file {i}")).collect();
    let children = json!([
        { "type": "input", "id": "search", "value": "salmon" },
        { "type": "list", "id": "places", "items": ["Home", "Bin"], "selected_index": 0, "drops": [1] },
        { "type": "list", "id": "files", "items": names, "selected": [], "drops": [0, 1] },
        { "type": "button", "id": "new", "label": "New" }
    ]);
    let mut files = window("files", [200, 20, 300, 400], children);
    set_menus(&mut files, true);
    let secret = json!([{ "type": "input", "id": "key", "secret": true }]);
    let mut person = person(vec![window("notes", [120, 60, 200, 120], secret), files]);
    person.desktop.menus = menus(json!([
        { "of": "os.open:notes", "items": [
            { "id": "os.open:notes", "label": "Open" },
            { "id": "os.unpin:os.open:notes", "label": "Remove", "keys": "delete" }
        ] },
        { "of": "", "items": [{ "id": "os.open:settings", "label": "Settings", "keys": "ctrl+e" }] }
    ]));
    person.presses(Key::Escape);
    assert_eq!(person.view().focus, None);
    person
}

fn menus(all: Value) -> Vec<os_core::WidgetMenu> {
    serde_json::from_value(all).unwrap()
}

fn set_menus(window: &mut UiNode, can_delete: bool) {
    let UiNode::Window { menus: all, .. } = window else { panic!("no window") };
    *all = menus(json!([
        { "of": "files", "items": [
            { "id": "copy", "label": "Copy", "keys": "ctrl+c" },
            { "label": "-" },
            { "id": "bin", "label": "To the bin", "keys": "delete ctrl+d", "disabled": !can_delete },
            { "id": "mark", "label": "Mark", "keys": "m" }
        ] },
        { "of": "", "items": [{ "id": "paste", "label": "Paste", "keys": "ctrl+v" }] }
    ]));
}

/// The app takes the selection over, as a real one does.
pub fn app_selects(person: &mut Person, rows: &[usize]) {
    let window = person.desktop.windows.iter_mut().find(|it| it.id() == Some("files")).unwrap();
    let Some(UiNode::List { selected, selected_index, .. }) = find::list_mut(window, "files")
    else {
        panic!("no list")
    };
    (*selected, *selected_index) = (Some(rows.to_vec()), rows.last().copied());
}

impl Person {
    pub fn right_clicks_at(&mut self, (x, y): (i32, i32)) -> Vec<Message> {
        self.does(Input::RightClick { x, y })
    }

    pub fn right_clicks(&mut self, window: &str, widget: &str) -> Vec<Message> {
        let at = self.middle_of(window, widget);
        self.right_clicks_at(at)
    }

    /// The middle of a row of a list.
    pub fn row(&mut self, widget: &str, index: usize) -> (i32, i32) {
        self.look_at(&key("files", widget), |placed| match &placed.parts {
            crate::ui::layout::Parts::Rows(part) => {
                let (_, row) = part.rows.iter().find(|(it, _)| *it == index).unwrap();
                (row.x + row.w / 2, row.y + row.h / 2)
            }
            _ => panic!("no rows"),
        })
    }

    /// The labels of the open menu. What can't be chosen is in parentheses.
    pub fn menu(&mut self) -> Vec<String> {
        self.see(|_, _, layout| {
            let items = layout.popup.iter().flat_map(|popup| &popup.items);
            let label = |item: &crate::ui::layout::popup::PopupItem| match &item.does {
                Does::Nothing if !item.is_divider() => format!("({})", item.label),
                _ => item.label.clone(),
            };
            items.map(label).collect()
        })
    }

    pub fn chooses(&mut self, label: &str) -> Vec<Message> {
        let index = self.menu().iter().position(|it| it == label).expect("it is in the menu");
        let (x, y) = self.popup_item(index);
        self.clicks_at(x, y)
    }
}

const ASK: &str = "Ask the agent about this";

#[test]
fn a_right_click_selects_the_row_and_shows_its_menu() {
    let mut person = file_manager();
    let at = person.row("files", 3);
    let sent = person.right_clicks_at(at);
    assert_sent(&sent, &[r#"files files {"index":3,"selected":[3]}"#]);
    assert_eq!(person.menu(), ["Copy", "-", "To the bin", "Mark", "-", ASK]);
    assert_sent(&person.chooses("To the bin"), &["files bin {}"]);
    assert!(person.menu().is_empty());

    // A row that is selected already brings the others along.
    app_selects(&mut person, &[2, 3]);
    assert!(person.right_clicks_at(at).is_empty());
    assert_sent(&person.chooses("Copy"), &["files copy {}"]);
}

#[test]
fn a_menu_follows_the_desktop_under_it() {
    let mut person = file_manager();
    let at = person.row("files", 3);
    person.right_clicks_at(at);
    let (x, y) = person.popup_item(2);
    person.moves(x, y);
    // The app answers only now: nothing here can be deleted.
    set_menus(&mut person.desktop.windows[1], false);
    assert_eq!(person.menu()[2], "(To the bin)");
    assert!(person.clicks_at(x, y).is_empty());
    assert!(person.presses(Key::Enter).is_empty());

    person.right_clicks_at(at);
    person.desktop.windows.pop();
    person.desktop.focused = None;
    assert!(person.menu().is_empty());
    assert_eq!(person.view().context, None);
}

#[test]
fn beside_the_rows_and_widgets_is_the_menu_of_the_window() {
    let mut person = file_manager();
    app_selects(&mut person, &[2, 3]);
    let list = person.rect("files", "files");
    let sent = person.right_clicks_at((list.x + 20, list.bottom() - 6));
    assert_sent(&sent, &[r#"files files {"selected":[]}"#]);
    assert_eq!(person.menu(), ["Paste", "-", ASK]);
    // The next right click opens another one, also on a widget without a menu.
    person.right_clicks("files", "new");
    assert_eq!(person.menu(), ["Paste", "-", ASK]);
    assert_sent(&person.chooses("Paste"), &["files paste {}"]);

    person.right_clicks_at((20, 400));
    assert_eq!(person.menu(), ["Settings"]);
    assert_sent(&person.chooses("Settings"), &[r#"desktop os.open {"arg":"settings"}"#]);
}

#[test]
fn the_keyboard_opens_and_uses_a_menu() {
    let mut person = file_manager();
    app_selects(&mut person, &[1]);
    person.presses(Key::Menu);
    assert_eq!(person.menu()[0], "Copy");
    person.presses(Key::Down);
    person.presses(Key::Down);
    assert_sent(&person.presses(Key::Enter), &["files mark {}"]);
    person.holds("shift+f10");
    person.presses(Key::Up);
    assert!(person.presses(Key::Enter).is_empty());
    assert!(person.view().agent_box.open);
    person.presses(Key::Escape);
    person.presses(Key::Escape);

    // Without a selected row, it is about the place.
    app_selects(&mut person, &[]);
    person.presses(Key::Menu);
    assert_eq!(person.menu(), ["Paste", "-", ASK]);
    person.presses(Key::Escape);
    assert!(person.menu().is_empty());
}

#[test]
fn clicks_beside_a_menu_and_a_question_close_it() {
    let mut person = file_manager();
    let at = person.row("files", 3);
    person.right_clicks_at(at);
    app_selects(&mut person, &[3]);
    let menu = person.see(|_, _, layout| layout.popup.clone().unwrap().rect);
    // On the menu itself a right click does nothing.
    person.right_clicks_at((menu.x + 5, menu.y + 5));
    assert!(!person.menu().is_empty());
    person.clicks_at(20, 400);
    assert!(person.menu().is_empty());

    person.right_clicks_at(at);
    person.asked("q1");
    assert!(person.menu().is_empty());
    assert!(person.right_clicks_at(at).is_empty());
    assert!(person.menu().is_empty());
}

#[test]
fn texts_have_the_usual_items() {
    let mut person = file_manager();
    let place = person.rect("files", "search");
    let at = (place.x + 8, place.y + 8);
    person.right_clicks_at(at);
    let items = ["(Cut)", "(Copy)", "Paste", "Select everything", "-", ASK];
    assert_eq!(person.menu(), items);
    assert!(person.chooses("Select everything").is_empty());
    // A right click inside of the selection keeps it.
    person.right_clicks_at(at);
    assert_eq!(person.menu()[..2], ["Cut", "Copy"]);
    assert_sent(&person.chooses("Cut"), &[r#"files search {"value":""}"#]);
    assert_eq!(person.controller.clipboard, "salmon");

    person.right_clicks_at(at);
    assert!(person.chooses("Paste").is_empty());
    assert!(person.controller.takes_paste());
    assert!(!person.controller.takes_paste());
    assert_sent(&person.presses_ctrl(Key::Char('v')), &[r#"files search {"value":"salmon"}"#]);
}

#[test]
fn a_key_is_not_copied_and_not_shown_to_the_agent() {
    let mut person = file_manager();
    person.desktop.windows.swap(0, 1);
    person.desktop.focused = Some("notes".into());
    person.right_clicks("notes", "key");
    assert_eq!(person.menu(), ["Paste", "(Select everything)"]);
}

#[test]
fn windows_have_a_menu_on_their_title_and_in_the_taskbar() {
    let mut person = file_manager();
    let window = person.see(|_, _, layout| layout.windows[1][0].rect);
    let title = (window.x + 100, window.y + 10);
    person.right_clicks_at(title);
    let items = ["Minimize", "Maximize", "Left half", "Right half", "-", "Close", "-", ASK];
    assert_eq!(person.menu(), items);
    assert_sent(&person.chooses("Left half"), &[r#"files os.snap {"side":"left"}"#]);
    person.right_clicks_at(title);
    assert_sent(&person.chooses("Maximize"), &["files os.zoom {}"]);
    person.right_clicks_at(title);
    assert_sent(&person.chooses("Close"), &["files os.close {}"]);

    let area = person.see(|_, _, layout| layout.area);
    if let UiNode::Window { x, y, w, h, .. } = &mut person.desktop.windows[1] {
        (*x, *y, *w, *h) = (area.x, area.y, area.w, area.h);
    }
    person.right_clicks_at((100, 10));
    assert_eq!(person.menu()[1], "Restore");

    let button = json!({ "type": "button", "id": "window:mail", "label": "Mail" });
    let Some(UiNode::Row { children, .. }) = &mut person.desktop.bar else { panic!("no bar") };
    children.push(node(button));
    person.right_clicks("", "window:mail");
    assert_eq!(person.menu(), ["Show", "-", "Close", "-", ASK]);
    assert_sent(&person.chooses("Show"), &["mail os.focus {}"]);
    let mail = person.rect("", "window:mail");
    person.right_clicks_at((mail.right() + 20, mail.y + mail.h / 2));
    assert!(person.menu().is_empty());
}

#[test]
fn the_os_offers_more_in_the_menu_of_a_title() {
    let mut person = file_manager();
    if let UiNode::Window { menus, .. } = &mut person.desktop.windows[1] {
        let share = MenuItem::new("os.offer", "Share…", IconName::Share);
        menus.push(WidgetMenu::new(TITLE_MENU, vec![share]));
    }
    let window = person.see(|_, _, layout| layout.windows[1][0].rect);
    person.right_clicks_at((window.x + 100, window.y + 10));
    assert_eq!(person.menu()[5..], ["Close", "-", "Share…", "-", ASK]);
    assert_sent(&person.chooses("Share…"), &["files os.offer {}"]);
}

#[test]
fn another_view_opens_with_a_request_for_the_agent() {
    let mut person = file_manager();
    if let UiNode::Window { menus, .. } = &mut person.desktop.windows[1] {
        let view = MenuItem::new(ASK_VIEW, "Ask the agent for a view…", IconName::Agent);
        menus.push(WidgetMenu::new(TITLE_MENU, vec![view]));
    }
    let window = person.see(|_, _, layout| layout.windows[1][0].rect);
    person.right_clicks_at((window.x + 100, window.y + 10));
    assert_sent(&person.chooses("Ask the agent for a view…"), &["files os.ask_view {}"]);
    person.types("a board");
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"files os.ask {"prompt":"Show this as a board"}"#]);
}

#[test]
fn an_icon_has_the_menu_and_the_keys_that_the_desktop_gives_it() {
    let mut person = file_manager();
    person.right_clicks("", "os.open:notes");
    assert_eq!(person.menu(), ["Open", "Remove", "-", ASK]);
    person.presses(Key::Escape);
    let removed = r#"desktop os.unpin {"arg":"os.open:notes"}"#;
    assert_sent(&person.presses(Key::Delete), &[removed]);

    // An icon without a menu, and the request about it.
    person.right_clicks("", "os.open:files");
    assert_eq!(person.menu(), [ASK]);
    person.chooses(ASK);
    person.types("why?");
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"desktop os.ask {"prompt":"why?","target":"os.open:files"}"#]);
}

#[test]
fn the_agent_is_asked_about_the_widget_that_was_clicked() {
    let mut person = file_manager();
    person.right_clicks("files", "new");
    person.chooses(ASK);
    assert_eq!(person.view().pointed, Some(key("files", "new")));
    person.types("why?");
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"files os.ask {"prompt":"why?","target":"new"}"#]);

    person.presses(Key::Escape);
    person.desktop.agent.connected = false;
    person.right_clicks("files", "new");
    assert_eq!(person.menu(), ["Paste"]);
}

#[test]
fn the_keys_of_items_work_without_the_menu() {
    let mut person = file_manager();
    app_selects(&mut person, &[1]);
    // Nothing has the keyboard, so they are for the first list with a menu.
    assert_sent(&person.presses(Key::Delete), &["files bin {}"]);
    assert_sent(&person.presses_ctrl(Key::Char('d')), &["files bin {}"]);
    assert_sent(&person.presses_ctrl(Key::Char('v')), &["files paste {}"]);
    assert_sent(&person.types("m"), &["files mark {}"]);
    set_menus(&mut person.desktop.windows[1], false);
    assert!(person.presses(Key::Delete).is_empty());

    // An input has its own keys.
    let (x, y) = person.middle_of("files", "search");
    person.clicks_at(x, y);
    assert_sent(&person.types("m"), &[r#"files search {"value":"salmonm"}"#]);
    assert!(person.presses_ctrl(Key::Char('c')).is_empty());
}

#[test]
fn a_picture_of_a_page_and_the_agent_box_have_no_menu() {
    let page = json!([{ "type": "bitmap_box", "id": "page", "fit": "page", "w": 100, "h": 80,
        "pixels": vec![0u32; 8000] }]);
    let mut person = person(vec![window("browser", [60, 40, 300, 200], page)]);
    let sent = person.right_clicks("browser", "page");
    assert!(sent.iter().all(|it| it.payload.get("press").is_none()), "{sent:?}");
    assert!(person.menu().is_empty());
    person.presses_ctrl(Key::Char('k'));
    person.right_clicks("desktop", "box.input");
    assert_eq!(person.menu(), ["(Cut)", "(Copy)", "Paste", "(Select everything)"]);
    person.presses(Key::Escape);
    assert!(person.view().agent_box.open);
}

#[test]
fn a_menu_stays_on_the_screen() {
    let mut person = file_manager();
    let rect = |person: &mut Person| person.see(|_, _, layout| layout.popup.clone().unwrap().rect);
    if let UiNode::Window { x, y, .. } = &mut person.desktop.windows[1] {
        (*x, *y) = (430, 200);
    }
    person.right_clicks_at((630, 400));
    let menu = rect(&mut person);
    assert!(menu.x >= 0 && menu.right() <= 640 && menu.y >= 0 && menu.bottom() <= 440, "{menu:?}");
    assert_eq!((menu.right(), menu.bottom()), (630, 400));
}

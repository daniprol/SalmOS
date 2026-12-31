//! How the menu after a right click, selected rows and icons look, in every theme.

use os_core::Language;
use os_core::language::speak;

use super::*;
use crate::ui::context_menu::{About, ContextMenu};
use crate::ui::layout::layout_desktop;

/// The least size of the window of SalmOS.
const SCREEN: (i32, i32) = (960, 600);

fn icon(id: &str, label: &str) -> UiNode {
    node(json!({ "type": "icon", "id": id, "label": label, "name": "file" }))
}

fn with_menu(about: About, at: (i32, i32)) -> ViewState {
    let context = ContextMenu { about, mark: None, at, picked: None, by_keys: false };
    ViewState { context: Some(context), ..ViewState::default() }
}

#[test]
fn the_outline_shows_what_a_right_click_offers() {
    let window = node(json!({
        "type": "window", "id": "files", "title": "Files", "x": 40, "y": 30, "w": 220,
        "menus": [
            { "of": "pick", "items": [
                { "id": "open", "label": "Open", "keys": "enter" },
                { "label": "-" },
                { "id": "bin", "label": "To the bin", "disabled": true },
            ] },
            { "of": "", "items": [{ "id": "new", "label": "New folder" }] },
        ],
        "children": [{ "type": "list", "id": "pick", "items": ["a", "b", "c"],
            "selected": [0, 2], "selected_index": 2 }],
    }));
    let icon = json!({ "type": "icon", "id": "os.open:files", "label": "Files", "name": "folder" });
    let menus = json!([
        { "of": "os.open:files", "items": [
            { "id": "os.unpin:files", "label": "Take away" },
            { "id": "other", "label": "Other", "disabled": true },
        ] },
        { "of": "", "items": [{ "id": "os.reset_icons", "label": "Put back" }] },
    ]);
    let desktop = Desktop {
        icons: vec![node(icon)],
        menus: serde_json::from_value(menus).unwrap(),
        ..desktop_with(vec![window])
    };
    let outline = outline::outline(&desktop);
    let expected = r##"icons
  icon #os.open:files "Files" folder [os.unpin:files]
right_click [os.reset_icons "Put back"]
window #files "Files" 40,30 220x0 focused
  list #pick 3 items, 2 selected
   >0 a
    1 b
   >2 c
  right_click #pick [open "Open" | bin "To the bin" disabled]
  right_click [new "New folder"]
"##;
    let (_, shown) = outline.split_once('\n').unwrap();
    assert_eq!(shown, expected);
}

#[test]
fn menus_fit_on_the_smallest_screen_in_every_language() {
    let input = json!([{ "type": "input", "id": "text", "value": "a" }]);
    let mut desktop = desktop_with(vec![window("notes", [40, 40, 300, 200], input)]);
    desktop.agent.connected = true;
    let abouts = [
        About::Window { id: "notes".into(), icon: None },
        About::Widget(WidgetKey::new("notes", "text")),
    ];
    for language in Language::ALL {
        speak(language);
        for theme in Themes::built_in().all() {
            for at in [(0, 0), (959, 0), (0, 599), (959, 599), (500, 300)] {
                for about in &abouts {
                    let view = with_menu(about.clone(), at);
                    let layout = layout_desktop(&desktop, &theme, &view, SCREEN.0, SCREEN.1);
                    let menu = layout.popup.unwrap().rect;
                    let what = format!("{} {language:?} {menu:?}", theme.id);
                    assert!(menu.x >= 0 && menu.right() <= SCREEN.0, "{what}");
                    assert!(menu.y >= 0 && menu.bottom() <= SCREEN.1, "{what}");
                    assert!(menu.w <= 340, "{what}");
                }
            }
        }
    }
    speak(Language::default());
}

#[test]
fn a_selected_icon_is_easy_to_see() {
    let desktop = Desktop { icons: vec![icon("os.open:a", "Letters")], ..Desktop::default() };
    let focus = Some(WidgetKey::new("", "os.open:a"));
    for theme in Themes::built_in().all() {
        let picture = |view: &ViewState| Picture::new(&desktop, &theme.id, view, SCREEN, 1);
        let plain = picture(&ViewState::default());
        let chosen = picture(&ViewState { focus: focus.clone(), ..ViewState::default() });
        let is_clear = |(x, y): (i32, i32)| {
            let parts = |color: u32| [color >> 16, color >> 8 & 255, color & 255];
            let (a, b) = (parts(plain.at(x, y)), parts(chosen.at(x, y)));
            a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > 40)
        };
        let all = (0..SCREEN.1).flat_map(|y| (0..SCREEN.0).map(move |x| (x, y)));
        let changed = all.filter(|at| is_clear(*at)).count();
        assert!(changed > 100, "{}: {changed} pixels", theme.id);
    }
}

#[test]
fn every_selected_row_is_drawn_so() {
    for theme in Themes::built_in().all() {
        let picture = |selected: Value| {
            let list = json!([{ "type": "list", "id": "l", "items": ["a", "a", "a", "a"], "selected": selected }]);
            let desktop = desktop_with(vec![window("w", [40, 40, 300, 340], list)]);
            let desktop = Desktop { theme: theme.id.clone(), ..desktop };
            let layout =
                layout_desktop(&desktop, &theme, &ViewState::default(), SCREEN.0, SCREEN.1);
            let rows = layout.windows[0].iter().find_map(|placed| match &placed.parts {
                Parts::Rows(part) => Some(part.rows.clone()),
                _ => None,
            });
            let picture = Picture::new(&desktop, &theme.id, &ViewState::default(), SCREEN, 1);
            let ground = |(_, row): &(usize, Rect)| picture.at(row.right() - 20, row.y + row.h / 2);
            rows.unwrap().iter().map(ground).collect::<Vec<_>>()
        };
        let (none, two) = (picture(json!([])), picture(json!([1, 3])));
        let changed: Vec<bool> = none.iter().zip(&two).map(|(a, b)| a != b).collect();
        assert_eq!(changed, [false, true, false, true], "{}", theme.id);
    }
}

#[test]
fn forty_icons_with_long_names_have_their_own_places() {
    let icons = (0..40).map(|n| icon(&format!("os.open_path:{n}"), &"long name ".repeat(9)));
    let desktop = Desktop { icons: icons.collect(), ..Desktop::default() };
    for theme in Themes::built_in().all() {
        let layout = layout_desktop(&desktop, &theme, &ViewState::default(), SCREEN.0, SCREEN.1);
        let slots = &layout.icon_slots;
        assert_eq!(slots.len(), 40);
        for (index, slot) in slots.iter().enumerate() {
            assert!(slot.x >= 0 && slot.right() <= SCREEN.0, "{} {slot:?}", theme.id);
            assert!(slot.y >= 0 && slot.bottom() <= SCREEN.1, "{} {slot:?}", theme.id);
            let covers =
                |other: &Rect| slot.intersect(*other).w > 0 && slot.intersect(*other).h > 0;
            assert!(!slots[index + 1..].iter().any(covers), "{} {slot:?}", theme.id);
        }
    }
}

#[test]
fn a_file_in_the_dock_stays_beside_the_window_of_its_app() {
    let bar = node(json!({ "type": "row", "children": [
        { "type": "button", "id": "window:notes", "label": "Notes", "icon": "file" },
    ] }));
    let icons = vec![icon("os.open_path:notes/plan.md", "plan.md"), icon("os.open:notes", "Notes")];
    let desktop = Desktop { bar: Some(bar), icons, ..Desktop::default() };
    let layout = layout_desktop(&desktop, &theme("macos"), &ViewState::default(), 960, 600);
    let is_docked = |placed: &&Placed| placed.parts == Parts::Dock && placed.id().is_some();
    let ids: Vec<_> = layout.dock.iter().filter(is_docked).filter_map(Placed::id).collect();
    assert_eq!(ids, ["os.open_path:notes/plan.md", "window:notes"]);
}

#[test]
fn a_choice_stands_between_the_menu_and_the_windows() {
    let bar = node(json!({ "type": "row", "children": [
        { "type": "menu", "id": "salmos", "label": "SalmOS", "items": ["Files"] },
        { "type": "select", "id": "space", "options": ["My desktop", "Trip"], "selected_index": 1 },
        { "type": "button", "id": "window:notes", "label": "Notes", "icon": "notes" },
        { "type": "button", "id": "undo", "label": "", "icon": "undo", "tip": "Undo" }
    ] }));
    let desktop = Desktop { bar: Some(bar), ..Desktop::default() };
    let layout = layout_desktop(&desktop, &theme("upstream"), &ViewState::default(), 1280, 720);
    let place = |id| layout.find("", id).unwrap().rect;
    assert!(place("salmos").right() <= place("space").x);
    assert!(place("space").right() <= place("window:notes").x);
    assert!(place("window:notes").right() <= place("undo").x);
}

//! Previews of themes, and the tips of buttons.

use os_core::Desktop;
use serde_json::{Value, json};

use super::{Picture, desktop_with, hit_center, key, window};
use crate::ui::layout::preview::preview_parts;
use crate::ui::*;

const W: i32 = 640;
const H: i32 = 480;

fn page_of_themes() -> Desktop {
    let preview = |theme: &std::sync::Arc<os_look::Theme>| {
        json!({ "type": "preview", "id": format!("theme:{}", theme.id), "theme": theme.id,
                "label": theme.name, "selected": theme.id == "win95" })
    };
    let previews: Vec<Value> = Themes::built_in().all().iter().map(preview).collect();
    let page = json!([{ "type": "scroll", "id": "page", "children": [
        { "type": "grid", "cols": 3, "children": previews }
    ] }]);
    desktop_with(vec![window("settings", [0, 0, 620, 400], page)])
}

#[test]
fn a_preview_has_the_look_of_its_own_theme() {
    let (themes, desktop, view) = (Themes::built_in(), page_of_themes(), ViewState::default());
    for (host, scale) in [("shadcn", 2), ("high_contrast", 1)] {
        let picture = Picture::new(&desktop, host, &view, (W, H), scale);
        let layout = layout_desktop(&desktop, &themes.find(host), &view, W, H);
        let shown = |id: &str| {
            let preview = layout.find("settings", &format!("theme:{id}")).unwrap().rect;
            preview_parts(preview).0
        };
        // The primary button, and the blue title bar on a screen that has no other blue.
        for (id, color) in [("shadcn", 0x18181b), ("material", 0x1976d2)] {
            assert!(picture.count(shown(id), color) > 40, "{id} in {host}");
        }
        let teal = shown("win95");
        assert_eq!(picture.at(teal.x + 5, teal.y + teal.h / 2), 0x008080, "win95 in {host}");
    }
}

#[test]
fn all_of_a_preview_can_be_clicked_and_the_rest_of_its_cell_not() {
    let (themes, desktop) = (Themes::built_in(), page_of_themes());
    let layout = layout_desktop(&desktop, &themes.find("shadcn"), &ViewState::default(), W, H);
    let preview = layout.find("settings", "theme:material").unwrap();
    let click = Hit::Button(key("settings", "theme:material"));
    assert_eq!(hit_center(&layout, preview).as_ref(), Some(&click));
    let Rect { x, y, w, h } = preview.rect;
    assert!(h > w / 2 + 10, "with the name");
    assert_eq!(hit(&layout, x + 2, y + h - 2).as_ref(), Some(&click));
    assert_ne!(hit(&layout, x + w + 1, y + 2).as_ref(), Some(&click));
}

#[test]
fn a_theme_that_only_the_host_has_is_an_empty_box() {
    let preview = json!([{ "type": "preview", "id": "p", "theme": "ocean", "label": "Ocean" }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 180], preview)]);
    let view = ViewState::default();
    let picture = Picture::new(&desktop, "win95", &view, (W, H), 1);
    let layout = layout_desktop(&desktop, &Themes::built_in().find("win95"), &view, W, H);
    let (shown, _) = preview_parts(layout.find("w", "p").unwrap().rect);
    let inside = shown.inset(2);
    assert_eq!(picture.count(inside, 0xc0c0c0), (inside.w * inside.h) as usize);
}

/// The tooltip for a button with this place on the screen.
fn tip_of(widget: &str, at: [i32; 2], theme: &str) -> Option<(Rect, Rect)> {
    let buttons = json!([
        { "type": "button", "id": "trash", "label": "", "icon": "trash", "tip": "Delete this note" },
        { "type": "button", "id": "plain", "label": "Plain" }
    ]);
    let mut desktop = desktop_with(vec![window("w", [at[0], at[1], 120, 90], buttons)]);
    let taskbar = json!({ "type": "row", "children": [
        { "type": "button", "id": "undo", "label": "", "icon": "undo", "tip": "Undo the last thing" },
        { "type": "button", "id": "window:w", "label": "Notes", "icon": "notes", "tip": "Notes" }
    ] });
    desktop.bar = serde_json::from_value(taskbar).unwrap();
    let window = if ["trash", "plain"].contains(&widget) { "w" } else { "" };
    let view = ViewState { tip: Some(key(window, widget)), ..ViewState::default() };
    let themes = Themes::built_in();
    let layout = layout_desktop(&desktop, &themes.find(theme), &view, W, H);
    let button = layout.find(window, widget).unwrap().rect;
    layout.tooltip.map(|tooltip| (button, tooltip.rect))
}

#[test]
fn a_tip_is_below_its_button_or_above_where_there_is_no_room() {
    let screen = Rect::new(0, 0, W, H);
    for theme in &Themes::built_in().all() {
        let (button, tip) = tip_of("trash", [150, 40], &theme.id).unwrap();
        assert_eq!(tip.y, button.bottom() + 6);
        let (button, tip) = tip_of("undo", [150, 40], &theme.id).unwrap();
        let at_top = button.y < H / 2;
        let expected = if at_top { button.bottom() + 6 } else { button.y - 6 - tip.h };
        assert_eq!(tip.y, expected, "{}", theme.id);
        let (_, tip) = tip_of("trash", [-5, 40], &theme.id).unwrap();
        assert_eq!(tip.intersect(screen), tip, "{}", theme.id);
    }
}

#[test]
fn a_tip_that_says_nothing_new_does_not_show() {
    assert_eq!(tip_of("plain", [150, 40], "shadcn"), None);
    assert_eq!(tip_of("window:w", [150, 40], "shadcn"), None);
}

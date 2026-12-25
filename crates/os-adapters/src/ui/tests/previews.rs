//! Previews of themes, and the tips of buttons.

use os_core::Desktop;
use serde_json::{Value, json};

use super::{desktop_with, hit_center, key, window};
use crate::ui::canvas::previews::Previews;
use crate::ui::layout::preview::{PICTURE_H, PICTURE_W};
use crate::ui::*;

const W: i32 = 420;
const H: i32 = 300;

fn page_of_themes() -> Desktop {
    let preview = |theme: &os_core::Theme| {
        json!({ "type": "preview", "id": format!("theme:{}", theme.id), "theme": theme.id,
                "label": theme.name, "selected": theme.id == "win95" })
    };
    let previews: Vec<Value> = Themes::built_in().all().iter().map(preview).collect();
    let page = json!([{ "type": "scroll", "id": "page", "children": [
        { "type": "grid", "cols": 3, "children": previews }
    ] }]);
    desktop_with(vec![window("settings", [0, 0, 420, 270], page)])
}

fn canvas_with_themes(scale: u32) -> Canvas {
    let mut canvas = Canvas::with_scale(W, H, scale);
    canvas.previews = Previews::new(Themes::built_in().all());
    canvas
}

#[test]
fn a_preview_has_the_colors_of_its_own_theme() {
    let (themes, desktop) = (Themes::built_in(), page_of_themes());
    for (host, scale) in [("aurora", 2), ("dos", 1)] {
        let (theme, view) = (themes.find(host), ViewState::default());
        let layout = layout_desktop(&desktop, theme, &view, W, H);
        let mut canvas = canvas_with_themes(scale);
        paint(&desktop, theme, &view, &mut canvas);
        for id in ["studio", "midnight", "salmon"] {
            let rect = layout.find("settings", &format!("theme:{id}")).unwrap().rect;
            assert_eq!(rect.w, PICTURE_W, "it doesn't stretch with its cell");
            // On the window, below its title and beside the lines of text.
            let (x, y) = ((rect.x + 12) * canvas.scale, (rect.y + 40) * canvas.scale);
            let pixel = canvas.pixels[(y * W * canvas.scale + x) as usize];
            assert_eq!(pixel, themes.find(id).colors.face.0, "{id} in {host}");
        }
    }
}

#[test]
fn all_of_a_preview_can_be_clicked_and_the_rest_of_its_cell_not() {
    let (themes, desktop) = (Themes::built_in(), page_of_themes());
    let layout = layout_desktop(&desktop, themes.find("aurora"), &ViewState::default(), W, H);
    let preview = layout.find("settings", "theme:salmon").unwrap();
    let click = Hit::Button(key("settings", "theme:salmon"));
    assert_eq!(hit_center(&layout, preview).as_ref(), Some(&click));
    let Rect { x, y, w, h } = preview.rect;
    assert!(h > PICTURE_H, "with the name");
    assert_eq!(hit(&layout, x + 2, y + h - 2).as_ref(), Some(&click));
    assert_ne!(hit(&layout, x + w + 1, y + 2).as_ref(), Some(&click));
}

#[test]
fn the_pictures_are_drawn_only_once_and_only_when_they_show() {
    let (themes, desktop) = (Themes::built_in(), page_of_themes());
    let (theme, view) = (themes.find("studio"), ViewState::default());
    let mut canvas = canvas_with_themes(1);
    paint(&desktop, theme, &view, &mut canvas);
    let first = canvas.pixels.clone();
    let must_be_known = |_: &os_core::Theme| panic!("drawn again");
    assert!(canvas.previews.picture("aurora", PICTURE_W, must_be_known).is_some());
    let mut was_drawn = false;
    canvas.previews.picture("dos", PICTURE_W, |_| {
        was_drawn = true;
        vec![0; (PICTURE_W * PICTURE_H) as usize]
    });
    assert!(was_drawn, "`dos` is far below the part that shows");
    paint(&desktop, theme, &view, &mut canvas);
    assert!(canvas.pixels == first);
}

#[test]
fn a_theme_that_only_the_host_has_is_an_empty_box() {
    let preview = json!([{ "type": "preview", "id": "p", "theme": "ocean", "label": "Ocean" }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 150], preview)]);
    let themes = Themes::built_in();
    let theme = themes.find("win95");
    let mut canvas = canvas_with_themes(1);
    paint(&desktop, theme, &ViewState::default(), &mut canvas);
    let layout = layout_desktop(&desktop, theme, &ViewState::default(), W, H);
    let Rect { x, y, .. } = layout.find("w", "p").unwrap().rect;
    assert_eq!(canvas.pixels[((y + 30) * W + x + 50) as usize], theme.colors.button.0);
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
    let layout = layout_desktop(&desktop, themes.find(theme), &view, W, H);
    let button = layout.find(window, widget).unwrap().rect;
    layout.tooltip.map(|tooltip| (button, tooltip.rect))
}

#[test]
fn a_tip_is_below_its_button_or_above_where_there_is_no_room() {
    let screen = Rect::new(0, 0, W, H);
    for theme in Themes::built_in().all() {
        let (button, tip) = tip_of("trash", [150, 40], &theme.id).unwrap();
        assert_eq!(tip.y, button.bottom() + 4);
        let (button, tip) = tip_of("undo", [150, 40], &theme.id).unwrap();
        let at_top = button.y < H / 2;
        let expected = if at_top { button.bottom() + 4 } else { button.y - 4 - tip.h };
        assert_eq!(tip.y, expected, "{}", theme.id);
        let (_, tip) = tip_of("trash", [-5, 40], &theme.id).unwrap();
        assert_eq!(tip.intersect(screen), tip, "{}", theme.id);
    }
}

#[test]
fn a_tip_that_says_nothing_new_does_not_show() {
    assert_eq!(tip_of("plain", [150, 40], "aurora"), None);
    assert_eq!(tip_of("window:w", [150, 40], "aurora"), None);
}

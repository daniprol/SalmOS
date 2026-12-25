//! Tests of layout, hit testing, drawing and the headless renderer together.

use os_core::theme::WindowAction;
use os_core::{Desktop, Renderer, Theme, UiNode};
use serde_json::{Value, json};

use crate::ui::hit::BarPart;
use crate::ui::layout::{Parts, Placed};
use crate::ui::view_state::WINDOW_BODY;
use crate::ui::*;

mod nasty;
mod scale;
mod space;

const W: i32 = 400;
const H: i32 = 300;

fn node(tree: Value) -> UiNode {
    serde_json::from_value(tree).unwrap()
}

fn window(id: &str, rect: [i32; 4], children: Value) -> UiNode {
    let [x, y, w, h] = rect;
    node(json!({
        "type": "window", "id": id, "title": id,
        "x": x, "y": y, "w": w, "h": h, "children": children
    }))
}

fn desktop_with(windows: Vec<UiNode>) -> Desktop {
    let focused = windows.last().and_then(UiNode::id).map(String::from);
    Desktop { windows, focused, ..Desktop::default() }
}

pub fn theme(id: &str) -> Theme {
    Themes::built_in().find(id).clone()
}

fn key(window: &str, widget: &str) -> WidgetKey {
    WidgetKey::new(window, widget)
}

fn notes() -> UiNode {
    window(
        "notes",
        [40, 30, 220, 0],
        json!([
            { "type": "row", "children": [
                { "type": "menu", "id": "file", "label": "File", "items": ["New", "-", "Save"] }
            ] },
            { "type": "input", "id": "title", "value": "Groceries" },
            { "type": "list", "id": "tags", "items": ["food", "home"], "selected_index": 1 },
            { "type": "row", "children": [
                { "type": "button", "id": "save", "label": "Save" },
                { "type": "text", "content": "Saved" }
            ] },
            { "type": "magic_bar", "value": "", "hint": "Ask", "busy": false }
        ]),
    )
}

/// Clicks in the middle of a widget.
fn hit_center(layout: &ScreenLayout, placed: &Placed) -> Option<Hit> {
    hit(layout, placed.rect.x + placed.rect.w / 2, placed.rect.y + placed.rect.h / 2)
}

#[test]
fn a_window_is_laid_out_to_the_pixel() {
    let desktop = desktop_with(vec![notes()]);
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let rect = |widget: &str| layout.find("notes", widget).unwrap().rect;
    // Frame 3, title bar 14, menu bar 15, padding 6, gap 5, magic bar 23.
    assert_eq!(rect("notes"), Rect::new(40, 30, 220, 3 + 14 + 15 + 6 + 68 + 6 + 23 + 3));
    assert_eq!(rect("file"), Rect::new(45, 47, 32, 15));
    assert_eq!(rect("title"), Rect::new(49, 68, 202, 16));
    assert_eq!(rect("tags"), Rect::new(49, 89, 202, 26));
    assert_eq!(rect("save"), Rect::new(49, 120, 42, 16));
    assert_eq!(rect(MAGIC_BAR), Rect::new(43, 142, 214, 23));
}

#[test]
fn a_title_tab_is_as_wide_as_the_title_and_the_space_beside_it_is_free() {
    let desktop = desktop_with(vec![window("a", [10, 40, 200, 100], json!([]))]);
    let layout = layout_desktop(&desktop, &theme("beos"), &ViewState::default(), W, H);
    let Parts::Window(part) = &layout.windows[0][0].parts else { panic!("not a window") };
    let tab = part.tab.unwrap();
    assert!(tab.w < 100);
    assert_eq!(part.body, Rect::new(10, 40 + 18, 200, 100 - 18));
    assert_eq!(hit(&layout, tab.x + 30, 45), Some(Hit::TitleBar { window: "a".into() }));
    assert_eq!(hit(&layout, 200, 45), None);
}

#[test]
fn lists_and_editors_share_spare_height() {
    let children = json!([
        { "type": "list", "id": "l", "items": ["a"] },
        { "type": "button", "id": "b", "label": "B" },
        { "type": "input", "id": "i", "rows": 3 }
    ]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 200], children)]);
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let rect = |widget: &str| layout.find("w", widget).unwrap().rect;
    // 200 high, minus frame, title and padding, is 168. Natural: 15 + 5 + 16 + 5 + 40.
    assert_eq!((rect("l").h, rect("i").h), (15 + 43, 40 + 43));
    assert_eq!(rect("i").bottom(), 200 - 3 - 6 - 1);
}

#[test]
fn every_part_of_a_window_can_be_hit() {
    let desktop = desktop_with(vec![notes()]);
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let find = |widget: &str| layout.find("notes", widget).unwrap();
    let window = || "notes".to_string();

    assert_eq!(hit_center(&layout, find("save")), Some(Hit::Button(key("notes", "save"))));
    assert_eq!(hit_center(&layout, find("file")), Some(Hit::Opener(key("notes", "file"))));
    assert_eq!(hit(&layout, 60, 106), Some(Hit::Item { key: key("notes", "tags"), index: 1 }));
    assert_eq!(hit(&layout, 54, 75), Some(Hit::Input { key: key("notes", "title"), position: 0 }));
    assert_eq!(hit(&layout, 80, 40), Some(Hit::TitleBar { window: window() }));
    assert_eq!(
        hit(&layout, 250, 38),
        Some(Hit::TitleButton { window: window(), action: WindowAction::Close })
    );
    assert_eq!(hit(&layout, 258, 166), Some(Hit::ResizeCorner { window: window() }));
    assert_eq!(hit(&layout, 46, 100), Some(Hit::Window { window: window() }));
    assert_eq!(hit(&layout, 300, 250), None);
    assert_eq!(widget_at(&layout, 60, 106), Some(key("notes", "tags")));
}

#[test]
fn a_link_can_be_hit_on_each_of_its_lines_but_not_beside_them() {
    let flow = json!([{ "type": "flow", "children": [
        { "type": "text", "content": "Words before " },
        { "type": "link", "id": "more", "label": "a link that needs a second line" },
        { "type": "text", "content": " and words after it" }
    ] }]);
    let desktop = desktop_with(vec![window("w", [10, 30, 200, 100], flow)]);
    let (theme, view) = (theme("win95"), ViewState::default());
    let layout = layout_desktop(&desktop, &theme, &view, 320, 200);
    let link = layout.all().find(|placed| placed.id() == Some("more")).unwrap();
    let Parts::Fragments(pieces) = &link.parts else { panic!("{link:?}") };
    assert_eq!(pieces.len(), 2);
    for piece in pieces {
        let found = hit(&layout, piece.rect.x + 2, piece.rect.y + 2);
        assert_eq!(found, Some(Hit::Button(key("w", "more"))));
    }
    // Its box starts at the left edge, where the words before it are.
    let beside = hit(&layout, link.rect.x + 2, link.rect.y + 2);
    assert_eq!(beside, Some(Hit::Window { window: "w".into() }));
}

#[test]
fn the_mouse_highlights_rows_title_buttons_and_answers() {
    let mut desktop = desktop_with(vec![notes()]);
    let mut view = ViewState::default();
    let layout = layout_desktop(&desktop, &theme("win95"), &view, W, H);
    hover(&mut view, &layout, hit(&layout, 60, 106).as_ref());
    assert_eq!((&view.hovered, view.hovered_item), (&Some(key("notes", "tags")), Some(1)));
    hover(&mut view, &layout, hit(&layout, 250, 38).as_ref());
    assert_eq!(view.hovered, None);
    assert_eq!(view.hovered_title, Some(("notes".into(), WindowAction::Close)));

    desktop.permission = Some(question("a.txt"));
    let layout = layout_desktop(&desktop, &theme("win95"), &view, W, H);
    let allow = hit_center(&layout, layout.find("q", "allow").unwrap());
    hover(&mut view, &layout, allow.as_ref());
    assert_eq!((view.hovered, view.hovered_title), (Some(key("q", "allow")), None));
}

#[test]
fn the_front_window_gets_the_click_and_a_dialog_blocks_the_rest() {
    let button = |id: &str| json!([{ "type": "button", "id": id, "label": "A wide button" }]);
    let back = window("back", [0, 20, 150, 60], button("b"));
    let mut front = window("front", [60, 20, 150, 60], button("f"));
    let theme = theme("win95");
    let view = ViewState::default();

    let desktop = desktop_with(vec![back.clone(), front.clone()]);
    let layout = layout_desktop(&desktop, &theme, &view, W, H);
    assert_eq!(hit(&layout, 72, 52), Some(Hit::Button(key("front", "f"))));
    assert_eq!(hit(&layout, 30, 52), Some(Hit::Button(key("back", "b"))));

    let UiNode::Window { modal, .. } = &mut front else { panic!("not a window") };
    *modal = true;
    let desktop = desktop_with(vec![back, front]);
    let layout = layout_desktop(&desktop, &theme, &view, W, H);
    assert_eq!(hit(&layout, 72, 52), Some(Hit::Button(key("front", "f"))));
    assert_eq!(hit(&layout, 30, 52), Some(Hit::Blocked));
}

#[test]
fn an_open_menu_comes_before_the_window_below_it() {
    let desktop = desktop_with(vec![notes()]);
    let view = ViewState { open: Some(key("notes", "file")), ..ViewState::default() };
    let layout = layout_desktop(&desktop, &theme("win95"), &view, W, H);
    let popup = layout.popup.as_ref().unwrap();
    assert_eq!((popup.rect.x, popup.rect.y), (45, 62));
    let at = |index: usize| hit(&layout, 50, popup.items[index].rect.y + 2);
    assert_eq!(at(0), Some(Hit::PopupItem { owner: key("notes", "file"), index: 0 }));
    assert_eq!(at(1), Some(Hit::Blocked));
    assert_eq!(at(2), Some(Hit::PopupItem { owner: key("notes", "file"), index: 2 }));
}

fn question(detail: &str) -> UiNode {
    node(json!({
        "type": "permission", "id": "q", "actor": "agent:salmos",
        "action": "The agent wants to delete 1 file", "detail": detail
    }))
}

#[test]
fn the_permission_question_blocks_everything_but_its_answers() {
    let mut desktop = desktop_with(vec![window("w", [0, 0, W, H], json!([]))]);
    desktop.permission = Some(question("a.txt"));
    for theme in Themes::built_in().all() {
        let view = ViewState { open: Some(key("w", "none")), ..ViewState::default() };
        let layout = layout_desktop(&desktop, theme, &view, W, H);
        let answer = |id: &str| hit_center(&layout, layout.find("q", id).unwrap());
        assert_eq!(answer("deny"), Some(Hit::Answer { allow: false }));
        assert_eq!(answer("allow"), Some(Hit::Answer { allow: true }));
        assert_eq!(hit(&layout, 5, 5), Some(Hit::Blocked));
        assert_eq!(hit_center(&layout, &layout.permission[0]), Some(Hit::Blocked));
    }
}

#[test]
fn a_guest_sees_the_question_without_buttons() {
    let mut question = question("a.txt");
    if let UiNode::Permission { id, .. } = &mut question {
        id.clear();
    }
    let desktop = Desktop { permission: Some(question), ..Desktop::default() };
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let texts: Vec<_> =
        layout.permission.iter().map(|placed| format!("{:?}", placed.node)).collect();
    assert!(texts.iter().any(|text| text.contains("The agent wants to delete 1 file")));
    assert!(layout.find("", "allow").is_none() && layout.find("", "deny").is_none());
}

#[test]
fn a_long_permission_detail_can_be_read_to_the_end() {
    let command = "rm -rf everything; ".repeat(200);
    let desktop = Desktop { permission: Some(question(&command)), ..Desktop::default() };
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let detail = layout.find("q", "detail").unwrap();
    assert!(detail.scroll_area().unwrap().max > 0);
    let Parts::TextArea(text) = &detail.parts else { panic!("not text") };
    assert_eq!(text.lines.last().unwrap().end, command.len());
    let allow = layout.find("q", "allow").unwrap();
    assert!(allow.clip.contains(allow.rect.x, allow.rect.bottom() - 1));
}

#[test]
fn the_question_dims_the_desktop_and_has_a_hazard_band() {
    let theme = theme("win95");
    let desktop = Desktop { permission: Some(question("a.txt")), ..Desktop::default() };
    let mut canvas = Canvas::new(W, H);
    paint(&desktop, &theme, &ViewState::default(), &mut canvas);
    let pixel = |x: i32, y: i32| canvas.pixels[(y * W + x) as usize];
    assert_eq!((pixel(0, 0), pixel(1, 0)), (theme.colors.desktop.0, 0));

    let layout = layout_desktop(&desktop, &theme, &ViewState::default(), W, H);
    let frame = layout.permission[0].rect;
    let (x, y) = (frame.x + 3, frame.y + 17);
    let band: Vec<u32> = (0..12).map(|i| pixel(x + i, y)).collect();
    assert_eq!(band[..6], [theme.colors.warn.0; 6]);
    assert_eq!(band[6..], [theme.colors.warn_text.0; 6]);
}

#[test]
fn an_empty_checkbox_is_visible_inside_a_scroll() {
    let children = json!([{ "type": "scroll", "id": "s", "children": [
        { "type": "checkbox", "id": "c", "label": "Done", "checked": false }
    ] }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 100], children)]);
    for theme in Themes::built_in().all() {
        let mut canvas = Canvas::new(W, H);
        paint(&desktop, theme, &ViewState::default(), &mut canvas);
        let layout = layout_desktop(&desktop, theme, &ViewState::default(), W, H);
        let rect = layout.find("w", "c").unwrap().rect;
        let edge = (rect.y + 6) * W + rect.x;
        assert_ne!(canvas.pixels[edge as usize], canvas.pixels[edge as usize - 2], "{}", theme.id);
    }
}

#[test]
fn lists_scroll_and_their_rows_move_with_them() {
    let items: Vec<String> = (0..50).map(|i| format!("row {i}")).collect();
    let list = json!([{ "type": "list", "id": "l", "items": items }]);
    let desktop = desktop_with(vec![window("w", [0, 20, 200, 150], list)]);
    let theme = theme("win95");
    let mut view = ViewState::default();
    let layout = layout_desktop(&desktop, &theme, &view, W, H);
    assert_eq!(hit(&layout, 30, 50), Some(Hit::Item { key: key("w", "l"), index: 0 }));
    let (scroll_key, area) = scroll_at(&layout, 30, 50).unwrap();
    assert_eq!(scroll_key, key("w", "l"));
    let thumb = area.thumb;
    let bar_hit = hit(&layout, thumb.x + 2, thumb.y + 2);
    assert_eq!(bar_hit, Some(Hit::ScrollBar { key: key("w", "l"), part: BarPart::Thumb }));

    view.scroll.insert(scroll_key, 9999);
    let layout = layout_desktop(&desktop, &theme, &view, W, H);
    let Parts::Rows(part) = &layout.find("w", "l").unwrap().parts else { panic!("no rows") };
    let last_whole = part.rows.iter().rfind(|(_, row)| row.bottom() <= part.view.bottom());
    assert_eq!(last_whole.unwrap().0, 49);
    let area = part.scroll.as_ref().unwrap();
    assert_eq!(area.offset_for_thumb(area.thumb.y), area.max);
}

#[test]
fn content_that_is_too_tall_makes_the_window_scroll() {
    let buttons: Vec<Value> = (0..20)
        .map(|i| json!({ "type": "button", "id": format!("b{i}"), "label": "Go" }))
        .collect();
    let desktop = desktop_with(vec![window("w", [0, 20, 200, 150], json!(buttons))]);
    let theme = theme("win95");
    let mut view = ViewState::default();
    let layout = layout_desktop(&desktop, &theme, &view, W, H);
    assert_eq!(scroll_at(&layout, 100, 100).unwrap().0, key("w", WINDOW_BODY));
    let last = layout.find("w", "b19").unwrap();
    assert_eq!(hit_center(&layout, last), None);

    view.scroll.insert(key("w", WINDOW_BODY), 9999);
    let layout = layout_desktop(&desktop, &theme, &view, W, H);
    let last = layout.find("w", "b19").unwrap();
    assert_eq!(hit_center(&layout, last), Some(Hit::Button(key("w", "b19"))));
}

#[test]
fn a_small_window_as_text() {
    let mut renderer = HeadlessRenderer::new(Themes::built_in(), 280, 187);
    let mut desktop = desktop_with(vec![notes()]);
    desktop.theme = "win95".into();
    renderer.render(&desktop).unwrap();
    let expected = "
      + notes =======================_=^=x=+
      | File                               |
      |                                    |
      | |Groceries_______________________| |
      |                                    |
      | |food                            | |
      | >home                            | |
      | |                                | |
      | [Save]  Saved                      |
      |                                    |
      | * Ask____________________________> |
      |                                    |
      +====================================+
";
    assert_eq!(renderer.ascii().trim_matches('\n'), expected.trim_matches('\n'));
}

#[test]
fn the_outline_has_ids_texts_and_state() {
    let mut renderer = HeadlessRenderer::new(Themes::built_in(), W, H);
    let mut desktop = desktop_with(vec![notes()]);
    desktop.theme = "win95".into();
    desktop.permission = Some(question("a.txt\nb.txt"));
    renderer.render(&desktop).unwrap();
    let expected = r##"desktop theme=win95
permission #q "The agent wants to delete 1 file" "a.txt\nb.txt"
window #notes "notes" 40,30 220x0 focused
  menu #file "File" [New | - | Save]
  input #title "Groceries"
  list #tags 2 items
    0 food
   >1 home
  button #save "Save"
  text "Saved"
  magic_bar ""
"##;
    assert_eq!(renderer.tree(), expected);
}

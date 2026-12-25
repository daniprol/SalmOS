//! Draws four sample screens in every theme, to look at themes without starting the OS:
//!
//! ```bash
//! cargo run -p os-adapters --example theme_sheet -- /tmp/themes 2
//! ```
//!
//! The folder gets one PNG per screen and theme, and each screen's widget tree as JSON. The
//! second argument is the number of screen pixels per logical pixel, 2 when it is left out.

use std::error::Error;
use std::path::PathBuf;

use os_adapters::ui::view_state::{Caret, ViewState};
use os_adapters::ui::{HeadlessRenderer, Themes, WidgetKey};
use os_core::theme::WindowAction;
use os_core::{Desktop, Renderer, UiNode};
use serde_json::{Value, json};

const WIDTH: i32 = 640;
const HEIGHT: i32 = 400;

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = PathBuf::from(arguments.next().ok_or("usage: theme_sheet <folder> [scale]")?);
    let scale = arguments.next().map_or(Ok(2), |scale| scale.parse())?;
    std::fs::create_dir_all(&folder)?;

    let menu_open = ViewState {
        open: Some(WidgetKey::new("", "file")),
        popup_item: Some(1),
        ..ViewState::default()
    };
    let screens = [
        ("desktop", desktop(false)?, ViewState::default()),
        ("widgets", widgets()?, menu_open),
        ("permission", desktop(true)?, ViewState::default()),
        ("in_use", desktop(false)?, in_use()),
    ];
    let themes = Themes::built_in();
    let mut renderer = HeadlessRenderer::new(themes.clone(), WIDTH, HEIGHT);
    for (name, mut desktop, view) in screens {
        let tree = serde_json::to_string_pretty(&desktop)?;
        std::fs::write(folder.join(format!("{name}.json")), tree)?;
        renderer.view = view;
        for theme in themes.all() {
            desktop.theme = theme.id.clone();
            renderer.render(&desktop)?;
            renderer.screenshot(&folder.join(format!("{name}-{}.png", theme.id)), scale)?;
        }
    }
    println!("{}", folder.display());
    Ok(())
}

/// Text being selected, a button held down, and the mouse over a row and a title button.
fn in_use() -> ViewState {
    ViewState {
        focus: Some(WidgetKey::new("notes", "body")),
        caret: Caret { position: 33, anchor: 8, scrolled_away: false },
        pressed: Some(WidgetKey::new("notes", "save")),
        hovered: Some(WidgetKey::new("files", "files")),
        hovered_item: Some(1),
        hovered_title: Some(("files".into(), WindowAction::Close)),
        pointed: Some(WidgetKey::new("term", "tscroll")),
        ..ViewState::default()
    }
}

fn node(tree: Value) -> Result<UiNode, serde_json::Error> {
    serde_json::from_value(tree)
}

/// The desktop from the design gallery.
fn desktop(asks_permission: bool) -> Result<Desktop, serde_json::Error> {
    let menu = |id: &str, label: &str, items: &[&str]| json!({ "type": "menu", "id": id, "label": label, "items": items });
    let icon = |id: &str, name: &str, label: &str| {
        node(json!({ "type": "icon", "id": id, "name": name, "label": label }))
    };
    let files = json!({
        "type": "window", "id": "files", "title": "Files", "x": 256, "y": 28, "w": 332, "h": 176,
        "children": [
            {
                "type": "table", "id": "files", "headers": ["Name", "Size"], "selected_index": 3,
                "rows": [
                    ["groceries.txt", "1 KB"], ["trip-plan.md", "4 KB"], ["budget.csv", "12 KB"],
                    ["photo-01.bmp", "88 KB"], ["photo-02.bmp", "91 KB"], ["photo-03.bmp", "90 KB"],
                    ["readme.txt", "2 KB"]
                ]
            },
            { "type": "row", "children": [
                { "type": "button", "id": "open", "label": "Open" },
                { "type": "button", "id": "delete", "label": "Delete" }
            ] }
        ]
    });
    let notes = json!({
        "type": "window", "id": "notes", "title": "Notes", "x": 83, "y": 64, "w": 268,
        "children": [
            { "type": "row", "children": [
                menu("n_file", "File", &["New", "Save"]), menu("n_edit", "Edit", &["Undo", "Clear"])
            ] },
            { "type": "input", "id": "title", "value": "Groceries" },
            {
                "type": "input", "id": "body", "rows": 4,
                "value": "Salmon, dill, lemons.\nBread for Saturday.\nAsk Ana about the oven."
            },
            { "type": "checkbox", "id": "pinned", "label": "Pinned", "checked": true },
            { "type": "row", "children": [
                { "type": "button", "id": "save", "label": "Save", "kind": "primary" },
                { "type": "button", "id": "sum", "label": "Summarize", "kind": "ghost" }
            ] },
            { "type": "magic_bar", "value": "", "hint": "Ask or edit...", "busy": false }
        ]
    });
    let terminal = json!({
        "type": "window", "id": "term", "title": "Terminal", "x": 300, "y": 268, "w": 313, "h": 122,
        "children": [
            { "type": "scroll", "id": "tscroll", "children": [
                { "type": "text", "content": "$ cargo run", "style": "mono" },
                { "type": "text", "content": "error: no such file: aps/notes.lua", "style": "error" }
            ] },
            { "type": "row", "children": [
                { "type": "text", "content": "Wrong folder name" },
                { "type": "button", "id": "fix", "label": "[Fix]", "kind": "fix" }
            ] }
        ]
    });
    let question = json!({
        "type": "permission", "id": "question", "actor": "agent:salmos",
        "action": "The agent wants to delete 3 files", "detail": "photo-01.bmp\nphoto-02.bmp\nphoto-03.bmp"
    });
    Ok(Desktop {
        bar: Some(node(json!({ "type": "row", "children": [
            menu("m_os", "SalmOS", &["About", "Restore windows", "-", "Ask to delete files"]),
            menu("m_theme", "Theme", &["Win95"]),
            menu("m_time", "Time", &["Undo last change"]),
            { "type": "text", "content": "9:41" }
        ] }))?),
        icons: vec![
            icon("i_files", "folder", "Files")?,
            icon("i_notes", "notes", "Notes")?,
            icon("i_term", "terminal", "Terminal")?,
            icon("i_agent", "agent", "Agent")?,
        ],
        windows: vec![node(terminal)?, node(files)?, node(notes)?],
        focused: Some("notes".into()),
        permission: if asks_permission { Some(node(question)?) } else { None },
        ..Desktop::default()
    })
}

/// The widgets that the desktop does not show, and an open menu.
fn widgets() -> Result<Desktop, serde_json::Error> {
    let pixel = |i: u32| ((i % 64 * 4) << 16) | ((i / 64 * 10) << 8) | 0x40;
    let picture: Vec<u32> = (0..64 * 24).map(pixel).collect();
    let controls = json!({
        "type": "window", "id": "controls", "title": "Controls", "x": 70, "y": 30, "w": 270,
        "children": [
            { "type": "row", "children": [
                { "type": "text", "content": "Heading", "style": "heading" },
                { "type": "text", "content": "Dim text for hints that wraps to a second line", "style": "dim" }
            ] },
            { "type": "row", "children": [
                { "type": "button", "id": "a", "label": "Cancel" },
                { "type": "button", "id": "b", "label": "Later", "disabled": true },
                { "type": "select", "id": "size", "options": ["Small", "Medium"], "selected_index": 1 }
            ] },
            { "type": "radio", "id": "r", "options": ["Ask every time", "Never allow"] },
            { "type": "input", "id": "empty", "placeholder": "Note title..." },
            { "type": "progress", "value": 62.0, "max": 100.0 },
            { "type": "separator" },
            { "type": "group", "label": "When an agent asks", "children": [
                { "type": "checkbox", "id": "g1", "label": "Play a sound", "checked": true },
                { "type": "checkbox", "id": "g2", "label": "Bring window forward" }
            ] },
            { "type": "bitmap_box", "w": 64, "h": 24, "pixels": picture }
        ]
    });
    let pages = json!({
        "type": "window", "id": "pages", "title": "Pages", "x": 360, "y": 24, "w": 260, "h": 368,
        "children": [
            { "type": "tabs", "id": "t", "labels": ["Look", "Agent", "Files"], "children": [
                { "type": "text", "content": "Theme, font size and spacing." }
            ] },
            { "type": "split_pane", "ratio": 0.4,
              "left": { "type": "list", "id": "l", "selected_index": 0, "items": [
                "Inbox", "Drafts", "Sent", "Archive", "Spam", "Trash", "Work", "Family", "Travel",
                "Receipts", "News", "Old", "Older", "Oldest"
              ] },
              "right": { "type": "column", "children": [
                { "type": "text", "content": "Ana", "style": "heading" },
                { "type": "text", "content": "The oven works again!" },
                { "type": "icon", "id": "i", "name": "gear", "label": "Gear" }
              ] } },
            { "type": "scroll", "id": "s", "children": [
                { "type": "text", "content": "$ ls apps", "style": "mono" },
                { "type": "text", "content": "notes.lua", "style": "mono" },
                { "type": "text", "content": "files.lua", "style": "mono" },
                { "type": "text", "content": "clock.lua", "style": "mono" },
                { "type": "text", "content": "$ cargo test", "style": "mono" },
                { "type": "text", "content": "42 passed", "style": "mono" }
            ] },
            { "type": "magic_bar", "value": "", "hint": "Ask or edit...", "busy": true }
        ]
    });
    Ok(Desktop {
        bar: Some(node(json!({ "type": "row", "children": [
            { "type": "menu", "id": "file", "label": "File", "items": ["New", "Open...", "-", "Close"] }
        ] }))?),
        windows: vec![node(controls)?, node(pages)?],
        focused: Some("pages".into()),
        ..Desktop::default()
    })
}

//! Opens a real window with a desktop that never changes, and prints every message:
//!
//! ```bash
//! cargo run -p os-adapters --features gui --example window_demo -- win95 2
//! ```
//!
//! The arguments are a theme and a scale. Both can be left out. There is no app behind the
//! widgets, so typed text and moved windows go back after a moment.

#[cfg(feature = "gui")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use os_adapters::ui::Themes;
    use os_adapters::window::{DesktopWindow, UiEvent, WindowOptions};

    let mut arguments = std::env::args().skip(1);
    let theme = arguments.next().unwrap_or("win95".into());
    let scale = arguments.next().map(|scale| scale.parse()).transpose()?;
    let mut desktop: os_core::Desktop = serde_json::from_value(desktop())?;
    desktop.theme = theme;

    let options = WindowOptions { title: "SalmOS".into(), width: 640, height: 400, scale };
    let window = DesktopWindow::new(options)?;
    let mut first = Some(desktop);
    window.run(Themes::built_in(), move |event| {
        match event {
            UiEvent::Resized { w, h } => println!("resized {w}x{h}"),
            UiEvent::Message(message) => {
                println!("{} {} {}", message.window_id, message.msg_type, message.payload);
            }
            UiEvent::Tick => {}
        }
        Ok(first.take())
    })?;
    Ok(())
}

#[cfg(feature = "gui")]
fn desktop() -> serde_json::Value {
    serde_json::json!({
        "theme": "", "focused": "notes", "permission": null,
        "bar": { "type": "row", "children": [
            { "type": "menu", "id": "system", "label": "SalmOS", "items": ["About", "-", "Quit"] },
            { "type": "menu", "id": "view", "label": "View", "items": ["Icons", "List"] },
            { "type": "text", "content": "9:41" }
        ] },
        "icons": [
            { "type": "icon", "id": "os.open:notes", "name": "notes", "label": "Notes" },
            { "type": "icon", "id": "os.open:files", "name": "folder", "label": "Files" }
        ],
        "windows": [
            {
                "type": "window", "id": "files", "title": "Files",
                "x": 80, "y": 30, "w": 220, "h": 160,
                "children": [
                    { "type": "list", "id": "pick", "items": ["a.txt", "b.txt"] },
                    { "type": "magic_bar", "value": "", "hint": "Ask or edit...", "busy": false }
                ]
            },
            {
                "type": "window", "id": "notes", "title": "Notes",
                "x": 200, "y": 90, "w": 260, "h": 230,
                "children": [
                    { "type": "input", "id": "title", "value": "Groceries" },
                    { "type": "input", "id": "body", "rows": 4, "value": "Salmon, dill, lemons." },
                    { "type": "checkbox", "id": "pinned", "label": "Pinned", "checked": true },
                    { "type": "button", "id": "save", "label": "Save", "kind": "primary" },
                    { "type": "magic_bar", "value": "", "hint": "Ask or edit...", "busy": false }
                ]
            }
        ]
    })
}

#[cfg(not(feature = "gui"))]
fn main() {
    println!("Run this with `--features gui`.");
}

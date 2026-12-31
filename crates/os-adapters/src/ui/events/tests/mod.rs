//! A person at a small desktop. The tests say what they do and look at the messages.

mod answering;
mod asking;
mod carrying;
mod changed;
mod chat_log;
mod choosing;
mod context;
mod copying;
mod document;
mod feed;
mod finding;
mod follow;
mod handing;
mod holding;
mod keys;
mod making;
mod marking;
mod mouse;
mod news;
mod outlining;
mod parts;
mod previews;
mod program;
mod scrolling;
mod secret;
mod selecting;
mod sheet;
mod shortcuts;
mod sliding;
mod staying;
mod stray;
mod suggesting;
mod talking;
mod terminal;
mod tips;
mod touching;
mod typing;

use os_core::{AgentStatus, Desktop, Message, UiNode};
use serde_json::{Value, json};

use super::*;
use crate::ui::layout::{Placed, layout_desktop};
use crate::ui::{Rect, Themes};

struct Person {
    controller: Controller,
    /// What the OS says. Tests change it like apps would.
    desktop: Desktop,
    now_ms: u64,
}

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

fn person(windows: Vec<UiNode>) -> Person {
    let bar = json!({ "type": "row", "children": [
        { "type": "menu", "id": "system", "label": "System",
          "items": ["About", "-", "Quit"] },
        { "type": "menu", "id": "theme", "label": "Theme", "items": ["Win95", "BeOS"] }
    ] });
    let icon = |app: &str| {
        let id = format!("os.open:{app}");
        node(json!({ "type": "icon", "id": id, "name": "notes", "label": app }))
    };
    let desktop = Desktop {
        second_screen: false,
        device: String::new(),
        sizes: Default::default(),
        trials: Vec::new(),
        signs: Default::default(),
        news: Default::default(),
        notices: Vec::new(),
        theme: "win95".into(),
        bar: Some(node(bar)),
        icons: vec![icon("notes"), icon("files")],
        menus: Vec::new(),
        focused: windows.last().and_then(UiNode::id).map(String::from),
        windows,
        questions: Vec::new(),
        agent: AgentStatus { connected: true, ..AgentStatus::default() },
        shortcuts: Default::default(),
        changed: Default::default(),
        outlined: Default::default(),
        marks: Default::default(),
    };
    Person { controller: Controller::default(), desktop, now_ms: 0 }
}

/// Two windows. `notes` is in front of `files`.
fn notes_and_files() -> Person {
    let names: Vec<String> = (0..30).map(|i| format!("file {i}")).collect();
    let files = json!([
        { "type": "list", "id": "files", "items": names, "selected_index": 0 },
        { "type": "button", "id": "delete:3", "label": "Delete" }
    ]);
    let notes = json!([
        { "type": "input", "id": "title", "value": "Salmon" },
        { "type": "input", "id": "body", "value": "one\ntwo", "rows": 4 },
        { "type": "checkbox", "id": "pinned", "label": "Pinned", "checked": true },
        { "type": "select", "id": "size", "options": ["Small", "Large"] },
        { "type": "tabs", "id": "tabs", "labels": ["One", "Two"] },
        { "type": "button", "id": "save", "label": "Save" }
    ]);
    person(vec![
        window("files", [60, 40, 200, 180], files),
        window("notes", [300, 40, 240, 340], notes),
    ])
}

impl Person {
    fn see<T>(&mut self, look: impl FnOnce(&mut Controller, &Desktop, &ScreenLayout) -> T) -> T {
        let desktop = self.controller.follow(&self.desktop, self.now_ms);
        let themes = Themes::built_in();
        let theme = &*themes.find("win95");
        let layout = layout_desktop(&desktop, theme, &self.controller.view, 640, 440);
        look(&mut self.controller, &desktop, &layout)
    }

    fn does(&mut self, input: Input) -> Vec<Message> {
        self.now_ms += 10;
        let now_ms = self.now_ms;
        self.see(|controller, desktop, layout| controller.handle(input, desktop, layout, now_ms))
    }

    /// Long enough for a new click, and to read a question.
    fn waits(&mut self) {
        self.now_ms += 500;
    }

    fn look_at<T>(&mut self, key: &WidgetKey, look: impl FnOnce(&Placed) -> T) -> T {
        self.see(|_, _, layout| look(find::placed(layout, key).expect("the widget is there")))
    }

    fn rect(&mut self, window: &str, widget: &str) -> Rect {
        self.look_at(&key(window, widget), |placed| placed.rect)
    }

    fn middle_of(&mut self, window: &str, widget: &str) -> (i32, i32) {
        let rect = self.rect(window, widget);
        (rect.x + rect.w / 2, rect.y + rect.h / 2)
    }

    /// The middle of an item of the open menu.
    fn popup_item(&mut self, index: usize) -> (i32, i32) {
        let rect = self.see(|_, _, layout| layout.popup.as_ref().unwrap().items[index].rect);
        (rect.x + rect.w / 2, rect.y + rect.h / 2)
    }

    fn moves(&mut self, x: i32, y: i32) {
        assert_eq!(self.does(Input::MouseMove { x, y }), []);
    }

    fn presses_mouse(&mut self, x: i32, y: i32) -> Vec<Message> {
        self.does(Input::MouseMove { x, y });
        self.does(Input::MouseDown { x, y, mods: Mods::default() })
    }

    fn releases_mouse(&mut self, x: i32, y: i32) -> Vec<Message> {
        self.does(Input::MouseUp { x, y })
    }

    fn clicks_at(&mut self, x: i32, y: i32) -> Vec<Message> {
        let mut messages = self.presses_mouse(x, y);
        messages.extend(self.releases_mouse(x, y));
        messages
    }

    fn clicks(&mut self, window: &str, widget: &str) -> Vec<Message> {
        let (x, y) = self.middle_of(window, widget);
        self.clicks_at(x, y)
    }

    fn alt_clicks(&mut self, window: &str, widget: &str) -> Vec<Message> {
        let (x, y) = self.middle_of(window, widget);
        self.does(Input::MouseDown { x, y, mods: Mods { alt: true, ..Mods::default() } })
    }

    fn drags(&mut self, from: (i32, i32), to: (i32, i32)) -> Vec<Message> {
        let mut messages = self.presses_mouse(from.0, from.1);
        self.moves(to.0, to.1);
        messages.extend(self.releases_mouse(to.0, to.1));
        messages
    }

    fn presses(&mut self, key: Key) -> Vec<Message> {
        self.does(Input::Key { key, mods: Mods::default() })
    }

    fn presses_ctrl(&mut self, key: Key) -> Vec<Message> {
        self.does(Input::Key { key, mods: Mods { ctrl: true, ..Mods::default() } })
    }

    fn presses_shift(&mut self, key: Key) -> Vec<Message> {
        self.does(Input::Key { key, mods: Mods { shift: true, ..Mods::default() } })
    }

    /// Such as `ctrl+shift+d`. The person holds on to Ctrl and Alt.
    fn holds(&mut self, keys: &str) -> Vec<Message> {
        self.does(press(&keys.parse().unwrap()).unwrap())
    }

    fn lets_go(&mut self) -> Vec<Message> {
        self.does(Input::Mods(Mods::default()))
    }

    /// One letter at a time.
    fn types(&mut self, text: &str) -> Vec<Message> {
        text.chars().flat_map(|letter| self.does(Input::Text(letter.into()))).collect()
    }

    /// The app puts the last typed value in its model, and the desktop shows it.
    fn app_echoes(&mut self, messages: &[Message]) {
        for message in messages.iter().filter(|message| message.payload.get("submit").is_none()) {
            if let Some(value) = message.text("value") {
                self.app_sets(&message.window_id, &message.msg_type, value);
            }
        }
    }

    fn app_sets(&mut self, window: &str, widget: &str, value: &str) {
        let mut windows = self.desktop.windows.iter_mut();
        let window = windows.find(|node| node.id() == Some(window)).unwrap();
        *find::input_value(window, widget).unwrap() = value.into();
    }

    /// The text that the person sees in an input.
    fn reads(&mut self, window: &str, widget: &str) -> String {
        self.look_at(&key(window, widget), |placed| match &placed.parts {
            crate::ui::layout::Parts::TextArea(area) => area.text.clone(),
            _ => panic!("not a text"),
        })
    }

    fn view(&mut self) -> &ViewState {
        self.see(|_, _, _| ());
        &self.controller.view
    }

    fn asked(&mut self, id: &str) {
        self.desktop.questions = vec![node(json!({
            "type": "permission", "id": id, "actor": "agent:files", "action": "delete a file",
            "detail": "a.txt"
        }))];
        self.see(|_, _, _| ());
    }
}

fn key(window: &str, widget: &str) -> WidgetKey {
    WidgetKey::new(window, widget)
}

/// `window type payload`, which is easy to compare. Without the text that was there before.
fn short(messages: &[Message]) -> Vec<String> {
    let line = |m: &Message| {
        let mut payload = m.payload.clone();
        payload.as_object_mut().map(|fields| fields.remove(os_core::WAS));
        format!("{} {} {payload}", m.window_id, m.msg_type)
    };
    messages.iter().map(line).collect()
}

#[track_caller]
fn assert_sent(messages: &[Message], expected: &[&str]) {
    assert_eq!(short(messages), expected);
    assert!(messages.iter().all(|message| message.actor == Actor::Human));
}

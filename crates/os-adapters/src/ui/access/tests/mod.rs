//! A person who hears the desktop. AccessKit's own reader takes everything that we say, and panics when a part
//! is missing or is there twice.

mod doing;
mod hearing;
mod saying;

use accesskit::{Action, ActionData, ActionRequest, NodeId, TreeId, TreeUpdate};
use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler};
use os_core::{AgentStatus, Desktop, Message, UiNode};
use serde_json::{Value, json};

use super::*;
use crate::ui::events::{Controller, Input, Key, Mods};
use crate::ui::{Themes, layout_desktop};

struct Listener {
    controller: Controller,
    desktop: Desktop,
    reader: Reader,
    tree: Option<Tree>,
    now_ms: u64,
}

/// Nothing to do with the changes. The tests look at all of it.
struct Quiet;

impl TreeChangeHandler for Quiet {
    fn node_added(&mut self, _: &NodeRef) {}
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

fn node(tree: Value) -> UiNode {
    serde_json::from_value(tree).unwrap()
}

/// One window with these widgets, in front.
fn listener(children: Value) -> Listener {
    let window = json!({
        "type": "window", "id": "app", "title": "App", "x": 100, "y": 40, "w": 420, "h": 460,
        "children": children
    });
    let bar = json!({ "type": "row", "children": [
        { "type": "menu", "id": "system", "label": "System", "items": ["About", "-", "Quit"] },
    ] });
    let icon = json!({ "type": "icon", "id": "os.open:notes", "name": "notes", "label": "Notes" });
    let desktop = Desktop {
        theme: "win95".into(),
        bar: Some(node(bar)),
        icons: vec![node(icon)],
        focused: Some("app".into()),
        windows: vec![node(window)],
        agent: AgentStatus { connected: true, ..AgentStatus::default() },
        ..Desktop::default()
    };
    let (controller, reader) = (Controller::default(), Reader::default());
    Listener { controller, desktop, reader, tree: None, now_ms: 1000 }
}

impl Listener {
    /// What is on the screen now goes to the reader. Returns the outline of it.
    fn hear(&mut self) -> String {
        let desktop = self.controller.follow(&self.desktop, self.now_ms).into_owned();
        let themes = Themes::default();
        let view = &self.controller.view;
        let layout = layout_desktop(&desktop, &themes.of(&desktop), view, 1280, 720);
        if let Some(update) = self.reader.update(&desktop, &layout, view, 1.0) {
            self.take(update);
        }
        spoken(self.reader.told.as_ref().unwrap())
    }

    fn take(&mut self, update: TreeUpdate) {
        match &mut self.tree {
            Some(tree) => tree.update_and_process_changes(update, &mut Quiet),
            None => self.tree = Some(Tree::new(update, true)),
        }
    }

    fn told(&self) -> &Told {
        self.reader.told.as_ref().unwrap()
    }

    /// The node with this name, or with this text when it has none.
    fn find(&mut self, name: &str) -> (NodeId, Node) {
        self.hear();
        let is_it = |node: &Node| node.label().or(node.value()) == Some(name);
        // Its name can also be in a text before it, which can't be pressed.
        let nodes = &self.told().nodes;
        let found = nodes.iter().filter(|(_, node)| is_it(node));
        let found = found.max_by_key(|(id, _)| self.told().goals.contains_key(id));
        found.cloned().unwrap_or_else(|| panic!("no {name}"))
    }

    fn ask(&mut self, node: NodeId, action: Action, data: Option<ActionData>) -> Vec<Message> {
        self.now_ms += 1000;
        let request = ActionRequest { action, target_tree: TreeId::ROOT, target_node: node, data };
        let assist = self.reader.assist(request);
        assist.map(|assist| self.input(Input::Assist(assist))).unwrap_or_default()
    }

    fn do_to(&mut self, name: &str, action: Action, data: Option<ActionData>) -> Vec<Message> {
        let (id, _) = self.find(name);
        self.ask(id, action, data)
    }

    fn press(&mut self, name: &str) -> Vec<Message> {
        self.do_to(name, Action::Click, None)
    }

    fn input(&mut self, input: Input) -> Vec<Message> {
        let desktop = self.controller.follow(&self.desktop, self.now_ms).into_owned();
        let themes = Themes::default();
        let layout =
            layout_desktop(&desktop, &themes.of(&desktop), &self.controller.view, 1280, 720);
        self.controller.handle(input, &desktop, &layout, self.now_ms)
    }

    fn key(&mut self, key: Key) -> Vec<Message> {
        self.input(Input::Key { key, mods: Mods::default() })
    }

    /// The line of the outline with the keyboard.
    fn focus(&mut self) -> String {
        let all = self.hear();
        let line = all.lines().find(|line| line.trim_start().starts_with("> "));
        line.unwrap_or_default().trim_start().trim_start_matches("> ").into()
    }

    /// What is said although the keyboard is somewhere else.
    fn news(&mut self) -> Option<String> {
        self.hear();
        let live = self.told().nodes.iter().find(|(_, node)| node.live().is_some());
        live.and_then(|(_, node)| node.value()).map(String::from)
    }
}

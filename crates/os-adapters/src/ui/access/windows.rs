//! The windows, and the way through the widgets of each.

use std::borrow::Cow;

use accesskit::{Node, NodeId, Role};
use os_core::{UiNode, tr};

use super::Goal;
use super::names::{joined, title_button};
use super::writer::{Claim, Writer, named};
use crate::ui::hit::Hit;
use crate::ui::layout::{Parts, Placed, WindowPart};

impl<'s> Writer<'s> {
    /// From the back to the front, as they are drawn. So what is on top is also on top for a finger.
    pub fn windows(&mut self) -> Vec<NodeId> {
        let layout = self.layout;
        layout.windows.iter().filter_map(|boxes| self.window(boxes)).collect()
    }

    fn window(&mut self, boxes: &'s [Placed<'s>]) -> Option<NodeId> {
        let desktop = self.desktop;
        let frame = boxes.first()?;
        let Parts::Window(part) = &frame.parts else { return None };
        let window = frame.window;
        let node = desktop.windows.iter().find(|node| node.id() == Some(window))?;
        let UiNode::Window { title, modal, children, .. } = node else { return None };
        self.text_before = None;
        let first = self.nodes.len();

        let mut inside = Vec::new();
        let sign = part.sign.as_ref().map(|sign| (sign.place, &*sign.text));
        if let Some((place, words)) = sign {
            let id = self.id(("sign", window));
            inside.push(self.add(id, named(Role::Label, words, place)));
        }
        let links = desktop.signs.get(window).into_iter().flat_map(|sign| &sign.links);
        for (at, link) in links.enumerate() {
            self.walk(link, &mut vec![usize::MAX, at], &mut inside);
        }
        self.text_before = None;
        for (at, child) in children.iter().enumerate() {
            self.walk(child, &mut vec![at], &mut inside);
        }
        // What the OS put among them, such as the Fix button of a terminal.
        for (at, placed) in boxes.iter().enumerate().skip(1) {
            let is_own = matches!(placed.node, Cow::Owned(_));
            if is_own && !matches!(placed.parts, Parts::TitleMark(_)) {
                inside.extend(self.widget(placed, &[usize::MAX - 1, at]));
            }
        }
        self.say_marks(window, first);
        inside.extend(self.title_buttons(window, part));

        let id = self.id(("window", window));
        let role = if *modal { Role::Dialog } else { Role::Window };
        let mut node = named(role, title, frame.rect);
        if *modal {
            node.set_modal();
        }
        let marks = desktop.marks.get(window).map(|marks| marks.words.join(", "));
        let changed = desktop.changed.get(window);
        let words = joined([sign.map(|it| it.1), marks.as_deref(), changed.map(|it| &**it)]);
        if !words.is_empty() {
            node.set_description(words);
        }
        node.set_children(inside);
        if desktop.focused.as_deref() == Some(window) {
            self.claim(Claim::Window, id);
        }
        Some(self.add_goal(id, node, Goal::Window(window.into())))
    }

    fn title_buttons(&mut self, window: &str, part: &WindowPart) -> Vec<NodeId> {
        let mut ids = Vec::new();
        for (action, rect) in &part.buttons {
            let id = self.id(("title", window, title_button(*action)));
            let node = named(Role::Button, title_button(*action), *rect);
            let goal = Hit::TitleButton { window: window.into(), action: *action };
            ids.push(self.add_goal(id, node, Goal::Click(goal)));
        }
        ids
    }

    /// Goes through a widget and all in it. Those that only arrange others are left out.
    pub fn walk(&mut self, node: &UiNode, path: &mut Vec<usize>, into: &mut Vec<NodeId>) {
        match node {
            UiNode::Group { label, .. } if !label.is_empty() => {
                let mut inside = Vec::new();
                self.text_before = Some(label.clone());
                self.children(node, path, &mut inside);
                self.text_before = None;
                let window = self.placed(node).map(|placed| placed.window);
                let id = self.id(("group", window, &*path));
                let mut group = Node::new(Role::Group);
                group.set_label(&**label);
                group.set_children(inside);
                if let Some(placed) = self.placed(node) {
                    group.set_bounds(super::bounds(placed.rect.intersect(placed.clip)));
                }
                into.push(self.add(id, group));
            }
            UiNode::Tabs { labels, selected_index, .. } => {
                let Some(placed) = self.placed(node) else { return };
                into.extend(self.widget(placed, path));
                let mut inside = Vec::new();
                self.text_before = None;
                self.children(node, path, &mut inside);
                if inside.is_empty() {
                    return;
                }
                let id = self.id(("page", placed.window, &*path));
                let mut page = Node::new(Role::TabPanel);
                if let Some(label) = labels.get(*selected_index) {
                    page.set_label(&**label);
                }
                page.set_children(inside);
                into.push(self.add(id, page));
            }
            UiNode::Flow { children } => self.flow(children, path, into),
            _ if !node.children().is_empty() => self.children(node, path, into),
            _ => {
                if let Some(placed) = self.placed(node) {
                    into.extend(self.widget(placed, path));
                }
            }
        }
    }

    fn children(&mut self, node: &UiNode, path: &mut Vec<usize>, into: &mut Vec<NodeId>) {
        for (at, child) in node.children().into_iter().enumerate() {
            path.push(at);
            self.walk(child, path, into);
            path.pop();
        }
        // A text at the end of a row says nothing about what comes below the row.
        self.text_before = None;
    }

    /// Texts beside each other are one sentence, although they look different.
    fn flow(&mut self, children: &[UiNode], path: &mut Vec<usize>, into: &mut Vec<NodeId>) {
        let is_text = |node: &UiNode| matches!(node, UiNode::Text { .. });
        for part in children.chunk_by(|one, next| is_text(one) && is_text(next)) {
            let at = children.iter().position(|it| std::ptr::eq(it, &part[0])).unwrap_or(0);
            path.push(at);
            match (part, self.placed(&part[0])) {
                ([_, _, ..], Some(placed)) => {
                    let texts = part.iter().filter_map(|text| match text {
                        UiNode::Text { content, .. } => Some(content.trim()),
                        _ => None,
                    });
                    let words = texts.collect::<Vec<_>>().join(" ");
                    let boxes = part.iter().filter_map(|text| self.placed(text));
                    let rect = boxes.fold(placed.rect, |all, it| all.union(it.rect));
                    let id = self.id(("sentence", placed.window, &*path));
                    let node = named(Role::Label, words, rect.intersect(placed.clip));
                    into.push(self.add(id, node));
                }
                _ => self.walk(&part[0], path, into),
            }
            path.pop();
        }
    }

    /// The icons on the desktop, or in the dock, and the taskbar.
    pub fn bar_and_icons(&mut self) -> (Vec<NodeId>, Vec<NodeId>) {
        let layout = self.layout;
        let mut icons = Vec::new();
        for (at, icon) in layout.icons.iter().chain(&layout.dock).enumerate() {
            icons.extend(self.widget(icon, &[at]));
        }
        let mut buttons = Vec::new();
        self.text_before = None;
        // They are placed from both ends, and read from the left.
        let mut bar: Vec<_> = layout.bar.iter().enumerate().skip(1).collect();
        bar.sort_by_key(|(_, placed)| placed.rect.x);
        for (at, placed) in bar {
            if let Parts::Clock = placed.parts {
                let id = self.id("clock");
                let words = &self.view.clock;
                buttons.push(self.add(id, named(Role::Label, &**words, placed.rect)));
            } else {
                buttons.extend(self.widget(placed, &[at]));
            }
        }
        (self.strip("icons", tr("Desktop icons"), icons), self.strip("bar", tr("Taskbar"), buttons))
    }

    fn strip(&mut self, name: &str, words: &str, children: Vec<NodeId>) -> Vec<NodeId> {
        if children.is_empty() {
            return children;
        }
        let id = self.id(name);
        let mut node = Node::new(Role::Toolbar);
        node.set_label(words);
        node.set_children(children);
        vec![self.add(id, node)]
    }
}

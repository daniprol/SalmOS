//! Collects the nodes for the screen reader, their numbers, and what each of them stands for.
//!
//! A number has to stay the same as long as the widget is the same one, or the screen reader begins to
//! read it again. So it comes from the names of the window and the widget, and from the way to those without
//! a name.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use accesskit::{Action, Node, NodeId, Role};
use os_core::{Desktop, UiNode, tr};

use super::names::joined;
use super::{Goal, ROOT, Told, bounds};
use crate::ui::events::find::{document, feed, front_window};
use crate::ui::layout::{Parts, Placed, ScreenLayout};
use crate::ui::rect::Rect;
use crate::ui::view_state::{ViewState, WidgetKey};

/// How sure it is that the keyboard is there. The highest one wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Claim {
    Window,
    /// Nothing has the keyboard, but keys go there.
    Usual,
    Widget,
    Popup,
    OnTop,
    Question,
}

pub struct Writer<'s> {
    pub desktop: &'s Desktop,
    pub layout: &'s ScreenLayout<'s>,
    pub view: &'s ViewState,
    /// The last text before the widget. It is the name of one that has none.
    pub text_before: Option<String>,
    /// The box of each widget that is borrowed from the desktop, by its address.
    boxes: HashMap<*const UiNode, &'s Placed<'s>>,
    pub nodes: Vec<(NodeId, Node)>,
    goals: HashMap<NodeId, Goal>,
    used: HashSet<u64>,
    focus: Option<(Claim, NodeId)>,
}

impl<'s> Writer<'s> {
    pub fn new(desktop: &'s Desktop, layout: &'s ScreenLayout<'s>, view: &'s ViewState) -> Self {
        let mut boxes = HashMap::new();
        for placed in layout.all() {
            // The ground behind a list is there for the same widget, before the list itself.
            if !matches!(placed.parts, Parts::Page | Parts::Around | Parts::Strip(_)) {
                boxes.insert(std::ptr::from_ref(&*placed.node), placed);
            }
        }
        Writer {
            desktop,
            layout,
            view,
            text_before: None,
            boxes,
            nodes: Vec::new(),
            goals: HashMap::new(),
            used: HashSet::from([ROOT.0]),
            focus: None,
        }
    }

    /// Where a widget of the desktop is. `None` when it found no room.
    pub fn placed(&self, node: &UiNode) -> Option<&'s Placed<'s>> {
        self.boxes.get(&std::ptr::from_ref(node)).copied()
    }

    /// A number for something. Two things with the same name get different ones, in their order.
    pub fn id(&mut self, name: impl Hash) -> NodeId {
        let mut hasher = DefaultHasher::new();
        name.hash(&mut hasher);
        let mut number = hasher.finish();
        while !self.used.insert(number) {
            number = number.wrapping_add(1);
        }
        NodeId(number)
    }

    pub fn add(&mut self, id: NodeId, node: Node) -> NodeId {
        self.nodes.push((id, node));
        id
    }

    /// A node that does something when the person presses it.
    pub fn add_goal(&mut self, id: NodeId, mut node: Node, goal: Goal) -> NodeId {
        if !node.is_disabled() {
            node.add_action(Action::Click);
            node.add_action(Action::Focus);
            self.goals.insert(id, goal);
        }
        self.add(id, node)
    }

    /// Letters are no buttons. This only says where they are.
    pub fn add_letters(&mut self, id: NodeId, node: Node, goal: Goal) -> NodeId {
        self.goals.insert(id, goal);
        self.add(id, node)
    }

    /// The keyboard may be here.
    pub fn claim(&mut self, claim: Claim, id: NodeId) {
        if self.focus.is_none_or(|(best, _)| claim >= best) {
            self.focus = Some((claim, id));
        }
    }

    pub fn claim_if_focused(&mut self, key: &WidgetKey, id: NodeId) {
        if self.view.focus.as_ref() == Some(key) {
            self.claim(Claim::Widget, id);
        }
    }

    /// What is chosen in a widget. With the keyboard elsewhere this is only in words: a screen reader follows
    /// each new choice, and would leave the text that the person writes for a list beside it.
    pub fn choose(&self, key: &WidgetKey, node: &mut Node, is_chosen: bool) {
        let front = front_window(self.desktop).filter(|it| it.id() == Some(&key.window));
        // Without anything else, keys go to the feed or the document of the window in front.
        let is_usual =
            |window: &UiNode| [feed(window), document(window)].contains(&Some(&key.widget));
        let has_keyboard = match &self.view.focus {
            Some(focus) => focus == key,
            None => front.is_some_and(is_usual),
        };
        if has_keyboard {
            node.set_selected(is_chosen);
        } else if is_chosen {
            node.set_description(joined([node.description(), Some(tr("entry|chosen"))]));
        }
    }

    /// The name for a widget without one. Each text is the name of only one widget.
    pub fn take_name(&mut self) -> Option<String> {
        self.text_before.take()
    }

    pub fn finish(mut self, screen: Node) -> Told {
        self.nodes.push((ROOT, screen));
        let focus = self.focus.map_or(ROOT, |(_, id)| id);
        Told { nodes: self.nodes, focus, goals: self.goals }
    }
}

/// A node with a name and a place.
pub fn named(role: Role, name: impl Into<String>, rect: Rect) -> Node {
    let mut node = Node::new(role);
    let name = name.into();
    if role == Role::Label {
        node.set_value(name);
    } else if !name.is_empty() {
        node.set_label(name);
    }
    node.set_bounds(bounds(rect));
    node
}

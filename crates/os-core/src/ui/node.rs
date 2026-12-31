//! Making widgets, and looking around in a tree of them.

use super::{ButtonKind, IconName, MenuItem, TextAlign, TextStyle, Tone, UiNode};

/// Such a row has no id of its own, because it sends nothing. The screen calls the first one in a window `os.row:0`.
pub const GIVING_ROW: &str = "os.row:";

impl UiNode {
    /// A window as an app returns it. The OS decides its id and place.
    pub fn window(title: &str, children: Vec<UiNode>) -> Self {
        UiNode::Window {
            id: String::new(),
            title: title.into(),
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            modal: false,
            flush: false,
            menus: Vec::new(),
            takes: Vec::new(),
            children,
        }
    }

    pub fn text(content: impl Into<String>, style: TextStyle) -> Self {
        UiNode::Text { content: content.into(), style, align: TextAlign::Left, tone: Tone::Neutral }
    }

    pub fn button(id: &str, label: &str, kind: ButtonKind) -> Self {
        UiNode::Button {
            id: id.into(),
            label: label.into(),
            kind,
            disabled: false,
            icon: None,
            tip: String::new(),
            active: false,
            tone: Tone::Neutral,
        }
    }

    /// A button for toolbars. `tip` says what it does.
    pub fn icon_button(id: &str, icon: IconName, tip: &str, enabled: bool) -> Self {
        UiNode::Button {
            id: id.into(),
            label: String::new(),
            kind: ButtonKind::Normal,
            disabled: !enabled,
            icon: Some(icon),
            tip: tip.into(),
            active: false,
            tone: Tone::Neutral,
        }
    }

    pub fn input(id: &str, value: &str, placeholder: &str) -> Self {
        UiNode::Input {
            id: id.into(),
            value: value.into(),
            placeholder: placeholder.into(),
            rows: 1,
            plain: false,
            style: TextStyle::Normal,
            secret: false,
            select_all: false,
            keys: false,
            own: false,
        }
    }

    /// The nodes directly inside this one.
    pub fn children(&self) -> Vec<&UiNode> {
        match self {
            UiNode::Window { children, .. }
            | UiNode::Row { children, .. }
            | UiNode::Column { children, .. }
            | UiNode::Grid { children, .. }
            | UiNode::Flow { children }
            | UiNode::Group { children, .. }
            | UiNode::Scroll { children, .. }
            | UiNode::Tabs { children, .. } => children.iter().collect(),
            UiNode::SplitPane { left, right, .. } => vec![left, right],
            _ => Vec::new(),
        }
    }

    /// Changes this widget and every one below it.
    pub fn each(&mut self, change: &mut impl FnMut(&mut UiNode)) {
        change(self);
        match self {
            UiNode::Window { children, .. }
            | UiNode::Row { children, .. }
            | UiNode::Column { children, .. }
            | UiNode::Grid { children, .. }
            | UiNode::Flow { children }
            | UiNode::Group { children, .. }
            | UiNode::Scroll { children, .. }
            | UiNode::Tabs { children, .. } => {
                children.iter_mut().for_each(|child| child.each(change));
            }
            UiNode::SplitPane { left, right, .. } => {
                left.each(change);
                right.each(change);
            }
            _ => {}
        }
    }

    /// Takes away every widget below this one, and every item of its menus, whose id is refused.
    pub fn keep_ids(&mut self, is_kept: &impl Fn(&str) -> bool) {
        if let UiNode::Window { menus, .. } = self {
            menus.iter_mut().for_each(|menu| menu.items.retain(|item| is_kept(&item.id)));
        }
        match self {
            UiNode::Window { children, .. }
            | UiNode::Row { children, .. }
            | UiNode::Column { children, .. }
            | UiNode::Grid { children, .. }
            | UiNode::Flow { children }
            | UiNode::Group { children, .. }
            | UiNode::Scroll { children, .. }
            | UiNode::Tabs { children, .. } => {
                children.retain(|child| child.id().is_none_or(is_kept));
                children.iter_mut().for_each(|child| child.keep_ids(is_kept));
            }
            UiNode::SplitPane { left, right, .. } => {
                left.keep_ids(is_kept);
                right.keep_ids(is_kept);
            }
            _ => {}
        }
    }

    /// The items in the menus of a window.
    pub fn menu_items(&self) -> impl Iterator<Item = &MenuItem> {
        let menus = match self {
            UiNode::Window { menus, .. } => &menus[..],
            _ => &[],
        };
        menus.iter().flat_map(|menu| &menu.items)
    }

    /// The widget's id, for the widgets that have one.
    pub fn id(&self) -> Option<&str> {
        match self {
            UiNode::Window { id, .. }
            | UiNode::Scroll { id, .. }
            | UiNode::Tabs { id, .. }
            | UiNode::Icon { id, .. }
            | UiNode::Link { id, .. }
            | UiNode::Button { id, .. }
            | UiNode::Input { id, .. }
            | UiNode::Terminal { id, .. }
            | UiNode::Preview { id, .. }
            | UiNode::Checkbox { id, .. }
            | UiNode::Slider { id, .. }
            | UiNode::Radio { id, .. }
            | UiNode::Select { id, .. }
            | UiNode::DateInput { id, .. }
            | UiNode::Menu { id, .. }
            | UiNode::List { id, .. }
            | UiNode::Table { id, .. }
            | UiNode::Steps { id, .. }
            | UiNode::Feed { id, .. }
            | UiNode::Document { id, .. }
            | UiNode::Part { id, .. }
            | UiNode::ChatLog { id, .. }
            | UiNode::Permission { id, .. } => Some(id),
            UiNode::BitmapBox { id, .. }
            | UiNode::SplitPane { id, .. }
            | UiNode::Chart { id, .. }
                if !id.is_empty() =>
            {
                Some(id)
            }
            _ => None,
        }
    }

    /// The same, to change it.
    pub fn id_mut(&mut self) -> Option<&mut String> {
        match self {
            UiNode::Window { id, .. }
            | UiNode::Scroll { id, .. }
            | UiNode::Tabs { id, .. }
            | UiNode::Icon { id, .. }
            | UiNode::Link { id, .. }
            | UiNode::Button { id, .. }
            | UiNode::Input { id, .. }
            | UiNode::Terminal { id, .. }
            | UiNode::Preview { id, .. }
            | UiNode::Checkbox { id, .. }
            | UiNode::Slider { id, .. }
            | UiNode::Radio { id, .. }
            | UiNode::Select { id, .. }
            | UiNode::DateInput { id, .. }
            | UiNode::Menu { id, .. }
            | UiNode::List { id, .. }
            | UiNode::Table { id, .. }
            | UiNode::Steps { id, .. }
            | UiNode::Feed { id, .. }
            | UiNode::Document { id, .. }
            | UiNode::Part { id, .. }
            | UiNode::ChatLog { id, .. }
            | UiNode::Permission { id, .. } => Some(id),
            UiNode::BitmapBox { id, .. }
            | UiNode::SplitPane { id, .. }
            | UiNode::Chart { id, .. }
                if !id.is_empty() =>
            {
                Some(id)
            }
            _ => None,
        }
    }

    /// Finds a widget by id in this tree.
    pub fn find(&self, wanted: &str) -> Option<&UiNode> {
        if let Some(number) = wanted.strip_prefix(GIVING_ROW) {
            return self.giving_rows().get(number.parse::<usize>().ok()?).copied();
        }
        if self.id() == Some(wanted) {
            return Some(self);
        }
        self.children().into_iter().find_map(|child| child.find(wanted))
    }

    /// Every `Row` below this widget that has something for other windows, in reading order.
    pub fn giving_rows(&self) -> Vec<&UiNode> {
        let mut rows = Vec::new();
        if matches!(self, UiNode::Row { gives, .. } if !gives.is_empty()) {
            rows.push(self);
        }
        self.children().into_iter().for_each(|child| rows.extend(child.giving_rows()));
        rows
    }

    /// True when the tree has the node that only the OS may create. App and agent trees that do
    /// are rejected, so that nobody can fake a permission question.
    pub fn contains_os_only(&self) -> bool {
        matches!(self, UiNode::Permission { .. })
            || self.children().into_iter().any(UiNode::contains_os_only)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_short_tree_from_an_agent_is_enough() {
        let node: UiNode = serde_json::from_value(json!({
            "type": "column",
            "children": [
                { "type": "text", "content": "Hello" },
                { "type": "button", "id": "save", "label": "Save", "kind": "ghost" }
            ]
        }))
        .unwrap();
        assert!(matches!(
            node.find("save"),
            Some(UiNode::Button { kind: ButtonKind::Ghost, disabled: false, .. })
        ));
    }

    #[test]
    fn os_only_nodes_are_found_at_any_depth() {
        let fake = UiNode::Permission {
            id: "p".into(),
            actor: "human".into(),
            run: String::new(),
            action: "Delete".into(),
            because: String::new(),
            detail: String::new(),
            trust: String::new(),
            words: None,
            lasting: String::new(),
            diff: Vec::new(),
        };
        let tree = UiNode::Group {
            label: "Harmless".into(),
            children: vec![UiNode::Row {
                gives: Default::default(),
                gap: None,
                children: vec![fake],
            }],
        };
        assert!(tree.contains_os_only());
        assert!(!UiNode::Separator.contains_os_only());
    }
}

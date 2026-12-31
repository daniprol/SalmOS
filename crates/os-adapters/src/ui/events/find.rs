//! Finds widgets by their key: in the desktop, to know what they are, and in the layout, to know
//! where they are.

use os_core::{Desktop, GIVING_ROW, Seen, UiNode};

use crate::ui::agent_box::ANSWER;
use crate::ui::hit::Hit;
use crate::ui::layout::{Parts, Placed, ScreenLayout};
use crate::ui::view_state::{DESKTOP, FIX, WINDOW_BODY, WidgetKey};

pub fn window<'d>(desktop: &'d Desktop, id: &str) -> Option<&'d UiNode> {
    desktop.windows.iter().find(|window| window.id() == Some(id))
}

pub fn front_window(desktop: &Desktop) -> Option<&UiNode> {
    window(desktop, desktop.focused.as_deref()?)
}

/// A widget of a window, of the taskbar, or a desktop icon. A window itself is not a widget,
/// not even when it has the same id as one. The Fix button of a terminal is a part of it.
pub fn node<'d>(desktop: &'d Desktop, key: &WidgetKey) -> Option<&'d UiNode> {
    if key.window.is_empty() {
        let mut roots = desktop.bar.iter().chain(&desktop.icons);
        return roots.find_map(|root| root.find(&key.widget));
    }
    let mut links = desktop.signs.get(&key.window).into_iter().flat_map(|sign| &sign.links);
    if let Some(link) = links.find(|link| link.id() == Some(&key.widget)) {
        return Some(link);
    }
    let window = window(desktop, &key.window)?;
    if key.widget.starts_with(GIVING_ROW) {
        return window.find(&key.widget);
    }
    let found = window.children().into_iter().find_map(|child| child.find(&key.widget));
    found.or_else(|| fixable(window).filter(|_| key.widget == FIX))
}

fn fixable(node: &UiNode) -> Option<&UiNode> {
    match node {
        UiNode::Terminal { fix: true, .. } => Some(node),
        _ => node.children().into_iter().find_map(fixable),
    }
}

/// The first terminal in a window.
pub fn terminal(node: &UiNode) -> Option<&str> {
    match node {
        UiNode::Terminal { id, .. } => Some(id),
        _ => node.children().into_iter().find_map(terminal),
    }
}

/// The first feed in a window.
pub fn feed(node: &UiNode) -> Option<&str> {
    match node {
        UiNode::Feed { id, .. } => Some(id),
        _ => node.children().into_iter().find_map(feed),
    }
}

/// The first document in a window.
pub fn document(node: &UiNode) -> Option<&str> {
    match node {
        UiNode::Document { id, .. } => Some(id),
        _ => node.children().into_iter().find_map(document),
    }
}

/// A document inside `node`, for writing.
pub fn document_mut<'n>(node: &'n mut UiNode, id: &str) -> Option<&'n mut Seen> {
    if !matches!(node, UiNode::Document { id: found, .. } if found == id) {
        return children_mut(node).into_iter().find_map(|child| document_mut(child, id));
    }
    match node {
        UiNode::Document { seen, .. } => seen.as_deref_mut(),
        _ => None,
    }
}

/// The first conversation in a window.
pub fn chat_log(node: &UiNode) -> Option<&str> {
    match node {
        UiNode::ChatLog { id, .. } => Some(id),
        _ => node.children().into_iter().find_map(chat_log),
    }
}

/// The line below the conversation of a window.
pub fn conversation_line(node: &UiNode) -> Option<&str> {
    match node {
        UiNode::Input { id, keys: true, .. } => Some(id),
        _ => node.children().into_iter().find_map(conversation_line),
    }
}

/// The box of a widget, of a whole window for [`WINDOW_BODY`], or of the agent box for [`ANSWER`].
pub fn placed<'l, 'd>(layout: &'l ScreenLayout<'d>, key: &WidgetKey) -> Option<&'l Placed<'d>> {
    if let Some(number) = key.widget.strip_prefix(GIVING_ROW) {
        let gives = |placed: &&Placed| matches!(&*placed.node, UiNode::Row { gives, .. } if !gives.is_empty());
        let mut rows = layout.all().filter(|placed| placed.window == key.window).filter(gives);
        return rows.nth(number.parse().ok()?);
    }
    layout.all().find(|placed| {
        placed.window == key.window
            && match placed.parts {
                Parts::Window(_) => key.widget == WINDOW_BODY,
                Parts::AgentBox(_) => key.widget == ANSWER,
                _ => placed.id() == Some(&key.widget),
            }
    })
}

/// The rows of a list or table in which several can be selected. `None` for all other widgets.
pub fn selected_rows(node: &UiNode) -> Option<&[usize]> {
    match node {
        UiNode::List { selected, .. } | UiNode::Table { selected, .. } => selected.as_deref(),
        _ => None,
    }
}

/// The row that the arrow keys go on from.
pub fn keyboard_row(node: &UiNode) -> Option<usize> {
    match node {
        UiNode::List { selected_index, .. }
        | UiNode::Table { selected_index, .. }
        | UiNode::Steps { selected_index, .. } => {
            selected_index.or_else(|| selected_rows(node)?.last().copied())
        }
        _ => None,
    }
}

pub fn row_count(node: &UiNode) -> usize {
    match node {
        UiNode::List { items, .. } => items.len(),
        UiNode::Table { rows, .. } => rows.len(),
        UiNode::Steps { items, .. } => items.len(),
        _ => 0,
    }
}

/// The first list or table inside `node` that is right.
pub fn list_where<'n>(node: &'n UiNode, is_right: &dyn Fn(&UiNode) -> bool) -> Option<&'n str> {
    match node {
        UiNode::List { id, .. } | UiNode::Table { id, .. } if is_right(node) => Some(id),
        _ => node.children().into_iter().find_map(|child| list_where(child, is_right)),
    }
}

/// Whether the text in this input is usually replaced and not changed.
pub fn selects_all(desktop: &Desktop, key: &WidgetKey) -> bool {
    matches!(node(desktop, key), Some(UiNode::Input { select_all: true, .. }))
}

/// The first such input inside `node`.
pub fn input_to_replace(node: &UiNode) -> Option<&str> {
    match node {
        UiNode::Input { id, select_all: true, .. } => Some(id),
        _ => node.children().into_iter().find_map(input_to_replace),
    }
}

/// The value of an input or a terminal inside `node`, for writing.
pub fn input_value<'n>(node: &'n mut UiNode, id: &str) -> Option<&'n mut String> {
    if !matches!(node, UiNode::Input { .. } | UiNode::Terminal { .. }) {
        return children_mut(node).into_iter().find_map(|child| input_value(child, id));
    }
    match node {
        UiNode::Input { id: found, value, .. } | UiNode::Terminal { id: found, value, .. }
            if found == id =>
        {
            Some(value)
        }
        _ => None,
    }
}

fn children_mut(node: &mut UiNode) -> Vec<&mut UiNode> {
    match node {
        UiNode::Window { children, .. }
        | UiNode::Row { children, .. }
        | UiNode::Column { children, .. }
        | UiNode::Grid { children, .. }
        | UiNode::Flow { children }
        | UiNode::Group { children, .. }
        | UiNode::Scroll { children, .. }
        | UiNode::Tabs { children, .. } => children.iter_mut().collect(),
        UiNode::SplitPane { left, right, .. } => vec![&mut **left, &mut **right],
        _ => Vec::new(),
    }
}

/// A list or table inside `node`, for writing.
pub fn list_mut<'n>(node: &'n mut UiNode, id: &str) -> Option<&'n mut UiNode> {
    if matches!(node, UiNode::List { id: found, .. } | UiNode::Table { id: found, .. } if found == id)
    {
        return Some(node);
    }
    children_mut(node).into_iter().find_map(|child| list_mut(child, id))
}

/// The first input whose value and number of rows are right.
pub fn input_where<'n>(node: &'n UiNode, is_right: &dyn Fn(&str, u16) -> bool) -> Option<&'n str> {
    match node {
        UiNode::Input { id, value, rows, .. } if is_right(value, *rows) => Some(id),
        _ => node.children().into_iter().find_map(|child| input_where(child, is_right)),
    }
}

/// The widget that was hit, if it was one.
pub fn key_of(hit: &Hit) -> Option<&WidgetKey> {
    match hit {
        Hit::Button(key)
        | Hit::Icon(key)
        | Hit::Opener(key)
        | Hit::Slider(key)
        | Hit::BesideRows(key) => Some(key),
        Hit::Checkbox { key, .. }
        | Hit::Item { key, .. }
        | Hit::FeedRow { key, .. }
        | Hit::Input { key, .. }
        | Hit::Terminal { key, .. }
        | Hit::ChatLog { key, .. }
        | Hit::Document { key, .. }
        | Hit::Picture { key, .. } => Some(key),
        _ => None,
    }
}

/// The window that was hit. `None` for the taskbar and the desktop.
pub fn window_of(hit: &Hit) -> Option<&str> {
    match hit {
        Hit::TitleButton { window, .. }
        | Hit::TitleBar { window }
        | Hit::ResizeCorner { window }
        | Hit::Window { window } => Some(window),
        Hit::ScrollBar { key, .. } => Some(&key.window),
        _ => key_of(hit)
            .map(|key| key.window.as_str())
            .filter(|window| !window.is_empty() && *window != DESKTOP),
    }
}

pub fn placed_key(placed: &Placed) -> WidgetKey {
    WidgetKey::new(placed.window, placed.id().unwrap_or_default())
}

//! Finds widgets by their key: in the desktop, to know what they are, and in the layout, to know
//! where they are.

use os_core::{Desktop, UiNode};

use crate::ui::hit::Hit;
use crate::ui::layout::{Parts, Placed, ScreenLayout};
use crate::ui::view_state::{DESKTOP, MAGIC_BAR, WINDOW_BODY, WidgetKey};

pub fn window<'d>(desktop: &'d Desktop, id: &str) -> Option<&'d UiNode> {
    desktop.windows.iter().find(|window| window.id() == Some(id))
}

pub fn front_window(desktop: &Desktop) -> Option<&UiNode> {
    window(desktop, desktop.focused.as_deref()?)
}

/// A widget of a window, of the menu bar, or a desktop icon. A window itself is not a widget,
/// not even when it has the same id as one.
pub fn node<'d>(desktop: &'d Desktop, key: &WidgetKey) -> Option<&'d UiNode> {
    if key.window.is_empty() {
        let mut roots = desktop.bar.iter().chain(&desktop.icons);
        return roots.find_map(|root| root.find(&key.widget));
    }
    let mut children = window(desktop, &key.window)?.children().into_iter();
    if key.widget == MAGIC_BAR {
        return children.find(|child| matches!(child, UiNode::MagicBar { .. }));
    }
    children.find_map(|child| child.find(&key.widget))
}

/// The box of a widget, or of a whole window for [`WINDOW_BODY`].
pub fn placed<'l, 'd>(layout: &'l ScreenLayout<'d>, key: &WidgetKey) -> Option<&'l Placed<'d>> {
    layout.all().find(|placed| {
        placed.window == key.window
            && match placed.parts {
                Parts::Window(_) => key.widget == WINDOW_BODY,
                _ => placed.id() == Some(&key.widget),
            }
    })
}

/// The value of an input inside `node`, for writing.
pub fn input_value<'n>(node: &'n mut UiNode, id: &str) -> Option<&'n mut String> {
    match node {
        UiNode::Input { id: found, value, .. } if found == id => Some(value),
        UiNode::Window { children, .. }
        | UiNode::Row { children, .. }
        | UiNode::Column { children, .. }
        | UiNode::Flow { children }
        | UiNode::Group { children, .. }
        | UiNode::Scroll { children, .. }
        | UiNode::Tabs { children, .. } => {
            children.iter_mut().find_map(|child| input_value(child, id))
        }
        UiNode::SplitPane { left, right, .. } => {
            input_value(left, id).or_else(|| input_value(right, id))
        }
        _ => None,
    }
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
        Hit::Button(key) | Hit::Icon(key) | Hit::Opener(key) | Hit::Slider(key) => Some(key),
        Hit::Checkbox { key, .. } | Hit::Item { key, .. } | Hit::Input { key, .. } => Some(key),
        _ => None,
    }
}

/// The window that was hit. `None` for the menu bar and the desktop.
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

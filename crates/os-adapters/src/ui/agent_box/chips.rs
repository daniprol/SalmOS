//! The chips of the agent box: what the next request is about, such as the window, the widget
//! that the person points at, and the copy that the agent works on.

use os_core::ui::window_button_id;
use os_core::{ButtonKind, Desktop, IconName, UiNode, fill, tr, tr_with};

use super::{FILE, FILES, WIDGET, WINDOW, numbered};
use crate::ui::on_copy::{self, DROP_COPY};
use crate::ui::view_state::{DESKTOP, ViewState};
use crate::ui::with_other;

const MAX_NAME: usize = 24;
const MAX_FILES: usize = 2;

/// The window that the next request is about, or the whole desktop; then the widget that the person
/// points at, and the copy of the files that the agent works on.
pub fn chips(
    desktop: &Desktop,
    view: &ViewState,
    window: Option<&UiNode>,
    title: Option<&str>,
    about: &str,
) -> Vec<UiNode> {
    let mut chips = Vec::new();
    chips.push(match title {
        Some(title) => chip(WINDOW, title, icon_of(desktop, window)),
        None => UiNode::button(WINDOW, tr("Whole desktop"), ButtonKind::Plain),
    });
    let pointed = view.pointed.as_ref().and_then(|key| match window {
        Some(window) => window.find(&key.widget).filter(|_| window.id() == Some(&key.window)),
        None => desktop.icons.iter().find(|it| key.is("", it.id().unwrap_or_default())),
    });
    if let Some(widget) = pointed {
        chips.push(chip(WIDGET, &name_of(widget), None));
    }
    chips.extend(file_chips(&view.agent_box.files));
    chips.extend(with_other::chip(desktop, view, about));
    if let Some((label, icon)) = on_copy::chip_label(desktop, view, about) {
        chips.push(chip(DROP_COPY, label, Some(icon)));
    }
    chips
}

/// Many files are one chip, because there is not much room.
fn file_chips(files: &[String]) -> Vec<UiNode> {
    if files.len() > MAX_FILES {
        let label = tr_with("{count} files", &[("count", &files.len())]);
        return vec![chip(FILES, &label, Some(IconName::Attach))];
    }
    let name = |path: &String| path.rsplit('/').next().unwrap_or(path).to_string();
    let one = |(at, path)| chip(&numbered(FILE, at), &name(path), Some(IconName::Attach));
    files.iter().enumerate().map(one).collect()
}

pub fn chip(id: &str, label: &str, icon: Option<IconName>) -> UiNode {
    let mut chip = UiNode::button(id, label, ButtonKind::Normal);
    if let UiNode::Button { icon: shown, tip, .. } = &mut chip {
        *shown = icon;
        *tip = tr("Leave this out").into();
    }
    chip
}

pub fn title_of(window: &UiNode) -> Option<String> {
    match window {
        UiNode::Window { title, .. } => Some(title.clone()),
        _ => None,
    }
}

/// The taskbar knows the icons of the windows.
fn icon_of(desktop: &Desktop, window: Option<&UiNode>) -> Option<IconName> {
    let id = window_button_id(window?.id()?);
    match desktop.bar.as_ref()?.find(&id)? {
        UiNode::Button { icon, .. } => *icon,
        _ => None,
    }
}

/// What a person would call a widget, such as `Save button`.
fn name_of(widget: &UiNode) -> String {
    let (name, kind) = match widget {
        UiNode::Button { label, tip, .. } => {
            (if label.is_empty() { tip } else { label }, tr("{name} button"))
        }
        UiNode::Input { placeholder, .. } => (placeholder, tr("{name} text")),
        UiNode::Checkbox { label, .. } => (label, tr("{name} checkbox")),
        UiNode::Menu { label, .. } => (label, tr("{name} menu")),
        UiNode::Icon { label, .. } => (label, tr("{name} icon")),
        _ => (&String::new(), tr("{name} part")),
    };
    let name = if name.is_empty() { widget.id().unwrap_or(DESKTOP) } else { name };
    let short: String = name.chars().take(MAX_NAME).collect();
    fill(kind, &[("name", &short)])
}

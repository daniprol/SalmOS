//! Builds the [`Desktop`] that people see and agents read: every app's view, plus the parts
//! that only the OS adds.

use os_core::{
    ButtonKind, Capability, Desktop, OsError, SystemInfo, TextStyle, UiNode, WindowInfo,
};

use super::Window;
use crate::permissions::is_personal;
use crate::runtime::Runtime;

/// Two or three lines in a window of the usual size.
const MAX_ERROR: usize = 160;
const MAGIC_BAR_HINT: &str = "Ask the agent to change this window";

impl Runtime {
    /// The whole screen as it is now.
    pub fn desktop(&mut self) -> Desktop {
        self.observe();
        let icons = self.registry.infos().into_iter().map(|app| UiNode::Icon {
            id: format!("os.open:{}", app.id),
            name: app.icon,
            label: app.title,
        });
        Desktop {
            theme: self.theme.clone(),
            bar: self.bar_view(),
            icons: icons.collect(),
            windows: self.windows.iter().filter(|w| !w.minimized).map(window_view).collect(),
            focused: self.windows.front().map(|window| window.id.clone()),
            permission: self.questions.front().map(|question| question.view(&self.windows)),
        }
    }

    /// Shows the system apps what changed. Their views need it.
    pub(crate) fn observe(&mut self) {
        if self.observed_version == self.version {
            return;
        }
        self.observed_version = self.version;
        let system = self.system_info();
        for window in self.windows.iter_mut() {
            window.app.observe(&system);
        }
        if let Some(bar) = &mut self.bar {
            bar.observe(&system);
        }
    }

    /// What system apps can see, also the windows that are minimized.
    pub fn system_info(&self) -> SystemInfo {
        let front = self.windows.front().map(|window| &window.id);
        let windows = self.windows.iter().map(|window| WindowInfo {
            id: window.id.clone(),
            title: window.app.title().into(),
            focused: front == Some(&window.id),
            minimized: window.minimized,
        });
        SystemInfo {
            theme: self.theme.clone(),
            themes: self.themes.clone(),
            apps: self.registry.infos(),
            windows: windows.collect(),
            events: self.events.iter().cloned().collect(),
            changes: self.history.labels(),
            position: self.history.position(),
        }
    }

    /// The first row in the bar app's window.
    fn bar_view(&self) -> Option<UiNode> {
        let bar = self.bar.as_ref()?;
        let view = bar.view();
        check_view(&view, &bar.capabilities()).ok()?;
        let UiNode::Window { children, .. } = view else {
            return None;
        };
        children.into_iter().next().filter(|node| matches!(node, UiNode::Row { .. }))
    }
}

/// Checks what an app wants to show. The root must be a window, and nothing in it may pretend
/// to be the OS: neither with a widget that only the OS creates, nor with a button that makes a
/// person send an `os.` message that the app itself could not.
pub(crate) fn check_view(view: &UiNode, capabilities: &[Capability]) -> Result<(), OsError> {
    if !matches!(view, UiNode::Window { .. }) {
        return Err(OsError::Invalid("the view must return a window".into()));
    }
    if view.contains_os_only() {
        return Err(OsError::Denied("only the OS can show this widget".into()));
    }
    check_ids(view, capabilities.contains(&Capability::Desktop))
}

/// Checks what a patch made of the menu bar. The rest of its window would never be seen.
pub(crate) fn check_bar(view: &UiNode) -> Result<(), OsError> {
    if matches!(view.children()[..], [UiNode::Row { .. }]) {
        return Ok(());
    }
    Err(OsError::Invalid(
        "the menu bar shows one Row and nothing else. Add widgets to `children[1].children` of its \
         window"
            .into(),
    ))
}

fn check_ids(node: &UiNode, controls_desktop: bool) -> Result<(), OsError> {
    let id = node.id().unwrap_or_default();
    let msg_type = id.split(':').next().unwrap_or_default();
    if is_personal(msg_type) {
        return Err(OsError::Denied(format!("only the OS can show a widget called `{id}`")));
    }
    if msg_type.starts_with("os.") && !controls_desktop {
        return Err(OsError::Denied(format!("the widget `{id}` needs the `desktop` capability")));
    }
    node.children().into_iter().try_for_each(|child| check_ids(child, controls_desktop))
}

/// An app's view in its place on the screen, with the parts that the OS adds at the end: the
/// error, the agent's hint and the magic bar.
fn window_view(window: &Window) -> UiNode {
    let view = window.app.view();
    let (title, modal, mut children) = match check_view(&view, &window.app.capabilities()) {
        Ok(()) => match view {
            UiNode::Window { title, modal, children, .. } => (title, modal, children),
            _ => (window.app.title().into(), false, Vec::new()),
        },
        Err(error) => {
            let text = format!("This app can't be shown. {error}");
            (window.app.title().into(), false, vec![error_text(text)])
        }
    };
    // All in one row, because small windows need their space for the app.
    let mut offers = Vec::new();
    if let Some(error) = &window.error {
        children.push(error_text(first_line(error)));
        offers.push(button("os.fix", "Fix", ButtonKind::Fix));
        offers.push(button("os.dismiss_error", "Dismiss", ButtonKind::Normal));
    }
    if let Some(hint) = &window.hint {
        offers.push(button("os.accept_ghost", &hint.label, ButtonKind::Ghost));
    }
    if !offers.is_empty() {
        children.push(UiNode::Row { gap: None, children: offers });
    }
    if !modal {
        children.push(UiNode::MagicBar {
            value: window.busy.clone().unwrap_or_default(),
            hint: MAGIC_BAR_HINT.into(),
            busy: window.busy.is_some(),
        });
    }
    let rect = window.rect;
    let id = window.id.clone();
    UiNode::Window { id, title, x: rect.x, y: rect.y, w: rect.w, h: rect.h, modal, children }
}

/// The start of an error. The agent gets all of it, and with it the output of a program that the
/// person can read in the window anyway.
fn first_line(error: &str) -> String {
    let line = error.lines().next().unwrap_or_default();
    let short: String = line.chars().take(MAX_ERROR).collect();
    if short.len() < error.trim_end().len() { format!("{short}…") } else { short }
}

fn error_text(content: String) -> UiNode {
    UiNode::Text { content, style: TextStyle::Error }
}

fn button(id: &str, label: &str, kind: ButtonKind) -> UiNode {
    UiNode::Button { id: id.into(), label: label.into(), kind, disabled: false }
}

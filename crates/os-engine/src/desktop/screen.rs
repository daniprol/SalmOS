//! Builds the [`Desktop`] that people see and agents read: every app's view, plus the parts
//! that only the OS adds.

use os_core::{
    Actor, ButtonKind, Capability, Command, Desktop, OsError, SystemInfo, TextStyle, UiNode,
    WindowInfo,
};
use serde_json::Value;

use super::{BAR_ID, Window, was_patched};
use crate::permissions::{Attempt, Verdict, check};
use crate::runtime::Runtime;

/// Two or three lines in a window of the usual size.
const MAX_ERROR: usize = 160;
const MAGIC_BAR_HINT: &str = "Ask the agent to change this window";

impl Runtime {
    /// The whole screen as it is now.
    pub fn desktop(&mut self) -> Desktop {
        self.observe();
        let has_agent = self.has_agent();
        let icons = self.registry.infos().into_iter().map(|app| UiNode::Icon {
            id: format!("os.open:{}", app.id),
            name: app.icon,
            label: app.title,
        });
        Desktop {
            theme: self.theme.clone(),
            bar: self.bar_view(),
            icons: icons.collect(),
            windows: self
                .windows
                .iter()
                .filter(|w| !w.minimized)
                .map(|w| window_view(w, has_agent))
                .collect(),
            focused: self.windows.front().map(|window| window.id.clone()),
            permission: self.questions.front().map(|question| question.view(&self.windows)),
            busy: self.desktop_task(),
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
        check_view(&view, BAR_ID, &bar.capabilities(), was_patched(bar.as_ref())).ok()?;
        let UiNode::Window { children, .. } = view else {
            return None;
        };
        children.into_iter().next().filter(|node| matches!(node, UiNode::Row { .. }))
    }
}

/// Checks what an app wants to show. The root must be a window, and nothing in it may pretend
/// to be the OS with a widget that only the OS creates.
///
/// A widget whose id starts with `os.` sends that message in the name of whoever clicks on it,
/// without a command. So it is only shown when the app could send the same message as a command
/// and nobody would be asked: otherwise an agent could write `os.undo` behind the label `Save`.
pub(crate) fn check_view(
    view: &UiNode,
    window_id: &str,
    capabilities: &[Capability],
    code_was_patched: bool,
) -> Result<(), OsError> {
    if !matches!(view, UiNode::Window { .. }) {
        return Err(OsError::Invalid("the view must return a window".into()));
    }
    if view.contains_os_only() {
        return Err(OsError::Denied("only the OS can show this widget".into()));
    }
    let mut ids = Vec::new();
    collect_os_ids(view, &mut ids);
    for id in ids {
        let msg_type = id.split(':').next().unwrap_or_default().to_string();
        let command = Command::Send { window_id: None, msg_type, payload: Value::Null };
        let verdict = check(&Attempt {
            actor: &Actor::Human,
            window_id,
            command: &command,
            capabilities,
            code_was_patched,
            overwrites: false,
        });
        match verdict {
            Verdict::Allow => {}
            Verdict::Ask => {
                return Err(OsError::Denied(format!(
                    "code from an agent can't show the widget `{id}`. Give it another id and \
                     return `cmd.send` from `update`, so that the person is asked"
                )));
            }
            Verdict::Deny(reason) => {
                return Err(OsError::Denied(format!("the widget `{id}`: {reason}")));
            }
        }
    }
    Ok(())
}

fn collect_os_ids<'a>(node: &'a UiNode, ids: &mut Vec<&'a str>) {
    ids.extend(node.id().filter(|id| id.starts_with("os.")));
    node.children().into_iter().for_each(|child| collect_os_ids(child, ids));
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

/// An app's view in its place on the screen, with the parts that the OS adds at the end: the
/// error, the agent's hint and the magic bar. Only an agent can fix an error.
fn window_view(window: &Window, has_agent: bool) -> UiNode {
    let view = window.app.view();
    let (title, modal, mut children) =
        match check_view(&view, &window.id, &window.app.capabilities(), window.runs_agent_code()) {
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
        if has_agent {
            offers.push(button("os.fix", "Fix", ButtonKind::Fix));
        }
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

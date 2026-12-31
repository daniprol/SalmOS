//! What a window shows where it has a part of another app: the widgets of that app, or why there are none.

use os_core::ui::PART;
use os_core::{Capability, OsError, Takes, TextStyle, UiNode, tr, tr_with};

use super::{needed_for, part_id};
use crate::apps::MAIL_ID;
use crate::desktop::Window;
use crate::desktop::screen::window_view;
use crate::runtime::Runtime;

impl Runtime {
    /// Puts the widgets of the other apps into a view. `is_shared` is for somebody who only gets this window.
    pub(in crate::desktop) fn fill_parts(
        &self,
        window: &Window,
        is_shared: bool,
        view: &mut UiNode,
    ) {
        let mut taken = Vec::new();
        view.each(&mut |node| {
            let UiNode::Part { id, app, part: name, show } = node else { return };
            let part = part_id(&window.id, id);
            let children = match self.why_empty(window, is_shared, app, name, &part) {
                None => {
                    taken.extend(self.taken_by_part(&part));
                    self.widgets_of_part(&part)
                }
                Some(words) => {
                    let title = self.title_of_app(app);
                    let title = if show.is_empty() { title } else { format!("{title}: {show}") };
                    let title = UiNode::text(title, TextStyle::Strong);
                    vec![title, UiNode::text(words, TextStyle::Dim)]
                }
            };
            *node = UiNode::Column { gap: None, children };
            node.each(&mut |inner| {
                if let Some(id) = inner.id_mut().filter(|id| !id.is_empty()) {
                    *id = format!("{PART}:{part}:{id}");
                }
            });
        });
        // What the window itself takes comes first.
        if let UiNode::Window { takes, .. } = view {
            takes.extend(taken);
        }
    }

    /// The files that a part takes, for the window that it is in.
    fn taken_by_part(&self, part: &str) -> Vec<Takes> {
        let Some(shown) = self.windows.get(part) else { return Vec::new() };
        let UiNode::Window { mut takes, .. } = window_view(shown, false) else { return Vec::new() };
        takes.iter_mut().for_each(|it| it.id = format!("{PART}:{part}:{}", it.id));
        takes
    }

    /// Why a part shows only a few words.
    fn why_empty(
        &self,
        window: &Window,
        is_shared: bool,
        app: &str,
        name: &str,
        part: &str,
    ) -> Option<String> {
        if window.trial.is_some() {
            return Some(tr("Other apps don't show while you try an app").into());
        }
        if self.part_named(app, name).is_none() {
            let title = self.title_of_app(app);
            return Some(match self.parts_offered(app) {
                None => tr_with("This needs the app {app}", &[("app", &title)]),
                Some(_) => tr_with("{app} can't show this here", &[("app", &title)]),
            });
        }
        let Some(shown) = self.windows.get(part) else {
            return Some(tr("There are too many parts in this window").into());
        };
        (is_shared && shown.app.is_private())
            .then(|| tr("Only the person at this computer can see this").into())
    }

    /// The title of an app, or its id when there is no such app.
    pub(crate) fn title_of_app(&self, id: &str) -> String {
        let installed = self.registry.infos().into_iter();
        let mut all = installed.chain(self.drawer.apps().map(|app| app.info.clone()));
        all.find(|info| info.id == id).map_or_else(|| id.into(), |info| info.title)
    }

    fn widgets_of_part(&self, part: &str) -> Vec<UiNode> {
        let Some(part) = self.windows.get(part) else { return Vec::new() };
        match window_view(part, false) {
            UiNode::Window { children, .. } if children.iter().any(needs_window) => {
                let words = "a part can't have a `Document` or another `Part` in it";
                vec![UiNode::text(words, TextStyle::Error)]
            }
            UiNode::Window { children, .. } => children,
            _ => Vec::new(),
        }
    }

    /// Whether the apps are there whose parts a new window wants to show. The answer is for the agent that writes it.
    pub(crate) fn check_apps_of_parts(&self, node: &UiNode) -> Result<(), OsError> {
        if let UiNode::Part { app, part, .. } = node
            && self.part_named(app, part).is_none()
        {
            let names =
                |parts: &os_core::PartNames| parts.keys().cloned().collect::<Vec<_>>().join("`, `");
            let problem = match self.parts_offered(app).filter(|parts| !parts.is_empty()) {
                Some(parts) => format!(
                    "`{app}` has these parts, and `part` says which one: `{}`",
                    names(parts)
                ),
                None => format!(
                    "there is no app `{app}` that offers a Part. {}",
                    self.apps_with_parts()
                ),
            };
            return Err(OsError::Invalid(problem));
        }
        node.children().into_iter().try_for_each(|child| self.check_apps_of_parts(child))
    }

    fn apps_with_parts(&self) -> String {
        let installed = self.registry.infos().into_iter();
        let all = installed.chain(self.drawer.apps().map(|app| app.info.clone()));
        let ids: Vec<String> = all.filter(|it| !it.parts.is_empty()).map(|it| it.id).collect();
        format!("These do: `{}`", ids.join("`, `"))
    }
}

/// Whether it only works in a window of its own: the OS knows documents and parts by the window that has them.
fn needs_window(node: &UiNode) -> bool {
    matches!(node, UiNode::Document { .. } | UiNode::Part { .. })
        || node.children().into_iter().any(needs_window)
}

/// Whether an app may show this widget, if it is a part. The answer is for the agent that writes the app.
pub(in crate::desktop) fn check_part(
    node: &UiNode,
    capabilities: &[Capability],
) -> Result<(), OsError> {
    let UiNode::Part { id, app, .. } = node else { return Ok(()) };
    let is_plain = |it: char| it.is_ascii_alphanumeric() || "-_".contains(it);
    if id.is_empty() || !id.chars().all(is_plain) {
        let text = "the id of a Part has only letters, digits, `-` and `_`, such as `letters`";
        return Err(OsError::Invalid(text.into()));
    }
    let needed = needed_for(app);
    if !capabilities.contains(&needed) {
        let what = if app == MAIL_ID { "letters" } else { app };
        return Err(OsError::Denied(format!(
            "a Part with {what} needs `{}` in `app.capabilities`. A patch can't add that to an app that is open, \
             so make a new window",
            needed.name()
        )));
    }
    Ok(())
}

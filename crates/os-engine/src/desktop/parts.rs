//! A live part of another app in a window, such as a conversation of Mail beside the contract that it is about.
//!
//! An app asks for it with the widget [`UiNode::Part`]. The OS then opens the other app without a window, as `call/letters`
//! for the part `letters` of the window `call`, and puts its widgets there. They are that app: what somebody does to
//! them goes to it and not to the app around it, so undo, permissions and private words work as in its own window.
//!
//! - The app around it says what shows, and never gets anything of it. Its code can come from anybody.
//! - Agents use a part like a window of the app. It has the same messages and the same foreign words.
//! - Whoever gets only this window from the person doesn't see the part.
//! - It is not saved. The next start opens it again.
//!
//! The tests are in `apps/tests/mail_part.rs`.

use os_core::ui::PART;
use os_core::{Actor, Capability, Message, OsError, Rect, TextStyle, UiNode, tr, tr_with};
use serde_json::{Value, json};

use super::Window;
use super::screen::window_view;
use crate::apps::MAIL_ID;
use crate::runtime::{Cause, Runtime};

/// The message that tells an app that it is a part, with `show`.
const SHOWN: &str = "part";
/// No window needs more, and each one is an app that runs.
const MAX_PARTS: usize = 4;
/// It is where the window around it is.
const NO_PLACE: Rect = Rect { x: 0, y: 0, w: 0, h: 0 };

/// Where a part belongs.
pub struct PartOf {
    window: String,
    /// What it shows now, in the words of its app.
    show: String,
}

impl Runtime {
    /// The apps that show as a part of this window.
    pub(crate) fn parts_of(&self, id: &str) -> Vec<String> {
        let is_in = |it: &&Window| it.part_of.as_ref().is_some_and(|part| part.window == id);
        self.windows.parts().filter(is_in).map(|part| part.id.clone()).collect()
    }

    /// The ids of the parts that a window shows, also those that open in a moment.
    pub(crate) fn parts_in_view(&self, id: &str) -> Vec<String> {
        let mut wanted = Vec::new();
        if let Some(window) = self.windows.get(id) {
            collect(id, &window.app.view(), &mut wanted);
        }
        wanted.into_iter().map(|(window, part, _)| part_id(&window, &part)).collect()
    }

    /// The window that a part is in.
    pub(crate) fn window_around(&self, id: &str) -> Option<&str> {
        Some(self.windows.get(id)?.part_of.as_ref()?.window.as_str())
    }

    /// Opens what the windows want to show now. A part that they don't show any more stays until its window
    /// closes, because somebody may have begun a letter in it.
    pub(crate) fn follow_parts(&mut self) {
        let mut wanted = Vec::new();
        for window in self.windows.iter() {
            // Nobody else can show one, see `check_part`.
            let may_show = window.app.capabilities().contains(&Capability::ShowMail);
            if may_show && window.trial.is_none() {
                collect(&window.id, &window.app.view(), &mut wanted);
            }
        }
        for (window, id, show) in wanted {
            let part = part_id(&window, &id);
            let is_new = self.windows.get(&part).is_none();
            if is_new {
                let is_full = self.parts_of(&window).len() >= MAX_PARTS;
                let Ok(app) = self.registry.open(MAIL_ID) else { continue };
                if is_full {
                    continue;
                }
                let mut opened = Window::new(part.clone(), MAIL_ID, app, NO_PLACE);
                opened.part_of = Some(PartOf { window, show: show.clone() });
                self.windows.add_part(opened);
                // It has not seen the OS yet.
                self.version += 1;
            } else if let Some(it) = self.windows.get_mut(&part).and_then(|it| it.part_of.as_mut())
            {
                if it.show == show {
                    continue;
                }
                it.show.clone_from(&show);
            }
            let shown = Message::new(Actor::System, part, SHOWN, json!({ "show": show }));
            self.enqueue(shown, Cause::PartOf(None));
        }
    }

    /// Puts the widgets of the other apps into a view. `is_shared` is for somebody who only gets this window.
    pub(super) fn fill_parts(&self, window: &Window, is_shared: bool, view: &mut UiNode) {
        view.each(&mut |node| {
            let UiNode::Part { id, show, .. } = node else { return };
            let part = part_id(&window.id, id);
            let words = if window.trial.is_some() {
                tr("Letters don't show while you try an app")
            } else if is_shared {
                tr("Only the person whose mail this is can see it")
            } else if self.windows.get(&part).is_none() {
                tr("There are too many parts in this window")
            } else {
                ""
            };
            let children = if words.is_empty() {
                self.widgets_of_part(&part)
            } else {
                let title = tr_with("Mail: {words}", &[("words", show)]);
                let title = UiNode::text(title, TextStyle::Strong);
                vec![title, UiNode::text(words, TextStyle::Dim)]
            };
            *node = UiNode::Column { gap: None, children };
            node.each(&mut |inner| {
                if let Some(id) = inner.id_mut().filter(|id| !id.is_empty()) {
                    *id = format!("{PART}:{part}:{id}");
                }
            });
        });
    }

    fn widgets_of_part(&self, part: &str) -> Vec<UiNode> {
        let Some(part) = self.windows.get(part) else { return Vec::new() };
        match window_view(part, false) {
            UiNode::Window { children, .. } => children,
            _ => Vec::new(),
        }
    }

    /// Somebody used a widget of a part, so this message is for the app that it is from. All others stay as
    /// they are.
    pub(crate) fn for_part(&self, message: Message) -> Result<Message, OsError> {
        if message.msg_type != PART {
            return Ok(message);
        }
        // Agents write to the part itself, and then its app knows who it is.
        if !message.actor.is_owner() {
            return Err(OsError::Denied("only the person can use this part of the window".into()));
        }
        let arg = message.text("arg").unwrap_or_default();
        let (part, inner) = arg.split_once(':').unwrap_or((arg, ""));
        if self.window_around(part) != Some(&message.window_id) {
            return Err(OsError::UnknownWindow(part.into()));
        }
        let (msg_type, arg) = match inner.split_once(':') {
            Some((msg_type, arg)) => (msg_type, Some(arg)),
            None => (inner, None),
        };
        let mut payload = message.payload.clone();
        if let Some(fields) = payload.as_object_mut() {
            fields.remove("arg");
            fields.extend(arg.map(|arg| ("arg".to_string(), Value::from(arg))));
        }
        Ok(Message::new(message.actor.clone(), part, msg_type, payload))
    }

    /// Lets the parts of a window put away what the person began there, before it closes. Returns whether one of them
    /// is still busy with that.
    pub(super) fn put_parts_away(&mut self, id: &str) -> bool {
        let parts = self.parts_of(id);
        for part in &parts {
            // An app that fails now must not keep the window open.
            let _ = self.finish_now(Message::new(Actor::Human, part, "closing", json!({})));
        }
        self.has_busy_part(id)
    }

    pub(super) fn has_busy_part(&self, id: &str) -> bool {
        let is_saving = |part: &String| self.app(part).is_some_and(|app| app.is_saving());
        self.parts_of(id).iter().any(is_saving)
    }
}

fn part_id(window: &str, id: &str) -> String {
    format!("{window}/{id}")
}

fn collect(window: &str, node: &UiNode, wanted: &mut Vec<(String, String, String)>) {
    if let UiNode::Part { id, show, .. } = node {
        let is_known = wanted.iter().any(|(other, known, _)| other == window && known == id);
        if !is_known {
            wanted.push((window.into(), id.clone(), show.clone()));
        }
    }
    node.children().into_iter().for_each(|child| collect(window, child, wanted));
}

/// Whether an app may show this widget, if it is a part. The answer is for the agent that writes the app.
pub(super) fn check_part(node: &UiNode, capabilities: &[Capability]) -> Result<(), OsError> {
    let UiNode::Part { id, app, .. } = node else { return Ok(()) };
    let is_plain = |it: char| it.is_ascii_alphanumeric() || "-_".contains(it);
    if app != MAIL_ID {
        return Err(OsError::Invalid(format!(
            "only `mail` can be a part of a window, not `{app}`"
        )));
    }
    if id.is_empty() || !id.chars().all(is_plain) {
        let text = "the id of a Part has only letters, digits, `-` and `_`, such as `letters`";
        return Err(OsError::Invalid(text.into()));
    }
    if !capabilities.contains(&Capability::ShowMail) {
        return Err(OsError::Denied(
            "a Part with letters needs `show_mail` in `app.capabilities`. A patch can't add that to an app \
             that is open, so make a new window"
                .into(),
        ));
    }
    Ok(())
}

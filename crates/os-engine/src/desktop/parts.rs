//! A live part of another app in a window, such as a conversation of Mail beside the contract that it is about.
//!
//! An app offers its parts in [`os_core::App::parts`], and another one asks for them with the widget [`UiNode::Part`]. The OS
//! then opens the first one without a window, as `call/letters` for the part `letters` of the window `call`, and puts
//! its widgets there. They are that app: what somebody does to them goes to it and not to the app around it, so
//! undo, permissions and private words work as in its own window.
//!
//! - The app around it says what shows, and never gets anything of it. Its code can come from anybody.
//! - Agents use a part like a window of the app. It has the same messages and the same foreign words.
//! - Whoever gets only this window from the person can look at a part, but not at one of a private app.
//! - It is not saved, and the history knows nothing of its model. The next start opens it again.
//!
//! What shows in the window is in `parts/view.rs`. The tests are in `apps/tests/parts.rs` and `mail_part.rs`.

mod view;

use os_core::ui::PART;
use os_core::{Actor, App, Capability, Message, OsError, PartNames, Rect, UiNode};
use serde_json::{Value, json};

use super::Window;
use super::spaces::memory_in;
use crate::apps::{MAIL_ID, VIEWER_ID};
use crate::drawer::memory::recall;
use crate::runtime::{Cause, Runtime};
pub(super) use view::check_part;

/// The message that tells an app what its part shows, with `part` and `show`.
pub(crate) const SHOWN: &str = "part";
/// No window needs more, and each one is an app that runs.
const MAX_PARTS: usize = 4;
/// It is where the window around it is.
const NO_PLACE: Rect = Rect { x: 0, y: 0, w: 0, h: 0 };

/// Where a part belongs.
pub struct PartOf {
    window: String,
    /// Which of the app's parts it is.
    name: String,
    /// What it shows now, in the words of its app.
    show: String,
}

/// A part that a window wants to show.
struct Wanted {
    /// Such as `call/letters`.
    id: String,
    window: String,
    app: String,
    name: String,
    show: String,
}

/// What an app needs to show a part of this one: the same as for opening it there.
fn needed_for(app: &str) -> Capability {
    match app {
        MAIL_ID => Capability::ShowMail,
        VIEWER_ID => Capability::FsRead,
        _ => Capability::ShowApps,
    }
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
        wanted.into_iter().map(|it| it.id).collect()
    }

    /// The window that a part is in.
    pub(crate) fn window_around(&self, id: &str) -> Option<&str> {
        Some(self.windows.get(id)?.part_of.as_ref()?.window.as_str())
    }

    /// The parts that an app offers. `None` when there is no such app.
    fn parts_offered(&self, app: &str) -> Option<&PartNames> {
        let saved = || self.drawer.apps().find(|it| it.info.id == app).map(|it| &it.info.parts);
        self.registry.parts_of(app).or_else(saved)
    }

    /// The whole name of a part. An app that has only one needs no name for it.
    fn part_named(&self, app: &str, name: &str) -> Option<String> {
        let parts = self.parts_offered(app)?;
        match name {
            "" if parts.len() == 1 => parts.keys().next().cloned(),
            _ => parts.contains_key(name).then(|| name.into()),
        }
    }

    /// Opens what the windows want to show now. A part that they don't show any more stays until its window
    /// closes, because somebody may have begun a letter in it.
    pub(crate) fn follow_parts(&mut self) {
        let mut wanted = Vec::new();
        for window in self.windows.iter() {
            // Only code that somebody wrote for SalmOS asks for one.
            let may_show = window.app.code().is_some() || window.runs_agent_code();
            if may_show && window.trial.is_none() {
                let capabilities = window.app.capabilities();
                let mut parts = Vec::new();
                collect(&window.id, &window.app.view(), &mut parts);
                // Without the capability the window shows nothing, see `check_part`.
                parts.retain(|part| capabilities.contains(&needed_for(&part.app)));
                wanted.extend(parts);
            }
        }
        for part in wanted {
            self.follow_part(part);
        }
    }

    fn follow_part(&mut self, wanted: Wanted) {
        let Some(name) = self.part_named(&wanted.app, &wanted.name) else { return };
        let Wanted { id, window, app, show, .. } = wanted;
        let known = self.windows.get(&id);
        let is_other = known.is_some_and(|it| {
            it.app_id != app || it.part_of.as_ref().is_none_or(|part| part.name != name)
        });
        if is_other && !self.is_put_away(&id) {
            return;
        }
        if self.windows.get(&id).is_none() {
            if self.parts_of(&window).len() >= MAX_PARTS {
                return;
            }
            let Ok((opened, source)) = self.start_part(&window, &app, &name) else { return };
            let mut opened = Window { source, ..Window::new(id.clone(), &app, opened, NO_PLACE) };
            let part_of = PartOf { window: window.clone(), name: name.clone(), show: show.clone() };
            opened.part_of = Some(part_of);
            // Those of the last start mean nothing to the new app.
            let _ = self.store.remove_timers_of(&id);
            self.windows.add_part(opened);
            // It has not seen the OS yet.
            self.version += 1;
        } else if let Some(it) = self.windows.get_mut(&id).and_then(|it| it.part_of.as_mut()) {
            if it.show == show {
                return;
            }
            it.show.clone_from(&show);
        }
        // The words can be from whoever wrote what is in the window around it.
        let sources = self.foreign_in(&window);
        self.mark_window(&id, &sources);
        let shown = json!({ "part": name, "show": show });
        self.enqueue(Message::new(Actor::System, id, SHOWN, shown), Cause::PartOf(None));
    }

    /// Closes a part whose place another app gets. What the person began there is kept first, so it can take until the
    /// next look.
    fn is_put_away(&mut self, id: &str) -> bool {
        let Some(window) = self.windows.get_mut(id) else { return true };
        if !std::mem::replace(&mut window.is_closing, true) {
            self.enqueue(Message::new(Actor::Human, id, "closing", json!({})), Cause::PartOf(None));
            return false;
        }
        !window.app.is_saving() && self.remove_window(id).is_ok()
    }

    /// Starts the app for a part. It knows what the app remembers, but only the window of the app keeps that.
    fn start_part(
        &mut self,
        window: &str,
        app_id: &str,
        name: &str,
    ) -> Result<(Box<dyn App>, Option<String>), OsError> {
        let source = self.saved_code(app_id);
        let mut app = match &source {
            Some(source) => (self.from_source)(app_id, source)?,
            None => self.registry.open(app_id)?,
        };
        let memory = memory_in(self.space_of(window), app_id);
        if !app.remembers().is_empty()
            && let Some(data) = self.memory.read(&memory)?
        {
            recall(app.as_mut(), &data)?;
        }
        app.view_as(name)?;
        Ok((app, source))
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

fn collect(window: &str, node: &UiNode, wanted: &mut Vec<Wanted>) {
    if let UiNode::Part { id, app, part, show } = node {
        let id = part_id(window, id);
        if !wanted.iter().any(|known| known.id == id) {
            wanted.push(Wanted {
                id,
                window: window.into(),
                app: app.clone(),
                name: part.clone(),
                show: show.clone(),
            });
        }
    }
    node.children().into_iter().for_each(|child| collect(window, child, wanted));
}

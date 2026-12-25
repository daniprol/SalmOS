//! The desktop: windows, themes, and the `os.` messages that control them.
//!
//! Anybody can send these, except where noted. Messages about one window use the message's
//! `window_id`. The others ignore it, and `"desktop"` is the usual value.
//!
//! | Message | Payload | What it does |
//! | :-- | :-- | :-- |
//! | `os.open` | `app` or `arg`, `reuse?`, `message?: { msg_type, payload }` | Opens an app in a new window, or brings one that is open to the front when `reuse` is true. Then sends it `message` |
//! | `os.close` | | Closes the window and drops its unanswered questions. Agents can only close the apps that they made |
//! | `os.focus` | | Brings the window to the front, also when it was minimized |
//! | `os.minimize` | | Hides the window until the next `os.focus` |
//! | `os.zoom` | | Fills the desktop, or goes back to the old place |
//! | `os.move` | `x`, `y` | |
//! | `os.resize` | `w`, `h` | |
//! | `os.theme` | `id` or `arg` | |
//! | `os.undo`, `os.redo` | | One step in the history. Not for agents |
//! | `os.travel` | `position` or `arg` | The moment after that many changes. Not for agents |
//! | `os.permit`, `os.deny` | `arg`: id of the question on the screen | Only [`Actor::Human`] |
//! | `os.accept_ghost` | | Sends the hint's message. Only a person, here or remote |
//! | `os.dismiss_ghost` | | Removes the hint |
//! | `os.ask` | `prompt` or `value`, `target?` | Asks the agent something about the window |
//! | `os.fix` | | Asks the agent to repair the window's error, and removes the error |
//! | `os.cancel` | | Stops everything that the agent is doing for the window |
//! | `os.dismiss_error` | | Removes the error |
//!
//! Apps send them with `Command::Send` and need `Capability::Desktop`, and so do apps that
//! have a widget with an `os.` id.

mod screen;
mod session;
mod windows;

use os_core::{Actor, App, Message, OsError};
use serde_json::Value;

use crate::effects::files_changed;
use crate::harness::AgentPrompt;
use crate::permissions::may_send;
use crate::runtime::{Origin, Runtime};

pub(crate) use screen::{check_bar, check_view};
pub use windows::{Hint, Rect};
pub(crate) use windows::{Window, Windows};

/// The registry id of the app that draws the menu bar, and the `window_id` for its messages.
pub const BAR_ID: &str = "os_bar";
/// The `window_id` for messages about the whole desktop.
pub const DESKTOP_ID: &str = "desktop";
/// The space kept free for the menu bar, enough for the tallest one of any theme.
pub const BAR_HEIGHT: i32 = 20;

const DEFAULT_THEME: &str = "salmon";

impl Runtime {
    /// Tells the OS how large the desktop is, in logical pixels.
    pub fn set_screen(&mut self, w: i32, h: i32) {
        self.windows.set_screen(w, h);
        self.version += 1;
    }

    /// What the agent is doing for a window, shown in its magic bar. `None` when it is done.
    pub fn set_busy(&mut self, window_id: &str, prompt: Option<String>) {
        self.change_window(window_id, |window| window.busy = prompt);
    }

    /// Offers the person a suggestion from the agent, as a dotted button.
    pub fn set_hint(&mut self, window_id: &str, hint: Option<Hint>) {
        self.change_window(window_id, |window| window.hint = hint);
    }

    /// Shows an error with a `[Fix]` button. Nothing happens when the window is gone. The menu
    /// bar has no place for one, so the front window shows it.
    pub fn set_error(&mut self, window_id: &str, error: Option<String>) {
        if let (BAR_ID, Some(error)) = (window_id, &error) {
            return self.show_error(window_id, error.clone());
        }
        self.change_window(window_id, |window| window.error = error);
    }

    /// Shows an error on the front window when its own window is gone.
    pub(crate) fn show_error(&mut self, window_id: &str, error: String) {
        let front = self.windows.front().map(|window| window.id.clone()).unwrap_or_default();
        let is_open = self.windows.get(window_id).is_some();
        self.set_error(if is_open { window_id } else { &front }, Some(error));
    }

    fn change_window(&mut self, window_id: &str, change: impl FnOnce(&mut Window)) {
        if let Some(window) = self.windows.get_mut(window_id) {
            change(window);
            self.version += 1;
        }
    }

    pub(crate) fn handle_os_message(&mut self, message: &Message) -> Result<(), OsError> {
        if !may_send(&message.actor, &message.msg_type) {
            let (actor, msg_type) = (&message.actor, &message.msg_type);
            return Err(OsError::Denied(format!("{actor} can't send `{msg_type}`")));
        }
        let id = &message.window_id;
        match message.msg_type.as_str() {
            "os.open" => self.open(message)?,
            "os.close" => {
                let is_from_agent = matches!(message.actor, Actor::Agent(_));
                if is_from_agent && self.windows.find_mut(id)?.source.is_none() {
                    return Err(OsError::Denied(format!(
                        "an agent can only close the apps that it made. `{id}` may have unsaved \
                         work, so ask the person to close it"
                    )));
                }
                self.windows.close(id)?;
                self.questions.retain(|question| {
                    question.request.ticket.is_some() || question.request.window_id != *id
                });
                self.forget_window(id);
            }
            "os.focus" => self.windows.focus(id)?,
            "os.minimize" => self.windows.find_mut(id)?.minimized = true,
            "os.zoom" => self.windows.zoom(id)?,
            "os.move" => {
                self.windows.move_to(id, number(message, "x")?, number(message, "y")?)?;
            }
            "os.resize" => {
                self.windows.resize(id, number(message, "w")?, number(message, "h")?)?;
            }
            "os.theme" => {
                let theme = text(message, "id")?;
                if !self.themes.iter().any(|(id, _)| id == theme) {
                    let known: Vec<_> = self.themes.iter().map(|(id, _)| id.as_str()).collect();
                    let known = known.join(", ");
                    return Err(OsError::Invalid(format!(
                        "no theme called `{theme}`, only {known}"
                    )));
                }
                self.theme = theme.into();
            }
            "os.undo" => self.undo()?,
            "os.redo" => self.redo()?,
            "os.travel" => {
                let position = message.index("position");
                let position = position.or_else(|| message.text("arg")?.parse().ok());
                self.travel(position.ok_or_else(|| missing("position"))?)?;
            }
            "os.permit" | "os.deny" => self.answer(message)?,
            "os.accept_ghost" => {
                let hint = self.windows.find_mut(id)?.hint.take();
                let hint = hint.ok_or_else(|| OsError::Invalid("there is no hint".into()))?;
                // The person saw only the label, so the message gets an agent's rights.
                let agent = Actor::Agent("hint".into());
                let accepted = Message::new(agent, id, hint.msg_type, hint.payload);
                self.queue.push_back((accepted, Origin::Action));
            }
            "os.dismiss_ghost" => self.windows.find_mut(id)?.hint = None,
            "os.ask" => {
                let prompt = message.text("prompt").or_else(|| message.text("value"));
                let prompt = prompt.map(str::trim).filter(|prompt| !prompt.is_empty());
                let prompt = prompt.ok_or_else(|| missing("prompt"))?.to_string();
                let target = message.text("target").map(String::from);
                self.ask_agent(AgentPrompt { window_id: id.clone(), prompt, target })?;
            }
            "os.fix" => {
                let error = self.windows.find_mut(id)?.error.take();
                let error = error.ok_or_else(|| OsError::Invalid("there is no error".into()))?;
                let prompt = format!("Fix this error: {error}");
                self.ask_agent(AgentPrompt { window_id: id.clone(), prompt, target: None })?;
            }
            "os.cancel" => self.cancel_tasks(id),
            "os.dismiss_error" => self.windows.find_mut(id)?.error = None,
            other => return Err(OsError::Invalid(format!("the OS has no message `{other}`"))),
        }
        Ok(())
    }

    fn open(&mut self, message: &Message) -> Result<(), OsError> {
        let app_id = text(message, "app")?;
        let first_message = match message.payload.get("message") {
            None | Some(Value::Null) => None,
            Some(first) => {
                let msg_type = first["msg_type"].as_str().ok_or_else(|| missing("msg_type"))?;
                if msg_type.starts_with("os.") {
                    return Err(OsError::Denied("the first message must be for the app".into()));
                }
                Some((msg_type.to_string(), first["payload"].clone()))
            }
        };
        let may_reuse = message.payload["reuse"] == true;
        let window_id = match self.windows.latest_of(app_id).filter(|_| may_reuse) {
            Some(id) => {
                self.windows.focus(&id)?;
                id
            }
            None => self.open_window(app_id, self.registry.open(app_id)?, None),
        };
        if let Some((msg_type, payload)) = first_message {
            let first = Message::new(message.actor.clone(), window_id, msg_type, payload);
            self.queue.push_back((first, Origin::Action));
        }
        Ok(())
    }

    /// Puts an app in a new window and returns the window's id. An app that shows files gets
    /// `files_changed` right away, so that it can load its first folder.
    pub(crate) fn open_window(
        &mut self,
        app_id: &str,
        app: Box<dyn App>,
        source: Option<String>,
    ) -> String {
        let window = self.windows.open(app_id, app, source);
        if window.wants_files_changed() {
            self.queue.push_back((files_changed(&window.id), Origin::PartOf(None)));
        }
        window.id.clone()
    }

    /// A person answered the question on the screen. The id proves that they saw this one, and
    /// not another that took its place just before the click.
    fn answer(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "arg")?;
        let is_front = self.questions.front().is_some_and(|front| front.id.to_string() == id);
        let Some(mut question) = self.questions.pop_front_if(|_| is_front) else {
            return Err(OsError::Invalid(format!("question `{id}` is not on the screen")));
        };
        if message.msg_type == "os.permit" {
            // Now the person knows what the patched code does, so it is their own decision.
            question.request.code_was_patched = false;
            self.execute(question.request);
        } else {
            let refused = OsError::Denied("the person said no".into());
            self.report_failure(&question.request, &refused);
        }
        Ok(())
    }
}

/// A text from the payload. A widget such as `os.theme:win95` carries it as `arg`.
fn text<'a>(message: &'a Message, key: &str) -> Result<&'a str, OsError> {
    message.text(key).or_else(|| message.text("arg")).ok_or_else(|| missing(key))
}

fn number(message: &Message, key: &str) -> Result<i32, OsError> {
    let number = message.payload.get(key).and_then(Value::as_i64);
    number.and_then(|number| i32::try_from(number).ok()).ok_or_else(|| missing(key))
}

fn missing(key: &str) -> OsError {
    OsError::Invalid(format!("the message needs `{key}`"))
}

#[cfg(test)]
mod tests;

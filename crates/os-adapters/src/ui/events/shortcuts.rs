//! What each keyboard shortcut does on this screen. Which keys it has is in `os_core::shortcut`, and
//! the person can change that.

use os_core::shortcut::{ASK, OPEN};
use os_core::{Keys, Message, Run, Shortcut};
use serde_json::json;

use super::key::keys;
use super::{Controller, Key, Mods, Scene, os_message};
use crate::ui::agent_box::conversation;
use crate::ui::view_state::DESKTOP;

impl Controller {
    /// The action of these keys. While a program runs in the terminal, it gets most keys.
    pub(super) fn action_of<'s>(&self, key: Key, mods: Mods, scene: Scene<'s>) -> Option<&'s str> {
        let keys = keys(key, mods);
        let shortcut = scene.desktop.shortcuts.find(&keys)?;
        let is_free = !self.is_in_program(scene) || stays_in_program(shortcut, &keys);
        is_free.then_some(shortcut.action.as_str())
    }

    pub(super) fn act(&mut self, action: &str, mods: Mods, scene: Scene) -> Vec<Message> {
        let front = scene.desktop.focused.as_deref();
        let to_front = |msg_type: &str, payload| front.map(|id| os_message(id, msg_type, payload));
        let message = match action {
            "switch" => self.switch(false, mods, scene),
            "switch_back" => self.switch(true, mods, scene),
            "left" | "right" => to_front("os.snap", json!({ "side": action })),
            "fill" => to_front("os.zoom", json!({})),
            "minimize" => front.map(|id| self.minimize(id, scene.now_ms)),
            "close" => to_front("os.close", json!({})),
            "show_desktop" => return self.show_desktop(scene),
            "full_screen" => {
                self.view.full_screen = !self.view.full_screen;
                None
            }
            "ask" => {
                self.toggle_box(scene.desktop);
                None
            }
            "suggest" => self.suggest(scene),
            "stop_agent" => return self.stop_agent(mods, scene),
            "menu" => {
                self.open_menu_bar(scene);
                None
            }
            "shortcuts" => {
                self.view.shows_shortcuts = true;
                None
            }
            "larger" => Some(os_message(DESKTOP, "os.scale", json!({ "step": 1 }))),
            "smaller" => Some(os_message(DESKTOP, "os.scale", json!({ "step": -1 }))),
            "usual_size" => Some(os_message(DESKTOP, "os.scale", json!({ "step": 0 }))),
            // In the agent box they are about the words in it.
            "undo" | "redo" if self.undo_draft() => None,
            "undo" | "redo" => {
                self.goes_to_change = true;
                Some(os_message(DESKTOP, &format!("os.{action}"), json!({})))
            }
            own => match (own.strip_prefix(OPEN), own.strip_prefix(ASK)) {
                (Some(app), _) => {
                    let payload = json!({ "app": app, "reuse": true });
                    Some(os_message(DESKTOP, "os.open", payload))
                }
                (_, Some(request)) => self.send_saved_request(request, scene.desktop),
                _ => None,
            },
        };
        message.into_iter().collect()
    }

    /// Stops the conversation that the agent box is about, or else the only one that goes on, also
    /// when it waits for an answer. With several of them the person chooses in the Agents app.
    fn stop_agent(&mut self, mods: Mods, scene: Scene) -> Vec<Message> {
        let goes_on = |run: &&Run| run.outcome.is_open() && !run.paused && run.parent.is_none();
        let mut runs: Vec<&Run> = conversation(scene.desktop, &self.view).filter(goes_on).collect();
        if runs.is_empty() {
            runs = scene.desktop.agent.runs.iter().filter(goes_on).collect();
        }
        if runs.iter().any(|run| run.conversation != runs[0].conversation) {
            return self.act("open:agents", mods, scene);
        }
        // The newest first, so that none of them starts when the one before it stops.
        let stop = |run: &Run| os_message(DESKTOP, "os.cancel", json!({ "id": run.id }));
        runs.into_iter().rev().map(stop).collect()
    }

    /// Puts all windows away, and the next time brings back the same ones.
    fn show_desktop(&mut self, scene: Scene) -> Vec<Message> {
        let windows: Vec<&str> =
            scene.desktop.windows.iter().filter_map(|window| window.id()).collect();
        if windows.is_empty() {
            let away = std::mem::take(&mut self.put_away).into_iter();
            let is_there = |id: &String| super::switching::is_open(scene.desktop, id);
            return away
                .filter(is_there)
                .map(|id| os_message(&id, "os.focus", json!({})))
                .collect();
        }
        self.put_away = windows.iter().map(|id| id.to_string()).collect();
        windows.into_iter().map(|id| self.minimize(id, scene.now_ms)).collect()
    }
}

/// Whether SalmOS keeps the keys while a program has the keyboard. Programs use Ctrl with a letter,
/// and the F keys. Full screen is an exception, so that nobody gets caught in it.
fn stays_in_program(shortcut: &Shortcut, keys: &Keys) -> bool {
    let is_rare = keys.alt || keys.meta || keys.ctrl && (keys.shift || !keys.types_character());
    match shortcut.action.as_str() {
        "ask" | "full_screen" => true,
        // Whoever presses them in an editor means the editor.
        "undo" | "redo" | "close" => false,
        _ => is_rare,
    }
}

//! The agent box: opening and closing it, its buttons, and sending a request. The box belongs to
//! this screen. The desktop only knows the requests and their answers.

use os_core::ui::{Exchange, Outcome};
use os_core::{Desktop, Message, UiNode};
use os_look::widgets::TURNS;
use serde_json::json;

use super::{Controller, Scene, find, message_to_window, os_message};
use crate::ui::agent_box::{
    ACCEPT_SUGGESTION, ANSWER, ASK, ASK_ROW, CLOSE_ANSWER, FOUND, GROW, POINT, RESUME, RETRY, SAVE,
    SETUP, SHOW_CHANGES, STOP, SUGGESTION, UNDO, WIDGET, WINDOW, asked_about, shown,
};
use crate::ui::hit::widget_at;
use crate::ui::view_state::{Caret, DESKTOP, WidgetKey};

/// An answer without words goes away by itself.
const DONE_MS: u64 = 6000;
/// How long the turning sign stays in one place while the agent works.
const BEAT_MS: u64 = 160;
/// The page of Settings that explains how to connect an agent.
const AGENT_PAGE: usize = 1;

/// What the controller remembers about the conversation.
#[derive(Default)]
pub struct Conversation {
    /// The last request that is over. `None` before the first look at the desktop.
    finished: Option<Option<String>>,
    /// When the answer goes away.
    until_ms: Option<u64>,
    /// How many requests Up went back.
    recalled: usize,
    /// The windows that were there at the last look.
    windows: Vec<String>,
    /// The sign turns.
    is_working: bool,
}

impl Conversation {
    pub fn is_moving(&self) -> bool {
        self.until_ms.is_some() || self.is_working
    }
}

impl Controller {
    /// `Ctrl+K` and the Ask button.
    pub(super) fn toggle_box(&mut self, desktop: &Desktop) {
        if self.view.is_asking() || (self.view.agent_box.open && !self.has_input(desktop)) {
            self.close_box();
        } else {
            self.open_box(desktop);
        }
    }

    pub(super) fn open_box(&mut self, desktop: &Desktop) {
        self.close_popup();
        self.view.agent_box.open = true;
        self.talk.recalled = 0;
        if self.has_input(desktop) {
            self.focus_on(WidgetKey::box_input());
        }
    }

    /// Without an agent, the box is still good for finding things, but not on a guest's screen.
    fn has_input(&self, desktop: &Desktop) -> bool {
        desktop.agent.connected || self.view.agent_box.can_search
    }

    /// The box shows an earlier request.
    pub(super) fn is_recalling(&self) -> bool {
        self.talk.recalled > 0
    }

    /// The words stay for the next time. The front window gets the keyboard as if it was new.
    pub(super) fn close_box(&mut self) {
        let had_keyboard = self.view.is_asking();
        let it = &mut self.view.agent_box;
        (it.open, it.about_desktop, it.is_pointing, it.answer) = (false, false, false, None);
        it.is_grown = false;
        self.view.pointed = None;
        self.talk.until_ms = None;
        self.forget_found();
        if had_keyboard {
            self.view.focus = None;
            self.front = None;
        }
    }

    /// A click beside the box closes it, unless there is something in it that would be missed: words
    /// that the person wrote, or an answer that they may still read.
    pub(super) fn click_beside_box(&mut self, desktop: &Desktop) {
        let answer = shown(desktop, &self.view);
        if !self.view.agent_box.draft.trim().is_empty() || answer.is_some_and(is_worth_reading) {
            self.view.focus.take_if(|focus| focus.window == DESKTOP);
        } else {
            self.close_box();
        }
    }

    /// Escape while the box is open.
    pub(super) fn escape_box(&mut self, desktop: &Desktop) -> Option<Message> {
        if self.view.agent_box.is_pointing {
            self.view.agent_box.is_pointing = false;
            self.view.pointed = None;
            return None;
        }
        let working = desktop.agent.working().filter(|_| self.view.is_asking());
        if let Some(working) = working.filter(|_| self.view.agent_box.draft.is_empty()) {
            return Some(os_message(&working.window_id, "os.cancel", json!({})));
        }
        self.close_box();
        None
    }

    /// Backspace at the start of an empty box drops what the request is about.
    pub(super) fn drop_reference(&mut self) {
        if self.view.pointed.take().is_none() {
            self.view.agent_box.about_desktop = true;
        }
    }

    /// Up and Down in the box go through the earlier requests. Returns false when there are none in
    /// this direction.
    pub(super) fn recall(&mut self, back: bool, desktop: &Desktop) -> bool {
        let exchanges = &desktop.agent.exchanges;
        let earlier = |steps: usize| exchanges.len().checked_sub(steps).map(|at| &exchanges[at]);
        let at = self.talk.recalled;
        let is_untouched = match at {
            0 => self.view.agent_box.draft.is_empty(),
            at => earlier(at).is_some_and(|it| it.request == self.view.agent_box.draft),
        };
        let next = if back { at + 1 } else { at.saturating_sub(1) };
        if !is_untouched || next == at {
            return false;
        }
        let request = match next {
            0 => String::new(),
            next => match earlier(next) {
                Some(exchange) => exchange.request.clone(),
                None => return false,
            },
        };
        self.talk.recalled = next;
        self.view.agent_box.draft = request;
        self.view.caret = super::typing::caret_at_end();
        true
    }

    /// Enter in the box.
    pub(super) fn send_request(&mut self, desktop: &Desktop) -> Option<Message> {
        let request = self.view.agent_box.draft.trim().to_string();
        if request.is_empty() {
            return None;
        }
        if !desktop.agent.connected {
            return self.open_setup();
        }
        let window = asked_about(desktop, &self.view).and_then(UiNode::id).unwrap_or(DESKTOP);
        let mut payload = json!({ "prompt": request });
        if let Some(target) = self.view.pointed.take().filter(|key| key.window == window) {
            payload["target"] = target.widget.into();
        }
        self.view.agent_box.draft.clear();
        // A second request after an answer is a conversation.
        if self.view.agent_box.answer.take().is_some() {
            self.view.agent_box.is_grown = true;
        }
        self.view.scroll.remove(&WidgetKey::new(DESKTOP, ANSWER));
        self.view.caret = Caret::default();
        (self.talk.until_ms, self.talk.recalled, self.cleared_draft) = (None, 0, None);
        Some(os_message(window, "os.ask", payload))
    }

    /// One of the buttons in the box, or the Ask button in the taskbar.
    pub(super) fn press_in_box(&mut self, button: &str, scene: Scene) -> Option<Message> {
        let desktop = scene.desktop;
        let answer = shown(desktop, &self.view);
        match button {
            ASK => self.toggle_box(desktop),
            CLOSE_ANSWER => {
                self.view.agent_box.answer = None;
                self.talk.until_ms = None;
                if self.view.agent_box.is_grown {
                    return None;
                }
                if !self.view.is_asking() && self.view.agent_box.draft.is_empty() {
                    self.close_box();
                }
            }
            STOP => {
                let working = desktop.agent.working()?;
                return Some(os_message(&working.window_id, "os.cancel", json!({})));
            }
            RESUME => return Some(os_message(DESKTOP, "os.resume_agent", json!({}))),
            RETRY => {
                let Exchange { window_id, request, .. } = answer?;
                self.view.agent_box.answer = None;
                return Some(os_message(window_id, "os.ask", json!({ "prompt": request })));
            }
            SHOW_CHANGES => {
                let Exchange { undo_to, compare_to, .. } = answer?;
                let range = json!({ "from": (*undo_to)?, "to": (*compare_to)? });
                return Some(open_app("history", "show", range));
            }
            UNDO => {
                let position = answer?.undo_to?;
                self.press_in_box(CLOSE_ANSWER, scene);
                return Some(os_message(DESKTOP, "os.travel", json!({ "position": position })));
            }
            SAVE => {
                let Exchange { request, reply, .. } = answer?;
                self.press_in_box(CLOSE_ANSWER, scene);
                let note = json!({ "title": request, "body": reply });
                return Some(open_app("notes", "write", note));
            }
            SETUP => return self.open_setup(),
            ASK_ROW => return self.send_request(desktop),
            WINDOW => {
                let about_desktop = !self.view.agent_box.about_desktop;
                self.view.agent_box.about_desktop = about_desktop;
                self.view.pointed = None;
            }
            WIDGET => self.view.pointed = None,
            POINT => {
                self.view.agent_box.is_pointing = !self.view.agent_box.is_pointing;
                self.view.pointed = None;
            }
            GROW => {
                self.view.agent_box.is_grown = !self.view.agent_box.is_grown;
                (self.view.agent_box.answer, self.talk.until_ms) = (None, None);
                self.view.scroll.remove(&WidgetKey::new(DESKTOP, ANSWER));
                self.forget_found();
            }
            SUGGESTION => return accept_suggestion(desktop),
            other => {
                let index = other.strip_prefix(FOUND)?.strip_prefix(':')?.parse().ok()?;
                return self.open_found(index);
            }
        }
        None
    }

    fn open_setup(&mut self) -> Option<Message> {
        self.close_box();
        Some(open_app("settings", "tab", json!({ "index": AGENT_PAGE })))
    }

    /// While the person looks for something to point at, it is outlined.
    pub(super) fn point_with_mouse(&mut self, scene: Scene) {
        let widget = widget_at(scene.layout, self.mouse.0, self.mouse.1);
        self.view.pointed = widget.filter(|key| {
            !key.window.is_empty()
                && key.window != DESKTOP
                && find::node(scene.desktop, key).is_some()
        });
    }

    /// Opens the box when an answer comes, and closes it again when the answer was only "Done".
    pub(super) fn follow_conversation(&mut self, desktop: &Desktop, now_ms: u64) {
        let agent = &desktop.agent;
        let ids = || desktop.windows.iter().filter_map(UiNode::id);
        let is_new = |id| !self.talk.windows.iter().any(|known| known == id);
        // The person opened an app, so they are done here. The agent opens windows while it works.
        if self.view.agent_box.open && !self.talk.is_working && ids().any(is_new) {
            self.click_beside_box(desktop);
        }
        self.talk.windows = ids().map(String::from).collect();
        self.talk.is_working = agent.working().is_some();
        self.view.beat = agent.working().map_or(0, |_| (now_ms / BEAT_MS % u64::from(TURNS)) as u8);
        let is_over = |it: &&Exchange| !matches!(it.outcome, Outcome::Waiting | Outcome::Working);
        let finished = agent.exchanges.iter().rfind(is_over);
        let id = finished.map(|exchange| exchange.id.clone());
        let is_first_look = self.talk.finished.is_none();
        if self.talk.finished.as_ref() != Some(&id) {
            self.talk.finished = Some(id.clone());
            // The terminal shows the answers to its own questions. Only what can be undone is here too.
            let is_news =
                |it: &&Exchange| !is_first_look && (!it.shown_in_window || it.undo_to.is_some());
            if let Some(exchange) = finished.filter(is_news) {
                self.view.agent_box.open = true;
                self.view.agent_box.answer = id;
                let about = asked_about(desktop, &self.view).and_then(UiNode::id);
                if self.view.agent_box.is_grown && exchange.window_id == about.unwrap_or(DESKTOP) {
                    return;
                }
                // The answer to a request about something else.
                self.view.agent_box.is_grown = false;
                let goes_away = !is_worth_reading(exchange);
                self.talk.until_ms = goes_away.then_some(now_ms + DONE_MS);
            }
        }
        if self.talk.until_ms.is_some_and(|until| now_ms >= until) {
            self.talk.until_ms = None;
            self.view.agent_box.answer = None;
            if !self.view.is_asking() && self.view.agent_box.draft.is_empty() {
                self.close_box();
            }
        }
    }
}

/// Words and problems stay until the person closes them.
fn is_worth_reading(exchange: &Exchange) -> bool {
    !exchange.reply.is_empty() || matches!(exchange.outcome, Outcome::Failed(_))
}

/// Accepts the OS's suggestion for the front window.
fn accept_suggestion(desktop: &Desktop) -> Option<Message> {
    let window = find::front_window(desktop)?.id()?;
    Some(message_to_window(window, ACCEPT_SUGGESTION))
}

fn open_app(app: &str, msg_type: &str, payload: serde_json::Value) -> Message {
    let message = json!({ "msg_type": msg_type, "payload": payload });
    os_message(DESKTOP, "os.open", json!({ "app": app, "reuse": true, "message": message }))
}

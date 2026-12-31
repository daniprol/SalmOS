//! The agent box: opening and closing it, its buttons, and sending a request. The box belongs to
//! this screen. The desktop only knows the requests and their answers.

use os_core::{Desktop, Message, Run, tr};
use serde_json::json;

use super::news::{DONE_MS, is_worth_reading};
use super::{Controller, Scene, find, os_message};
use crate::ui::agent_box::{
    ANSWER, ASK, ASK_ROW, CLOSE_ANSWER, CONNECT, COPY_CELLS, FILE, FILES, FOUND, GO_ON, GROW, IDEA,
    IDEAS, KEEP, LEAVE_FULL_SCREEN, MAKE_APP, MAKE_SKILL, MAKING, POINT, RESUME, RETRY, SAVE,
    SEE_BUILD, SETUP, SHOW_CHANGES, SIGN_IN, STEPS, STOP, UNDO, WIDGET, WINDOW, WORK_STEPS,
    about_window, build_of, conversation_id, number_of, offers_to_go_on, shown,
};
use crate::ui::at_work::working;
use crate::ui::card::{BOX_ALLOW, BOX_ALWAYS, BOX_DENY, BOX_STOP, BOX_TRUST, asking_run};
use crate::ui::hit::widget_at;
use crate::ui::mode::{BOX_NO_YOLO, BOX_START_YOLO, BOX_UNDO_YOLO, MODE};
use crate::ui::on_copy::{COPY, DISCARD_COPY, KEEP_COPY, LOOK_AT_COPY};
use crate::ui::view_state::{Caret, DESKTOP, WidgetKey};
use crate::ui::with_other::{WITH, can_ask};

/// The page of Settings that explains how to connect an agent.
const AGENT_PAGE: usize = 2;

impl Controller {
    /// The shortcut for the agent, and the Ask button.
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
        let had_keyboard = self.is_in_box();
        let it = &mut self.view.agent_box;
        (it.open, it.about_desktop, it.is_pointing, it.answer) = (false, false, false, None);
        (it.is_grown, it.choosing, it.making, it.ideas) = (false, None, None, None);
        self.view.pointed = None;
        self.talk.until_ms = None;
        self.forget_found();
        if had_keyboard {
            self.view.focus = None;
            self.front = None;
        }
    }

    /// A click beside the box closes it, unless there is something in it that would be missed: words
    /// that the person wrote, a question, or an answer that they may still read.
    pub(super) fn click_beside_box(&mut self, desktop: &Desktop) {
        let answer = shown(desktop, &self.view);
        let is_missed = self.card.is_some() || answer.is_some_and(is_worth_reading);
        if is_missed || !self.view.agent_box.draft.trim().is_empty() {
            self.view.focus.take_if(|focus| focus.window == DESKTOP);
        } else {
            self.close_box();
        }
    }

    /// Escape while the box is open. It stops only the work that the box is about, never an agent
    /// that works on something else. A question waits then, and the taskbar says so.
    pub(super) fn escape_box(&mut self, desktop: &Desktop) -> Option<Message> {
        if self.view.agent_box.is_pointing {
            self.view.agent_box.is_pointing = false;
            self.view.pointed = None;
            return None;
        }
        if self.view.agent_box.ideas.is_some() {
            self.close_box();
            return None;
        }
        if self.view.agent_box.making.take().is_some() {
            return None;
        }
        if self.view.agent_box.choosing.take().is_some() {
            self.focus_on(WidgetKey::box_input());
            return None;
        }
        let is_untouched = self.view.agent_box.draft.is_empty() && self.card.is_none();
        let can_stop = is_untouched && self.view.is_asking();
        let about = conversation_id(desktop, &self.view);
        let working = working(desktop, about).filter(|run| can_stop && run.conversation == about);
        if let Some(working) = working {
            return Some(os_message(&working.window_id, "os.cancel", json!({})));
        }
        self.close_box();
        None
    }

    /// Backspace at the start of an empty box drops what the request is about.
    pub(super) fn drop_reference(&mut self) {
        if self.view.agent_box.making.take().is_some() {
            return;
        }
        self.view.agent_box.ideas = None;
        if self.view.pointed.take().is_none() {
            self.view.agent_box.about_desktop = true;
        }
    }

    /// Up and Down in the box go through the earlier requests. Returns false when there are none in
    /// this direction.
    pub(super) fn recall(&mut self, back: bool, desktop: &Desktop) -> bool {
        let runs = &desktop.agent.runs;
        let earlier = |steps: usize| runs.len().checked_sub(steps).map(|at| &runs[at]);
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
                Some(run) => run.request.clone(),
                None => return false,
            },
        };
        self.talk.recalled = next;
        self.view.agent_box.ideas = None;
        self.view.agent_box.draft = request;
        self.view.caret = super::typing::caret_at_end();
        true
    }

    /// Opens the box with the start of a request, for the view that is about to open in front.
    pub(super) fn ask_for_view(&mut self, desktop: &Desktop) {
        self.view.agent_box.about_desktop = false;
        self.open_box(desktop);
        if self.view.agent_box.draft.trim().is_empty() {
            self.view.agent_box.draft = format!("{} ", tr("Show this as"));
            self.view.caret = super::typing::caret_at_end();
        }
    }

    /// A request that the person saved with a shortcut goes the same way as one that they type, and
    /// is about the same window. The words that are in the box already stay there.
    pub(super) fn send_saved_request(
        &mut self,
        request: &str,
        desktop: &Desktop,
    ) -> Option<Message> {
        self.open_box(desktop);
        let draft = std::mem::replace(&mut self.view.agent_box.draft, request.into());
        let message = self.send_request(desktop);
        self.view.agent_box.draft = draft;
        self.view.caret = super::typing::caret_at_end();
        message
    }

    /// Enter in the box.
    pub(super) fn send_request(&mut self, desktop: &Desktop) -> Option<Message> {
        let request = self.view.agent_box.draft.trim().to_string();
        if request.is_empty() {
            return self.go_on(desktop);
        }
        if !can_ask(desktop, &self.view) {
            return self.open_setup();
        }
        let window = about_window(desktop, &self.view);
        let mut payload = self.request(&request, conversation_id(desktop, &self.view), desktop);
        if let Some(target) = self.view.pointed.take().filter(|key| is_in(key, window)) {
            payload["target"] = target.widget.into();
        }
        let files = std::mem::take(&mut self.view.agent_box.files);
        if !files.is_empty() {
            payload["files"] = json!(files);
        }
        self.view.agent_box.draft.clear();
        (self.view.agent_box.choosing, self.view.agent_box.ideas) = (None, None);
        // A second request after an answer is a conversation.
        if self.view.agent_box.answer.take().is_some() {
            self.view.agent_box.is_grown = true;
        }
        self.view.scroll.remove(&WidgetKey::new(DESKTOP, ANSWER));
        self.view.caret = Caret::default();
        (self.talk.until_ms, self.talk.recalled, self.cleared_draft) = (None, 0, None);
        Some(os_message(window, "os.ask", payload))
    }

    /// The row "Go on with the rest", also with Enter in the empty box.
    fn go_on(&mut self, desktop: &Desktop) -> Option<Message> {
        if !offers_to_go_on(desktop, &self.view) {
            return None;
        }
        self.talk.until_ms = None;
        self.focus_on(WidgetKey::box_input());
        Some(os_message(about_window(desktop, &self.view), "os.ask", json!({ "go_on": true })))
    }

    /// One of the buttons in the box, or the Ask button in the taskbar.
    pub(super) fn press_in_box(&mut self, button: &str, scene: Scene) -> Option<Message> {
        let desktop = scene.desktop;
        let answer = shown(desktop, &self.view);
        let about = conversation_id(desktop, &self.view);
        match button {
            ASK => self.toggle_box(desktop),
            LEAVE_FULL_SCREEN => self.view.full_screen = false,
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
                let window = &working(desktop, about)?.window_id;
                return Some(os_message(window, "os.cancel", json!({})));
            }
            STEPS => {
                let show = show_steps(answer?);
                self.close_box();
                return Some(show);
            }
            WORK_STEPS => {
                let run = working(desktop, about)?;
                return Some(build_of(run).map_or_else(|| show_steps(run), show_build));
            }
            SEE_BUILD => {
                let run = answer?;
                let show = show_build(build_of(run).or(run.build.as_deref())?);
                self.close_box();
                return Some(show);
            }
            MAKE_APP => self.start_making(answer?),
            MAKE_SKILL => return Some(self.ask_for_skill(answer?, desktop)),
            MAKING => self.view.agent_box.making = None,
            BOX_STOP => {
                let run = &asking_run(desktop, about)?.id;
                return Some(os_message(DESKTOP, "os.cancel", json!({ "id": run })));
            }
            RESUME => return Some(os_message(DESKTOP, "os.resume_agent", json!({}))),
            RETRY => return Some(self.ask_again(answer?, desktop)),
            SHOW_CHANGES => {
                let Run { id, changed, .. } = answer?;
                let (from, to) = (*changed)?;
                let range = json!({ "from": from, "to": to, "run": id });
                return Some(open_app("history", "show", range));
            }
            COPY_CELLS => {
                let run = answer?.clone();
                self.press_in_box(CLOSE_ANSWER, scene);
                let mut fill = json!(run.fill?);
                (fill["copy"], fill["instead_of"]) = (true.into(), run.id.into());
                return Some(os_message(&run.window_id, "os.fill", fill));
            }
            UNDO => {
                let run = answer?.id.clone();
                self.press_in_box(CLOSE_ANSWER, scene);
                return Some(os_message(DESKTOP, "os.undo_run", json!({ "arg": run })));
            }
            KEEP => {
                let run = answer?.id.clone();
                // Time to see that it is kept.
                self.talk.until_ms = self.talk.until_ms.map(|_| scene.now_ms + DONE_MS);
                return Some(os_message(DESKTOP, "os.keep_changes", json!({ "run": run })));
            }
            SAVE => {
                let Run { request, reply, .. } = answer?;
                self.press_in_box(CLOSE_ANSWER, scene);
                let note = json!({ "title": request, "body": reply });
                return Some(open_app("notes", "write", note));
            }
            SETUP => return self.open_setup(),
            ASK_ROW => return self.send_request(desktop),
            GO_ON => return self.go_on(desktop),
            WINDOW => {
                let about_desktop = !self.view.agent_box.about_desktop;
                self.view.agent_box.about_desktop = about_desktop;
                (self.view.pointed, self.view.agent_box.ideas) = (None, None);
            }
            WIDGET => self.view.pointed = None,
            FILES => self.view.agent_box.files.clear(),
            other if let Some(at) = number_of(FILE, other) => {
                let files = &mut self.view.agent_box.files;
                if at < files.len() {
                    files.remove(at);
                }
            }
            POINT => {
                self.view.agent_box.is_pointing = !self.view.agent_box.is_pointing;
                (self.view.pointed, self.view.agent_box.ideas) = (None, None);
            }
            IDEAS => return self.suggest(scene),
            GROW => {
                self.view.agent_box.is_grown = !self.view.agent_box.is_grown;
                (self.view.agent_box.answer, self.view.agent_box.ideas) = (None, None);
                self.talk.until_ms = None;
                self.view.scroll.remove(&WidgetKey::new(DESKTOP, ANSWER));
                self.forget_found();
            }
            BOX_DENY | BOX_ALLOW | BOX_ALWAYS | BOX_TRUST => {
                return self.answer_card(button, scene);
            }
            LOOK_AT_COPY | KEEP_COPY | DISCARD_COPY => return self.press_copy(button, scene),
            other if other.starts_with(CONNECT) => {
                let service = other.strip_prefix(CONNECT)?.strip_prefix(':')?;
                self.close_box();
                return Some(open_app("drawer", "connection", json!({ "arg": service })));
            }
            other if other.starts_with(SIGN_IN) => {
                let service = other.strip_prefix(SIGN_IN)?.strip_prefix(':')?;
                return Some(os_message(DESKTOP, "os.sign_in", json!({ "service": service })));
            }
            other if other.starts_with(COPY) => return self.press_copy(other, scene),
            other if other.starts_with(WITH) => self.choose_other(other, scene),
            // The mode button itself, and its rows such as `box.mode:auto`.
            other if other.starts_with(MODE) => return self.press_mode(other, scene),
            BOX_START_YOLO | BOX_NO_YOLO | BOX_UNDO_YOLO => return self.press_mode(button, scene),
            other => {
                if let Some(index) = number_of(IDEA, other) {
                    return self.accept_idea(index, desktop);
                }
                return self.open_found(number_of(FOUND, other)?);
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
}

/// The icons belong to the whole desktop.
fn is_in(key: &WidgetKey, window: &str) -> bool {
    key.window == window || key.window.is_empty() && window == DESKTOP
}

fn show_steps(run: &Run) -> Message {
    open_app("agents", "show", json!({ "run": run.id }))
}

fn show_build(build: &str) -> Message {
    open_app("agents", "show", json!({ "build": build }))
}

pub(super) fn open_app(app: &str, msg_type: &str, payload: serde_json::Value) -> Message {
    let message = json!({ "msg_type": msg_type, "payload": payload });
    os_message(DESKTOP, "os.open", json!({ "app": app, "reuse": true, "message": message }))
}

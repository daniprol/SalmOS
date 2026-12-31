//! Keeps the view in step with a desktop that changes under our hands: windows close, questions
//! appear, and a host far away takes a moment to agree with us.

use std::borrow::Cow;

use os_core::ui::window_button_id;
use os_core::{Desktop, UiNode};

use super::typing::caret_at_end;
use super::{Controller, PATIENCE_MS, find};
use crate::ui::card::covering;
use crate::ui::context_menu::{About, ContextMenu, mark_with};
use crate::ui::view_state::{BoxState, Caret, DESKTOP, ViewState, WidgetKey};

/// The permission question on the screen.
pub struct Question {
    pub id: String,
    pub since_ms: u64,
    /// What had the keyboard before, and gets it back.
    focus_before: Option<WidgetKey>,
}

/// A window that was let go after moving or resizing it.
pub struct Dropped {
    pub at_ms: u64,
    /// The place it still has in the desktop.
    pub from: [i32; 4],
}

impl Controller {
    /// Adapts to the latest desktop and returns it the way this person sees it: with
    /// what they typed, selected or moved but that is not in the desktop yet.
    pub fn follow<'d>(&mut self, desktop: &'d Desktop, now_ms: u64) -> Cow<'d, Desktop> {
        self.follow_device(desktop);
        self.follow_question(desktop, now_ms);
        self.follow_conversation(desktop, now_ms);
        self.follow_choice(desktop);
        self.follow_card(desktop, now_ms);
        self.follow_new_input(desktop);
        self.follow_front_window(desktop);
        let had_keyboard = self.view.focus.clone();
        self.forget_what_is_gone(desktop, now_ms);
        self.follow_feeds(desktop);
        self.follow_terminal(desktop);
        self.follow_switcher(desktop);
        self.follow_dropped_window(desktop, now_ms);
        self.follow_slider(desktop, now_ms);
        self.follow_tip(now_ms);
        self.follow_outlined(desktop, now_ms);
        let desktop = self.with_typed_text(desktop, now_ms);
        self.follow_text(&desktop);
        let desktop = self.with_typed_lines(desktop, now_ms);
        self.follow_documents(&desktop, had_keyboard.as_ref());
        let desktop = self.with_chosen_rows(desktop, now_ms);
        let desktop = self.with_moved_icon(desktop, now_ms);
        self.follow_carried(&desktop);
        desktop
    }

    /// The person looks at the desktop of another computer now, or came back. Nothing that they began to type for
    /// one of them may go to the other.
    fn follow_device(&mut self, desktop: &Desktop) {
        if self.device == desktop.device {
            return;
        }
        let ViewState { full_screen, clock, today, agent_box, .. } = std::mem::take(&mut self.view);
        let agent_box = BoxState { can_search: agent_box.can_search, ..BoxState::default() };
        *self = Controller {
            view: ViewState { full_screen, clock, today, agent_box, ..ViewState::default() },
            device: desktop.device.clone(),
            mouse: self.mouse,
            clipboard: std::mem::take(&mut self.clipboard),
            ..Controller::default()
        };
    }

    /// A question that covers the desktop interrupts everything. Afterwards the keyboard goes back to where it was.
    fn follow_question(&mut self, desktop: &Desktop, now_ms: u64) {
        let id = covering(desktop).and_then(UiNode::id);
        if id == self.question.as_ref().map(|question| question.id.as_str()) {
            return;
        }
        let focus_before = match self.question.take() {
            Some(answered) => answered.focus_before,
            None => self.view.focus.take(),
        };
        let Some(id) = id else {
            self.view.focus = focus_before;
            return;
        };
        self.question = Some(Question { id: id.into(), since_ms: now_ms, focus_before });
        self.view.focus = None;
        self.view.pressed = None;
        (self.view.dragging, self.view.carried) = (None, None);
        self.press = None;
        (self.view.switcher, self.view.recording) = (None, None);
        self.view.shows_shortcuts = false;
        self.close_popup();
    }

    /// A window that comes to the front gets the keyboard, where a person most likely wants to
    /// write: in a document, in the first empty input, at the start of the text editor, or in the first input. A feed
    /// comes before all inputs but an editor. Not while the person writes to the agent.
    fn follow_front_window(&mut self, desktop: &Desktop) {
        if self.question.is_some() || self.view.is_asking() || self.front == desktop.focused {
            return;
        }
        self.front = desktop.focused.clone();
        let Some(window) = find::front_window(desktop) else { return };
        let id = window.id().unwrap_or_default();
        let is_in_use = |key: &Option<WidgetKey>| key.as_ref().is_some_and(|key| key.window == id);
        if is_in_use(&self.view.focus) {
            return;
        }
        if let Some(document) = find::document(window) {
            self.view.focus = Some(WidgetKey::new(id, document));
            return;
        }
        let empty = find::input_where(window, &|value, _| value.is_empty());
        let editor = || find::input_where(window, &|_, rows| rows > 1);
        let input = match find::feed(window) {
            Some(feed) => editor().or(Some(feed)),
            None => empty.or_else(editor).or_else(|| find::input_where(window, &|_, _| true)),
        };
        self.view.focus = input.map(|input| WidgetKey::new(id, input));
        self.view.caret = if input == editor() { Caret::default() } else { caret_at_end() };
        if self.view.focus.as_ref().is_some_and(|key| find::selects_all(desktop, key)) {
            self.offer_all();
        }
    }

    /// An input for a new name, which appears in the window in front, gets the keyboard. Not while the
    /// person writes somewhere else.
    fn follow_new_input(&mut self, desktop: &Desktop) {
        let front = find::front_window(desktop);
        let input = front.and_then(find::input_to_replace).map(String::from);
        let is_new = input.is_some() && input != self.offered && self.front == desktop.focused;
        self.offered = input.clone();
        let is_free = self.question.is_none() && !self.view.is_asking();
        if is_new
            && is_free
            && self.focused_field(desktop).is_none()
            && let (Some(window), Some(input)) = (&desktop.focused, input)
        {
            self.view.focus = Some(WidgetKey::new(window, input));
            self.offer_all();
        }
    }

    fn forget_what_is_gone(&mut self, desktop: &Desktop, now_ms: u64) {
        let question = self.question.as_ref().map(|question| question.id.as_str());
        let view = &mut self.view;
        for key in [
            &mut view.focus,
            &mut view.hovered,
            &mut view.pressed,
            &mut view.open,
            &mut view.pointed,
            &mut view.recording,
        ] {
            key.take_if(|key| {
                question != Some(&key.window)
                    && key.window != DESKTOP
                    && find::node(desktop, key).is_none()
            });
        }
        // A window that was just minimized may still be in the desktop for a moment.
        self.minimized.retain(|id, since_ms| {
            find::window(desktop, id).is_none() || now_ms < *since_ms + PATIENCE_MS
        });
        let is_open = |id: &str| {
            ["", DESKTOP].contains(&id)
                || find::window(desktop, id).is_some()
                || self.minimized.contains_key(id)
        };
        view.scroll.retain(|key, _| question == Some(&key.window) || is_open(&key.window));
        view.panes.retain(|key, _| is_open(&key.window));
        view.feeds.retain(|key, _| is_open(&key.window));
        view.documents.retain(|key, _| is_open(&key.window));
        self.seen_feeds.retain(|key, _| view.feeds.contains_key(key));
        view.dragging.take_if(|(window, _)| !is_open(window));
        view.context.take_if(|menu| !is_there(menu, desktop, view.agent_box.open));
    }

    /// The window stays where it was let go until the desktop moves it there.
    fn follow_dropped_window(&mut self, desktop: &Desktop, now_ms: u64) {
        let Some(dropped) = &self.dropped else { return };
        let window = self.view.dragging.as_ref().and_then(|(id, _)| find::window(desktop, id));
        let is_waiting = window.is_some_and(|window| place(window) == dropped.from)
            && now_ms < dropped.at_ms + PATIENCE_MS;
        if !is_waiting {
            self.dropped = None;
            self.view.dragging = None;
        }
    }
}

/// Whether there is still something that a menu can be about.
fn is_there(menu: &ContextMenu, desktop: &Desktop, has_box: bool) -> bool {
    match &menu.about {
        About::Mark { .. } => menu.mark.is_some_and(|id| mark_with(desktop, id).is_some()),
        About::Widget(key) | About::Place(key) if key.window == DESKTOP => has_box,
        About::Widget(key) => find::node(desktop, key).is_some(),
        About::Place(key) => {
            let has_window = key.window.is_empty() || find::window(desktop, &key.window).is_some();
            has_window && (key.widget.is_empty() || find::node(desktop, key).is_some())
        }
        About::Window { id, .. } => {
            let button = WidgetKey::new("", window_button_id(id));
            find::window(desktop, id).is_some() || find::node(desktop, &button).is_some()
        }
    }
}

/// Where the desktop says that a window is.
pub fn place(window: &UiNode) -> [i32; 4] {
    match window {
        UiNode::Window { x, y, w, h, .. } => [*x, *y, *w, *h],
        _ => [0; 4],
    }
}

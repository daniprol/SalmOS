//! Decides where a key goes: to the question, the open menu, a shortcut, a text or a widget.

use os_core::{Interaction, Message, UiNode};

use super::answering::answer_message;
use super::{Controller, Key, Mods, Scene, find, message};
use crate::ui::layout::{ALLOW, ALWAYS, DENY, Placed, Popup};
use crate::ui::view_state::WidgetKey;

/// A question ignores answers for this long, so that nobody answers one that they had no time
/// to see: they were typing, or clicking on what was there before.
pub(super) const TIME_TO_READ_MS: u64 = 400;

impl Controller {
    pub(super) fn key(&mut self, key: Key, mods: Mods, scene: Scene) -> Vec<Message> {
        if let Some(messages) = self.record(key, mods, scene) {
            return messages;
        }
        let action = self.action_of(key, mods, scene);
        // Nothing keeps a person in full screen, not even a question that they can't answer.
        if self.view.full_screen && action == Some("full_screen") {
            return self.act("full_screen", mods, scene);
        }
        if self.question.is_some() {
            return self.question_key(key, scene).into_iter().collect();
        }
        if self.view.switcher.is_some() {
            return self.switcher_key(key, mods, scene);
        }
        if self.view.shows_shortcuts {
            self.view.shows_shortcuts = action.is_none() && key != Key::Escape;
            if action.is_none_or(|action| action == "shortcuts") {
                return Vec::new();
            }
        }
        if self.view.open.is_some() {
            if action.is_none() {
                return self.popup_key(key, scene).into_iter().collect();
            }
            self.close_popup();
        }
        if let Some(action) = action {
            return self.act(action, mods, scene);
        }
        if let Some(messages) = self.program_key(key, mods, scene) {
            return messages;
        }
        if let Some(messages) = self.picture_key(key, mods, scene) {
            return messages;
        }
        if let Some(messages) = self.terminal_key(key, mods, scene) {
            return messages;
        }
        if let Some(messages) = self.conversation_key(key, mods, scene) {
            return messages;
        }
        if self.move_in_choice(key, scene) {
            return Vec::new();
        }
        if let Some(messages) = self.text_key(key, mods, scene) {
            return messages;
        }
        if let Some(messages) = self.feed_key(key, mods, scene) {
            return messages;
        }
        let message = match key {
            Key::Tab => self.tab(mods.shift, scene),
            Key::Escape => self.escape(scene),
            Key::Backspace => self.press_back(scene),
            _ => self.widget_key(key, scene),
        };
        message.into_iter().collect()
    }

    /// Characters go to the focused text. The space bar also uses the focused widget.
    pub(super) fn text(&mut self, text: &str, scene: Scene) -> Vec<Message> {
        let is_space = text == " ";
        if let Some(messages) = self.record_text(text, scene) {
            return messages;
        }
        if self.view.switcher.is_some() || self.view.shows_shortcuts {
            return Vec::new();
        }
        if self.question.is_some() || self.view.open.is_some() {
            return if is_space {
                self.key(Key::Enter, Mods::default(), scene)
            } else {
                Vec::new()
            };
        }
        if let Some(messages) = self.text_for_program(text, scene) {
            return messages;
        }
        if let Some(messages) = self.text_for_picture(text, scene) {
            return messages;
        }
        if let Some(messages) = self.insert_text(text, scene) {
            return messages;
        }
        if !is_space && self.is_in_box() {
            self.focus_on(WidgetKey::box_input());
            return self.insert_text(text, scene).unwrap_or_default();
        }
        if let Some(messages) = self.text_for_feed(text, scene) {
            return messages;
        }
        if !is_space {
            return self.stray_text(text, scene);
        }
        let focus = self.view.focus.clone();
        focus.and_then(|key| self.activate(&key, scene)).into_iter().collect()
    }

    /// The keyboard is on Deny until the person moves it.
    fn question_key(&mut self, key: Key, scene: Scene) -> Option<Message> {
        let question = self.question.as_ref()?.id.clone();
        let has_lasting = scene.layout.find(&question, ALWAYS).is_some();
        let answers = if has_lasting { &[DENY, ALLOW, ALWAYS][..] } else { &[DENY, ALLOW] };
        let is_focused = |answer: &&str| self.view.is_focused(&question, answer);
        let at = answers.iter().position(is_focused).unwrap_or(0);
        let next = match key {
            Key::Tab | Key::Right | Key::Down => (at + 1) % answers.len(),
            Key::Left | Key::Up => (at + answers.len() - 1) % answers.len(),
            Key::Enter => return self.answer(answers[at], scene),
            Key::Escape => return self.answer(DENY, scene),
            _ => return None,
        };
        self.view.focus = Some(WidgetKey::new(question, answers[next]));
        None
    }

    /// Answers the question on the screen, unless it has only just appeared.
    pub(super) fn answer(&self, answer: &str, scene: Scene) -> Option<Message> {
        let question = self.question.as_ref().filter(|_| self.can_answer(scene))?;
        Some(answer_message(&question.id, answer))
    }

    /// Never on a guest's screen, where the question has no id.
    pub(super) fn can_answer(&self, scene: Scene) -> bool {
        self.question.as_ref().is_some_and(|question| {
            !question.id.is_empty() && scene.now_ms >= question.since_ms + TIME_TO_READ_MS
        })
    }

    // Menus

    pub(super) fn open_menu_bar(&mut self, scene: Scene) {
        let menus = scene.layout.bar.iter().filter(|placed| is_menu(placed));
        if let Some(first) = menus.map(find::placed_key).next() {
            self.view.open = Some(first);
            self.view.popup_item = Some(0);
        }
    }

    /// An item of the open menu or select was chosen.
    pub(super) fn choose(&mut self, popup: &Popup, index: usize, scene: Scene) -> Option<Message> {
        popup.items.get(index)?;
        Some(message(scene.desktop, &popup.owner, Interaction::Pick(index)))
    }

    fn popup_key(&mut self, key: Key, scene: Scene) -> Option<Message> {
        let Some(popup) = &scene.layout.popup else {
            self.close_popup();
            return None;
        };
        match key {
            Key::Up | Key::Down => {
                self.view.popup_item = next_item(popup, key == Key::Down);
            }
            Key::Left | Key::Right => {
                let boxes = scene.layout.all().filter(|placed| placed.window == popup.owner.window);
                let menus: Vec<_> =
                    boxes.filter(|placed| is_menu(placed)).map(find::placed_key).collect();
                if let Some(at) = menus.iter().position(|menu| *menu == popup.owner) {
                    let step = if key == Key::Right { 1 } else { menus.len() - 1 };
                    self.view.open = Some(menus[(at + step) % menus.len()].clone());
                    self.view.popup_item = Some(0);
                }
            }
            Key::Enter => {
                self.close_popup();
                return self.choose(popup, popup.highlighted?, scene);
            }
            Key::Escape | Key::Tab => self.close_popup(),
            _ => {}
        }
        None
    }
}

/// The item above or below the highlighted one. It goes around, and jumps over dividing lines.
fn next_item(popup: &Popup, down: bool) -> Option<usize> {
    let count = popup.items.len();
    let step = if down { 1 } else { count.saturating_sub(1) };
    let mut at = popup.highlighted.unwrap_or(if down { count.saturating_sub(1) } else { 0 });
    for _ in 0..count {
        at = (at + step) % count;
        if !popup.items[at].is_divider() {
            return Some(at);
        }
    }
    None
}

fn is_menu(placed: &Placed) -> bool {
    matches!(&*placed.node, UiNode::Menu { .. })
}

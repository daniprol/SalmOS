//! The keyboard and the mouse in a terminal. The typing itself is in [`super::typing`], like for
//! every other text. Here is what only a terminal does: earlier commands, Ctrl+C, Ctrl+L, scrolling
//! with the keys, and selecting the output.

use os_core::{Desktop, Interaction, Message, UiNode};

use super::mouse::Grab;
use super::typing::caret_at_end;
use super::{Controller, Key, Mods, Scene, find, message};
use crate::ui::layout::{Parts, TerminalPart};
use crate::ui::view_state::{Caret, Selected, WidgetKey};

impl Controller {
    /// Handles the keys that mean something else than in an input. `None` for all others.
    pub(super) fn terminal_key(
        &mut self,
        key: Key,
        mods: Mods,
        scene: Scene,
    ) -> Option<Vec<Message>> {
        let terminal = self.view.focus.clone()?;
        let part = part_of(scene, &terminal)?;
        let has_selection = !part.selection.is_empty();
        let press = match key {
            Key::Char('c') if mods.ctrl && (has_selection || mods.shift) => {
                if has_selection {
                    self.clipboard = part.text[part.selection.clone()].to_string();
                }
                if !mods.shift {
                    self.deselect();
                }
                return Some(Vec::new());
            }
            Key::Char('c') if mods.ctrl => "stop",
            Key::Char('l') if mods.ctrl => "clear",
            Key::Up => "up",
            Key::Down => "down",
            Key::PageUp | Key::PageDown => {
                let area = part.scroll.as_ref()?;
                let page = (part.shown.len() as i32 - 1).max(1) * part.line_h;
                let by = if key == Key::PageUp { -page } else { page };
                self.scroll_to(terminal, area.offset + by, scene);
                return Some(Vec::new());
            }
            Key::Escape if has_selection => {
                self.deselect();
                return Some(Vec::new());
            }
            Key::Enter => {
                self.show_line(&terminal);
                self.view.caret = caret_at_end();
                return None;
            }
            _ => return None,
        };
        self.show_line(&terminal);
        self.view.caret = caret_at_end();
        Some(vec![message(scene.desktop, &terminal, Interaction::Key(press))])
    }

    /// Whoever types wants to see it, also after reading what is above.
    pub(super) fn show_line(&mut self, terminal: &WidgetKey) {
        self.view.scroll.remove(terminal);
        self.view.selected = None;
    }

    fn deselect(&mut self) {
        self.view.selected = None;
        let caret = &mut self.view.caret;
        caret.anchor = caret.position;
    }

    /// A click in what is typed moves the caret. Everywhere else it only starts a selection.
    pub(super) fn press_in_terminal(
        &mut self,
        key: WidgetKey,
        at: usize,
        is_double: bool,
        mods: Mods,
        scene: Scene,
    ) {
        let Some(part) = part_of(scene, &key) else { return };
        if self.view.focus.as_ref() != Some(&key) {
            self.focus_on(key.clone());
        }
        let before = self.view.selected.take().filter(|it| mods.shift && it.key == key);
        let (from, to) = match before {
            Some(before) => (before.from, at),
            None if is_double => {
                let word = part.word_at(at);
                (word.start, word.end)
            }
            None => (at, at),
        };
        self.select(key.clone(), part, from, to);
        self.hold(Grab::Text(key));
    }

    /// The mouse moved to this place of the text while it was held down.
    pub(super) fn select_up_to(&mut self, part: &TerminalPart, at: usize) {
        if let Some(Selected { key, from, .. }) = self.view.selected.take() {
            self.select(key, part, from, at);
        }
    }

    fn select(&mut self, key: WidgetKey, part: &TerminalPart, from: usize, to: usize) {
        let in_typed = |at: usize| {
            let before = part.text.get(part.typed_at..at)?;
            Some(before.chars().count())
        };
        let scrolled_away = self.view.caret.scrolled_away;
        match (in_typed(from), in_typed(to)) {
            (Some(anchor), Some(position)) => {
                self.view.caret = Caret { position, anchor, scrolled_away };
            }
            _ => self.view.caret.anchor = self.view.caret.position,
        }
        self.view.selected = Some(Selected { key, from, to });
    }

    /// The terminal of the front window, or the line below its conversation, takes the keyboard whenever nothing else has it: when its
    /// window comes to the front, and after the agent box or a menu.
    pub(super) fn follow_terminal(&mut self, desktop: &Desktop) {
        let is_busy = self.question.is_some() || self.view.agent_box.open;
        if is_busy || self.view.focus.is_some() {
            return;
        }
        let Some(front) = find::front_window(desktop) else { return };
        let line = find::terminal(front).or_else(|| find::conversation_line(front));
        if let (Some(window), Some(line)) = (front.id(), line) {
            self.focus_on(WidgetKey::new(window, line));
        }
    }
}

pub(super) fn part_of<'s>(scene: Scene<'s>, key: &WidgetKey) -> Option<&'s TerminalPart> {
    match &find::placed(scene.layout, key)?.parts {
        Parts::Terminal(part) => Some(part),
        _ => None,
    }
}

/// Whether Enter takes the line away. While a command runs, the next one waits.
pub(super) fn takes_line(node: Option<&UiNode>) -> bool {
    matches!(
        node,
        Some(UiNode::Terminal { busy: false, .. } | UiNode::Input { keys: true, .. })
    )
}

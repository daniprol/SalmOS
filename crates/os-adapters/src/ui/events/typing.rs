//! Typing in inputs, in terminals and in the agent box.
//!
//! What a person types shows at once, and every change is sent to the app. The app may be on
//! another computer, so its answer can arrive after the next letters. Until it has caught up,
//! [`Typed`] keeps the text on this screen, and nothing that was typed gets lost.

use std::borrow::Cow;

use os_core::{Desktop, Edit, Interaction, Message, UiNode, WAS};
use serde_json::Value;

use super::terminal::takes_line;
use super::text::TextEdit;
use super::{Controller, Key, Mods, PATIENCE_MS, Scene, find, message};
use crate::ui::layout::{Parts, TextArea};
use crate::ui::view_state::{Caret, WidgetKey};

/// The text of an input that is ahead of the desktop.
pub struct Typed {
    key: WidgetKey,
    text: String,
    /// The value that the desktop had when we last looked.
    seen: String,
    /// The values that we sent and that did not come back yet, oldest first.
    waiting: Vec<String>,
    at_ms: u64,
}

/// The focused input or terminal, or the one in the agent box.
pub struct Field {
    key: WidgetKey,
    text: String,
    kind: FieldKind,
}

#[derive(PartialEq, Clone, Copy)]
enum FieldKind {
    Line,
    Editor,
    Terminal,
    AgentBox,
    /// A cell of a table. The document gets the text when the person leaves the cell.
    Cell,
    /// For a key. Nobody hears about the text before Enter.
    Secret,
}

impl Field {
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Positions after the end mean the end.
pub fn caret_at_end() -> Caret {
    Caret { position: usize::MAX, anchor: usize::MAX, scrolled_away: false }
}

impl Controller {
    /// Puts text that is not in the desktop yet into a copy of it. When the app changed the text
    /// to something that we did not send, or takes too long, the app is right.
    pub(super) fn with_typed_text<'d>(
        &mut self,
        desktop: &'d Desktop,
        now_ms: u64,
    ) -> Cow<'d, Desktop> {
        if let Some(shown) = self.with_stars(desktop) {
            return Cow::Owned(shown);
        }
        let Some(typed) = &mut self.typed else { return Cow::Borrowed(desktop) };
        let value = match find::node(desktop, &typed.key) {
            Some(UiNode::Input { value, .. } | UiNode::Terminal { value, .. })
                if now_ms < typed.at_ms + PATIENCE_MS =>
            {
                value
            }
            _ => {
                self.typed = None;
                return Cow::Borrowed(desktop);
            }
        };
        if *value != typed.seen {
            typed.seen = value.clone();
            match typed.waiting.iter().position(|sent| sent == value) {
                Some(index) => drop(typed.waiting.drain(..=index)),
                None => typed.waiting.clear(),
            }
        }
        if typed.waiting.is_empty() {
            self.typed = None;
            return Cow::Borrowed(desktop);
        }
        let mut mine = desktop.clone();
        let windows = mine.windows.iter_mut();
        for window in windows.filter(|window| window.id() == Some(&typed.key.window)) {
            if let Some(value) = find::input_value(window, &typed.key.widget) {
                *value = typed.text.clone();
            }
        }
        Cow::Owned(mine)
    }

    /// When somebody else types in the text with the focus, the caret stays at its letter.
    pub(super) fn follow_text(&mut self, desktop: &Desktop) {
        let shown = self.view.focus.as_ref().and_then(|key| match find::node(desktop, key)? {
            UiNode::Input { value, secret: false, .. } => Some((key.clone(), value.clone())),
            _ => None,
        });
        if let (Some((key, new)), Some((key_before, old))) = (&shown, &self.followed)
            && key == key_before
            && old != new
        {
            let edit = Edit::between(old, new);
            let caret = &mut self.view.caret;
            caret.position = edit.moved_caret(caret.position);
            caret.anchor = edit.moved_caret(caret.anchor);
        }
        self.followed = shown;
    }

    /// Selects all of the text with the focus, so that the next letter replaces it.
    pub(super) fn offer_all(&mut self) {
        self.view.caret = Caret { anchor: 0, ..caret_at_end() };
        self.offers_all = true;
    }

    /// Where typing goes now. `None` when something else than a text has the focus.
    pub(super) fn focused_field(&self, desktop: &Desktop) -> Option<Field> {
        let key = self.view.focus.clone()?;
        if key == WidgetKey::box_input() {
            let text = self.view.agent_box.draft.clone();
            return Some(Field { key, text, kind: FieldKind::AgentBox });
        }
        if let Some(cell) = self.view.cell.as_ref().filter(|cell| cell.key == key) {
            let text = cell.text.clone();
            return Some(Field { key, text, kind: FieldKind::Cell });
        }
        let (value, kind) = match find::node(desktop, &key)? {
            UiNode::Input { secret: true, .. } => {
                let text = self.secret_in(&key);
                return Some(Field { key, text, kind: FieldKind::Secret });
            }
            UiNode::Input { value, rows: 0..=1, .. } => (value, FieldKind::Line),
            UiNode::Input { value, .. } => (value, FieldKind::Editor),
            UiNode::Terminal { id, value, .. } if *id == key.widget => (value, FieldKind::Terminal),
            _ => return None,
        };
        let typed = self.typed.as_ref().filter(|typed| typed.key == key);
        let text = typed.map_or(value, |typed| &typed.text).clone();
        Some(Field { key, text, kind })
    }

    /// Handles the keys that mean something in a text. `None` for all others.
    pub(super) fn text_key(&mut self, key: Key, mods: Mods, scene: Scene) -> Option<Vec<Message>> {
        let field = self.focused_field(scene.desktop)?;
        let mut edit = TextEdit::new(&field.text, self.view.caret);
        let by_word = mods.ctrl || mods.alt;
        let selection = edit.selection();
        match key {
            Key::Enter if field.kind == FieldKind::Editor && !mods.ctrl => edit.insert("\n"),
            Key::Enter if field.kind == FieldKind::AgentBox && mods.shift => edit.insert("\n"),
            Key::Enter if field.kind == FieldKind::AgentBox => {
                if let Some(order) = self.order_app(scene.desktop) {
                    return Some(vec![order]);
                }
                let idea = self.picked_idea(scene.desktop).filter(|_| !mods.ctrl);
                if let Some(index) = idea {
                    return Some(self.accept_idea(index, scene.desktop).into_iter().collect());
                }
                let picked = self.view.agent_box.picked.filter(|_| !mods.ctrl);
                if let Some(index) = picked {
                    return Some(self.open_found(index).into_iter().collect());
                }
                return Some(self.send_request(scene.desktop).into_iter().collect());
            }
            Key::Enter if field.kind == FieldKind::Secret && field.text.is_empty() => {
                return Some(Vec::new());
            }
            Key::Enter => {
                self.secret = None;
                let submit = Interaction::Submit(field.text.clone());
                let mut submit = message(scene.desktop, &field.key, submit);
                self.add_size(&mut submit, &field.key, scene);
                if find::selects_all(scene.desktop, &field.key) {
                    self.offer_all();
                }
                if !field.text.is_empty() && takes_line(find::node(scene.desktop, &field.key)) {
                    // The next letter starts a new line, also before the host has taken this one.
                    self.get_ahead(field, String::new(), scene.now_ms);
                }
                return Some(vec![submit]);
            }
            Key::Up | Key::Down
                if field.kind == FieldKind::AgentBox
                    && (self.move_in_ideas(key, scene.desktop) || self.move_pick(key)) =>
            {
                return Some(Vec::new());
            }
            Key::Up | Key::Down
                if field.kind == FieldKind::AgentBox
                    && self.recall(key == Key::Up, scene.desktop) =>
            {
                return Some(Vec::new());
            }
            Key::Backspace if field.kind == FieldKind::AgentBox && field.text.is_empty() => {
                self.drop_reference();
                return Some(Vec::new());
            }
            Key::Backspace => edit.delete_to(edit.left(by_word)),
            Key::Delete => edit.delete_to(edit.right(by_word)),
            Key::Left | Key::Right if !selection.is_empty() && !mods.shift && !by_word => {
                let end = if key == Key::Left { selection.start } else { selection.end };
                edit.move_to(end, false);
            }
            Key::Left => edit.move_to(edit.left(by_word), mods.shift),
            Key::Right => edit.move_to(edit.right(by_word), mods.shift),
            Key::Home if mods.ctrl || is_one_line(field.kind) => edit.move_to(0, mods.shift),
            Key::End if mods.ctrl || is_one_line(field.kind) => {
                edit.move_to(edit.len(), mods.shift)
            }
            Key::Home | Key::End => {
                let line = line_around(scene, &field.key)?;
                edit.move_to(if key == Key::Home { line.0 } else { line.1 }, mods.shift);
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown if field.kind != FieldKind::Line => {
                edit.move_to(self.position_above_or_below(key, scene, &field.key)?, mods.shift);
            }
            Key::Char('a') if mods.ctrl => edit.select(0..edit.len()),
            Key::Char('c') if mods.ctrl => {
                self.copy(&edit);
                return Some(Vec::new());
            }
            Key::Char('x') if mods.ctrl => {
                self.copy(&edit);
                edit.delete_to(selection.end);
            }
            Key::Char('v') if mods.ctrl => edit.insert(&typeable(&self.clipboard, field.kind)),
            _ => return None,
        }
        Some(self.keep(field, edit, scene))
    }

    /// Typed characters in the focused field. `None` when there is none.
    pub(super) fn insert_text(&mut self, text: &str, scene: Scene) -> Option<Vec<Message>> {
        let field = self.focused_field(scene.desktop)?;
        let mut edit = TextEdit::new(&field.text, self.view.caret);
        let text = typeable(text, field.kind);
        if !text.is_empty() {
            edit.insert(&text);
        }
        Some(self.keep(field, edit, scene))
    }

    pub(super) fn select_word(&mut self, scene: Scene) {
        let Some(field) = self.focused_field(scene.desktop) else { return };
        let mut edit = TextEdit::new(&field.text, self.view.caret);
        edit.select(edit.word_around(self.view.caret.position));
        self.view.caret = edit.caret();
    }

    /// Undo in a cell of a table brings back what the cell says. In the agent box it is about the words there,
    /// not about the desktop: it clears them, and once more brings them back. Returns false when there is nothing to clear or bring back.
    pub(super) fn undo_draft(&mut self) -> bool {
        if !self.view.is_asking() {
            return self.view.cell.take().is_some();
        }
        self.view.agent_box.ideas = None;
        let draft = &mut self.view.agent_box.draft;
        if draft.is_empty() {
            let Some(cleared) = self.cleared_draft.take() else { return false };
            *draft = cleared;
        } else {
            self.cleared_draft = Some(std::mem::take(draft));
        }
        self.view.caret = caret_at_end();
        true
    }

    fn copy(&mut self, edit: &TextEdit) {
        if !edit.selection().is_empty() && self.secret.is_none() {
            self.clipboard = edit.selected_text();
        }
    }

    /// Keeps the result of an edit. A changed input tells its app. What is in the agent box
    /// is nobody's business until Enter.
    fn keep(&mut self, field: Field, edit: TextEdit, scene: Scene) -> Vec<Message> {
        self.view.caret = edit.caret();
        if field.kind == FieldKind::Terminal {
            self.show_line(&field.key);
        }
        let text = edit.text();
        if text == field.text {
            return Vec::new();
        }
        if field.kind == FieldKind::Secret {
            self.secret = Some((field.key, text));
            return Vec::new();
        }
        if field.kind == FieldKind::Cell {
            if let Some(cell) = &mut self.view.cell {
                cell.text = text;
            }
            return Vec::new();
        }
        if field.kind == FieldKind::AgentBox {
            self.view.agent_box.draft = text;
            (self.view.agent_box.choosing, self.view.agent_box.ideas) = (None, None);
            self.cleared_draft = None;
            return Vec::new();
        }
        let mut changed = message(scene.desktop, &field.key, Interaction::Type(text.clone()));
        // Somebody else may be typing there too.
        changed.payload[WAS] = Value::from(field.text.clone());
        self.get_ahead(field, text, scene.now_ms);
        vec![changed]
    }

    /// Shows a new text in an input before the desktop has it.
    fn get_ahead(&mut self, field: Field, text: String, now_ms: u64) {
        let key = field.key;
        let typed = self.typed.take().filter(|typed| typed.key == key);
        let mut typed = typed.unwrap_or_else(|| Typed {
            key: key.clone(),
            text: String::new(),
            seen: field.text,
            waiting: Vec::new(),
            at_ms: 0,
        });
        self.followed = Some((key, text.clone()));
        typed.text = text.clone();
        typed.waiting.push(text);
        typed.at_ms = now_ms;
        self.typed = Some(typed);
    }

    /// Moves by one line or by one page. The caret stays in its column, also after passing a
    /// short line.
    fn position_above_or_below(
        &mut self,
        key: Key,
        scene: Scene,
        field: &WidgetKey,
    ) -> Option<usize> {
        let area = text_area(scene, field)?;
        let caret = area.caret?;
        let page = (area.view.h / area.line_h).max(1);
        let lines = match key {
            Key::Up => -1,
            Key::Down => 1,
            Key::PageUp => -page,
            _ => page,
        };
        let x = *self.column_x.get_or_insert(caret.x);
        Some(area.position_at(x, caret.y + area.line_h / 2 + lines * area.line_h))
    }
}

/// Whether nothing knows where its lines are on the screen.
fn is_one_line(kind: FieldKind) -> bool {
    matches!(kind, FieldKind::Terminal | FieldKind::Cell)
}

/// Without control characters, and in one line where there is only one. In a terminal, several
/// lines stay several lines, and wait for Enter like everything else.
fn typeable(text: &str, kind: FieldKind) -> String {
    let text = text.replace("\r\n", "\n");
    let text = match kind {
        FieldKind::Line => text.replace('\n', " "),
        FieldKind::Terminal => text.trim_end_matches('\n').replace('\t', "    "),
        FieldKind::Editor | FieldKind::AgentBox | FieldKind::Cell => text,
        // A star has the length of such a letter, so the caret is right. Keys have no others.
        FieldKind::Secret => text.chars().filter(char::is_ascii_graphic).collect(),
    };
    text.chars().filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\t')).collect()
}

fn text_area<'s>(scene: Scene<'s>, key: &WidgetKey) -> Option<&'s TextArea> {
    match &find::placed(scene.layout, key)?.parts {
        Parts::TextArea(area) => Some(area),
        _ => None,
    }
}

/// The positions where the caret's line starts and ends, as it is wrapped on the screen.
fn line_around(scene: Scene, key: &WidgetKey) -> Option<(usize, usize)> {
    let area = text_area(scene, key)?;
    let middle = area.caret?.y + area.line_h / 2;
    let start = area.position_at(i32::MIN, middle);
    Some((start, area.position_at(i32::MAX, middle)))
}

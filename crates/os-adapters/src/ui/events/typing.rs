//! Typing in inputs and in the magic bar.
//!
//! What a person types shows at once, and every change is sent to the app. The app may be on
//! another computer, so its answer can arrive after the next letters. Until it has caught up,
//! [`Typed`] keeps the text on this screen, and nothing that was typed gets lost.

use std::borrow::Cow;

use os_core::{Desktop, Interaction, Message, UiNode};
use serde_json::json;

use super::text::TextEdit;
use super::{Controller, Key, Mods, PATIENCE_MS, Scene, find, message, os_message};
use crate::ui::layout::{Parts, TextArea};
use crate::ui::view_state::{Caret, DESKTOP, MAGIC_BAR, WidgetKey};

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

/// The focused input or magic bar.
pub struct Field {
    key: WidgetKey,
    text: String,
    kind: FieldKind,
}

#[derive(PartialEq, Clone, Copy)]
enum FieldKind {
    Line,
    Editor,
    MagicBar { busy: bool },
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
        let Some(typed) = &mut self.typed else { return Cow::Borrowed(desktop) };
        let value = match find::node(desktop, &typed.key) {
            Some(UiNode::Input { value, .. }) if now_ms < typed.at_ms + PATIENCE_MS => value,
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

    /// Where typing goes now. `None` when something else than a text has the focus.
    pub(super) fn focused_field(&self, desktop: &Desktop) -> Option<Field> {
        let key = self.view.focus.clone()?;
        if key == WidgetKey::desktop_bar() {
            let text = self.view.drafts.get(DESKTOP).cloned().unwrap_or_default();
            return Some(Field {
                key,
                text,
                kind: FieldKind::MagicBar { busy: desktop.busy.is_some() },
            });
        }
        let (text, kind) = match find::node(desktop, &key)? {
            UiNode::MagicBar { busy, .. } => {
                let draft = self.view.drafts.get(&key.window).cloned();
                (draft.unwrap_or_default(), FieldKind::MagicBar { busy: *busy })
            }
            UiNode::Input { value, rows, .. } => {
                let typed = self.typed.as_ref().filter(|typed| typed.key == key);
                let text = typed.map_or(value, |typed| &typed.text).clone();
                (text, if *rows > 1 { FieldKind::Editor } else { FieldKind::Line })
            }
            _ => return None,
        };
        Some(Field { key, text, kind })
    }

    /// Handles the keys that mean something in a text. `None` for all others.
    pub(super) fn text_key(&mut self, key: Key, mods: Mods, scene: Scene) -> Option<Vec<Message>> {
        let field = self.focused_field(scene.desktop)?;
        let mut edit = TextEdit::new(&field.text, self.view.caret);
        let by_word = mods.ctrl || mods.alt;
        let selection = edit.selection();
        match key {
            Key::Enter if field.kind == FieldKind::Editor => edit.insert("\n"),
            Key::Enter => return Some(self.submit(&field, scene)),
            Key::Escape if field.kind == (FieldKind::MagicBar { busy: true }) => {
                return Some(vec![os_message(&field.key.window, "os.cancel", json!({}))]);
            }
            Key::Backspace => edit.delete_to(edit.left(by_word)),
            Key::Delete => edit.delete_to(edit.right(by_word)),
            Key::Left | Key::Right if !selection.is_empty() && !mods.shift && !by_word => {
                let end = if key == Key::Left { selection.start } else { selection.end };
                edit.move_to(end, false);
            }
            Key::Left => edit.move_to(edit.left(by_word), mods.shift),
            Key::Right => edit.move_to(edit.right(by_word), mods.shift),
            Key::Home if mods.ctrl => edit.move_to(0, mods.shift),
            Key::End if mods.ctrl => edit.move_to(edit.len(), mods.shift),
            Key::Home | Key::End => {
                let line = line_around(scene, &field.key)?;
                edit.move_to(if key == Key::Home { line.0 } else { line.1 }, mods.shift);
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown
                if field.kind == FieldKind::Editor =>
            {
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

    /// Undo in a magic bar is about the request in it, not about the desktop: it clears the draft,
    /// and once more brings it back. Returns false when there is no draft to clear or bring back.
    pub(super) fn undo_draft(&mut self, desktop: &Desktop) -> bool {
        let Some(Field { key, text, kind: FieldKind::MagicBar { .. } }) =
            self.focused_field(desktop)
        else {
            return false;
        };
        let after = if text.is_empty() {
            let cleared = self.cleared_draft.take_if(|(window, _)| *window == key.window);
            let Some((_, draft)) = cleared else { return false };
            draft
        } else {
            self.cleared_draft = Some((key.window.clone(), text));
            String::new()
        };
        self.view.drafts.insert(key.window, after);
        self.view.caret = caret_at_end();
        true
    }

    fn copy(&mut self, edit: &TextEdit) {
        if !edit.selection().is_empty() {
            self.clipboard = edit.selected_text();
        }
    }

    /// Keeps the result of an edit. A changed input tells its app. A draft in the magic bar is
    /// nobody's business until Enter.
    fn keep(&mut self, field: Field, edit: TextEdit, scene: Scene) -> Vec<Message> {
        self.view.caret = edit.caret();
        let text = edit.text();
        if text == field.text {
            return Vec::new();
        }
        if let FieldKind::MagicBar { .. } = field.kind {
            self.view.drafts.insert(field.key.window, text);
            self.cleared_draft = None;
            return Vec::new();
        }
        let key = field.key;
        let typed = self.typed.take().filter(|typed| typed.key == key);
        let mut typed = typed.unwrap_or_else(|| Typed {
            key: key.clone(),
            text: String::new(),
            seen: field.text,
            waiting: Vec::new(),
            at_ms: 0,
        });
        typed.text = text.clone();
        typed.waiting.push(text.clone());
        typed.at_ms = scene.now_ms;
        self.typed = Some(typed);
        vec![message(scene.desktop, &key, Interaction::Type(text))]
    }

    /// Enter in a single line. In the magic bar it asks the agent, about the widget that was
    /// pointed at when there is one in this window.
    fn submit(&mut self, field: &Field, scene: Scene) -> Vec<Message> {
        let window = &field.key.window;
        match field.kind {
            FieldKind::MagicBar { busy } => {
                let prompt = field.text.trim();
                if busy || prompt.is_empty() {
                    return Vec::new();
                }
                let mut payload = json!({ "prompt": prompt });
                if let Some(target) = self.view.pointed.take_if(|key| key.window == *window) {
                    payload["target"] = target.widget.into();
                }
                self.view.drafts.remove(window);
                self.cleared_draft = None;
                self.view.caret = Caret::default();
                if window == DESKTOP {
                    self.stop_asking();
                }
                vec![os_message(window, "os.ask", payload)]
            }
            _ => {
                let submit = Interaction::Submit(field.text.clone());
                vec![message(scene.desktop, &field.key, submit)]
            }
        }
    }

    pub(super) fn focus_magic_bar(&mut self, window: &str, desktop: &Desktop) {
        let key = WidgetKey::new(window, MAGIC_BAR);
        if find::node(desktop, &key).is_some() {
            self.focus_on(key);
        }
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

/// Without control characters, and in one line where there is only one.
fn typeable(text: &str, kind: FieldKind) -> String {
    let text = text.replace("\r\n", "\n");
    let text = if kind == FieldKind::Editor { text } else { text.replace('\n', " ") };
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

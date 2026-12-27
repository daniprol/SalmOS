//! The keys and the mouse in a document. What was typed shows at once, and goes to the OS as a step: the app
//! has no code for it.
//!
//! - [`editing`]: what each key does to the lines.
//! - [`following`]: what is not in the desktop yet, and changes by others while this person works.
//! - [`telling`]: which lines and which selection the OS has to know.

mod editing;
pub(super) mod following;
mod telling;

use os_core::{DocumentLook, Message, Seen, Selection, Spot, Step, UiNode};
use serde_json::json;

use self::editing::{Done, Editing};
use super::mouse::Grab;
use super::{Controller, Key, Mods, Scene, find, os_message};
use crate::ui::layout::{DocumentPart, Parts};
use crate::ui::view_state::WidgetKey;

/// A document that has lines, on the screen as this person sees it.
#[derive(Clone, Copy)]
struct Open<'s> {
    seen: &'s Seen,
    look: DocumentLook,
}

impl Controller {
    /// Handles the keys that mean something in a document. `None` for all others.
    pub(super) fn document_key(
        &mut self,
        key: Key,
        mods: Mods,
        scene: Scene,
    ) -> Option<Vec<Message>> {
        let id = self.view.focus.clone()?;
        let open = open_document(scene, &id)?;
        let it = self.editing(&id, open);
        let (selection, extends) = (it.selection, mods.shift);
        let by_word = mods.ctrl || mods.alt;
        let done = match key {
            Key::Enter if !mods.ctrl => it.enter(),
            Key::Tab if !by_word => it.tab(mods.shift),
            Key::Backspace => it.delete_left(by_word),
            Key::Delete => it.delete_to(it.right(by_word)),
            Key::Left | Key::Right if !selection.is_empty() && !extends && !by_word => {
                let (from, to) = selection.ends();
                it.go_to(if key == Key::Left { from } else { to }, false)
            }
            Key::Left => it.go_to(it.left(by_word), extends),
            Key::Right => it.go_to(it.right(by_word), extends),
            Key::Home if mods.ctrl => it.go_to(Spot::default(), extends),
            Key::End if mods.ctrl => it.go_to(it.everything().to, extends),
            Key::Home => it.go_to(it.home(), extends),
            Key::End => it.go_to(it.end_of(selection.to.line), extends),
            Key::Up | Key::Down | Key::PageUp | Key::PageDown if !by_word => {
                it.go_to(self.above_or_below(key, &id, selection.to, open.seen, scene), extends)
            }
            Key::Char('a') if mods.ctrl => Done::Moved(it.everything()),
            Key::Char('c' | 'x') if mods.ctrl => {
                // Without a selection it is the whole line, like in other editors.
                let what = match selection.is_empty() {
                    true => it.whole_line(selection.to.line),
                    false => selection,
                };
                let mut messages = Vec::new();
                match it.text_of(what) {
                    Some(text) => self.clipboard = text,
                    None => {
                        let payload = json!({ "id": id.widget, "selection": what });
                        messages.push(os_message(&id.window, "os.copy_lines", payload));
                    }
                }
                if key == Key::Char('x') {
                    let cut = Editing { selection: what, ..it }.put("");
                    messages.extend(self.finish(&id, open.seen, cut, scene));
                }
                return Some(messages);
            }
            Key::Char('v') if mods.ctrl => it.put(&typeable(&self.clipboard)),
            _ => return None,
        };
        Some(self.finish(&id, open.seen, done, scene))
    }

    /// Typed characters in the document with the keyboard. `None` when there is none.
    pub(super) fn text_for_document(&mut self, text: &str, scene: Scene) -> Option<Vec<Message>> {
        let id = self.view.focus.clone()?;
        let open = open_document(scene, &id)?;
        let text = typeable(text);
        if text.is_empty() {
            return Some(Vec::new());
        }
        let done = self.editing(&id, open).put(&text);
        Some(self.finish(&id, open.seen, done, scene))
    }

    fn editing<'s>(&self, id: &WidgetKey, open: Open<'s>) -> Editing<'s> {
        let selection = self.view.document(&id.window, &id.widget).selection;
        Editing::new(open.seen, open.look, selection)
    }

    /// Shows what a key did, and tells the OS when it changed something.
    fn finish(&mut self, id: &WidgetKey, seen: &Seen, done: Done, scene: Scene) -> Vec<Message> {
        let change = match done {
            Done::Moved(selection) => {
                self.select_in_document(id, selection);
                return Vec::new();
            }
            Done::Changed(step, selection) => {
                self.select_in_document(id, selection);
                self.show_step(id, seen, &step, selection, scene);
                json!({ "steps": [step], "selection": selection })
            }
            Done::Beyond(text) => {
                let selection = self.view.document(&id.window, &id.widget).selection;
                self.goes_to_change = true;
                json!({ "steps": Vec::<Step>::new(), "put": { "selection": selection, "text": text } })
            }
        };
        let mut payload = change;
        payload["id"] = json!(id.widget);
        payload["version"] = json!(seen.version);
        vec![os_message(&id.window, "os.edit", payload)]
    }

    pub(super) fn select_in_document(&mut self, id: &WidgetKey, selection: Selection) {
        let view = self.view.documents.entry(id.clone()).or_default();
        (view.selection, view.shows_caret) = (selection, true);
    }

    /// One row or one page up or down. The caret stays in its column, also after passing a short line.
    fn above_or_below(
        &mut self,
        key: Key,
        id: &WidgetKey,
        at: Spot,
        seen: &Seen,
        scene: Scene,
    ) -> Spot {
        let down = matches!(key, Key::Down | Key::PageDown);
        let part = part_of(scene, id);
        if matches!(key, Key::Up | Key::Down)
            && let Some((part, caret)) = part.and_then(|part| Some((part, part.caret?)))
        {
            let x = *self.column_x.get_or_insert(caret.x);
            if let Some(spot) = part.beside_caret(down, x) {
                return spot;
            }
        }
        let by = match key {
            Key::Up | Key::Down => 1,
            _ => part.map_or(1, DocumentPart::page),
        };
        let last = seen.total.saturating_sub(1);
        match (down, at.line) {
            (false, 0) => Spot::default(),
            (true, line) if line == last => Spot { line, letter: usize::MAX },
            (false, line) => Spot { line: line.saturating_sub(by), ..at },
            (true, line) => Spot { line: (line + by).min(last), ..at },
        }
    }

    // The mouse

    pub(super) fn press_in_document(
        &mut self,
        id: WidgetKey,
        (at, on_number): (Spot, bool),
        is_double: bool,
        mods: Mods,
        scene: Scene,
    ) {
        let had_focus = self.view.focus.as_ref() == Some(&id);
        self.view.focus = Some(id.clone());
        let Some(open) = open_document(scene, &id) else { return };
        let it = self.editing(&id, open);
        let selection = match on_number {
            true => it.whole_line(at.line),
            false if is_double => it.word_at(at),
            false => Selection::caret(at),
        };
        let from = if mods.shift && had_focus { it.selection.from } else { selection.from };
        self.select_in_document(&id, Selection { from, to: selection.to });
        self.hold(Grab::Document(id));
    }

    pub(super) fn drag_in_document(&mut self, id: &WidgetKey, (x, y): (i32, i32), scene: Scene) {
        let Some(part) = part_of(scene, id) else { return };
        let from = self.view.document(&id.window, &id.widget).selection.from;
        self.select_in_document(id, Selection { from, to: part.spot_at(x, y) });
    }

    /// A right click outside of what is selected moves the caret there.
    pub(super) fn place_caret_for_menu(&mut self, id: &WidgetKey, at: Spot) {
        let selection = self.view.document(&id.window, &id.widget).selection;
        let (from, to) = selection.ends();
        let is_inside = !selection.is_empty() && from <= at && at <= to;
        if self.view.focus.as_ref() != Some(id) || !is_inside {
            self.view.focus = Some(id.clone());
            self.select_in_document(id, Selection::caret(at));
        }
    }
}

fn open_document<'s>(scene: Scene<'s>, id: &WidgetKey) -> Option<Open<'s>> {
    match find::node(scene.desktop, id)? {
        UiNode::Document { look, seen: Some(seen), .. } if seen.total > 0 => {
            seen.problem.is_empty().then_some(Open { seen, look: *look })
        }
        _ => None,
    }
}

pub(super) fn part_of<'s>(scene: Scene<'s>, id: &WidgetKey) -> Option<&'s DocumentPart> {
    match &find::placed(scene.layout, id)?.parts {
        Parts::Document(part) => Some(part),
        _ => None,
    }
}

/// Without control characters.
fn typeable(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    text.chars().filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\t')).collect()
}

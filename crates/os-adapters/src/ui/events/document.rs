//! The keys and the mouse in a document. What was typed shows at once, and goes to the OS as a step: the app
//! has no code for it.
//!
//! - [`changes`]: what others changed, and where a place is afterwards.
//! - [`editing`]: what each key does to the lines.
//! - [`filling`]: going on with cells in others, and the width of columns.
//! - [`following`]: what is not in the desktop yet, and changes by others while this person works.
//! - [`pasting`]: formulas in cells that are copied.
//! - [`pointing`]: cells that are clicked while somebody writes a formula.
//! - [`rich`]: tables and lists in files that say what each line is, such as those of Word.
//! - [`sheet`]: the same for a table.
//! - [`telling`]: which lines and which selection the OS has to know.
//! - [`writing`]: styles and lists on a page.

mod cells;
mod changes;
mod editing;
mod filling;
pub(super) mod following;
pub(super) mod pasting;
mod pointing;
pub(super) mod rich;
mod sheet;
mod telling;
mod writing;

use os_core::{DocumentLook, MarkLook, Message, Seen, Selection, Spot, Step, UiNode};
use serde_json::json;

use self::cells::Cells;
use self::editing::{Done, Editing};
use super::mouse::Grab;
use super::{Controller, Key, Mods, Scene, find, os_message};
use crate::ui::hit::DocumentSide;
use crate::ui::layout::{DocumentPart, Parts, column_count};
use crate::ui::view_state::WidgetKey;

/// A document that has lines, on the screen as this person sees it.
#[derive(Clone, Copy)]
struct Open<'s> {
    seen: &'s Seen,
    look: DocumentLook,
    path: &'s str,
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
        if open.look == DocumentLook::Table {
            return self.sheet_key(key, mods, &id, open, scene);
        }
        let it = self.editing(&id, open);
        let (selection, extends) = (it.selection, mods.shift);
        let by_word = mods.ctrl || mods.alt;
        if let Some(done) = it.rich_key(key, mods) {
            return Some(self.finish(&id, open, done, scene));
        }
        let done = match key {
            Key::Enter if !mods.ctrl => it.enter_in_list().unwrap_or_else(|| it.enter()),
            Key::Tab if !by_word => {
                it.tab_in_list(mods.shift).unwrap_or_else(|| it.tab(mods.shift))
            }
            Key::Char('b') if mods.ctrl && it.has_signs() => it.style(MarkLook::Bold),
            Key::Char('i') if mods.ctrl && it.has_signs() => it.style(MarkLook::Italic),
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
                let what =
                    if selection.is_empty() { it.whole_line(selection.to.line) } else { selection };
                let text = self.copy_lines(&it, what, open.path).or_else(|| it.text_of(what));
                let mut messages = self.copy_in_document(&id, what, open, text);
                if key == Key::Char('x') {
                    let cut = Editing { selection: what, ..it }.put("");
                    messages.extend(self.finish(&id, open, cut, scene));
                }
                return Some(messages);
            }
            Key::Char('v') if mods.ctrl => self
                .paste_lines(&it, open.path)
                .unwrap_or_else(|| it.put(&typeable(&self.clipboard))),
            _ => return None,
        };
        Some(self.finish(&id, open, done, scene))
    }

    /// Typed characters in the document with the keyboard. `None` when there is none.
    pub(super) fn text_for_document(&mut self, text: &str, scene: Scene) -> Option<Vec<Message>> {
        let id = self.view.focus.clone()?;
        let open = open_document(scene, &id)?;
        let text = typeable(text);
        if text.is_empty() {
            return Some(Vec::new());
        }
        if open.look == DocumentLook::Table {
            return self.text_for_sheet(&text, &id);
        }
        let done = self.editing(&id, open).put(&text);
        Some(self.finish(&id, open, done, scene))
    }

    /// What the person selected in the document with the keyboard, or in several cells of a table. `None` also
    /// when it is so long that only the OS has all of it.
    pub(super) fn selected_in_document(&self, scene: Scene) -> Option<String> {
        let id = self.view.focus.clone()?;
        let open = open_document(scene, &id)?;
        let selection = self.view.document(&id.window, &id.widget).selection;
        if selection.is_empty() {
            return None;
        }
        if open.look == DocumentLook::Table {
            return Some(Cells::new(open.seen, selection).copy()?.0);
        }
        self.editing(&id, open).text_of(selection)
    }

    /// Puts a suggestion in the place of the word where the person is.
    pub(super) fn spell_word(
        &mut self,
        id: &WidgetKey,
        word: &str,
        scene: Scene,
    ) -> Option<Message> {
        let open = open_document(scene, id)?;
        let here = open.seen.word.as_ref()?;
        let to = Spot { letter: here.to, ..here.from };
        let selection = Selection { from: here.from, to };
        let done = Editing { selection, ..self.editing(id, open) }.put(word);
        self.finish(id, open, done, scene).pop()
    }

    fn editing<'s>(&self, id: &WidgetKey, open: Open<'s>) -> Editing<'s> {
        let selection = self.view.document(&id.window, &id.widget).selection;
        Editing::new(open.seen, open.look, selection)
    }

    /// Copies the text of a selection. The OS does it when only it has all of the lines.
    fn copy_in_document(
        &mut self,
        id: &WidgetKey,
        selection: Selection,
        open: Open,
        text: Option<String>,
    ) -> Vec<Message> {
        if let Some(text) = text {
            self.clipboard = text;
            return Vec::new();
        }
        let payload = json!({ "id": id.widget, "selection": selection, "look": open.look });
        vec![os_message(&id.window, "os.copy_lines", payload)]
    }

    /// Shows what a key did, and tells the OS when it changed something.
    fn finish(&mut self, id: &WidgetKey, open: Open, done: Done, scene: Scene) -> Vec<Message> {
        let Open { seen, look, .. } = open;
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
                let put = json!({ "selection": selection, "text": text, "look": look });
                json!({ "steps": Vec::<Step>::new(), "put": put })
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

    /// The first cell of a whole column can be far above, and nobody wants to go there.
    fn stays_there(&mut self, id: &WidgetKey) {
        self.view.documents.entry(id.clone()).or_default().shows_caret = false;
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
        (at, side): (Spot, DocumentSide),
        is_double: bool,
        mods: Mods,
        scene: Scene,
    ) {
        let had_focus = self.view.focus.as_ref() == Some(&id);
        self.view.focus = Some(id.clone());
        match side {
            DocumentSide::Edge(column) => return self.grab_edge(id, column, scene),
            DocumentSide::Handle => {
                let from = self.view.document(&id.window, &id.widget).selection.block();
                return self.hold(Grab::Handle { key: id, from });
            }
            _ => {}
        }
        let Some(open) = open_document(scene, &id) else { return };
        let is_table = open.look == DocumentLook::Table;
        if is_table
            && side == DocumentSide::Inside
            && self.press_in_sheet(&id, at, is_double, open, scene)
        {
            return;
        }
        let it = self.editing(&id, open);
        let last = Spot { line: open.seen.total - 1, letter: column_count(open.seen) - 1 };
        let selection = match side {
            DocumentSide::Numbers if is_table => {
                Selection { from: Spot { letter: last.letter, ..at }, to: Spot { letter: 0, ..at } }
            }
            DocumentSide::Numbers => it.whole_line(at.line),
            DocumentSide::Heads | DocumentSide::Edge(_) => {
                Selection { from: Spot { line: last.line, ..at }, to: Spot { line: 0, ..at } }
            }
            DocumentSide::Inside if is_double && !is_table => it.word_at(at),
            DocumentSide::Inside | DocumentSide::Handle => Selection::caret(at),
        };
        let before = self.view.document(&id.window, &id.widget).selection;
        let from = if mods.shift && had_focus { before.from } else { selection.from };
        self.select_in_document(&id, Selection { from, to: selection.to });
        if side == DocumentSide::Heads {
            self.stays_there(&id);
            return;
        }
        self.hold(Grab::Document(id));
    }

    pub(super) fn drag_in_document(&mut self, id: &WidgetKey, (x, y): (i32, i32), scene: Scene) {
        let Some(part) = part_of(scene, id) else { return };
        if let Some(open) = open_document(scene, id).filter(|it| it.look == DocumentLook::Table) {
            let cells = Cells::new(open.seen, Selection::default());
            if self.point_further(id, (x, y), &cells, scene) {
                return;
            }
        }
        let from = self.view.document(&id.window, &id.widget).selection.from;
        self.select_in_document(id, Selection { from, to: part.spot_at(x, y) });
    }

    /// A right click outside of what is selected moves the caret there.
    pub(super) fn place_caret_for_menu(&mut self, id: &WidgetKey, at: Spot, scene: Scene) {
        let selection = self.view.document(&id.window, &id.widget).selection;
        let (from, to) = selection.ends();
        let block = selection.block();
        let is_inside = if part_of(scene, id).is_some_and(|part| part.sheet.is_some()) {
            (block.top..=block.bottom).contains(&at.line)
                && (block.left..=block.right).contains(&at.letter)
        } else {
            !selection.is_empty() && from <= at && at <= to
        };
        if self.view.focus.as_ref() != Some(id) || !is_inside {
            self.view.focus = Some(id.clone());
            self.select_in_document(id, Selection::caret(at));
        }
    }
}

fn open_document<'s>(scene: Scene<'s>, id: &WidgetKey) -> Option<Open<'s>> {
    match find::node(scene.desktop, id)? {
        UiNode::Document { look, path, seen: Some(seen), .. } if seen.total > 0 => {
            seen.problem.is_empty().then_some(Open { seen, look: *look, path })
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

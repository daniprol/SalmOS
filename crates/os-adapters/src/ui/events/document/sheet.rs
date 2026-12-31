//! The keys and the mouse in a table. A selection there is a block of cells, and the `letter` of a place is its
//! column.
//!
//! While somebody types in a cell, the text is only on this screen, in [`TypedCell`]. It goes into the document
//! as soon as they are somewhere else, in whatever way they left.

use os_core::document::as_copied;
use os_core::document::looks::CellLook;
use os_core::{Message, Selection, Spot, Step, TableChange};

use super::cells::Cells;
use super::editing::Done;
use super::{Open, open_document, part_of};
use crate::ui::events::mouse::Grab;
use crate::ui::events::typing::caret_at_end;
use crate::ui::events::{Controller, Key, Mods, Scene};
use crate::ui::view_state::{Caret, TypedCell, WidgetKey};

impl Controller {
    pub(super) fn sheet_key(
        &mut self,
        key: Key,
        mods: Mods,
        id: &WidgetKey,
        open: Open,
        scene: Scene,
    ) -> Option<Vec<Message>> {
        let typed = self.view.cell.as_ref().filter(|cell| cell.key == *id);
        let is_typing = typed.is_some();
        if key == Key::Char('e') && mods.ctrl {
            // What is in the cell now is an example too.
            let typed = self.put_typed_cell(scene).map(|(_, message)| message);
            return Some(typed.into_iter().chain(self.fill_rest(id, scene)).collect());
        }
        let stays_in_cell = match key {
            Key::Enter | Key::Tab | Key::Escape => false,
            Key::Up | Key::Down | Key::PageUp | Key::PageDown => false,
            Key::Left | Key::Right => typed.is_some_and(|cell| !cell.is_new) || mods.shift,
            _ => true,
        };
        if is_typing && stays_in_cell {
            return None;
        }
        let selection = self.view.document(&id.window, &id.widget).selection;
        let it = Cells::new(open.seen, selection);
        match key {
            Key::Escape if is_typing => {
                self.view.cell = None;
                return Some(Vec::new());
            }
            Key::F(2) => {
                self.type_in_cell(id, selection.to, it.text(), false);
                return Some(Vec::new());
            }
            _ => {}
        }
        let page = part_of(scene, id).map_or(1, |part| part.page()) as isize;
        let Some(to) = sheet_move(key, mods, &it, page) else {
            return self.sheet_edit(key, mods, id, open, &it, scene);
        };
        let extends = mods.shift && !matches!(key, Key::Enter | Key::Tab) && !is_typing;
        // Only the first of the cells that are one has something.
        let to = it.large_at(to).filter(|_| !extends).map_or(to, |large| large.start());
        self.select_in_document(
            id,
            Selection { from: if extends { selection.from } else { to }, to },
        );
        Some(Vec::new())
    }

    /// What a key that changes the table does: Backspace and Delete empty the cells, and with Ctrl
    /// it selects all, changes the look, copies, cuts, fills or pastes. `None` for the other keys.
    fn sheet_edit(
        &mut self,
        key: Key,
        mods: Mods,
        id: &WidgetKey,
        open: Open,
        it: &Cells,
        scene: Scene,
    ) -> Option<Vec<Message>> {
        let selection = it.selection;
        let done = match key {
            Key::Backspace | Key::Delete => it.put(""),
            Key::Char('a') if mods.ctrl => {
                let selection = Selection { from: it.end(), to: Spot::default() };
                self.select_in_document(id, selection);
                self.stays_there(id);
                return Some(Vec::new());
            }
            Key::Char('b' | 'i' | 'u') if mods.ctrl && open.seen.is_book() => {
                let look = match key {
                    Key::Char('b') => CellLook::Bold,
                    Key::Char('i') => CellLook::Italic,
                    _ => CellLook::Underlined,
                };
                let on = !it.has_look(&look);
                let change = TableChange::Look { at: it.name(selection)?, look, on };
                return Some(self.change_table(id, change, scene).into_iter().collect());
            }
            Key::Char('c' | 'x') if mods.ctrl => {
                let copied = it.copy();
                self.remember_copied(copied.as_ref(), key == Key::Char('x'), it);
                let copied = copied.map(|(shown, _)| shown);
                if let Some(text) = &copied {
                    self.remember_cells(id, selection.block().left, text);
                }
                let mut messages = self.copy_in_document(id, selection, open, copied);
                if key == Key::Char('x') {
                    messages.extend(self.finish(id, open, it.put(""), scene));
                }
                return Some(messages);
            }
            Key::Char('d' | 'r') if mods.ctrl => {
                let message = self.fill_selected(id, key == Key::Char('d'), scene);
                return Some(message.into_iter().collect());
            }
            Key::Char('v') if mods.ctrl => it.put(&self.cells_to_paste(it)),
            _ => return None,
        };
        Some(self.finish(id, open, done, scene))
    }

    /// The first letter of a new text for a cell. The others go where all typing goes.
    pub(super) fn text_for_sheet(&mut self, text: &str, id: &WidgetKey) -> Option<Vec<Message>> {
        if self.view.cell.as_ref().is_some_and(|cell| cell.key == *id) {
            return None;
        }
        let at = self.view.document(&id.window, &id.widget).selection.to;
        self.type_in_cell(id, at, text.into(), true);
        Some(Vec::new())
    }

    fn type_in_cell(&mut self, id: &WidgetKey, at: Spot, text: String, is_new: bool) {
        self.view.cell = Some(TypedCell { key: id.clone(), at, text, is_new, pointed: None });
        self.view.caret = caret_at_end();
        self.select_in_document(id, Selection::caret(at));
    }

    /// A press on a cell. The second one opens it.
    pub(super) fn press_in_sheet(
        &mut self,
        id: &WidgetKey,
        at: Spot,
        is_double: bool,
        open: Open,
        scene: Scene,
    ) -> bool {
        let typed = part_of(scene, id).and_then(|part| part.sheet.as_ref()?.typed.as_ref());
        let (x, y) = self.mouse();
        if let Some(area) = typed.filter(|area| area.view.contains(x, y))
            && let Some(cell) = &mut self.view.cell
        {
            let text = &area.text[..area.position_at(x, y).min(area.text.len())];
            let position = text.chars().count();
            self.view.caret = Caret { position, anchor: position, scrolled_away: false };
            cell.is_new = false;
            return true;
        }
        if self.point_at_cell(id, at, &Cells::new(open.seen, Selection::caret(at))) {
            self.hold(Grab::Document(id.clone()));
            return true;
        }
        if is_double {
            let text = Cells::new(open.seen, Selection::caret(at)).text();
            self.type_in_cell(id, at, text, false);
        }
        is_double
    }

    /// Puts what was typed into its cell when the person is not in it any more.
    pub(in crate::ui::events) fn leave_cell(&mut self, scene: Scene) -> Option<Message> {
        let cell = self.view.cell.as_ref()?;
        let selection = self.view.document(&cell.key.window, &cell.key.widget).selection;
        let is_there = self.view.focus.as_ref() == Some(&cell.key) && selection.to == cell.at;
        if is_there { None } else { self.put_typed_cell(scene).map(|(_, message)| message) }
    }

    fn put_typed_cell(&mut self, scene: Scene) -> Option<(Step, Message)> {
        let cell = self.view.cell.take()?;
        let open = open_document(scene, &cell.key)?;
        let done = Cells::new(open.seen, Selection::caret(cell.at)).put(&as_copied(&cell.text));
        let Done::Changed(step, _) = done else { return None };
        // The person is where they went.
        let selection = self.view.document(&cell.key.window, &cell.key.widget).selection;
        let done = Done::Changed(step.clone(), selection);
        let message = self.finish(&cell.key, open, done, scene).pop()?;
        Some((step, message))
    }
}

/// Where a key that moves goes in a table: Enter and Tab to the next cell, the arrows, Page Up and
/// Down, Home and End, and with Ctrl to the edges. `None` for the other keys.
fn sheet_move(key: Key, mods: Mods, it: &Cells, page: isize) -> Option<Spot> {
    let at = it.selection.to;
    let to = match key {
        Key::Enter if !mods.ctrl => it.beside(if mods.shift { -1 } else { 1 }, 0),
        Key::Tab if !mods.ctrl => it.beside(0, if mods.shift { -1 } else { 1 }),
        Key::Up if mods.ctrl => Spot { line: 0, ..at },
        Key::Down if mods.ctrl => Spot { line: it.end().line, ..at },
        Key::Left if mods.ctrl => Spot { letter: 0, ..at },
        Key::Right if mods.ctrl => Spot { letter: it.end().letter, ..at },
        Key::Up => it.beside(-1, 0),
        Key::Down => it.beside(1, 0),
        Key::PageUp => it.beside(-page, 0),
        Key::PageDown => it.beside(page, 0),
        Key::Left => it.beside(0, -1),
        Key::Right => it.beside(0, 1),
        Key::Home if mods.ctrl => Spot::default(),
        Key::End if mods.ctrl => it.end(),
        Key::Home => Spot { letter: 0, ..at },
        Key::End => Spot { letter: it.end().letter, ..at },
        _ => return None,
    };
    Some(to)
}

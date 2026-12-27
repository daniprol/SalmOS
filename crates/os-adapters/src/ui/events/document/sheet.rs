//! The keys and the mouse in a table. A selection there is a block of cells, and the `letter` of a place is its
//! column.
//!
//! While somebody types in a cell, the text is only on this screen, in [`TypedCell`]. It goes into the document
//! as soon as they are somewhere else, in whatever way they left.

use std::ops::Range;

use os_core::document::cells::{CELL, cells_of, rows_of};
use os_core::document::large::written_behind;
use os_core::document::looks::CellLook;
use os_core::document::{as_copied, text_of};
use os_core::{Block, DocumentLook, Message, Seen, Selection, Spot, Step, TableChange};

use super::editing::Done;
use super::{Open, open_document, part_of};
use crate::ui::events::mouse::Grab;
use crate::ui::events::typing::caret_at_end;
use crate::ui::events::{Controller, Key, Mods, Scene};
use crate::ui::layout::{column_count, line_count};
use crate::ui::view_state::{Caret, TypedCell, WidgetKey};

/// Somebody who works in a table.
pub(super) struct Cells<'s> {
    seen: &'s Seen,
    pub selection: Selection,
}

impl<'s> Cells<'s> {
    pub fn new(seen: &'s Seen, selection: Selection) -> Self {
        Cells { seen, selection }
    }

    pub fn put(&self, copied: &str) -> Done {
        let rows = self.seen.rows();
        let put = rows.and_then(|rows| rows.put(self.selection, copied));
        // The OS says why that can't be.
        let is_seen = |(step, _): &(Step, Selection)| {
            let Seen { lines, first, .. } = self.seen;
            !self.seen.is_book() || written_behind(lines, *first, step, CELL).is_none()
        };
        match put.filter(is_seen) {
            Some((Step::Lines { old, new, .. }, selection)) if old == new => Done::Moved(selection),
            Some((step, selection)) => Done::Changed(step, selection),
            None => Done::Beyond(copied.into()),
        }
    }

    /// What the selected cells show, for the clipboard, and what they say.
    pub fn copy(&self) -> Option<(String, String)> {
        let rows = self.seen.rows()?;
        let shown = |line, column| Some(self.seen.result(line, column)?.text.clone());
        Some((rows.copy(self.selection, shown)?, rows.copy(self.selection, |_, _| None)?))
    }

    /// The large cell that a cell is part of.
    fn large_at(&self, at: Spot) -> Option<Block> {
        self.seen.large_cells().into_iter().find(|large| large.has(at))
    }

    /// Whether the cell with the keyboard has a look already.
    fn has_look(&self, look: &CellLook) -> bool {
        let at = self.selection.to;
        let marks = self.seen.line(at.line).map(|line| &line.cells);
        marks
            .is_some_and(|marks| marks.iter().any(|mark| mark.has(at.letter) && mark.look == *look))
    }

    /// What the cell with the keyboard says.
    fn text(&self) -> String {
        let at = self.selection.to;
        let row = self.rows().into_iter().find(|row| row.contains(&at.line));
        row.and_then(|row| self.cells(row).into_iter().nth(at.letter)).unwrap_or_default()
    }

    /// The lines of the rows that are here.
    fn rows(&self) -> Vec<Range<usize>> {
        let Seen { first, lines, table, .. } = self.seen;
        let rows = table.iter().flat_map(|table| rows_of(lines, table.separator));
        rows.map(|row| first + row.start..first + row.end).collect()
    }

    fn cells(&self, row: Range<usize>) -> Vec<String> {
        let (seen, first) = (self.seen, self.seen.first);
        let separator = seen.table.as_ref().map_or(',', |table| table.separator);
        cells_of(&text_of(&seen.lines[row.start - first..row.end - first]), separator)
    }

    /// The cell that is so many rows further down and columns to the right.
    fn beside(&self, down: isize, right: isize) -> Spot {
        let mut at = self.selection.to;
        if let Some(large) = self.large_at(at) {
            at.line = if down > 0 { large.bottom } else { at.line };
            at.letter = if right > 0 { large.right } else { at.letter };
        }
        let last = column_count(self.seen) - 1;
        let letter = at.letter.saturating_add_signed(right).min(last);
        let rows = self.rows();
        let row = rows.iter().position(|row| row.contains(&at.line));
        let row = row.and_then(|row| rows.get(row.checked_add_signed(down)?));
        // Most rows have one line, and those that are not here can't say more.
        let far =
            at.line.saturating_add_signed(down).min(line_count(self.seen, DocumentLook::Table) - 1);
        Spot { line: row.map_or(far, |row| row.start), letter }
    }

    /// The last row and the last column that have something.
    fn end(&self) -> Spot {
        let columns = self.seen.table.as_ref().map_or(1, |table| table.widths.len());
        Spot { line: self.seen.total.saturating_sub(1), letter: columns.max(1) - 1 }
    }

    /// The number of the row that a line is in, from 0. `None` for lines above those that are here.
    pub fn row_number(&self, line: usize) -> Option<usize> {
        let first = self.seen.table.as_ref()?.first_row;
        let rows = self.rows();
        let end = self.seen.first + self.seen.lines.len();
        match rows.iter().position(|row| row.contains(&line)) {
            Some(index) => Some(first + index),
            None => Some(first + rows.len() + line.checked_sub(end)?),
        }
    }

    /// What a formula calls some cells.
    pub fn name(&self, selection: Selection) -> Option<String> {
        let block = selection.block();
        let (top, bottom) = (self.row_number(block.top)?, self.row_number(block.bottom)?);
        Some(Block { top, bottom, ..block }.name())
    }
}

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
        let at = selection.to;
        let page = part_of(scene, id).map_or(1, |part| part.page()) as isize;
        let to = match key {
            Key::Escape if is_typing => {
                self.view.cell = None;
                return Some(Vec::new());
            }
            Key::Enter if !mods.ctrl => it.beside(if mods.shift { -1 } else { 1 }, 0),
            Key::Tab if !mods.ctrl => it.beside(0, if mods.shift { -1 } else { 1 }),
            Key::F(2) => {
                let text = it.text();
                self.type_in_cell(id, at, text, false);
                return Some(Vec::new());
            }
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
            _ => {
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
                        self.remember_copied(copied.as_ref(), key == Key::Char('x'), &it);
                        let copied = copied.map(|(shown, _)| shown);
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
                    Key::Char('v') if mods.ctrl => it.put(&self.cells_to_paste(&it)),
                    _ => return None,
                };
                return Some(self.finish(id, open, done, scene));
            }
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

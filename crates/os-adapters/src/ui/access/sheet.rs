//! A document as a table. The keyboard is on a cell, and the voice says its name and what it shows.

use accesskit::{Action, Node, NodeId, Role};
use os_core::{Spot, tr, tr_with};

use super::Goal;
use super::document::{cell_name, empty};
use super::letters::{runs_of, selection_of};
use super::names::joined;
use super::writer::{Writer, named};
use crate::ui::hit::{DocumentSide, Hit};
use crate::ui::layout::{DocumentPart, DocumentRow, Placed, Sheet};
use crate::ui::view_state::WidgetKey;

impl Writer<'_> {
    pub fn sheet(
        &mut self,
        id: NodeId,
        key: WidgetKey,
        name: &str,
        placed: &Placed,
        part: &DocumentPart,
    ) {
        let Some(sheet) = part.sheet.as_deref() else { return };
        let mut node = named(Role::Grid, name, placed.rect.intersect(placed.clip));
        node.set_row_count(part.total);
        node.set_column_count(sheet.columns.len());
        self.claim_document(&key, id);
        let shown = part.view;
        let is_shown =
            |(_, (x, w)): &(usize, &(i32, i32))| *w > 0 && x + w > shown.x && *x < shown.right();
        let columns: Vec<_> = sheet.columns.iter().enumerate().filter(is_shown).collect();
        let mut rows = Vec::new();
        for (at, row) in part.rows.iter().enumerate() {
            let mut cells = Vec::new();
            for (column, _) in &columns {
                cells.extend(self.cell(&key, (part, sheet), (at, row), *column));
            }
            let row_id = self.id(("row", &key, row.line));
            let mut node = Node::new(Role::Row);
            node.set_row_index(row.line);
            node.set_children(cells);
            rows.push(self.add(row_id, node));
        }
        node.set_children(rows);
        let click = Hit::Document { key, at: part.selection.to, side: DocumentSide::Inside };
        self.add_goal(id, node, Goal::Click(click));
    }

    fn cell(
        &mut self,
        key: &WidgetKey,
        (part, sheet): (&DocumentPart, &Sheet),
        (at, row): (usize, &DocumentRow),
        column: usize,
    ) -> Option<NodeId> {
        let id = self.id(("cell", key, row.line, column));
        let rect = sheet.cell(row, column)?.intersect(part.view);
        let spot = Spot { line: row.line, letter: column };
        let number = sheet.numbers.get(at).copied().unwrap_or(row.line + 1);
        let name = cell_name(spot, number);
        let is_here = column == part.selection.to.letter && holds(part, at, part.selection.to.line);
        if let Some(typed) = sheet.typed.as_ref().filter(|_| is_here) {
            let mut node = named(Role::TextInput, name, rect);
            node.add_action(Action::SetTextSelection);
            node.add_action(Action::ReplaceSelectedText);
            let selection = selection_of(self.view.caret, &typed.text);
            self.write_letters(&mut node, key, runs_of(typed), Some(selection));
            self.claim_if_focused(key, id);
            return Some(self.add(id, node));
        }
        let cell = sheet.cells.get(at)?.as_ref()?.get(column);
        let words = match cell {
            Some(cell) if !cell.text.is_empty() => {
                let comment = cell.has_comment.then(|| tr("has a comment"));
                joined([Some(&*cell.text), comment])
            }
            _ => empty().into(),
        };
        let mut node = named(Role::Cell, format!("{name}: {words}"), rect);
        node.set_column_index(column);
        let block = &sheet.block;
        let is_in_block =
            (block.left..=block.right).contains(&column) && sheet.has_row(row, part.row_h);
        self.choose(key, &mut node, is_in_block);
        if is_here {
            if (block.top, block.left) != (block.bottom, block.right) {
                let count = (block.bottom - block.top + 1, block.right - block.left + 1);
                let words = [("rows", &count.0 as &dyn std::fmt::Display), ("columns", &count.1)];
                node.set_description(tr_with("{rows} rows and {columns} columns selected", &words));
            }
            self.claim_document(key, id);
        }
        let click = Hit::Document { key: key.clone(), at: spot, side: DocumentSide::Inside };
        Some(self.add_goal(id, node, Goal::Click(click)))
    }
}

/// Whether a line is in this row. A row can have several.
fn holds(part: &DocumentPart, at: usize, line: usize) -> bool {
    let next = part.rows.get(at + 1).map_or(part.rows[at].line + 1, |next| next.line);
    (part.rows[at].line..next.max(part.rows[at].line + 1)).contains(&line)
}

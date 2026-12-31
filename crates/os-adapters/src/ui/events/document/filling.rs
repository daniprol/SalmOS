//! Going on with cells in others, by dragging the corner of what is selected or with Ctrl+E, Ctrl+D and Ctrl+R, and
//! columns that get wider or narrower. The width is only on this screen when the file has no place for it, like CSV.

use os_core::document::{Block, column_name};
use os_core::{Message, Selection, Spot, TableChange};
use serde_json::{Value, json};

use super::cells::Cells;
use super::{open_document, part_of};
use crate::ui::events::mouse::Grab;
use crate::ui::events::{Controller, Scene, os_message};
use crate::ui::layout::LEAST_W;
use crate::ui::view_state::WidgetKey;

impl Controller {
    pub(super) fn grab_edge(&mut self, id: WidgetKey, column: usize, scene: Scene) {
        let sheet = part_of(scene, &id).and_then(|part| part.sheet.as_ref());
        if let Some((_, width)) = sheet.and_then(|sheet| sheet.columns.get(column)) {
            let offset = width - self.mouse.0;
            self.hold(Grab::ColumnEdge { key: id, column, offset });
        }
    }

    pub(in crate::ui::events) fn drag_edge(&mut self, id: &WidgetKey, column: usize, width: i32) {
        let widths = self.view.widths.entry(id.clone()).or_default();
        widths.insert(column, width.max(LEAST_W));
    }

    /// The edge is let go. A book has a place for the width. Until the OS has it, the one of this screen counts.
    pub(in crate::ui::events) fn drop_edge(
        &mut self,
        id: &WidgetKey,
        column: usize,
        scene: Scene,
    ) -> Option<Message> {
        let width = *self.view.widths.get(id)?.get(&column)?;
        let letters = part_of(scene, id)?.sheet.as_ref()?.letters_in(width);
        self.keep_width(id, column, letters, scene)
    }

    /// A double click: as wide as the cells need it.
    pub(in crate::ui::events) fn forget_width(
        &mut self,
        id: &WidgetKey,
        column: usize,
        scene: Scene,
    ) -> Option<Message> {
        if let Some(widths) = self.view.widths.get_mut(id) {
            widths.remove(&column);
        }
        let table = open_document(scene, id)?.seen.table.as_ref()?;
        self.keep_width(id, column, *table.widths.get(column)? as u32, scene)
    }

    fn keep_width(
        &mut self,
        id: &WidgetKey,
        column: usize,
        letters: u32,
        scene: Scene,
    ) -> Option<Message> {
        let is_book = open_document(scene, id)?.seen.is_book();
        let name = column_name(column);
        let change = TableChange::Width { at: format!("{name}:{name}"), letters };
        is_book.then(|| self.change_table(id, change, scene)).flatten()
    }

    /// While the corner is dragged, what is selected shows which cells get something: to the side or up and down,
    /// where the mouse is further away.
    pub(in crate::ui::events) fn drag_handle(&mut self, id: &WidgetKey, from: Block, scene: Scene) {
        let Some(part) = part_of(scene, id) else { return };
        let to = part.spot_at(self.mouse.0, self.mouse.1);
        let beyond = |at: usize, first: usize, last: usize| {
            first.saturating_sub(at).max(at.saturating_sub(last))
        };
        let down = beyond(to.line, from.top, from.bottom);
        let right = beyond(to.letter, from.left, from.right);
        let mut all = from;
        if down >= right {
            (all.top, all.bottom) = (from.top.min(to.line), from.bottom.max(to.line));
        } else {
            (all.left, all.right) = (from.left.min(to.letter), from.right.max(to.letter));
        }
        self.select_in_document(id, selection_of(all));
        // The first cell doesn't have to be on the screen.
        self.stays_there(id);
    }

    /// The corner is let go: the OS fills the cells, because it has all rows. Numbers and formulas go on at once, and
    /// different words are a question to the agent.
    pub(in crate::ui::events) fn drop_handle(
        &mut self,
        id: &WidgetKey,
        from: Block,
        scene: Scene,
    ) -> Option<Message> {
        let selection = self.view.document(&id.window, &id.widget).selection;
        if selection.block() == from {
            return None;
        }
        let seen = open_document(scene, id)?.seen;
        let cells = Cells::new(seen, selection);
        let (at, from) = (cells.name(selection)?, cells.name(selection_of(from))?);
        Some(fill_message(id, json!({ "at": at, "from": from })))
    }

    /// Ctrl+E: the empty cells of this column, or those that are selected, get something like the others.
    pub(in crate::ui::events) fn fill_rest(
        &mut self,
        id: &WidgetKey,
        scene: Scene,
    ) -> Option<Message> {
        let selection = self.view.document(&id.window, &id.widget).selection;
        let at = Cells::new(open_document(scene, id)?.seen, selection).name(selection)?;
        Some(fill_message(id, json!({ "at": at })))
    }

    /// Ctrl+D and Ctrl+R: the other selected cells go on with the first row, or with the first column. With one
    /// row or column, it is the one before it.
    pub(super) fn fill_selected(
        &mut self,
        id: &WidgetKey,
        goes_down: bool,
        scene: Scene,
    ) -> Option<Message> {
        let selection = self.view.document(&id.window, &id.widget).selection;
        let (mut from, mut all) = (selection.block(), selection.block());
        if goes_down {
            all.top = if from.top == from.bottom { from.top.checked_sub(1)? } else { from.top };
            (from.top, from.bottom) = (all.top, all.top);
        } else {
            all.left = if from.left == from.right { from.left.checked_sub(1)? } else { from.left };
            (from.left, from.right) = (all.left, all.left);
        }
        self.fill(id, selection_of(all), from, scene)
    }

    fn fill(
        &mut self,
        id: &WidgetKey,
        all: Selection,
        from: Block,
        scene: Scene,
    ) -> Option<Message> {
        let seen = open_document(scene, id)?.seen;
        let cells = Cells::new(seen, all);
        let (at, from) = (cells.name(all)?, cells.name(selection_of(from))?);
        self.change_table(id, TableChange::Fill { at, from }, scene)
    }

    /// Asks the OS for a change that needs more than the cells on this screen.
    pub(super) fn change_table(
        &mut self,
        id: &WidgetKey,
        change: TableChange,
        scene: Scene,
    ) -> Option<Message> {
        let seen = open_document(scene, id)?.seen;
        let selection = self.view.document(&id.window, &id.widget).selection;
        let payload = json!({
            "id": id.widget, "version": seen.version, "steps": [], "selection": selection,
            "table": [change],
        });
        Some(os_message(&id.window, "os.edit", payload))
    }
}

fn fill_message(id: &WidgetKey, mut payload: Value) -> Message {
    payload["id"] = json!(id.widget);
    os_message(&id.window, "os.fill", payload)
}

fn selection_of(block: Block) -> Selection {
    Selection {
        from: Spot { line: block.top, letter: block.left },
        to: Spot { line: block.bottom, letter: block.right },
    }
}

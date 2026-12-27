//! Going on with cells in others, by dragging the corner of what is selected or with Ctrl+D and Ctrl+R, and
//! columns that get wider or narrower. The width is only on this screen, because a CSV file has no place for it.

use os_core::document::Block;
use os_core::{Message, Selection, Spot, TableChange};
use serde_json::json;

use super::sheet::Cells;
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

    /// A double click: as wide as the cells need it.
    pub(super) fn forget_width(&mut self, id: &WidgetKey, column: usize) {
        if let Some(widths) = self.view.widths.get_mut(id) {
            widths.remove(&column);
        }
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

    /// The corner is let go: the OS fills the cells, because it has all rows.
    pub(in crate::ui::events) fn drop_handle(
        &mut self,
        id: &WidgetKey,
        from: Block,
        scene: Scene,
    ) -> Option<Message> {
        let selection = self.view.document(&id.window, &id.widget).selection;
        if selection.block() == from { None } else { self.fill(id, selection, from, scene) }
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
        let selection = self.view.document(&id.window, &id.widget).selection;
        let payload = json!({
            "id": id.widget, "version": seen.version, "steps": [], "selection": selection,
            "table": [TableChange::Fill { at, from }],
        });
        Some(os_message(&id.window, "os.edit", payload))
    }
}

fn selection_of(block: Block) -> Selection {
    Selection {
        from: Spot { line: block.top, letter: block.left },
        to: Spot { line: block.bottom, letter: block.right },
    }
}

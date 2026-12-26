//! The rows of a feed as characters: `*` for a new one, `x` for a marked one, `>` for the chosen one, and
//! `...` for one that is not here yet.

use os_core::UiNode;

use super::{CELL_W, Grid, draw_scroll, middle};
use crate::ui::icons::icon_name;
use crate::ui::layout::Placed;
use crate::ui::layout::feed::{FeedPart, ICON_STEP};
use crate::ui::rect::Rect;

pub(super) fn draw_feed(grid: &mut Grid, placed: &Placed, part: &FeedPart) {
    let UiNode::Feed { rows, selected_index, .. } = &*placed.node else { return };
    grid.sides(placed.rect);
    grid.clip = part.view.intersect(placed.clip);
    for line in &part.lines {
        let y = middle(line.title);
        if *selected_index == Some(line.index) {
            grid.text(line.rect.x, y, ">");
        }
        let Some(row) = line.known.and_then(|known| rows.get(known)) else {
            grid.text(line.title.x, y, "...");
            continue;
        };
        let sign = match (row.marked, row.strong) {
            (true, _) => "x",
            (_, true) => "*",
            _ => " ",
        };
        grid.text(line.sign.x + line.sign.w / 2, y, sign);
        write_in(grid, line.title, &row.title);
        write_in(grid, line.words, format!("{}  {}", row.line, row.start).trim());
        for (icon, at) in row.icons.iter().zip(0..) {
            let name: String = icon_name(*icon).chars().take(2).collect();
            grid.text(line.icons.x + at * ICON_STEP, y, &name);
        }
        let note_w = row.note.chars().count() as i32 * CELL_W;
        grid.text(line.note.right() - note_w.min(line.note.w), y, &row.note);
        if let Some(hint) = line.hint {
            grid.field(hint, '<', &row.hint, ' ', '>');
        }
    }
    grid.clip = placed.clip;
    draw_scroll(grid, part.scroll.as_ref());
}

/// As many letters as there is room for.
fn write_in(grid: &mut Grid, room: Rect, text: &str) {
    let text: String = text.chars().take((room.w / CELL_W).max(0) as usize).collect();
    grid.text(room.x, middle(room), &text);
}

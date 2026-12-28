//! Lists and tables.

use os_core::{IconName, Tone, UiNode};
use os_look::canvas::rect;
use os_look::icons;
use os_look::skin::Rgba;
use os_look::theme::{Family, ToneLook};

use super::Painter;
use crate::ui::events::find::{keyboard_row, selected_rows};
use crate::ui::icons::picture;
use crate::ui::layout::rows::CELL_MARGIN;
use crate::ui::layout::{Placed, RowsPart, Surface, tone_look};
use crate::ui::rect::Rect;
use crate::ui::view_state::Cargo;

/// How far an item is to the right for each step below another one.
const PER_DEPTH: i32 = 14;

/// What the rows mean.
#[derive(Clone, Copy)]
struct Tones<'n> {
    rows: &'n [Tone],
    /// The column that shows it as a label. Without one, all words of the row have the color.
    label: Option<usize>,
}

/// Items that are deep below others still have half of the row.
fn inset_of(depths: &[u8], index: usize, row_w: i32) -> i32 {
    let depth = depths.get(index).copied().unwrap_or(0);
    (i32::from(depth) * PER_DEPTH).min(row_w / 2)
}

impl Painter<'_> {
    pub(super) fn list(&mut self, placed: &Placed, part: &RowsPart) {
        let UiNode::List { items, icons, notes, depths, tones, .. } = &*placed.node else {
            return;
        };
        self.rows_ground(placed, part, items.len());
        let tones = Tones { rows: tones, label: (!notes.is_empty()).then_some(1) };
        self.rows(placed, part, (icons, depths), tones, |row, column| {
            let texts = if column == 0 { items } else { notes };
            texts.get(row).map_or("", String::as_str)
        });
    }

    pub(super) fn table(&mut self, placed: &Placed, part: &RowsPart) {
        let UiNode::Table { headers, rows, icons, tones, tone_column, .. } = &*placed.node else {
            return;
        };
        self.rows_ground(placed, part, rows.len());
        if part.header.h > 0 {
            self.header(part, headers);
        }
        let tones = Tones { rows: tones, label: *tone_column };
        self.rows(placed, part, (icons, &[]), tones, |row, column| {
            rows.get(row).and_then(|row| row.get(column)).map_or("", String::as_str)
        });
    }

    /// The box around the rows. Those that go from edge to edge of a window have none.
    pub(super) fn rows_ground(&mut self, placed: &Placed, part: &RowsPart, count: usize) {
        match placed.surface {
            Surface::Page => {}
            Surface::Side => {
                let row_h = part.rows.first().map_or(0, |(_, row)| row.h);
                self.ui.side_card(placed.rect.into(), (count as i32 * row_h) as f32);
            }
            _ => {
                self.ui.canvas.skin(placed.rect.into(), &self.ui.theme.list);
                if self.is_focused(placed) && !self.ui.theme.is_classic() {
                    self.ui.focus(placed.rect.into(), self.ui.theme.list.radius[0]);
                }
            }
        }
    }

    fn header(&mut self, part: &RowsPart, titles: &[String]) {
        let count = part.columns.len();
        let mut left = part.header.x;
        let cells = part.columns.iter().enumerate().map(|(column, (x, w))| {
            // The first one is above the pictures too. In Windows 95 each one is a button, and the
            // last one goes to the edge.
            let is_last = column + 1 == count;
            let to_edge = is_last && self.ui.theme.family == Family::Win95;
            let right = if to_edge { part.header.right() } else { x + w };
            let cell_w = right - left;
            left = right;
            let align = if is_last && part.last_is_right { 1.0 } else { 0.0 };
            (titles.get(column).map_or("", String::as_str), cell_w as f32, align)
        });
        let cells: Vec<_> = cells.collect();
        self.ui.head(part.header.into(), &cells);
    }

    /// `text_of` gives the text by row and column.
    fn rows<'t>(
        &mut self,
        placed: &Placed,
        part: &RowsPart,
        (pictures, depths): (&[IconName], &[u8]),
        tones: Tones,
        text_of: impl Fn(usize, usize) -> &'t str,
    ) {
        let theme = self.ui.theme;
        let at_side = placed.surface == Surface::Side;
        let is_table = matches!(&*placed.node, UiNode::Table { .. });
        let several = selected_rows(&placed.node);
        let keyboard = keyboard_row(&placed.node);
        let target = self.drop_target(placed);
        self.ui.canvas.clip(part.view.into(), [0.0; 4]);
        for (index, row) in &part.rows {
            let is_selected = several.map_or(keyboard == Some(*index), |rows| rows.contains(index));
            let is_hovered = self.is_hovered(placed) && self.view.hovered_item == Some(*index);
            if is_table && !is_selected {
                self.ui.row_line((*row).into(), *index);
            }
            let ink = self.ui.row((*row).into(), at_side, is_selected, is_hovered);
            if keyboard == Some(*index) && self.is_focused(placed) {
                self.keyboard_mark(*row, several.map_or(1, <[usize]>::len), is_selected);
            }
            if target == Some(*index) {
                self.ui.drop_row((*row).into());
            }
            let inset = inset_of(depths, *index, row.w);
            if let Some(icon) = pictures.get(*index) {
                self.row_picture(row.x + inset, *row, *icon, ink, is_selected);
            }
            for (column, (x, w)) in part.columns.iter().enumerate() {
                let inset = if column == 0 { inset } else { 0 };
                let cell_w = w - inset - CELL_MARGIN * 2;
                let cell = Rect::new(x + inset + CELL_MARGIN, row.y, cell_w, row.h);
                let is_last = column > 0 && column + 1 == part.columns.len();
                let align = if is_last && part.last_is_right { 1.0 } else { 0.0 };
                let is_detail = column > 0 && !pictures.is_empty() && !is_selected;
                let ink = if is_detail { theme.dim } else { ink };
                let tone = tones.rows.get(*index).and_then(|tone| tone_look(*tone, theme));
                let ink = match tone {
                    Some(look) if tones.label == Some(column) => {
                        self.label_in(cell, text_of(*index, column), Some(&look), align);
                        continue;
                    }
                    // What is chosen has a ground of its own.
                    Some(look) if tones.label.is_none() && !is_selected => theme.tone_ink(&look),
                    _ => ink,
                };
                self.ui.canvas.label_cut(
                    cell.into(),
                    text_of(*index, column),
                    theme.body,
                    ink,
                    align,
                );
            }
        }
        self.ui.canvas.unclip();
        if let Some(scroll) = &part.scroll {
            self.scrollbar(scroll);
        }
    }

    /// A label in a cell, at its start or at its end. It never fills a cell that is larger.
    pub(super) fn label_in(
        &mut self,
        cell: Rect,
        words: &str,
        look: Option<&ToneLook>,
        align: f32,
    ) {
        if words.is_empty() {
            return;
        }
        let theme = self.ui.theme;
        let w = (theme.label_w(words) as i32).min(cell.w);
        let h = (theme.label_h() as i32).min(cell.h);
        let x = cell.x + ((cell.w - w) as f32 * align) as i32;
        self.ui.tone_label(Rect::new(x, cell.y + (cell.h - h) / 2, w, h).into(), words, look);
    }

    /// The row that takes what the mouse carries.
    fn drop_target(&self, placed: &Placed) -> Option<usize> {
        match &self.view.carried.as_ref()?.what {
            Cargo::Rows { target: Some((key, index)), .. } => {
                placed.id().is_some_and(|id| key.is(placed.window, id)).then_some(*index)
            }
            _ => None,
        }
    }

    /// Among several selected rows, the one from which the arrow keys go on.
    fn keyboard_mark(&mut self, row: Rect, selected: usize, is_selected: bool) {
        if selected > 1 || selected == 1 && self.ui.theme.is_classic() {
            self.ui.row_mark(row.into(), is_selected);
        }
    }

    fn row_picture(&mut self, x: i32, row: Rect, icon: IconName, ink: Rgba, is_selected: bool) {
        let size = self.ui.theme.small_icon();
        let x = (x + CELL_MARGIN) as f32;
        let y = (row.y as f32 + (row.h as f32 - size) / 2.0).round();
        let name = picture(icon);
        if icons::is_picture(name) {
            let on = (is_selected && self.ui.front).then_some(&self.ui.theme.select);
            self.ui.small_picture(name, x, y, size, on);
        } else {
            self.ui.icon(name, rect(x, y, size, size), ink);
        }
    }
}

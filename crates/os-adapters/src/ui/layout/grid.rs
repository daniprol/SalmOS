//! Cells of equal size: the keys of a calculator, or pictures to choose from.

use os_core::UiNode;
use os_look::Theme;

use super::place::{Inside, Placer};
use super::size::{gap_or_default, is_tall, natural_size};
use crate::ui::rect::Rect;

/// The size of every cell in a grid of this width: as high as the highest child.
pub fn grid_cell(
    children: &[UiNode],
    cols: u16,
    width: i32,
    gap: i32,
    theme: &Theme,
) -> (i32, i32) {
    let cols = i32::from(cols.max(1));
    let cell_w = ((width - gap * (cols - 1)) / cols).max(0);
    let heights = children.iter().map(|child| natural_size(child, cell_w, theme).h);
    (cell_w, heights.max().unwrap_or(0))
}

/// The start and the length of one of `count` cells that fill `length` with gaps between them.
/// Some are a pixel longer than others, so that nothing is left at the end.
fn cell_at(index: i32, count: i32, length: i32, gap: i32) -> (i32, i32) {
    let start = |index| index * (length + gap) / count;
    (start(index), start(index + 1) - gap - start(index))
}

impl<'a> Placer<'a, '_> {
    /// Places what is in a `Grid`. The cells are as wide as the grid allows, and as high too when
    /// they hold something that can grow.
    pub fn place_cells(&mut self, grid: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        let UiNode::Grid { cols, gap, children } = grid else { return };
        let gap = gap_or_default(*gap, self.theme);
        let (_, cell_h) = grid_cell(children, *cols, rect.w, gap, self.theme);
        let cols = i32::from(*cols).max(1);
        let rows = (children.len() as i32 + cols - 1) / cols;
        let natural_h = rows * (cell_h + gap) - gap;
        let h = if is_tall(grid) { rect.h.max(natural_h) } else { natural_h };
        for (child, index) in children.iter().zip(0..) {
            let (x, w) = cell_at(index % cols, cols, rect.w, gap);
            let (y, h) = cell_at(index / cols, rows, h, gap);
            self.place(child, Rect::new(rect.x + x, rect.y + y, w, h), inside);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::cell_at;

    #[test]
    fn cells_fill_their_space_exactly() {
        for length in 60..90 {
            let cells: Vec<_> = (0..4).map(|index| cell_at(index, 4, length, 3)).collect();
            assert_eq!(cells[0].0, 0);
            assert_eq!(cells[3].0 + cells[3].1, length);
            assert!(cells.windows(2).all(|two| two[0].0 + two[0].1 + 3 == two[1].0));
        }
    }
}

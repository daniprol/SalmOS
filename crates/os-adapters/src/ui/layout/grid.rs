//! Cells of equal size: the keys of a calculator, or pictures to choose from.

use os_core::UiNode;
use os_look::Theme;

use super::place::{Inside, Placer};
use super::size::{gap_or_default, is_tall, natural_size};
use crate::ui::rect::{Rect, px};

/// How many of `count` cells are next to each other: `cols`, or fewer where each would be narrower than `least`.
pub fn grid_cols(
    (cols, count): (u16, usize),
    least: Option<u16>,
    width: i32,
    gap: i32,
    theme: &Theme,
) -> i32 {
    let wanted = i32::from(cols.max(1));
    let Some(least) = least else { return wanted };
    let least = px(theme.space(f32::from(least))).max(1);
    let cols = ((width + gap) / (least + gap)).clamp(1, wanted);
    // Four cards are better two by two than three and a lonely one.
    let count = count as i32;
    let is_lonely = cols < wanted && cols > 2 && count % cols == 1 && count % (cols - 1) == 0;
    if is_lonely { cols - 1 } else { cols }
}

/// The size of every cell in a grid of this width: as high as the highest child.
pub fn grid_cell(
    children: &[UiNode],
    cols: i32,
    width: i32,
    gap: i32,
    theme: &Theme,
) -> (i32, i32) {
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
        let UiNode::Grid { cols, least, gap, children } = grid else { return };
        let gap = gap_or_default(*gap, self.theme);
        let cols = grid_cols((*cols, children.len()), *least, rect.w, gap, self.theme);
        let (_, cell_h) = grid_cell(children, cols, rect.w, gap, self.theme);
        let rows = (children.len() as i32 + cols - 1) / cols;
        let natural_h = rows * (cell_h + gap) - gap;
        let h = if is_tall(grid) { rect.h.max(natural_h) } else { natural_h };
        for (child, index) in children.iter().zip(0..) {
            let (x, w) = cell_at(index % cols, cols, rect.w, gap);
            let (y, h) = cell_at(index / cols, rows, h, gap);
            let cell = Rect::new(rect.x + x, rect.y + y, w, h);
            self.place(child, self.beside_controls(child, cell), inside);
        }
    }

    /// Words in a line of buttons are at the height of theirs. In a higher cell they stay at the top.
    fn beside_controls(&self, child: &UiNode, cell: Rect) -> Rect {
        if !matches!(child, UiNode::Text { .. }) || cell.h > px(self.theme.control_h) {
            return cell;
        }
        let own = natural_size(child, cell.w, self.theme).h.min(cell.h);
        Rect::new(cell.x, cell.y + (cell.h - own) / 2, cell.w, own)
    }
}

#[cfg(test)]
mod tests {
    use super::{cell_at, grid_cols};

    #[test]
    fn a_narrow_grid_has_fewer_columns_and_leaves_no_card_alone() {
        let theme = os_look::theme::all().remove(0);
        let cols = |count, width| grid_cols((4, count), Some(150), width, 10, &theme);
        assert_eq!([cols(4, 700), cols(4, 500), cols(4, 300), cols(4, 90)], [4, 2, 1, 1]);
        assert_eq!([cols(3, 500), cols(5, 500), cols(7, 500)], [3, 3, 3]);
    }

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

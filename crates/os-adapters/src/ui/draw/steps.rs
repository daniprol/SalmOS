//! Lines with a sign for how far each one is.

use os_core::ui::{Stage, StepItem};
use os_look::text::measure;
use os_look::widgets;

use super::Painter;
use crate::ui::layout::rows::CELL_MARGIN;
use crate::ui::layout::{Placed, RowsPart, Surface};
use crate::ui::rect::{Rect, centered, px};

/// From a line to those below it.
const INDENT: i32 = 20;
/// Deeper ones would have no room for their words.
const DEEPEST: u8 = 6;

impl Painter<'_> {
    pub(super) fn steps(
        &mut self,
        placed: &Placed,
        part: &RowsPart,
        items: &[StepItem],
        selected: Option<usize>,
    ) {
        self.rows_ground(placed, part, items.len());
        let theme = self.ui.theme;
        let size = px(theme.small_icon());
        let at_side = placed.surface == Surface::Side;
        self.ui.canvas.clip(part.view.into(), [0.0; 4]);
        for (index, row) in &part.rows {
            let Some(item) = items.get(*index) else { continue };
            let is_selected = selected == Some(*index);
            let is_hovered = self.is_hovered(placed) && self.view.hovered_item == Some(*index);
            let ink = self.ui.row((*row).into(), at_side, is_selected, is_hovered);
            if is_selected && self.is_focused(placed) && theme.is_classic() {
                self.ui.focus(row.inset(-3).into(), 0.0);
            }
            let quiet = if is_selected { ink } else { theme.dim };
            let sign_ink = match item.stage {
                _ if is_selected => ink,
                Stage::Asking | Stage::Failed => theme.warn,
                Stage::Done => theme.dim,
                _ => ink,
            };
            let x = row.x + CELL_MARGIN + i32::from(item.depth.min(DEEPEST)) * INDENT;
            let sign = Rect::new(x, row.y + centered(row.h, size), size, size);
            self.ui.stage(sign.into(), sign_of(item.stage, self.view.beat), sign_ink);

            let detail_w = px(measure(&item.detail, theme.small).ceil());
            let detail = Rect::new(row.right() - CELL_MARGIN - detail_w, row.y, detail_w, row.h);
            self.ui.canvas.label(detail.into(), &item.detail, theme.small, quiet, 1.0);
            let x = sign.right() + CELL_MARGIN;
            let label = Rect::new(x, row.y, (detail.x - CELL_MARGIN - x).max(0), row.h);
            let is_open = matches!(item.stage, Stage::Working | Stage::Asking);
            let font = if is_open { theme.strong } else { theme.body };
            let ink = if item.stage == Stage::Waiting { quiet } else { ink };
            self.ui.canvas.label_cut(label.into(), &item.label, font, ink, 0.0);
        }
        self.ui.canvas.unclip();
        if let Some(scroll) = &part.scroll {
            self.scrollbar(scroll);
        }
    }
}

pub(super) fn sign_of(stage: Stage, beat: u8) -> widgets::Stage {
    match stage {
        Stage::Waiting => widgets::Stage::Waiting,
        Stage::Working => widgets::Stage::Working(beat),
        Stage::Paused => widgets::Stage::Paused,
        Stage::Asking => widgets::Stage::Asking,
        Stage::Done => widgets::Stage::Done,
        Stage::Stopped => widgets::Stage::Stopped,
        Stage::Failed => widgets::Stage::Failed,
    }
}

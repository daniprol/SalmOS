//! The outlines around what an agent changed in a window, for a moment. They are drawn over the finished window, so
//! they move nothing in it. [`super::super::events`] says when.

use std::ptr;

use os_core::{Outlined, OutlinedPart, UiNode};
use os_look::Theme;
use os_look::skin::Fill;
use os_look::theme::Family;

use super::Painter;
use crate::ui::layout::{Parts, Placed, WindowPart, line_height};
use crate::ui::rect::{Rect, px};

/// Between a widget and its outline, so that it doesn't look like the one of the keyboard.
const GAP: i32 = 4;
/// How much farther away an outline is when it comes and goes.
const SETTLES: f32 = 4.0;
/// The light around an outline, from the inside: how much of the color is left, in percent.
const LIGHT: [u32; 4] = [34, 20, 10, 4];
/// The size of the line at the edge for something that is scrolled out of view.
const EDGE: (i32, i32) = (72, 4);

impl Painter<'_> {
    pub(super) fn outlines(
        &mut self,
        outlined: &Outlined,
        strength: f32,
        (frame, part): (&Placed, &WindowPart),
        boxes: &[Placed],
    ) {
        if strength <= 0.0 {
            return;
        }
        // It has no soft edges and nothing that moves.
        let is_plain = self.ui.theme.family == Family::Contrast;
        let strength = if is_plain { 1.0 } else { strength };
        let farther = px((1.0 - strength) * SETTLES);
        self.ui.canvas.fade(strength);
        for outline in all_outlines(outlined, frame, part, boxes, self.ui.theme) {
            self.outline(outline.inset(-farther), (GAP + farther) as f32, is_plain);
        }
        self.ui.canvas.unfade();
    }

    fn outline(&mut self, outline: Rect, gap: f32, is_plain: bool) {
        let theme = self.ui.theme;
        let radius = theme.button.normal.radius[0].min(10.0);
        let round = |out: f32| if radius > 0.0 { [radius + gap + out; 4] } else { [0.0; 4] };
        if !is_plain {
            for (step, share) in LIGHT.into_iter().enumerate() {
                let out = step as i32 + 1;
                let light = Fill::Solid(theme.agent.alpha(share));
                self.ui.canvas.ring(outline.inset(-out).into(), round(out as f32), 1.0, &light);
            }
        }
        let width = if is_plain { 3.0 } else { 2.0 };
        self.ui.canvas.ring(outline.into(), round(0.0), width, &Fill::Solid(theme.agent));
    }
}

/// Outlines that would cross are one around both.
fn all_outlines(
    outlined: &Outlined,
    frame: &Placed,
    part: &WindowPart,
    boxes: &[Placed],
    theme: &Theme,
) -> Vec<Rect> {
    let mut all: Vec<Rect> = Vec::new();
    for place in outlined.parts.iter().filter_map(|it| place_of(it, frame, part, boxes, theme)) {
        let mut outline = around(place);
        while let Some(at) = all.iter().position(|other| is_over(*other, outline)) {
            outline = outline.union(all.remove(at));
        }
        all.push(outline);
    }
    all
}

fn is_over(one: Rect, other: Rect) -> bool {
    let both = one.intersect(other);
    both.w > 0 && both.h > 0
}

/// Where a part is on the screen, and the area in which it can show.
fn place_of(
    outlined: &OutlinedPart,
    frame: &Placed,
    part: &WindowPart,
    boxes: &[Placed],
    theme: &Theme,
) -> Option<(Rect, Rect)> {
    if outlined.path.is_empty() {
        return Some((part.content.inset(GAP * 2), part.content));
    }
    let mut node = &*frame.node;
    for index in &outlined.path {
        node = node.children().get(*index).copied()?;
    }
    let mut inside = Vec::new();
    add_all(node, &mut inside);
    let is_inside = |placed: &&Placed| inside.iter().any(|it| ptr::eq(*it, &*placed.node));
    let mut found = boxes.iter().filter(is_inside);
    let first = found.next()?;
    if let (Some(column), Parts::Rows(rows)) = (outlined.column, &first.parts) {
        let (x, w) = *rows.columns.get(column)?;
        let end = rows.rows.last().map_or(rows.header.bottom(), |(_, row)| row.bottom());
        let h = end.min(rows.view.bottom()) - rows.header.y;
        // The room between two columns belongs to the left one.
        return Some((Rect::new(x, rows.header.y, w - GAP, h), first.clip));
    }
    if let (UiNode::Text { style, .. }, Parts::Lines(lines)) = (node, &first.parts) {
        // Words have no edge of their own, so they need more air beside them. Below them there can be too much.
        let h = first.rect.h.min(lines.len() as i32 * line_height(theme, *style));
        let Rect { x, w, .. } = first.rect;
        return Some((Rect { x: x - GAP, w: w + GAP * 2, h, ..first.rect }, first.clip));
    }
    Some((found.fold(first.rect, |all, placed| all.union(placed.rect)), first.clip))
}

fn add_all<'a>(node: &'a UiNode, all: &mut Vec<&'a UiNode>) {
    all.push(node);
    node.children().into_iter().for_each(|child| add_all(child, all));
}

/// All four sides show, also at the edge of the window, and as far from the widget as the opposite one. What is
/// scrolled out of view gets a short line at the edge where it is.
fn around((place, clip): (Rect, Rect)) -> Rect {
    let room = clip.inset(1);
    let line = |y| Rect::new(place.x + (place.w - EDGE.0) / 2, y, EDGE.0, EDGE.1).intersect(room);
    if place.y >= clip.bottom() {
        return line(room.bottom() - EDGE.1);
    }
    if place.bottom() <= clip.y {
        return line(room.y);
    }
    let shown = place.intersect(room);
    let beside = GAP.min(shown.x - room.x).min(room.right() - shown.right());
    let above = GAP.min(shown.y - room.y).min(room.bottom() - shown.bottom());
    Rect::new(shown.x - beside, shown.y - above, shown.w + beside * 2, shown.h + above * 2)
}

#[cfg(test)]
#[path = "outlines_tests.rs"]
mod tests;

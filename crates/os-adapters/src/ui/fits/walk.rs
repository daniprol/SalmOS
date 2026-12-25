//! Goes through a window from the outside in. On the way it learns how much room each widget has,
//! and why it is not more.

use std::collections::HashMap;
use std::ptr;

use os_core::UiNode;
use os_look::Theme;

use super::widget::{THIN, find_in_status_line, find_in_widget};
use super::{Fault, Finding, Spot, Why};
use crate::ui::layout::{Parts, Placed, Strip, natural_size};
use crate::ui::rect::Rect;

/// Wide enough for any label, to learn how wide a widget wants to be.
const ANY_W: i32 = 4000;

/// What is wrong in a window. `boxes` is what the layout made of it.
pub fn walk<'t, 'a: 't>(
    window: &UiNode,
    boxes: impl Iterator<Item = &'t Placed<'a>>,
    theme: &'t Theme,
) -> Vec<Finding> {
    let mut walk = Walk { theme, boxes: HashMap::new(), found: Vec::new() };
    for placed in boxes {
        // A widget with several grounds has its own box first.
        walk.boxes.entry(ptr::from_ref(&*placed.node)).or_insert(placed);
    }
    walk.window(window);
    walk.found
}

struct Walk<'t, 'a> {
    theme: &'t Theme,
    /// By the address of the widget.
    boxes: HashMap<*const UiNode, &'t Placed<'a>>,
    found: Vec<Finding>,
}

impl<'t, 'a> Walk<'t, 'a> {
    fn placed(&self, node: &UiNode) -> Option<&'t Placed<'a>> {
        self.boxes.get(&ptr::from_ref(node)).copied()
    }

    fn window(&mut self, node: &UiNode) {
        let Some(placed) = self.placed(node) else { return };
        let Parts::Window(part) = &placed.parts else { return };
        let scrolled = part.scroll.as_ref().map(|area| area.view.bottom() + area.max);
        let bottom = scrolled.unwrap_or(part.content.bottom());
        let is_flush = matches!(node, UiNode::Window { flush: true, .. });
        for child in node.children() {
            // From edge to edge there is something else right below each part.
            let own = self.placed(child).filter(|_| is_flush).map(|it| it.rect.bottom());
            let spot = Spot {
                right: part.content.right(),
                bottom: Some(own.map_or(bottom, |own| own.min(bottom))),
                wide: Why::Window { w: placed.rect.w },
                high: Why::Floor,
            };
            self.widget(child, spot);
        }
    }

    fn widget(&mut self, node: &UiNode, spot: Spot) {
        let Some(placed) = self.placed(node) else { return };
        let w = placed.rect.w;
        match node {
            UiNode::Window { .. } => self.window(node),
            UiNode::Row { children, .. } => self.row(node, children, placed, spot),
            UiNode::Grid { cols, children, .. } => {
                for child in children {
                    let Some(cell) = self.placed(child) else { continue };
                    let wide = Why::Grid { cols: *cols, cell_w: cell.rect.w };
                    self.widget(child, Spot { right: cell.rect.right(), wide, ..spot });
                }
            }
            UiNode::SplitPane { left, right, .. } => {
                let bottom = spot.bottom.map(|bottom| bottom.min(placed.rect.bottom()));
                self.side(left, "the left side of a SplitPane", w, Spot { bottom, ..spot });
                self.side(right, "the right side of a SplitPane", w, Spot { bottom, ..spot });
            }
            UiNode::Scroll { children, .. } => {
                find_in_widget(placed, spot, self.theme, &mut self.found);
                let inside = Spot { right: placed.rect.right(), bottom: None, ..spot };
                children.iter().for_each(|child| self.widget(child, inside));
            }
            UiNode::Text { content, .. } if placed.parts == Parts::Strip(Strip::Status) => {
                find_in_status_line(placed, content, self.theme, &mut self.found);
            }
            _ => {
                find_in_widget(placed, spot, self.theme, &mut self.found);
                node.children().into_iter().for_each(|child| self.widget(child, spot));
            }
        }
    }

    fn row(&mut self, node: &UiNode, children: &[UiNode], placed: &Placed, spot: Spot) {
        let row = placed.rect;
        let boxes: Vec<(&UiNode, Rect)> =
            children.iter().filter_map(|it| Some((it, self.placed(it)?.rect))).collect();
        let is_strip = matches!(placed.parts, Parts::MenuBar | Parts::Strip(_));
        let spot = Spot {
            high: if is_strip { Why::Toolbar } else { spot.high },
            bottom: if is_strip { Some(row.bottom()) } else { spot.bottom },
            ..spot
        };
        if placed.parts == Parts::MenuBar {
            return self.menu_bar(&boxes, row, spot);
        }
        let left = boxes.iter().map(|(_, it)| it.x).min().unwrap_or(row.x);
        let right = boxes.iter().map(|(_, it)| it.right()).max().unwrap_or(row.x);
        let missing: i32 = boxes.iter().map(|(child, it)| self.missing_width(child, it.w)).sum();
        // A toolbar has the same space at both ends.
        let has = row.w - (left - row.x) * 2;
        let (row, needs) = (ptr::from_ref(node), right - left + missing);
        let wide = Why::Row { row, needs, has, count: children.len() };
        for (index, (child, own)) in boxes.iter().enumerate() {
            // Beside the last one there is nothing that it could cover.
            let is_last = index + 1 == boxes.len();
            let right = if is_last { spot.right } else { own.right() };
            self.widget(child, Spot { right, wide, ..spot });
        }
    }

    /// Its menus start at the left and its texts at the right, so they can meet.
    fn menu_bar(&mut self, boxes: &[(&UiNode, Rect)], bar: Rect, spot: Spot) {
        let is_text = |child: &UiNode| matches!(child, UiNode::Text { .. });
        let menus = boxes.iter().filter(|(child, _)| !is_text(child)).map(|(_, it)| it.right());
        let texts = boxes.iter().filter(|(child, _)| is_text(child)).map(|(_, it)| it.x);
        let texts_from = texts.min().unwrap_or(bar.right());
        let missing = menus.max().unwrap_or(bar.x) - texts_from;
        let wide = Why::MenuBar { needs: bar.w + missing.max(0), has: bar.w };
        for (child, _) in boxes {
            let right = if is_text(child) { bar.right() } else { texts_from };
            self.widget(child, Spot { right, wide, ..spot });
        }
    }

    /// What a row took from the label of a widget, because there was not enough for all.
    fn missing_width(&self, node: &UiNode, w: i32) -> i32 {
        match node {
            UiNode::Button { .. } | UiNode::Checkbox { .. } => {
                (natural_size(node, ANY_W, self.theme).w - w).max(0)
            }
            _ => 0,
        }
    }

    /// One side of a `SplitPane` that is `whole` pixels wide.
    fn side(&mut self, node: &UiNode, who: &str, whole: i32, spot: Spot) {
        let Some(placed) = self.placed(node) else {
            self.found.push(Finding { who: who.into(), fault: Fault::LeftOut, why: Why::Beside });
            return;
        };
        // From edge to edge of a window, texts are in the middle of their side.
        let w = if placed.clip.w < whole { placed.clip.w } else { placed.rect.w };
        let wide = Why::Side { w };
        if w < THIN {
            self.found.push(Finding { who: who.into(), fault: Fault::Thin, why: wide });
            return;
        }
        self.widget(node, Spot { right: placed.rect.right(), wide, ..spot });
    }
}

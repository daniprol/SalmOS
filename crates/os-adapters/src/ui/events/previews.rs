//! The arrow keys on a page of `Preview`s, such as the themes in Settings. They move the keyboard
//! from one to the next, and Enter chooses.

use os_core::UiNode;

use super::{Controller, Key, Scene, find};
use crate::ui::rect::Rect;
use crate::ui::view_state::WidgetKey;

impl Controller {
    /// Returns false when the key is not about previews. Without a widget that has the keyboard,
    /// the first arrow goes to the chosen preview.
    pub(super) fn move_between_previews(&mut self, key: Key, scene: Scene) -> bool {
        let Some(front) = scene.desktop.focused.as_deref() else { return false };
        let previews: Vec<(WidgetKey, Rect, bool)> = scene
            .layout
            .all()
            .filter(|placed| placed.window == front)
            .filter_map(|placed| match &*placed.node {
                UiNode::Preview { selected, .. } => {
                    Some((find::placed_key(placed), placed.rect, *selected))
                }
                _ => None,
            })
            .collect();
        let is_arrow = matches!(key, Key::Up | Key::Down | Key::Left | Key::Right);
        let next = match &self.view.focus {
            None if is_arrow => previews.iter().position(|(.., selected)| *selected).or(Some(0)),
            None => return false,
            Some(focus) => {
                let Some(at) = previews.iter().position(|(key, ..)| key == focus) else {
                    return false;
                };
                let rects: Vec<Rect> = previews.iter().map(|(_, rect, _)| *rect).collect();
                match key {
                    Key::Left => at.checked_sub(1),
                    Key::Right => Some(at + 1),
                    Key::Up | Key::Down => in_next_row(&rects, at, key == Key::Down),
                    Key::Home => Some(0),
                    Key::End => previews.len().checked_sub(1),
                    _ => return false,
                }
            }
        };
        if previews.is_empty() {
            return false;
        }
        if let Some((key, ..)) = next.and_then(|next| previews.get(next)) {
            self.view.focus = Some(key.clone());
            self.scroll_into_view(key, scene);
        }
        true
    }
}

/// The one in the row below or above that is closest to the same column.
fn in_next_row(rects: &[Rect], at: usize, down: bool) -> Option<usize> {
    let from = rects[at];
    let away = |rect: &Rect| if down { rect.y - from.y } else { from.y - rect.y };
    let others = rects.iter().enumerate().filter(|(_, rect)| away(rect) > 0);
    others.min_by_key(|(_, rect)| (away(rect), (rect.x - from.x).abs())).map(|(index, _)| index)
}

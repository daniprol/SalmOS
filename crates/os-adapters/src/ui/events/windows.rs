//! Moving, resizing, closing, minimizing and zooming windows with the mouse.

use os_core::Message;
use os_look::widgets::Act;
use serde_json::json;

use super::follow::{Dropped, place};
use super::mouse::Grab;
use super::{Controller, Scene, find, os_message};
use crate::ui::hit::Hit;
use crate::ui::layout::Parts;
use crate::ui::rect::Rect;

/// Windows can't be made smaller. The same as in the engine.
const MIN_WINDOW: (i32, i32) = (200, 120);
/// How much of a window stays above the taskbar, so that it can be dragged back.
pub const TITLE_LEFT: i32 = 28;

impl Controller {
    pub(super) fn grab_window(&mut self, id: String, resize: bool, scene: Scene) {
        let frame = scene.layout.windows.iter().filter_map(|boxes| boxes.first());
        let rect = frame.filter(|frame| frame.window == id).map(|frame| frame.rect).next();
        if let Some(from) = rect {
            self.hold(Grab::Window { id, from, resize });
        }
    }

    pub(super) fn press_title_button(&mut self, button: Hit, now_ms: u64) -> Option<Message> {
        let Hit::TitleButton { window, action } = button else { return None };
        let msg_type = match action {
            Act::Close => "os.close",
            Act::Minimize => return Some(self.minimize(&window, now_ms)),
            Act::Zoom => "os.zoom",
        };
        Some(os_message(&window, msg_type, json!({})))
    }

    pub(super) fn minimize(&mut self, window: &str, now_ms: u64) -> Message {
        self.minimized.insert(window.into(), now_ms);
        os_message(window, "os.minimize", json!({}))
    }

    pub(super) fn drop_window(
        &mut self,
        id: &str,
        from: Rect,
        resize: bool,
        scene: Scene,
    ) -> Option<Message> {
        let to = self.view.dragging.as_ref().map(|(_, rect)| *rect).filter(|to| *to != from);
        let (Some(to), Some(window)) = (to, find::window(scene.desktop, id)) else {
            self.view.dragging = None;
            return None;
        };
        self.dropped = Some(Dropped { at_ms: scene.now_ms, from: place(window) });
        Some(if resize {
            // The sign below the title is not a part of the app's own height.
            let frame = scene.layout.windows.iter().filter_map(|boxes| boxes.first());
            let sign_h =
                frame.filter(|frame| frame.window == id).find_map(|frame| match &frame.parts {
                    Parts::Window(part) => part.sign.as_ref().map(|sign| sign.place.h),
                    _ => None,
                });
            let sign_h = sign_h.unwrap_or(0);
            os_message(id, "os.resize", json!({ "w": to.w, "h": to.h - sign_h }))
        } else {
            os_message(id, "os.move", json!({ "x": to.x, "y": to.y }))
        })
    }
}

/// Where a window is after dragging it. Its title bar can't go off the screen or
/// under the taskbar.
pub fn drag_window(from: Rect, (dx, dy): (i32, i32), resize: bool, scene: Scene) -> Rect {
    if resize {
        let (min_w, min_h) = MIN_WINDOW;
        return Rect { w: (from.w + dx).max(min_w), h: (from.h + dy).max(min_h), ..from };
    }
    let bar = scene.layout.bar.first().map_or(Rect::new(0, i32::MAX, 0, 0), |bar| bar.rect);
    let (top, bottom) = if bar.y == 0 { (bar.h, i32::MAX) } else { (0, bar.y) };
    let y = (from.y + dy).min(bottom - TITLE_LEFT).max(top);
    Rect { x: from.x + dx, y, ..from }
}

//! The open windows: their order, places and sizes.

use os_core::{App, OsError, UiNode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{BAR_HEIGHT, BAR_ID, DESKTOP_ID};

const DEFAULT_SCREEN: (i32, i32) = (640, 400);
const DEFAULT_SIZE: (i32, i32) = (280, 200);
const MIN_SIZE: (i32, i32) = (120, 80);
/// How much of a title bar always stays on the screen, so that it can be dragged back.
const REACHABLE: (i32, i32) = (40, 16);
/// New windows open one step further down and right, and start over after this many.
const CASCADE_STEP: i32 = 20;
const CASCADE_LENGTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// A suggestion from the agent. Pressing it sends `msg_type` to the window.
#[derive(Debug, Clone, PartialEq)]
pub struct Hint {
    pub label: String,
    pub msg_type: String,
    pub payload: Value,
}

pub struct Window {
    pub id: String,
    pub app: Box<dyn App>,
    /// The app's name in the registry, or the name an agent gave it.
    pub app_id: String,
    /// The code of an app that an agent wrote. Such an app is not in the registry.
    pub source: Option<String>,
    pub rect: Rect,
    /// Where the window goes back to. Only set while it is zoomed.
    pub unzoomed: Option<Rect>,
    pub minimized: bool,
    pub error: Option<String>,
    pub hint: Option<Hint>,
    /// The prompt that the agent is working on.
    pub busy: Option<String>,
}

impl Window {
    pub fn wants_files_changed(&self) -> bool {
        self.app.available_messages().iter().any(|name| name == "files_changed")
    }
}

/// All windows, back to front.
pub struct Windows {
    list: Vec<Window>,
    screen: (i32, i32),
}

impl Default for Windows {
    fn default() -> Self {
        Windows { list: Vec::new(), screen: DEFAULT_SCREEN }
    }
}

impl Windows {
    pub fn iter(&self) -> impl Iterator<Item = &Window> {
        self.list.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Window> {
        self.list.iter_mut()
    }

    pub fn get(&self, id: &str) -> Option<&Window> {
        self.list.iter().find(|window| window.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Window> {
        self.list.iter_mut().find(|window| window.id == id)
    }

    /// Like `get_mut`, for messages about a window that has to exist.
    pub fn find_mut(&mut self, id: &str) -> Result<&mut Window, OsError> {
        self.get_mut(id).ok_or_else(|| OsError::UnknownWindow(id.into()))
    }

    /// The window that gets the keyboard: the one in front that can be seen.
    pub fn front(&self) -> Option<&Window> {
        self.list.iter().rfind(|window| !window.minimized)
    }

    /// The window of an installed app that was in front last.
    pub fn latest_of(&self, app_id: &str) -> Option<String> {
        let is_open = |window: &&Window| window.app_id == app_id && window.source.is_none();
        self.list.iter().rfind(is_open).map(|window| window.id.clone())
    }

    /// `notes`, or `notes-2` when there is one already.
    pub fn free_id(&self, app_id: &str) -> String {
        let is_free = |id: &str| id != BAR_ID && id != DESKTOP_ID && self.get(id).is_none();
        if is_free(app_id) {
            return app_id.into();
        }
        let mut number = 2;
        loop {
            let id = format!("{app_id}-{number}");
            if is_free(&id) {
                return id;
            }
            number += 1;
        }
    }

    /// Opens a window in front, in the size that the app asks for.
    pub fn open(&mut self, app_id: &str, app: Box<dyn App>, source: Option<String>) -> &mut Window {
        let (w, h) = match app.view() {
            UiNode::Window { w, h, .. } if w > 0 && h > 0 => (w, h),
            _ => DEFAULT_SIZE,
        };
        let step = (self.list.len() % CASCADE_LENGTH) as i32 * CASCADE_STEP;
        let (w, h) = self.fitting_size(w, h);
        // The first windows leave the desktop icons at the left visible.
        let (x, y) = (96 + step, BAR_HEIGHT + 12 + step);
        let rect = Rect {
            x: x.min(self.screen.0 - w).max(0),
            y: y.min(self.screen.1 - h).max(BAR_HEIGHT),
            w,
            h,
        };
        self.add(Window {
            id: self.free_id(app_id),
            app,
            app_id: app_id.into(),
            source,
            rect,
            unzoomed: None,
            minimized: false,
            error: None,
            hint: None,
            busy: None,
        })
    }

    /// Adds a window in front of the others.
    pub fn add(&mut self, window: Window) -> &mut Window {
        let index = self.list.len();
        self.list.push(window);
        &mut self.list[index]
    }

    pub fn close(&mut self, id: &str) -> Result<(), OsError> {
        let index = self.index(id)?;
        self.list.remove(index);
        Ok(())
    }

    pub fn focus(&mut self, id: &str) -> Result<(), OsError> {
        let index = self.index(id)?;
        self.list[index..].rotate_left(1);
        self.find_mut(id)?.minimized = false;
        Ok(())
    }

    pub fn zoom(&mut self, id: &str) -> Result<(), OsError> {
        let full = self.full_rect();
        let window = self.find_mut(id)?;
        match window.unzoomed.take() {
            Some(rect) => window.rect = rect,
            None => {
                window.unzoomed = Some(window.rect);
                window.rect = full;
            }
        }
        Ok(())
    }

    pub fn move_to(&mut self, id: &str, x: i32, y: i32) -> Result<(), OsError> {
        let rect = self.find_mut(id)?.rect;
        self.place(id, Rect { x, y, ..rect })
    }

    pub fn resize(&mut self, id: &str, w: i32, h: i32) -> Result<(), OsError> {
        let rect = self.find_mut(id)?.rect;
        self.place(id, Rect { w, h, ..rect })
    }

    /// The width and height of the desktop.
    pub fn screen(&self) -> (i32, i32) {
        self.screen
    }

    /// Changes the size of the desktop and brings back windows that would be lost.
    pub fn set_screen(&mut self, w: i32, h: i32) {
        self.screen = (w, h);
        let full = self.full_rect();
        for index in 0..self.list.len() {
            let rect = self.reachable(self.list[index].rect);
            let window = &mut self.list[index];
            window.rect = if window.unzoomed.is_some() { full } else { rect };
        }
    }

    /// Moving or resizing a zoomed window makes it a normal one again.
    fn place(&mut self, id: &str, rect: Rect) -> Result<(), OsError> {
        let rect = self.reachable(rect);
        let window = self.find_mut(id)?;
        window.rect = rect;
        window.unzoomed = None;
        Ok(())
    }

    fn reachable(&self, rect: Rect) -> Rect {
        let (w, h) = self.fitting_size(rect.w, rect.h);
        let (right, bottom) = (self.screen.0 - REACHABLE.0, self.screen.1 - REACHABLE.1);
        Rect {
            x: rect.x.min(right).max(REACHABLE.0 - w),
            y: rect.y.min(bottom).max(BAR_HEIGHT),
            w,
            h,
        }
    }

    fn fitting_size(&self, w: i32, h: i32) -> (i32, i32) {
        let full = self.full_rect();
        (w.min(full.w).max(MIN_SIZE.0), h.min(full.h).max(MIN_SIZE.1))
    }

    fn full_rect(&self) -> Rect {
        Rect { x: 0, y: BAR_HEIGHT, w: self.screen.0, h: self.screen.1 - BAR_HEIGHT }
    }

    fn index(&self, id: &str) -> Result<usize, OsError> {
        let index = self.list.iter().position(|window| window.id == id);
        index.ok_or_else(|| OsError::UnknownWindow(id.into()))
    }
}

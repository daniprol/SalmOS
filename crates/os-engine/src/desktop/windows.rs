//! The open windows: their order, places and sizes.

use os_core::{App, OsError, Place, Rect, Side, Sizes, UiNode, ViewOf};

use super::parts::PartOf;
use super::room::{is_tall, room_for};
use super::{BAR_ID, DESKTOP_ID};
use crate::builds::Trial;
use crate::harness::AGENT_NAME;
use crate::history::Author;
use crate::permissions::HINT_NAME;

const DEFAULT_AREA: Rect = Rect { x: 0, y: 0, w: 1280, h: 684 };
const DEFAULT_SIZE: (i32, i32) = (480, 340);
const MIN_SIZE: (i32, i32) = (200, 120);
/// How much of a title bar always stays on the screen, so that it can be dragged back.
const REACHABLE: (i32, i32) = (72, 28);
/// The first window opens here in the area for windows, so that two columns of desktop icons stay
/// visible.
const FIRST_PLACE: (i32, i32) = (188, 20);
/// New windows open in one of this many steps from the first place to the bottom right corner.
const STEPS: i32 = 8;
/// Names that no window can have, because they mean something else as a window or as an actor.
const RESERVED: [&str; 4] = [BAR_ID, DESKTOP_ID, AGENT_NAME, HINT_NAME];

pub fn is_reserved(id: &str) -> bool {
    RESERVED.contains(&id)
}

pub struct Window {
    pub id: String,
    pub app: Box<dyn App>,
    /// The app's name in the registry, or the name an agent gave it.
    pub app_id: String,
    /// The code of an app that an agent wrote. Such an app is not in the registry.
    pub source: Option<String>,
    /// Set when the person tries an app that is not installed.
    pub trial: Option<Trial>,
    pub place: Place,
    pub error: Option<String>,
    /// Its app is doing what it still has to do before the window closes.
    pub is_closing: bool,
    /// Somebody closed it, and it waits until its app has saved everything.
    pub closes_for: Option<Author>,
    /// The version of the history that its app was told about.
    pub history_seen: u64,
    /// The app whose memory this window keeps, see [`crate::drawer::memory`]. No two windows have the
    /// same.
    pub memory: Option<String>,
    /// Set when it is only another view of the app in another window, see [`super::views`].
    pub view_of: Option<ViewOf>,
    /// Set when it only shows inside of another window, see [`super::parts`].
    pub part_of: Option<PartOf>,
    /// The id of the device that shows it, see [`crate::runtime`]. `None` for this computer.
    pub screen: Option<String>,
    /// Where it was here before it went to another screen.
    pub home: Option<Place>,
    /// It is in a workspace that is not on the screen, or the other way round, see [`super::spaces`].
    pub is_away: bool,
}

impl Window {
    /// The window of an original app.
    pub fn new(id: String, app_id: &str, app: Box<dyn App>, rect: Rect) -> Self {
        Window {
            id,
            app,
            app_id: app_id.into(),
            source: None,
            trial: None,
            place: Place { rect, unzoomed: None, side: None, minimized: false, resized: false },
            error: None,
            is_closing: false,
            closes_for: None,
            history_seen: 0,
            memory: None,
            view_of: None,
            part_of: None,
            screen: None,
            home: None,
            is_away: false,
        }
    }

    pub fn wants_files_changed(&self) -> bool {
        self.wants("files_changed")
    }

    /// Whether the app asked for a message that the OS sends by itself. A second view doesn't, because the
    /// main window has it already.
    pub fn wants(&self, msg_type: &str) -> bool {
        self.view_of.is_none() && self.app.available_messages().iter().any(|name| name == msg_type)
    }

    /// Whether it is on the screen of this computer now.
    pub fn is_visible(&self) -> bool {
        self.is_on(None)
    }

    /// The same for the screen of a device. That one is not in a workspace: it keeps what it has.
    pub fn is_on(&self, screen: Option<&str>) -> bool {
        let is_away = self.is_away && screen.is_none();
        !self.place.minimized && !is_away && self.screen.as_deref() == screen
    }

    /// Whether anybody can see it, here or on the screen of a device.
    pub fn is_seen(&self) -> bool {
        self.is_on(self.screen.as_deref())
    }

    /// Whether an agent wrote the app or a part of it.
    pub fn runs_agent_code(&self) -> bool {
        self.source.is_some() || was_patched(self.app.as_ref())
    }
}

pub fn was_patched(app: &dyn App) -> bool {
    !app.snapshot().patches.is_empty()
}

/// All windows, back to front.
pub struct Windows {
    list: Vec<Window>,
    /// The apps that only show as a part of a window. Whoever goes through all windows doesn't get them, and
    /// whoever knows the id does.
    parts: Vec<Window>,
    /// The ids of the devices that are second screens now.
    pub screens: Vec<String>,
    /// The screen without the taskbar.
    area: Rect,
    /// How large the person wants texts and more. New windows are larger too.
    sizes: Sizes,
}

impl Default for Windows {
    fn default() -> Self {
        Windows {
            list: Vec::new(),
            parts: Vec::new(),
            screens: Vec::new(),
            area: DEFAULT_AREA,
            sizes: Sizes::default(),
        }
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
        self.list.iter().chain(&self.parts).find(|window| window.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Window> {
        self.list.iter_mut().chain(&mut self.parts).find(|window| window.id == id)
    }

    pub fn parts(&self) -> impl Iterator<Item = &Window> {
        self.parts.iter()
    }

    pub fn parts_mut(&mut self) -> impl Iterator<Item = &mut Window> {
        self.parts.iter_mut()
    }

    pub fn add_part(&mut self, window: Window) {
        self.parts.push(window);
    }

    /// Like `get_mut`, for messages about a window that has to exist.
    pub fn find_mut(&mut self, id: &str) -> Result<&mut Window, OsError> {
        self.get_mut(id).ok_or_else(|| OsError::UnknownWindow(id.into()))
    }

    /// The window that gets the keyboard: the one in front that can be seen.
    pub fn front(&self) -> Option<&Window> {
        self.front_on(None)
    }

    /// The same on the screen of a device.
    pub fn front_on(&self, screen: Option<&str>) -> Option<&Window> {
        self.list.iter().rfind(|window| window.is_on(screen))
    }

    /// The window of an app that was in front last. A saved app has a `source`.
    pub fn latest_of(&self, app_id: &str, source: Option<&str>) -> Option<String> {
        let is_open = |window: &&Window| {
            let is_it = window.app_id == app_id && window.source.as_deref() == source;
            is_it && window.view_of.is_none() && !window.is_away
        };
        self.list.iter().rfind(is_open).map(|window| window.id.clone())
    }

    /// `notes`, or `notes-2` when there is one already or `was_used` knows one.
    pub fn free_id(&self, app_id: &str, was_used: impl Fn(&str) -> bool) -> String {
        let is_free = |id: &str| !is_reserved(id) && self.get(id).is_none() && !was_used(id);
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

    /// Opens a window in front, in the size that the app asks for, or larger when its content needs
    /// more. `was_used` says which ids belong to earlier windows that undo can bring back.
    pub fn open(
        &mut self,
        app_id: &str,
        app: Box<dyn App>,
        source: Option<String>,
        was_used: impl Fn(&str) -> bool,
    ) -> &mut Window {
        let (w, h) = self.size_for(&app.view(), self.sizes);
        let rect = self.free_place(w, h);
        let id = self.free_id(app_id, was_used);
        self.add(Window { source, ..Window::new(id, app_id, app, rect) })
    }

    /// The place farthest from the visible windows, on the diagonal line from the first place to the
    /// bottom right corner. There every window shows its title bar and a part of its content.
    fn free_place(&self, w: i32, h: i32) -> Rect {
        const MARGIN: i32 = 8;
        let Rect { x: left, y: top, w: area_w, h: area_h } = self.area;
        // On a large screen the second window is beside the first one, not far away from it.
        let right = (area_w - w - MARGIN).min(FIRST_PLACE.0 + w + MARGIN);
        let bottom = (area_h - h - MARGIN).min(FIRST_PLACE.1 + h / 2);
        // A window that needs the whole screen covers the icons.
        let first = (FIRST_PLACE.0.min(right).max(0), FIRST_PLACE.1.min(bottom).max(0));
        let (left, right) = (left + first.0, left + right);
        let (top, bottom) = (top + first.1, top + bottom);
        let place = |step| {
            let x = left + (right - left).max(0) * step / STEPS;
            let y = top + (bottom - top).max(0) * step / STEPS;
            Rect { x, y, w, h }
        };
        let distance = |rect: &Rect| {
            let visible = self.list.iter().filter(|window| window.is_visible());
            let distances = visible.map(|window| {
                let other = window.place.rect;
                (other.x - rect.x).abs().max((other.y - rect.y).abs())
            });
            distances.min().unwrap_or(i32::MAX)
        };
        // Of several equal ones, the last one counts: the first place.
        (0..=STEPS).rev().map(place).max_by_key(distance).unwrap_or(place(0))
    }

    /// Adds a window in front of the others.
    pub fn add(&mut self, window: Window) -> &mut Window {
        let index = self.list.len();
        self.list.push(window);
        &mut self.list[index]
    }

    pub fn close(&mut self, id: &str) -> Result<(), OsError> {
        if let Some(index) = self.parts.iter().position(|window| window.id == id) {
            self.parts.remove(index);
            return Ok(());
        }
        let index = self.index(id)?;
        self.list.remove(index);
        Ok(())
    }

    pub fn focus(&mut self, id: &str) -> Result<(), OsError> {
        let index = self.index(id)?;
        self.list[index..].rotate_left(1);
        self.find_mut(id)?.place.minimized = false;
        Ok(())
    }

    pub fn zoom(&mut self, id: &str) -> Result<(), OsError> {
        self.fill(id, None)
    }

    pub fn snap(&mut self, id: &str, side: Side) -> Result<(), OsError> {
        self.fill(id, Some(side))
    }

    /// Fills the desktop or one half of it. The second time, the window goes back to its old place.
    fn fill(&mut self, id: &str, side: Option<Side>) -> Result<(), OsError> {
        let filled = self.part(side);
        let place = &mut self.find_mut(id)?.place;
        match place.unzoomed {
            Some(rect) if place.side == side => {
                (place.rect, place.unzoomed, place.side) = (rect, None, None);
            }
            old => {
                place.unzoomed = old.or(Some(place.rect));
                (place.rect, place.side) = (filled, side);
            }
        }
        Ok(())
    }

    /// One half of the desktop, or all of it.
    fn part(&self, side: Option<Side>) -> Rect {
        let Rect { x, y, w, h } = self.area;
        let left = w / 2;
        match side {
            None => self.area,
            Some(Side::Left) => Rect { x, y, w: left, h },
            Some(Side::Right) => Rect { x: x + left, y, w: w - left, h },
        }
    }

    pub fn move_to(&mut self, id: &str, x: i32, y: i32) -> Result<(), OsError> {
        let rect = self.find_mut(id)?.place.rect;
        self.put(id, Rect { x, y, ..rect })
    }

    pub fn resize(&mut self, id: &str, w: i32, h: i32) -> Result<(), OsError> {
        let place = &mut self.find_mut(id)?.place;
        place.resized = true;
        let rect = Rect { w, h, ..place.rect };
        self.put(id, rect)
    }

    /// Makes a window larger when its content needs more than it did, up to the size of the
    /// desktop. It never gets smaller, and never changes once somebody chose its size.
    pub fn grow(&mut self, id: &str) {
        let is_free = |window: &&Window| !window.place.resized && window.place.unzoomed.is_none();
        let Some(window) = self.get(id).filter(is_free) else { return };
        let (old, needed) = (window.place.rect, self.size_for(&window.app.view(), self.sizes));
        self.change_size(id, old.w.max(needed.0), old.h.max(needed.1));
    }

    /// Windows that still have their first size get the one for the new sizes.
    pub fn set_sizes(&mut self, sizes: Sizes) {
        let old = std::mem::replace(&mut self.sizes, sizes);
        if old == sizes {
            return;
        }
        let is_free = |window: &&Window| !window.place.resized && window.place.unzoomed.is_none();
        let free = self.list.iter().filter(is_free).map(|window| {
            let (view, rect) = (window.app.view(), window.place.rect);
            let (first, new) = (self.size_for(&view, old), self.size_for(&view, sizes));
            let is_first = (rect.w, rect.h) == first;
            let (w, h) = if is_first { new } else { (rect.w.max(new.0), rect.h.max(new.1)) };
            (window.id.clone(), w, h)
        });
        for (id, w, h) in free.collect::<Vec<_>>() {
            self.change_size(&id, w, h);
        }
    }

    fn change_size(&mut self, id: &str, w: i32, h: i32) {
        let Some(old) = self.get(id).map(|window| window.place.rect) else { return };
        let (w, h) = self.fitting_size(w, h);
        // What would grow over the edge of the desktop goes the other way.
        let Rect { x: left, y: top, w: area_w, h: area_h } = self.area;
        let x = old.x.min((left + area_w - w).max(left));
        let y = old.y.min((top + area_h - h).max(top));
        let rect = Rect {
            x: if w > old.w { x } else { old.x },
            y: if h > old.h { y } else { old.y },
            w,
            h,
        };
        if let Some(window) = self.get_mut(id) {
            window.place.rect = rect;
        }
    }

    /// The first size of a window, with room for larger texts.
    fn size_for(&self, view: &UiNode, sizes: Sizes) -> (i32, i32) {
        let ((w, h), (wider, higher)) = (first_size(view), sizes.window_factors());
        let larger = |length: i32, by: f32| (length as f32 * by).round() as i32;
        self.fitting_size(larger(w, wider), larger(h, higher))
    }

    /// The part of the screen that is for windows.
    pub fn area(&self) -> Rect {
        self.area
    }

    /// Changes the size of the desktop, also when everything on it gets larger. Windows that were completely
    /// on it stay so, and others are not lost.
    pub fn set_area(&mut self, area: Rect) {
        let old = std::mem::replace(&mut self.area, area);
        for index in 0..self.list.len() {
            let place = self.list[index].place;
            self.list[index].place.rect = match place.unzoomed {
                Some(_) => self.part(place.side),
                None if is_inside(place.rect, old) => self.inside(place.rect),
                None => self.reachable(place.rect),
            };
        }
    }

    fn inside(&self, rect: Rect) -> Rect {
        let ((w, h), area) = (self.fitting_size(rect.w, rect.h), self.area);
        Rect {
            x: rect.x.min(area.x + area.w - w).max(area.x),
            y: rect.y.min(area.y + area.h - h).max(area.y),
            w,
            h,
        }
    }

    /// Moving or resizing a zoomed window makes it a normal one again.
    fn put(&mut self, id: &str, rect: Rect) -> Result<(), OsError> {
        let rect = self.reachable(rect);
        let place = &mut self.find_mut(id)?.place;
        place.rect = rect;
        (place.unzoomed, place.side) = (None, None);
        Ok(())
    }

    fn reachable(&self, rect: Rect) -> Rect {
        let (w, h) = self.fitting_size(rect.w, rect.h);
        let Rect { x, y, w: area_w, h: area_h } = self.area;
        Rect {
            x: rect.x.min(x + area_w - REACHABLE.0).max(x + REACHABLE.0 - w),
            y: rect.y.min(y + area_h - REACHABLE.1).max(y),
            w,
            h,
        }
    }

    fn fitting_size(&self, w: i32, h: i32) -> (i32, i32) {
        let full = self.area;
        (w.min(full.w).max(MIN_SIZE.0), h.min(full.h).max(MIN_SIZE.1))
    }

    fn index(&self, id: &str) -> Result<usize, OsError> {
        let index = self.list.iter().position(|window| window.id == id);
        index.ok_or_else(|| OsError::UnknownWindow(id.into()))
    }
}

fn is_inside(rect: Rect, area: Rect) -> bool {
    let (right, bottom) = (area.x + area.w, area.y + area.h);
    rect.x >= area.x && rect.y >= area.y && rect.x + rect.w <= right && rect.y + rect.h <= bottom
}

/// The size that an app asks for. One without a height is as high as its content, or has the usual
/// height when it contains a list or a page.
pub fn first_size(view: &UiNode) -> (i32, i32) {
    let UiNode::Window { w, h, flush, .. } = view else { return DEFAULT_SIZE };
    let (least_w, least_h) = room_for(view);
    let w = if *w > 0 { *w } else { DEFAULT_SIZE.0 };
    let h = match *h {
        h if h > 0 => h,
        _ if *flush || is_tall(view) => DEFAULT_SIZE.1,
        _ => least_h,
    };
    (w.max(least_w), h.max(least_h))
}

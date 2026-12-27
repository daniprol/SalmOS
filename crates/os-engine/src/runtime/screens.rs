//! Second screens: another computer of the person that shows some windows of this one. A window is always on one
//! screen only, and goes back to its place at the end.

use os_core::{
    Actor, Desktop, IconName, MenuItem, Message, OsError, Place, Rect, SystemInfo, TextStyle,
    UiNode, tr, tr_with,
};
use serde_json::json;

use super::Runtime;
use crate::apps::AGENTS_ID;
use crate::desktop::{DESKTOP_ID, Window, text};
use crate::history::Author;

/// The first window on a second screen is here, and each next one a bit further.
const FIRST_PLACE: (i32, i32) = (40, 36);
const STEP: i32 = 32;

/// The messages about second screens. The person can also send them from another device.
pub(crate) fn moves_windows(msg_type: &str) -> bool {
    matches!(msg_type, "os.second_screen" | "os.end_screen" | "os.to_screen")
}

impl Runtime {
    pub fn is_screen(&self, id: &str) -> bool {
        self.windows.screens.iter().any(|screen| screen == id)
    }

    /// `os.second_screen`: a device shows windows of this desktop, or no longer.
    pub(crate) fn change_screen(&mut self, message: &Message, by: &Author) -> Result<(), OsError> {
        let id = self.device(text(message, "id")?)?.id.clone();
        if message.payload["on"] == false {
            self.end_screen(&id);
        } else if !self.is_screen(&id) {
            self.windows.screens.push(id.clone());
            // An empty screen would look broken, and this is what people want to see from the corner of an eye.
            let agents = json!({ "app": AGENTS_ID });
            let open = Message::new(message.actor.clone(), DESKTOP_ID, "os.open", agents);
            // Without that app the screen is empty at first.
            let _ = self.open(&open, by);
            if let Some(window) = self.windows.latest_of(AGENTS_ID, None) {
                self.move_to_screen(&window, Some(id))?;
            }
        }
        Ok(())
    }

    /// `os.to_screen`: moves a window to a second screen, or back with an empty `id`.
    pub(crate) fn change_screen_of(&mut self, message: &Message) -> Result<(), OsError> {
        let id = Some(text(message, "id")?).filter(|id| !id.is_empty());
        if id.is_some_and(|id| !self.is_screen(id)) {
            return Err(OsError::Invalid("this device is no second screen now".into()));
        }
        self.move_to_screen(&message.window_id, id.map(String::from))
    }

    fn move_to_screen(&mut self, window_id: &str, screen: Option<String>) -> Result<(), OsError> {
        let is_there = |window: &&Window| window.screen == screen;
        let count = self.windows.iter().filter(is_there).count() as i32;
        let window = self.windows.find_mut(window_id)?;
        if window.screen == screen {
            return Ok(());
        }
        match &screen {
            Some(_) => {
                window.home.get_or_insert(window.place);
                let (x, y) = (FIRST_PLACE.0 + count * STEP, FIRST_PLACE.1 + count * STEP);
                let old = window.place.unzoomed.unwrap_or(window.place.rect);
                let rect = Rect { x, y, ..old };
                window.place =
                    Place { rect, unzoomed: None, side: None, minimized: false, ..window.place };
            }
            None => window.place = window.home.take().unwrap_or(window.place),
        }
        window.screen = screen;
        self.windows.focus(window_id)?;
        self.version += 1;
        Ok(())
    }

    /// The other screens for a window, in the menu of its title.
    pub(crate) fn screen_items(&self, window: &Window) -> Vec<MenuItem> {
        let item = |id: &str, name: &str| {
            let words = tr_with("Move to {name}", &[("name", &name)]);
            MenuItem::new(format!("os.to_screen:{id}"), &words, IconName::Cast)
        };
        let screens = self.devices.list.iter().filter(|device| {
            self.is_screen(&device.id) && window.screen.as_ref() != Some(&device.id)
        });
        let here = window.screen.as_ref().map(|_| item("", &self.devices.own_name));
        here.into_iter().chain(screens.map(|device| item(&device.id, &device.name))).collect()
    }

    /// The device went away, or the person wants its windows back.
    pub fn end_screen(&mut self, id: &str) {
        if !self.is_screen(id) {
            return;
        }
        self.windows.screens.retain(|screen| screen != id);
        for window in self.windows.iter_mut().filter(|it| it.screen.as_deref() == Some(id)) {
            window.screen = None;
            window.place = window.home.take().unwrap_or(window.place);
        }
        self.version += 1;
    }

    /// What somebody opens on a second screen opens there.
    pub(crate) fn screen_of(&self, actor: &Actor) -> Option<String> {
        let Actor::Device(name) = actor else { return None };
        let device = self.devices.list.iter().find(|device| device.name == *name)?;
        self.is_screen(&device.id).then(|| device.id.clone())
    }

    /// The desktop of a second screen: its windows, and a bar that says what this is.
    pub fn desktop_on(&mut self, screen: &str) -> Desktop {
        let own = self.desktop();
        let system = self.system_on(Some(screen));
        let windows = self.windows_on(Some(screen));
        let mut bar = self.bar_with(&system);
        if let Some(UiNode::Row { children, .. }) = &mut bar {
            let words = tr_with("Second screen of {name}", &[("name", &self.devices.own_name)]);
            children.push(UiNode::text(words, TextStyle::Dim));
            let end = format!("os.end_screen:{screen}");
            children.push(UiNode::icon_button(
                &end,
                IconName::Close,
                tr("Stop using it as a screen"),
                true,
            ));
        }
        // The bar of this computer goes on with what it had.
        self.bar_with(&self.system_on(None));
        Desktop {
            bar,
            icons: Vec::new(),
            menus: Vec::new(),
            focused: self.windows.front_on(Some(screen)).map(|window| window.id.clone()),
            windows,
            second_screen: true,
            ..own
        }
    }

    /// The same as [`Runtime::system_info`], with the windows of one screen only.
    pub(crate) fn system_on(&self, screen: Option<&str>) -> SystemInfo {
        let mut system = self.system_info();
        let front = self.windows.front_on(screen).map(|window| window.id.clone());
        system.windows.retain(|info| {
            self.windows.get(&info.id).is_some_and(|window| window.screen.as_deref() == screen)
        });
        for info in &mut system.windows {
            info.focused = front.as_ref() == Some(&info.id);
            info.away &= screen.is_none();
        }
        system
    }
}

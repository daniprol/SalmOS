//! What agents do to the desktop itself: open windows, move them, change the theme. Each is a step
//! in the history, so that undo takes back everything that a request did.
//!
//! What a person arranges is no step, because they press undo to get their work back, not to move a
//! window. So undo leaves alone whatever is not as the agent left it any more.

use os_core::{ChangeKind, Message, OsError, Place, tr_with};

use crate::history::Author;
use crate::runtime::Runtime;

/// The `os.` messages that change how the desktop looks.
const ARRANGING: [&str; 9] = [
    "os.open",
    "os.view",
    "os.focus",
    "os.minimize",
    "os.zoom",
    "os.snap",
    "os.move",
    "os.resize",
    "os.theme",
];

pub(super) fn arranges(msg_type: &str) -> bool {
    ARRANGING.contains(&msg_type)
}

impl Runtime {
    /// Carries out a message of an agent, and records what is different afterwards.
    pub(super) fn arrange(&mut self, message: &Message, by: &Author) -> Result<(), OsError> {
        // These two are about the desktop, whatever window they name.
        let is_about_window = !matches!(&*message.msg_type, "os.open" | "os.theme");
        if is_about_window && self.is_trial(&message.window_id) {
            return self.carry_out(message, by);
        }
        self.check_moment(&by.actor)?;
        let seq = self.last_seq();
        let old_theme = self.theme.clone();
        let old_places: Vec<(String, Place)> =
            self.windows.iter().map(|window| (window.id.clone(), window.place)).collect();
        self.carry_out(message, by)?;

        if self.theme != old_theme {
            let name = self.themes.iter().find(|(id, _)| *id == self.theme);
            let label =
                tr_with("Theme: {name}", &[("name", &name.map_or(&self.theme, |(_, name)| name))]);
            let kind = ChangeKind::ThemeChanged { before: old_theme, after: self.theme.clone() };
            self.record(seq, by, &message.window_id, label, kind)?;
        }
        let places: Vec<(String, Place)> =
            self.windows.iter().map(|window| (window.id.clone(), window.place)).collect();
        for (id, after) in places {
            match old_places.iter().find(|(old_id, _)| *old_id == id) {
                None => self.record_opened(seq, by, &id)?,
                Some((_, before)) if *before != after => {
                    let label = tr_with(
                        "Arranged {title}",
                        &[("title", &self.app(&id).map_or("", |app| app.title()))],
                    );
                    let kind = ChangeKind::WindowPlaced { before: *before, after };
                    self.record(seq, by, &id, label, kind)?;
                }
                Some(_) => {}
            }
        }
        Ok(())
    }

    /// Records that an agent opened a window.
    pub(crate) fn record_opened(&mut self, seq: u64, by: &Author, id: &str) -> Result<(), OsError> {
        let window = self.windows.find_mut(id)?;
        let label = tr_with("Opened {title}", &[("title", &window.app.title())]);
        let kind = ChangeKind::WindowOpened { window: window.save(), timers: Vec::new() };
        self.record(seq, by, id, label, kind)
    }

    /// Undo or redo of a new place. What a person changed since then stays.
    pub(crate) fn move_back(&mut self, id: &str, from: Place, to: Place) {
        let Some(window) = self.windows.get_mut(id) else { return };
        let place = &mut window.place;
        let (now, old, new) = (&mut place.rect, from.rect, to.rect);
        if (now.x, now.y) == (old.x, old.y) {
            (now.x, now.y) = (new.x, new.y);
        }
        if (now.w, now.h) == (old.w, old.h) {
            (now.w, now.h) = (new.w, new.h);
            place.resized = to.resized;
        }
        if (place.unzoomed, place.side) == (from.unzoomed, from.side) {
            (place.unzoomed, place.side) = (to.unzoomed, to.side);
        }
        if place.minimized == from.minimized {
            place.minimized = to.minimized;
        }
        // The desktop may be smaller than it was then.
        self.windows.set_area(self.windows.area());
    }

    /// Undo or redo of a new theme, unless a person chose another one since then.
    pub(crate) fn change_theme_back(&mut self, from: &str, to: String) {
        if self.theme == from && self.themes.iter().any(|(id, _)| *id == to) {
            self.theme = to;
        }
    }
}

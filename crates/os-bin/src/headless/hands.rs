//! The commands that use the keyboard and the mouse of this screen, exactly as in the window. With
//! them a script can open the agent box, menus and tooltips, which are not in the tree.

use os_adapters::ui::events::{Input, Mods, press};
use os_core::{Keys, OsError, UiNode};
use os_engine::desktop::BAR_ID;

use super::commands::{Answer, first_word, news, text};
use super::{Headless, NEWS};

impl Headless {
    pub(super) fn key(&mut self, name: &str) -> Answer {
        self.use_hands([read_key(name)?, Input::Mods(Mods::default())])
    }

    /// Presses keys and holds Ctrl, Alt and the others down until `release`.
    pub(super) fn hold(&mut self, name: &str) -> Answer {
        self.use_hands([read_key(name)?])
    }

    pub(super) fn release(&mut self) -> Answer {
        self.use_hands([Input::Mods(Mods::default())])
    }

    pub(super) fn write(&mut self, words: &str) -> Answer {
        self.use_hands(words.chars().map(|letter| Input::Text(letter.into())))
    }

    pub(super) fn mouse(&mut self, place: &str) -> Answer {
        let (x, y) = self.find_place(place)?;
        self.use_hands([Input::MouseMove { x, y }])
    }

    pub(super) fn mouse_click(&mut self, place: &str) -> Answer {
        let (x, y) = self.find_place(place)?;
        let mods = Mods::default();
        self.use_hands([
            Input::MouseMove { x, y },
            Input::MouseDown { x, y, mods },
            Input::MouseUp { x, y },
        ])
    }

    /// Each input sees what the ones before it did.
    fn use_hands(&mut self, inputs: impl IntoIterator<Item = Input>) -> Answer {
        let known = news(&self.runtime.desktop());
        for input in inputs {
            for mut message in self.look()?.input(input) {
                message.actor = self.actor.clone();
                match self.runtime.dispatch(message) {
                    // As in the window: an undo with an empty history does nothing.
                    Ok(()) | Err(OsError::Invalid(_) | OsError::UnknownWindow(_)) => {}
                    Err(error) => return Err(text(error)),
                }
            }
            if let Some(words) = self.renderer.controller.new_search() {
                self.runtime.search(&words);
            }
            self.settle_for(NEWS).map_err(text)?;
        }
        self.outcome(&known)
    }

    /// `<window> <widget>` or `<x> <y>`.
    fn find_place(&mut self, place: &str) -> Result<(i32, i32), String> {
        let (first, second) = first_word(place);
        if let (Ok(x), Ok(y)) = (first.parse(), second.parse()) {
            return Ok((x, y));
        }
        // On the screen the taskbar and the icons have no window.
        let is_icon = |icon: &UiNode| icon.id() == Some(second);
        let desktop = self.runtime.desktop();
        let window = if first == BAR_ID || desktop.icons.iter().any(is_icon) { "" } else { first };
        let place = self.look()?.place_of(window, second);
        place.ok_or_else(|| format!("`{place:?}` is not on the screen", place = [first, second]))
    }
}

/// Such as `enter`, `ctrl+k` or `shift+tab`.
fn read_key(name: &str) -> Result<Input, String> {
    let keys: Keys = name.parse().map_err(text)?;
    press(&keys).ok_or_else(|| format!("there is no key `{name}`"))
}

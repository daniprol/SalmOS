//! The commands that use the keyboard and the mouse of this screen, exactly as in the window. With
//! them a script can open the agent box, menus and tooltips, which are not in the tree.

use os_adapters::ui::events::{Input, Mods, press};
use os_core::{Keys, Message, OsError, UiNode};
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

    pub(super) fn mouse_click(&mut self, place: &str, mods: Mods) -> Answer {
        let (x, y) = self.find_place(place)?;
        self.use_hands([
            Input::MouseMove { x, y },
            Input::MouseDown { x, y, mods },
            Input::MouseUp { x, y },
        ])
    }

    pub(super) fn mouse_double_click(&mut self, place: &str) -> Answer {
        let (x, y) = self.find_place(place)?;
        let known = news(&self.desktop());
        self.use_hands([Input::MouseMove { x, y }])?;
        for input in [
            Input::MouseDown { x, y, mods: Mods::default() },
            Input::MouseUp { x, y },
            Input::MouseDown { x, y, mods: Mods::default() },
            Input::MouseUp { x, y },
        ] {
            let messages = self.look()?.quick_input(input);
            self.dispatch_all(messages)?;
        }
        self.outcome(&known)
    }

    pub(super) fn right_click(&mut self, place: &str) -> Answer {
        let (x, y) = self.find_place(place)?;
        self.use_hands([Input::MouseMove { x, y }, Input::RightClick { x, y }])
    }

    /// `<place> to <place>`. The word can also be a part of a name, so every one is tried.
    pub(super) fn drag(&mut self, places: &str, lets_go: bool) -> Answer {
        const TO: &str = " to ";
        let mut problem =
            "drag needs two places: `drag files files 3 to files files 0`".to_string();
        for (at, _) in places.match_indices(TO) {
            let (from, to) = (&places[..at], &places[at + TO.len()..]);
            if let Err(error) = self.find_place(to) {
                problem = error;
                continue;
            }
            let (x, y) = match self.find_place(from) {
                Ok(place) => place,
                Err(error) => {
                    problem = error;
                    continue;
                }
            };
            let known = news(&self.desktop());
            let mods = Mods::default();
            self.use_hands([Input::MouseMove { x, y }, Input::MouseDown { x, y, mods }])?;
            // A long list may have to scroll now, as with the wheel during a drag.
            let (x, y) = self.find_place(to)?;
            let up = lets_go.then_some(Input::MouseUp { x, y });
            self.use_hands([Input::MouseMove { x, y }].into_iter().chain(up))?;
            return self.outcome(&known);
        }
        Err(problem)
    }

    /// Each input sees what the ones before it did.
    fn use_hands(&mut self, inputs: impl IntoIterator<Item = Input>) -> Answer {
        let known = news(&self.desktop());
        for input in inputs {
            let messages = self.look()?.input(input);
            self.dispatch_all(messages)?;
            if self.renderer.controller.takes_paste() {
                let messages = self.look()?.input(Input::paste());
                self.dispatch_all(messages)?;
            }
        }
        self.outcome(&known)
    }

    fn dispatch_all(&mut self, messages: Vec<Message>) -> Result<(), String> {
        for mut message in messages {
            message.actor = self.actor.clone();
            match self.dispatch(message) {
                // As in the window: an undo with an empty history does nothing.
                Ok(()) | Err(OsError::Invalid(_) | OsError::UnknownWindow(_)) => {}
                Err(error) => return Err(text(error)),
            }
        }
        if let Some(words) = self.renderer.controller.new_search() {
            self.runtime.search(&words);
        }
        self.settle_for(NEWS).map_err(text)
    }

    /// `<window> <widget>`, `<window> <widget> <n>` for an entry of it, or `<x> <y>`.
    pub(super) fn find_place(&mut self, place: &str) -> Result<(i32, i32), String> {
        let (first, second) = first_word(place);
        if let (Ok(x), Ok(y)) = (first.parse(), second.parse()) {
            return Ok((x, y));
        }
        // A window is a widget of itself.
        let second = if second.is_empty() { first } else { second };
        // On the screen the taskbar and the icons have no window.
        let is_icon = |icon: &UiNode| icon.id() == Some(second);
        let desktop = self.desktop();
        let window = if first == BAR_ID || desktop.icons.iter().any(is_icon) { "" } else { first };
        let screen = self.look()?;
        let mut place = screen.place_of(window, second);
        if place.is_none()
            && let Some((widget, number)) = second.rsplit_once(' ')
            && let Ok(number) = number.parse()
        {
            place = screen.place_of_entry(window, widget, number);
        }
        place.ok_or_else(|| format!("`{first} {second}` is not on the screen"))
    }
}

/// Such as `enter`, `ctrl+k` or `shift+tab`.
fn read_key(name: &str) -> Result<Input, String> {
    let keys: Keys = name.parse().map_err(text)?;
    press(&keys).ok_or_else(|| format!("there is no key `{name}`"))
}

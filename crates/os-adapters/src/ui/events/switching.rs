//! The window switcher. The keys of `switch` show all windows, pressing them again chooses the next
//! one, and letting go of Ctrl or Alt brings it to the front.

use os_core::{Desktop, Message, UiNode};
use serde_json::json;

use super::{Controller, Key, Mods, Scene, find, os_message};
use crate::ui::hit::Hit;
use crate::ui::layout::window_of_button;
use crate::ui::view_state::Switcher;

impl Controller {
    /// Opens the switcher with the window that was in front before this one.
    pub(super) fn switch(&mut self, back: bool, mods: Mods, scene: Scene) -> Option<Message> {
        let hold = Mods { shift: false, ..mods };
        let windows = windows(scene.desktop);
        if hold == Mods::default() {
            return self.switch_at_once(back, scene);
        }
        let last = windows.len().checked_sub(1)?;
        let chosen = match (back, &scene.desktop.focused) {
            (true, _) => last,
            (false, Some(_)) => 1.min(last),
            (false, None) => 0,
        };
        self.hold = hold;
        self.view.switcher = Some(Switcher { windows, chosen });
        None
    }

    /// For a key such as F6, where there is nothing to let go of. The window at the back comes to
    /// the front, so that repeating it visits all of them.
    fn switch_at_once(&self, back: bool, scene: Scene) -> Option<Message> {
        let next = match scene.desktop.windows.as_slice() {
            [.., before, _] if back => before,
            [first, .., _] => first,
            _ => return None,
        };
        Some(os_message(next.id()?, "os.focus", json!({})))
    }

    pub(super) fn switcher_key(&mut self, key: Key, mods: Mods, scene: Scene) -> Vec<Message> {
        let is_back = match (key, self.action_of(key, mods, scene)) {
            (Key::Escape, _) => {
                self.view.switcher = None;
                return Vec::new();
            }
            (Key::Enter, _) => return self.choose_window(),
            (Key::Left | Key::Up, _) => true,
            (Key::Right | Key::Down, _) => false,
            (Key::Tab, _) => mods.shift,
            (_, Some(action @ ("switch" | "switch_back"))) => action == "switch_back",
            _ => return Vec::new(),
        };
        if let Some(Switcher { windows, chosen }) = &mut self.view.switcher {
            let step = if is_back { windows.len() - 1 } else { 1 };
            *chosen = (*chosen + step) % windows.len();
        }
        Vec::new()
    }

    /// Other keys are held down now than before.
    pub(super) fn hold_keys(&mut self, mods: Mods) -> Vec<Message> {
        let Mods { ctrl, alt, meta, .. } = self.hold;
        let is_held = (!ctrl || mods.ctrl) && (!alt || mods.alt) && (!meta || mods.meta);
        if is_held { Vec::new() } else { self.choose_window() }
    }

    /// The chosen window comes to the front.
    pub(super) fn choose_window(&mut self) -> Vec<Message> {
        let chosen = self.view.switcher.take().and_then(|mut switcher| {
            let index = switcher.chosen;
            (index < switcher.windows.len()).then(|| switcher.windows.swap_remove(index))
        });
        chosen.map(|id| os_message(&id, "os.focus", json!({}))).into_iter().collect()
    }

    /// A click beside the windows changes nothing.
    pub(super) fn press_in_switcher(&mut self, hit: &Option<Hit>) -> Vec<Message> {
        match (hit, &mut self.view.switcher) {
            (Some(Hit::Tile(index)), Some(switcher)) => {
                switcher.chosen = *index;
                self.choose_window()
            }
            _ => {
                self.view.switcher = None;
                Vec::new()
            }
        }
    }

    /// Closes the switcher when one of its windows is gone.
    pub(super) fn follow_switcher(&mut self, desktop: &Desktop) {
        self.view.switcher.take_if(|it| !it.windows.iter().all(|id| is_open(desktop, id)));
    }
}

/// All windows, the front one first. The minimized ones are last, and only the taskbar has them.
fn windows(desktop: &Desktop) -> Vec<String> {
    let visible = desktop.windows.iter().rev().filter_map(UiNode::id);
    let minimized = minimized(desktop).filter(|id| find::window(desktop, id).is_none());
    visible.chain(minimized).map(String::from).collect()
}

fn minimized(desktop: &Desktop) -> impl Iterator<Item = &str> {
    desktop.bar.iter().flat_map(UiNode::children).filter_map(window_of_button)
}

pub(super) fn is_open(desktop: &Desktop, id: &str) -> bool {
    find::window(desktop, id).is_some() || minimized(desktop).any(|it| it == id)
}

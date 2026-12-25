//! A program that runs in the focused terminal gets the keys, like in every terminal. They go to it
//! as `os.type`, which nobody else hears and nothing remembers, because they can be a password.

use os_core::{Message, UiNode};
use serde_json::{Value, json};

use super::terminal::part_of;
use super::{Controller, Key, Mods, Scene, find, os_message};
use crate::ui::view_state::WidgetKey;

impl Controller {
    /// `None` when no program has the keyboard, and for the keys that always belong to SalmOS.
    pub(super) fn program_key(
        &mut self,
        key: Key,
        mods: Mods,
        scene: Scene,
    ) -> Option<Vec<Message>> {
        let terminal = self.program(scene)?;
        let part = part_of(scene, &terminal)?;
        let selected = &part.text[part.selection.clone()];
        let name = match key {
            Key::F6 | Key::F10 => return None,
            Key::Char('k') | Key::Tab if mods.ctrl => return None,
            // It shows more than its own screen, so these go through the earlier output.
            Key::PageUp | Key::PageDown if part.scroll.is_some() => return None,
            Key::Char('c') if mods.ctrl && (mods.shift || !selected.is_empty()) => return None,
            Key::Char('v') if mods.ctrl => {
                let paste = json!({ "paste": self.clipboard });
                return Some(vec![self.typed(&terminal, paste, scene)]);
            }
            Key::Char(letter) => format!("ctrl+{letter}"),
            Key::Tab if mods.shift => "back_tab".into(),
            Key::Enter => "enter".into(),
            Key::Escape => "escape".into(),
            Key::Tab => "tab".into(),
            Key::Backspace => "backspace".into(),
            Key::Delete => "delete".into(),
            Key::Left => "left".into(),
            Key::Right => "right".into(),
            Key::Up => "up".into(),
            Key::Down => "down".into(),
            Key::Home => "home".into(),
            Key::End => "end".into(),
            Key::PageUp => "page_up".into(),
            Key::PageDown => "page_down".into(),
        };
        Some(vec![self.typed(&terminal, json!({ "key": name }), scene)])
    }

    pub(super) fn text_for_program(&mut self, text: &str, scene: Scene) -> Option<Vec<Message>> {
        let terminal = self.program(scene)?;
        Some(vec![self.typed(&terminal, json!({ "text": text }), scene)])
    }

    /// The size of a terminal goes along with everything that a program may need it for.
    pub(super) fn add_size(&mut self, message: &mut Message, terminal: &WidgetKey, scene: Scene) {
        let Some(part) = part_of(scene, terminal) else { return };
        (message.payload["cols"], message.payload["rows"]) =
            (part.size.0.into(), part.size.1.into());
        self.told_size = Some((terminal.clone(), part.size));
    }

    /// Tells the program when its window has another size now.
    pub(super) fn tell_size(&mut self, scene: Scene) -> Option<Message> {
        let terminal = self.program(scene)?;
        let part = part_of(scene, &terminal)?;
        let (known, size) = self.told_size.as_ref()?;
        if *known != terminal || *size == part.size {
            return None;
        }
        let mut message = os_message(&terminal.window, "os.type", json!({ "text": "" }));
        self.add_size(&mut message, &terminal, scene);
        Some(message)
    }

    fn typed(&mut self, terminal: &WidgetKey, payload: Value, scene: Scene) -> Message {
        self.show_line(terminal);
        let mut message = os_message(&terminal.window, "os.type", payload);
        self.add_size(&mut message, terminal, scene);
        message
    }

    /// The focused terminal, if a program in it waits for keys.
    fn program(&self, scene: Scene) -> Option<WidgetKey> {
        let key = self.view.focus.clone()?;
        let node = find::node(scene.desktop, &key)?;
        matches!(node, UiNode::Terminal { program: true, .. }).then_some(key)
    }
}

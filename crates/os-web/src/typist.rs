//! Types the request of an example into the agent box, letter by letter, with the same keys that a
//! person would press.

use std::collections::VecDeque;

use os_adapters::ui::events::{Input, Key, Mods};

use crate::scenes::Scene;

/// Time to look at the desktop first, and to read the request before it goes.
const LOOK_MS: u64 = 900;
const READ_MS: u64 = 600;
const LETTER_MS: u64 = 24;

/// What is still to be typed, and when.
#[derive(Default)]
pub struct Typist(VecDeque<(u64, Input)>);

impl Typist {
    pub fn new(scene: &Scene, now_ms: u64) -> Self {
        let ctrl = Mods { ctrl: true, ..Mods::default() };
        let key = |key, mods| Input::Key { key, mods };
        let mut at = now_ms + LOOK_MS;
        let mut inputs = VecDeque::from([(at, key(Key::Char('k'), ctrl))]);
        at += READ_MS;
        if scene.about_desktop {
            // Takes the window in front out of the box.
            inputs.push_back((at, key(Key::Backspace, Mods::default())));
            at += READ_MS;
        }
        for letter in scene.request.chars() {
            inputs.push_back((at, Input::Text(letter.into())));
            at += LETTER_MS;
        }
        inputs.push_back((at + READ_MS, key(Key::Enter, Mods::default())));
        Typist(inputs)
    }

    /// The next input, if it is time for it.
    pub fn next(&mut self, now_ms: u64) -> Option<Input> {
        let (due, _) = self.0.front()?;
        if *due <= now_ms { self.0.pop_front().map(|(_, input)| input) } else { None }
    }

    pub fn is_done(&self) -> bool {
        self.0.is_empty()
    }
}

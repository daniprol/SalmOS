//! Combinations of keys next to each other, such as `Alt Tab  Ctrl Tab  F6`: in the settings, and in
//! the list of all shortcuts.

use os_core::ui::RECORD_KEYS;
use os_core::{Keys, UiNode, to_translate, tr};
use os_look::Theme;

use super::size::Size;
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, px};

/// Between two combinations.
const GAP: i32 = 10;
/// Around the keys on a button.
const BUTTON_PAD: i32 = 8;
/// What the button for new keys says while it waits for them.
pub const PRESS_THE_KEYS: &str = to_translate("Press the keys");

/// The combinations that have room, and `+2` when there are two more.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct KeyCaps {
    pub shown: Vec<(Rect, Vec<String>)>,
    pub more: Option<(Rect, String)>,
}

impl KeyCaps {
    /// They end at the right edge of `room`.
    pub fn new(keys: &[Keys], room: Rect, theme: &Theme) -> KeyCaps {
        let fits = all_w(keys, theme) <= room.w;
        let more = format!("+{}", keys.len().saturating_sub(1));
        let mut right = room.right();
        let mut part = KeyCaps::default();
        let shown = if fits { keys } else { &keys[..1] };
        if !fits {
            let w = text_width(theme.small, &more);
            part.more = Some((Rect::new(right - w, room.y, w, room.h), more));
            right -= w + GAP / 2;
        }
        for keys in shown.iter().rev() {
            let w = one_w(keys, theme);
            part.shown.insert(0, (Rect::new(right - w, room.y, w, room.h), keys.caps()));
            right -= w + GAP;
        }
        part
    }
}

fn one_w(keys: &Keys, theme: &Theme) -> i32 {
    let caps = keys.caps();
    px(theme.keys_w(&caps.iter().map(String::as_str).collect::<Vec<_>>()))
}

fn all_w(keys: &[Keys], theme: &Theme) -> i32 {
    let widths: i32 = keys.iter().map(|keys| one_w(keys, theme) + GAP).sum();
    (widths - GAP).max(0)
}

/// The keys on a button that waits for others after a click. `None` for all other buttons. It has no
/// keys when its label is something else, such as `Add keys`.
pub fn keys_on_button(node: &UiNode) -> Option<Vec<Keys>> {
    let UiNode::Button { id, label, .. } = node else { return None };
    if !id.starts_with(RECORD_KEYS) {
        return None;
    }
    let keys: Result<Vec<Keys>, _> = label.split_whitespace().map(str::parse).collect();
    Some(keys.unwrap_or_default())
}

pub fn keys_button_size(keys: &[Keys], label: &str, theme: &Theme) -> Size {
    let words = [label, tr(PRESS_THE_KEYS)].map(|words| px(theme.button_w(words, false)));
    let words = if keys.is_empty() { words[0].max(words[1]) } else { words[1] };
    Size { w: words.max(all_w(keys, theme) + BUTTON_PAD * 2), h: px(theme.control_h) }
}

pub fn caps_on_button(keys: &[Keys], button: Rect, theme: &Theme) -> KeyCaps {
    let room = Rect::new(button.x + BUTTON_PAD, button.y, button.w - BUTTON_PAD * 2, button.h);
    KeyCaps::new(keys, room, theme)
}

//! The window switcher, the list of all shortcuts, and the button that waits for new keys.

use os_core::{Keys, UiNode, to_translate, tr};
use os_look::widgets::Kind;

use super::Painter;
use crate::ui::icons::app_picture;
use crate::ui::layout::key_caps::{KeyCaps, PRESS_THE_KEYS, caps_on_button};
use crate::ui::layout::{ListRow, Placed, ShortcutList, SwitcherPart};
use crate::ui::rect::Rect;

const HINT: &str = to_translate("You can change them in Settings");

impl Painter<'_> {
    pub(super) fn switcher(&mut self, part: &SwitcherPart) {
        self.ui.switcher(part.ground.into());
        for (index, tile) in part.tiles.iter().enumerate() {
            let is_chosen = index == part.chosen;
            self.ui.switcher_tile(tile.rect.into(), app_picture(tile.icon), &tile.title, is_chosen);
        }
    }

    pub(super) fn shortcut_list(&mut self, list: &ShortcutList) {
        let theme = self.ui.theme;
        let ink = theme.agent_box.ink;
        self.ui.switcher(list.ground.into());
        self.ui.canvas.label(list.title.into(), tr("Keyboard shortcuts"), theme.heading, ink, 0.0);
        self.ui.canvas.label(list.hint.into(), tr(HINT), theme.small, theme.dim, 1.0);
        for (rect, name) in &list.groups {
            self.ui.canvas.label(Rect::into(*rect), name, theme.strong, ink, 0.0);
        }
        for ListRow { rect, name, keys } in &list.rows {
            self.ui.canvas.label_cut(Rect::into(*rect), name, theme.body, ink, 0.0);
            self.key_caps(keys);
        }
    }

    /// The keys of a shortcut, or what the button says while it waits for others.
    pub(super) fn keys_button(&mut self, placed: &Placed, label: &str, keys: &[Keys]) {
        let theme = self.ui.theme;
        let rect = placed.rect.into();
        let waits = placed.id().is_some_and(|id| {
            self.view.recording.as_ref().is_some_and(|key| key.is(placed.window, id))
        });
        let is_off = matches!(&*placed.node, UiNode::Button { disabled: true, .. });
        let state = self.state(placed, is_off, false);
        if waits {
            self.ui.button(rect, tr(PRESS_THE_KEYS), None, Kind::Primary, state);
        } else if keys.is_empty() {
            self.ui.button(rect, label, None, Kind::Normal, state);
        } else {
            self.ui.button(rect, "", None, Kind::Plain, state);
            self.key_caps(&caps_on_button(keys, placed.rect, theme));
        }
        if self.is_focused(placed) && !waits {
            self.ui.focus(rect, theme.button.normal.radius[0]);
        }
    }

    fn key_caps(&mut self, part: &KeyCaps) {
        for (rect, caps) in &part.shown {
            let caps: Vec<&str> = caps.iter().map(String::as_str).collect();
            self.ui.keys(Rect::into(*rect), &caps);
        }
        if let Some((rect, more)) = &part.more {
            let theme = self.ui.theme;
            self.ui.canvas.label(Rect::into(*rect), more, theme.small, theme.dim, 0.5);
        }
    }
}

//! The list of all shortcuts, on top of everything: what the keys do now, in groups.

use os_core::shortcut::{Group, TEXT_KEYS};
use os_core::{Keys, Shortcuts, tr};
use os_look::Theme;

use super::key_caps::KeyCaps;
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, centered, px};

const PAD: i32 = 24;
const COLUMN_W: f32 = 392.0;
const COLUMN_GAP: i32 = 40;
const GROUP_GAP: i32 = 14;
/// The most that a row uses for its name when it has many keys, in percent.
const NAME_SHARE: i32 = 64;
/// The groups in each column, from the top.
const COLUMNS: [[Group; 2]; 2] = [[Group::Windows, Group::Agent], [Group::Apps, Group::Editing]];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShortcutList {
    pub ground: Rect,
    pub title: Rect,
    pub hint: Rect,
    pub groups: Vec<(Rect, &'static str)>,
    pub rows: Vec<ListRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListRow {
    pub rect: Rect,
    pub name: String,
    pub keys: KeyCaps,
}

/// The rows that find no room are left out. The settings have them all.
pub fn shortcut_list(shortcuts: &Shortcuts, theme: &Theme, screen: Rect) -> ShortcutList {
    let line_h = px(theme.line_h);
    let row_h = (px(theme.key_h()) + 4).max(line_h + 2);
    let title_h = line_h + 14;
    let column_w = px(theme.text_size(COLUMN_W)).min((screen.w - 32 - PAD * 2 - COLUMN_GAP) / 2);
    let bottom = screen.h - 16 - PAD * 2;

    let mut list = ShortcutList::default();
    let mut lowest = 0;
    for (index, groups) in (0..).zip(COLUMNS) {
        let x = index * (column_w + COLUMN_GAP);
        let mut y = title_h;
        for group in groups {
            let rows = rows_of(group, shortcuts);
            if rows.is_empty() || y + line_h + row_h > bottom {
                continue;
            }
            list.groups.push((Rect::new(x, y, column_w, line_h), group.name()));
            y += line_h + 4;
            for (name, keys) in rows {
                if y + row_h > bottom {
                    break;
                }
                // The name goes first, but the keys always have room for one combination.
                let name_w = text_width(theme.body, &name) + 16;
                let name_w = name_w.min(column_w * NAME_SHARE / 100);
                let room = Rect::new(x + name_w, y, column_w - name_w, row_h);
                let keys = KeyCaps::new(&keys, room, theme);
                // A long name goes up to the keys.
                let end = keys.shown.first().map_or(room.right(), |(caps, _)| caps.x);
                let rect = Rect::new(x, y, end - 12 - x, row_h);
                list.rows.push(ListRow { rect, name, keys });
                y += row_h;
            }
            y += GROUP_GAP;
        }
        lowest = lowest.max(y - GROUP_GAP);
    }
    let w = column_w * 2 + COLUMN_GAP;
    list.title = Rect::new(0, 0, w, line_h);
    list.hint = list.title;
    let (ground_w, ground_h) = (w + PAD * 2, lowest + PAD * 2);
    let ground =
        Rect::new(centered(screen.w, ground_w), centered(screen.h, ground_h), ground_w, ground_h);
    list.moved_to(ground)
}

impl ShortcutList {
    fn moved_to(mut self, ground: Rect) -> ShortcutList {
        let (left, top) = (ground.x + PAD, ground.y + PAD);
        let move_in = |rect: &mut Rect| (rect.x, rect.y) = (rect.x + left, rect.y + top);
        self.ground = ground;
        move_in(&mut self.title);
        move_in(&mut self.hint);
        self.groups.iter_mut().for_each(|(rect, _)| move_in(rect));
        for ListRow { rect, keys, .. } in &mut self.rows {
            move_in(rect);
            keys.shown.iter_mut().for_each(|(rect, _)| move_in(rect));
            keys.more.iter_mut().for_each(|(rect, _)| move_in(rect));
        }
        self
    }
}

/// The names and keys of a group. Actions without keys are not in it.
fn rows_of(group: Group, shortcuts: &Shortcuts) -> Vec<(String, Vec<Keys>)> {
    let own = shortcuts.0.iter().filter(|it| it.group == group && !it.keys.is_empty());
    let own = own.map(|it| (it.name.clone(), it.keys.clone()));
    let fixed = TEXT_KEYS.iter().filter(|_| group == Group::Editing).map(|(keys, name)| {
        let keys = keys.split(' ').filter_map(|keys| keys.parse().ok()).collect();
        (tr(name).to_string(), keys)
    });
    own.chain(fixed).collect()
}

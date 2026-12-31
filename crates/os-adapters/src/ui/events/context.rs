//! The menu after a right click: opening it, and doing what was chosen. What it offers is in
//! [`crate::ui::context_menu`].

use os_core::{ASK_VIEW, Interaction, Message, UiNode};
use serde_json::json;

use super::feed::{is_in_feed, place_of_chosen};
use super::mouse::bring_to_front;
use super::{Controller, Key, Mods, Scene, find, os_message};
use crate::ui::context_menu::{About, ContextMenu, Does, entries, is_text, menu_of};
use crate::ui::hit::{Hit, hit, mark_at, widget_at};
use crate::ui::layout::{Parts, Popup, is_icon_of, window_of_button};
use crate::ui::view_state::{BOX_INPUT, Caret, DESKTOP, Selected, WidgetKey};

/// From where a menu opens with keys up to what it is about.
const ABOVE: i32 = 4;
const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false, meta: false };

impl Controller {
    pub(super) fn right_click(&mut self, x: i32, y: i32, scene: Scene) -> Vec<Message> {
        self.mouse = (x, y);
        if self.press.is_some() || self.question.is_some() || self.view.switcher.is_some() {
            return Vec::new();
        }
        let is_on_menu = |popup: &Popup| popup.rect.contains(x, y);
        if scene.layout.popup.as_ref().is_some_and(is_on_menu) {
            return Vec::new();
        }
        self.close_popup();
        self.view.recording = None;
        if std::mem::take(&mut self.view.shows_shortcuts) {
            return Vec::new();
        }
        if std::mem::take(&mut self.view.agent_box.is_pointing) {
            self.view.pointed = None;
        }
        let hit = hit(scene.layout, x, y);
        let is_in_box = scene.layout.agent_box.first().is_some_and(|it| it.rect.contains(x, y));
        if self.view.agent_box.open && !is_in_box {
            self.click_beside_box(scene.desktop);
        }
        let mut messages = hit.as_ref().map(|hit| bring_to_front(hit, scene)).unwrap_or_default();
        messages.extend(self.choose_for_menu(hit.as_ref(), scene));
        if let Some(about) = self.about_what(hit.as_ref(), scene) {
            self.open_context(about, (x, y), false, scene);
        }
        messages
    }

    /// Selects what was hit, like other desktops do before they show a menu.
    fn choose_for_menu(&mut self, hit: Option<&Hit>, scene: Scene) -> Option<Message> {
        match hit? {
            Hit::Item { key, index } => {
                menu_of(scene.desktop, &key.window, &key.widget)?;
                self.view.focus = Some(key.clone());
                self.choose_row_for_menu(key, *index, scene)
            }
            Hit::FeedRow { key, index, .. } => {
                self.view.focus = Some(key.clone());
                self.choose_in_feed_for_menu(key, *index, scene)
            }
            Hit::BesideRows(key) => {
                self.view.focus = Some(key.clone());
                self.choose_rows(key, None, Vec::new(), scene)
            }
            Hit::Input { key, position } if key.window != DESKTOP || key.widget == BOX_INPUT => {
                let Caret { position: to, anchor: from, .. } = self.view.caret;
                let is_inside = from.min(to) <= *position && *position <= from.max(to);
                if self.view.focus.as_ref() != Some(key) || from == to || !is_inside {
                    self.view.focus = Some(key.clone());
                    let (position, anchor) = (*position, *position);
                    self.view.caret = Caret { position, anchor, scrolled_away: false };
                }
                self.offers_all = false;
                None
            }
            Hit::Document { key, at, .. } => {
                self.place_caret_for_menu(key, *at, scene);
                None
            }
            Hit::Terminal { key, .. } => {
                if self.view.focus.as_ref() != Some(key) {
                    self.focus_on(key.clone());
                }
                None
            }
            Hit::Icon(key) if key.window.is_empty() => {
                self.view.focus = Some(key.clone());
                None
            }
            Hit::Window { window } => {
                self.view.focus.take_if(|focus| focus.window != *window);
                None
            }
            _ => None,
        }
    }

    /// `None` where a right click does nothing: in the picture of a page, which is not ours, and on
    /// the parts of the OS that have no menu.
    fn about_what(&self, hit: Option<&Hit>, scene: Scene) -> Option<About> {
        let Some(hit) = hit else {
            let mut bars = scene.layout.bar.iter().chain(&scene.layout.dock);
            let is_on_bar = bars.any(|it| it.rect.contains(self.mouse.0, self.mouse.1));
            return (!is_on_bar).then(|| About::Place(WidgetKey::default()));
        };
        let at_mouse = || {
            let widget = widget_at(scene.layout, self.mouse.0, self.mouse.1);
            widget.filter(|key| find::node(scene.desktop, key).is_some())
        };
        match hit {
            Hit::TitleBar { window } | Hit::TitleButton { window, .. } => {
                Some(About::Window { id: window.clone(), icon: None })
            }
            Hit::Window { window } | Hit::ResizeCorner { window } => {
                let widget = at_mouse().filter(|key| key.window == *window);
                Some(About::Place(widget.unwrap_or_else(|| WidgetKey::new(window, ""))))
            }
            Hit::Picture { .. } | Hit::ScrollBar { .. } => None,
            Hit::Button(key) if key.window.is_empty() => {
                let button = find::node(scene.desktop, key)?;
                let id = window_of_button(button)?.to_string();
                let is_in_dock = scene.layout.dock.iter().any(|it| it.id() == Some(&key.widget));
                let mut icons = scene.desktop.icons.iter().filter_map(UiNode::id);
                let icon = icons.find(|icon| is_in_dock && is_icon_of(icon, &id));
                Some(About::Window { icon: icon.map(String::from), id })
            }
            Hit::Input { key, .. } if key.window == DESKTOP => {
                (key.widget == BOX_INPUT).then(|| About::Widget(key.clone()))
            }
            Hit::Item { key, .. } if menu_of(scene.desktop, &key.window, &key.widget).is_some() => {
                Some(About::Widget(key.clone()))
            }
            Hit::BesideRows(key) => Some(About::Place(key.clone())),
            Hit::FeedRow { key, index, .. } if !is_in_feed(key, *index, scene) => {
                Some(About::Place(key.clone()))
            }
            hit => {
                let key = find::key_of(hit).filter(|key| key.window != DESKTOP)?;
                Some(about_widget(key, scene))
            }
        }
    }

    /// The Menu key and Shift+F10: about what has the keyboard, next to it.
    pub(super) fn open_menu_with_keys(&mut self, scene: Scene) {
        let front = scene.desktop.focused.as_deref();
        let about = match self.view.focus.clone() {
            Some(key) if key.window == DESKTOP && key.widget != BOX_INPUT => return,
            Some(key) if key.window == DESKTOP => About::Widget(key),
            Some(key) => about_widget(&key, scene),
            None => match front {
                Some(front) => match self.list_with_menu(front, scene) {
                    Some(list) => about_widget(&list, scene),
                    None => About::Place(WidgetKey::new(front, "")),
                },
                None => About::Place(WidgetKey::default()),
            },
        };
        let at = place_of(&about, scene).unwrap_or(self.mouse);
        self.open_context(about, at, true, scene);
    }

    fn open_context(&mut self, about: About, at: (i32, i32), by_keys: bool, scene: Scene) {
        // With keys it opens below the row or the letter that it is about.
        let (x, y) = if by_keys { (at.0, at.1 - ABOVE) } else { at };
        let mark = mark_at(scene.layout, x, y).map(|it| it.mark.id);
        let menu = ContextMenu { about, mark, at, picked: None, by_keys };
        if !entries(&menu, scene.desktop, &self.view, scene.layout).is_empty() {
            self.view.context = Some(menu);
        }
    }

    /// An item of the open menu was chosen.
    pub(super) fn do_from_menu(&mut self, does: &Does, scene: Scene) -> Option<Message> {
        let about = self.view.context.take()?.about;
        let key = match &about {
            About::Widget(key) | About::Place(key) => key.clone(),
            About::Window { icon: Some(icon), .. } => WidgetKey::new("", icon),
            About::Window { id, .. } | About::Mark { window: id } => WidgetKey::new(id, ""),
        };
        let to_window = |msg_type: &str, payload| match &about {
            About::Window { id, .. } => Some(os_message(id, msg_type, payload)),
            _ => None,
        };
        match does {
            Does::Nothing | Does::Pick(_) | Does::Day(_) | Does::Month(_) => None,
            Does::App(id) => Some(message_of_item(&key.window, id)),
            Does::Title(item) => match &about {
                About::Window { id, .. } => {
                    if item == ASK_VIEW {
                        self.ask_for_view(scene.desktop);
                    }
                    Some(message_of_item(id, item))
                }
                _ => None,
            },
            Does::Cut | Does::Copy | Does::Paste | Does::SelectAll => {
                self.edit_from_menu(does, &key, scene)
            }
            Does::FillRest => self.fill_rest(&key, scene),
            Does::Spell(word) => self.spell_word(&key, word, scene),
            Does::Learn { word, forget } => {
                let payload = json!({ "word": word, "forget": forget });
                Some(os_message(&key.window, "os.learn_word", payload))
            }
            Does::PutBack(id) => Some(os_message(&key.window, "os.put_back", json!({ "id": id }))),
            Does::IsRight(id) => {
                let payload = id.map_or(json!({}), |id| json!({ "id": id }));
                Some(os_message(&key.window, "os.is_right", payload))
            }
            Does::OpenSource(path) => {
                Some(os_message(&key.window, "os.open_path", json!({ "path": path })))
            }
            Does::Show => to_window("os.focus", json!({})),
            Does::Zoom => to_window("os.zoom", json!({})),
            Does::LeftHalf => to_window("os.snap", json!({ "side": "left" })),
            Does::RightHalf => to_window("os.snap", json!({ "side": "right" })),
            Does::Close => to_window("os.close", json!({})),
            Does::Minimize => match &about {
                About::Window { id, .. } => Some(self.minimize(id, scene.now_ms)),
                _ => None,
            },
            Does::Ask => {
                let widget = match about {
                    About::Window { .. } => None,
                    _ => Some(key).filter(|key| !key.widget.is_empty()),
                };
                self.ask_about(widget, scene);
                let is_front =
                    |id: &str| id.is_empty() || scene.desktop.focused.as_deref() == Some(id);
                match about {
                    About::Window { id, .. } if !is_front(&id) => {
                        Some(os_message(&id, "os.focus", json!({})))
                    }
                    _ => None,
                }
            }
        }
    }

    /// The same as the keys that people know for it.
    fn edit_from_menu(&mut self, does: &Does, key: &WidgetKey, scene: Scene) -> Option<Message> {
        let part = find::placed(scene.layout, key).map(|placed| &placed.parts);
        let is_log = matches!(part, Some(Parts::ChatLog(_)));
        if !is_log && self.view.focus.as_ref() != Some(key) {
            self.focus_on(key.clone());
        }
        match (does, part) {
            (Does::Paste, _) => {
                let window = find::window(scene.desktop, &key.window);
                if let (true, Some(line)) = (is_log, window.and_then(find::conversation_line)) {
                    self.focus_on(WidgetKey::new(&key.window, line));
                }
                self.wants_paste = true;
                None
            }
            (Does::Copy, Some(Parts::Terminal(part))) => {
                self.clipboard = part.text[part.selection.clone()].to_string();
                None
            }
            (Does::Copy, Some(Parts::ChatLog(part))) => {
                self.clipboard = part.text[part.selection.clone()].trim_end().to_string();
                None
            }
            (Does::SelectAll, Some(Parts::Terminal(part))) => {
                self.view.caret.anchor = self.view.caret.position;
                let (key, to) = (key.clone(), part.text.len());
                self.view.selected = Some(Selected { key, from: 0, to });
                None
            }
            (Does::SelectAll, Some(Parts::ChatLog(part))) => {
                let (key, to) = (key.clone(), part.text.len());
                self.view.selected = Some(Selected { key, from: 0, to });
                None
            }
            _ => {
                let letter = match does {
                    Does::Cut => 'x',
                    Does::Copy => 'c',
                    _ => 'a',
                };
                let key = Key::Char(letter);
                let done = self.document_key(key, CTRL, scene);
                let done = done.or_else(|| self.text_key(key, CTRL, scene));
                done.or_else(|| self.copy_rows(key, CTRL, scene))?.pop()
            }
        }
    }

    /// Opens the agent box to write a request about this widget, or about the whole window.
    pub(super) fn ask_about(&mut self, widget: Option<WidgetKey>, scene: Scene) {
        self.view.agent_box.about_desktop =
            widget.as_ref().is_some_and(|key| key.window.is_empty());
        self.view.pointed = widget;
        self.open_box(scene.desktop);
    }
}

/// A click on an item is like one on a button of the same window. The items of icons, and of the
/// desktop, are for the OS.
pub(super) fn message_of_item(window: &str, id: &str) -> Message {
    let window = if window.is_empty() { DESKTOP } else { window };
    Interaction::Click.into_message(os_core::Actor::Human, window, id)
}

fn about_widget(key: &WidgetKey, scene: Scene) -> About {
    let node = find::node(scene.desktop, key).filter(|node| node.id() == Some(&key.widget));
    // A menu about the selected rows needs some.
    let is_unselected = node.and_then(find::selected_rows).is_some_and(<[usize]>::is_empty);
    let has_menu = menu_of(scene.desktop, &key.window, &key.widget).is_some() && !is_unselected;
    let is_icon = key.window.is_empty();
    let is_task = matches!(node, Some(UiNode::Checkbox { done_style: true, .. }));
    if has_menu || is_icon || is_task || node.is_some_and(is_text) {
        About::Widget(key.clone())
    } else {
        About::Place(key.clone())
    }
}

/// Where a menu opens without the mouse: below the row or the caret, or else the widget.
fn place_of(about: &About, scene: Scene) -> Option<(i32, i32)> {
    const INSIDE: i32 = 24;
    let (About::Widget(key) | About::Place(key)) = about else { return None };
    if key.widget.is_empty() {
        let mut frames = scene.layout.windows.iter().filter_map(|boxes| boxes.first());
        let frame = frames.find(|frame| frame.window == key.window);
        let area = frame.map_or(scene.layout.area, |frame| match &frame.parts {
            Parts::Window(part) => part.content,
            _ => frame.rect,
        });
        return Some((area.x + INSIDE, area.y + INSIDE));
    }
    let placed = find::placed(scene.layout, key)?;
    let below = match &placed.parts {
        Parts::Rows(part) => {
            let row = find::keyboard_row(find::node(scene.desktop, key)?);
            let row = part.rows.iter().find(|(index, _)| Some(*index) == row);
            let row = row.map(|(_, row)| (row.x + INSIDE, row.bottom()));
            row.filter(|(_, y)| *y <= part.view.bottom())
        }
        Parts::Feed(part) => {
            let row = place_of_chosen(key, part, scene)?;
            Some((row.x + INSIDE, row.bottom()))
        }
        Parts::TextArea(area) => area.caret.map(|caret| (caret.x, caret.bottom())),
        Parts::Document(part) => part.caret.map(|caret| (caret.x, caret.bottom())),
        Parts::Terminal(part) => part.caret.map(|caret| (caret.x, caret.bottom())),
        _ => None,
    };
    Some(below.unwrap_or((placed.rect.x + INSIDE.min(placed.rect.w / 2), placed.rect.bottom())))
}

//! What a press of the mouse button does on each kind of widget.

use os_core::{Interaction, Message, UiNode};
use serde_json::json;

use super::mouse::{Grab, is_in_dock};
use super::typing::caret_at_end;
use super::{Controller, Mods, Scene, find, message, os_message};
use crate::ui::hit::{DocumentSide, Hit};
use crate::ui::view_state::{BOX_INPUT, Caret, DESKTOP, WidgetKey};

impl Controller {
    pub(super) fn press_on(
        &mut self,
        hit: Hit,
        is_double: bool,
        mods: Mods,
        scene: Scene,
    ) -> Option<Message> {
        match hit {
            Hit::Icon(key) if key.window.is_empty() && !is_in_dock(&key, scene) => {
                self.view.focus = Some(key.clone());
                if is_double {
                    // From now on the keyboard is for what opens. Delete would remove the icon.
                    self.view.focus = None;
                    return Some(message(scene.desktop, &key, Interaction::Click));
                }
                self.hold(Grab::Icon(key));
            }
            Hit::Button(key) | Hit::Icon(key) | Hit::Checkbox { key, .. } => {
                // The box keeps the keyboard, and so does the window behind the taskbar.
                if key.window != DESKTOP && !key.window.is_empty() {
                    self.view.focus = Some(key.clone());
                }
                self.view.pressed = Some(key.clone());
                self.hold(Grab::Widget(key));
            }
            Hit::Opener(key) => {
                if matches!(
                    find::node(scene.desktop, &key),
                    Some(UiNode::Select { .. } | UiNode::DateInput { .. })
                ) {
                    self.view.focus = Some(key.clone());
                }
                self.view.open = Some(key);
                self.hold(Grab::Menu { just_opened: true });
            }
            Hit::Item { key, index } => {
                self.view.focus = Some(key.clone());
                if let Some(messages) = self.press_on_row(&key, index, is_double, mods, scene) {
                    return messages.into_iter().next();
                }
                let node = find::node(scene.desktop, &key);
                if matches!(node, Some(UiNode::List { .. } | UiNode::Table { .. })) {
                    self.hold(Grab::Row { key: key.clone(), index, collapses: false });
                }
                let can_open = matches!(
                    node,
                    Some(UiNode::List { .. } | UiNode::Table { .. } | UiNode::Steps { .. })
                );
                // In a tree one click opens, and the second one of a fast pair must not close it again.
                let is_tree =
                    matches!(node, Some(UiNode::List { depths, .. }) if !depths.is_empty());
                let interaction = if is_double != is_tree && can_open {
                    Interaction::Open(index)
                } else {
                    Interaction::Pick(index)
                };
                return Some(message(scene.desktop, &key, interaction));
            }
            Hit::Cross { key, index } => self.hold(Grab::Cross { key, index }),
            Hit::Chart { key: Some(key), spot, series } => {
                self.hold(Grab::Chart { key, index: spot.index, series });
            }
            Hit::Chart { .. } => {}
            Hit::Line(key) => self.press_on_line(key, is_double, scene),
            Hit::BesideRows(key) => {
                self.view.focus = Some(key.clone());
                if !mods.ctrl && !mods.shift {
                    return self.choose_rows(&key, None, Vec::new(), scene);
                }
            }
            // What a question is about can be read and scrolled.
            Hit::Input { key, .. } if key.window == DESKTOP && key.widget != BOX_INPUT => {}
            Hit::Input { key, position } => {
                self.press_in_text(key, position, is_double, mods, scene);
            }
            Hit::Terminal { key, at } => self.press_in_terminal(key, at, is_double, mods, scene),
            Hit::ChatLog { key, at } => self.press_in_chat_log(key, at, is_double, mods, scene),
            Hit::Document { key, side: DocumentSide::Edge(column), .. } if is_double => {
                return self.forget_width(&key, column, scene);
            }
            Hit::Document { key, at, side } => {
                self.press_in_document(key, (at, side), is_double, mods, scene);
            }
            Hit::Picture { key, at } => return Some(self.press_on_picture(key, at, is_double)),
            Hit::Slider(key) => {
                self.view.focus = Some(key.clone());
                self.slide_to_mouse(&key, scene);
                self.hold(Grab::Slider(key));
            }
            Hit::ScrollBar { key, part } => self.press_scroll_bar(key, part, scene),
            Hit::TitleButton { .. } => self.hold(Grab::TitleButton(hit)),
            Hit::TitleBar { window } if is_double => {
                return Some(os_message(&window, "os.zoom", json!({})));
            }
            Hit::TitleBar { window } => self.grab_window(window, false, scene),
            Hit::ResizeCorner { window } => self.grab_window(window, true, scene),
            Hit::Window { window } => {
                self.view.focus.take_if(|focus| focus.window != window);
            }
            Hit::Given(key) => {
                self.view.focus.take_if(|focus| focus.window != key.window);
                self.hold(Grab::Row { key, index: 0, collapses: false });
            }
            Hit::PopupItem { .. } | Hit::Answer(_) | Hit::Tile(_) | Hit::Blocked => {}
            Hit::FeedRow { .. } => {}
        }
        None
    }

    fn press_in_text(
        &mut self,
        key: WidgetKey,
        position: usize,
        is_double: bool,
        mods: Mods,
        scene: Scene,
    ) {
        let extends = mods.shift && self.view.focus.as_ref() == Some(&key);
        let anchor = if extends { self.view.caret.anchor } else { position };
        let is_offered = std::mem::take(&mut self.offers_all)
            && self.view.caret == Caret { anchor: 0, ..caret_at_end() };
        let is_first = self.view.focus.as_ref() != Some(&key) || is_offered;
        self.view.focus = Some(key.clone());
        if is_first && find::selects_all(scene.desktop, &key) {
            self.view.caret = Caret { anchor: 0, ..caret_at_end() };
            return;
        }
        self.view.caret = Caret { position, anchor, scrolled_away: false };
        if is_double {
            self.select_word(scene);
        }
        self.hold(Grab::Text(key));
    }
}

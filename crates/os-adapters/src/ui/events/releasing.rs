//! What letting go of the mouse button does: a click, or the end of a drag.

use os_core::{Interaction, Message};
use serde_json::json;

use super::mouse::{Grab, Press};
use super::{Controller, Scene, find, message, os_message};
use crate::ui::hit::{Hit, hit};
use crate::ui::layout::CHANGED_MARK;

impl Controller {
    pub(super) fn mouse_up(&mut self, x: i32, y: i32, scene: Scene) -> Vec<Message> {
        self.mouse = (x, y);
        self.view.pressed = None;
        let is_moved = self.press.as_ref().is_some_and(|press| press.moved);
        // The second click of a fast pair forgets the first one.
        let is_click = !is_moved && self.last_click.as_ref().is_some_and(|it| it.is_at(x, y));
        let is_on_title = matches!(&self.press, Some(Press { grab: Grab::Window { .. }, .. }));
        let sent = self.let_go(x, y, scene);
        if is_click && !is_on_title {
            self.open_card((x, y), scene);
        }
        sent
    }

    fn let_go(&mut self, x: i32, y: i32, scene: Scene) -> Vec<Message> {
        let Some(press) = self.press.take() else { return Vec::new() };
        if press.moved {
            // A click after a drag is a first one.
            self.last_click = None;
        }
        if let Some(carried) = self.view.carried.take()
            && !self.is_still_a_click(&carried, scene)
        {
            return self.drop_carried(carried, scene).into_iter().collect();
        }
        let hit = hit(scene.layout, x, y);
        let sent = match press.grab {
            Grab::Row { key, index, collapses: true } if !press.moved => {
                self.choose_rows(&key, Some(index), vec![index], scene)
            }
            Grab::Widget(key) => {
                let is_over = hit.as_ref().and_then(find::key_of) == Some(&key);
                is_over.then(|| self.activate(&key, scene)).flatten()
            }
            Grab::TitleButton(button) if hit.as_ref() == Some(&button) => {
                self.press_title_button(button, scene.now_ms)
            }
            Grab::Answer(answer) if hit == Some(Hit::Answer(answer)) => self.answer(answer, scene),
            Grab::Window { id, resize: false, .. }
                if !press.moved && is_on_mark(&id, x, y, scene) =>
            {
                if scene.desktop.marks.contains_key(&id) {
                    self.go_to_next_mark(&id, scene);
                    return Vec::new();
                }
                Some(os_message(&id, "os.show_changes", json!({})))
            }
            Grab::Window { id, from, resize } => self.drop_window(&id, from, resize, scene),
            Grab::Cross { key, index } => {
                let cross = Hit::Cross { key: key.clone(), index };
                let is_over = hit == Some(cross);
                is_over.then(|| message(scene.desktop, &key, Interaction::Close(index)))
            }
            Grab::Chart { key, index, series } if !press.moved => {
                Some(message(scene.desktop, &key, Interaction::Point { index, series }))
            }
            Grab::Line { key, offset } if press.moved => {
                self.drag_line(&key, offset, scene);
                self.let_line_go(&key, scene)
            }
            Grab::Slider(key) => {
                self.slide_to_mouse(&key, scene);
                self.let_slider_go(&key, scene)
            }
            Grab::Handle { key, from } => self.drop_handle(&key, from, scene),
            Grab::ColumnEdge { key, column, .. } if press.moved => {
                self.drop_edge(&key, column, scene)
            }
            Grab::Picture(key) => self.release_picture(&key, scene),
            Grab::ChatLog(key) if !press.moved => self.click_in_chat_log(&key, scene),
            Grab::Menu { just_opened } => {
                // A popup can open right under the mouse. That is not a choice yet.
                if just_opened && !press.moved {
                    return Vec::new();
                }
                self.release_on_menu(hit, scene)
            }
            _ => None,
        };
        sent.into_iter().collect()
    }

    fn release_on_menu(&mut self, hit: Option<Hit>, scene: Scene) -> Option<Message> {
        match hit {
            Some(Hit::PopupItem { index, .. }) => {
                self.choose_in_popup(scene.layout.popup.as_ref()?, index, scene)
            }
            // On the menu itself or on a dividing line.
            Some(Hit::Opener(_) | Hit::Blocked) => None,
            _ => {
                self.close_popup();
                None
            }
        }
    }
}

/// Whether the mouse is on the star in the title of a window in which an agent changed something.
fn is_on_mark(window: &str, x: i32, y: i32, scene: Scene) -> bool {
    let mark = scene.layout.find(window, CHANGED_MARK);
    let is_known =
        scene.desktop.changed.contains_key(window) || scene.desktop.marks.contains_key(window);
    is_known && mark.is_some_and(|it| it.rect.contains(x, y))
}

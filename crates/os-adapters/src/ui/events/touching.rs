//! The mouse and the keys on the picture of a web page. They go to the page as `os.touch`, which
//! nobody else hears and nothing remembers, because they can be a password.

use os_core::page::Touch;
use os_core::{Message, UiNode};
use serde_json::json;

use super::key::keys;
use super::mouse::Grab;
use super::{Controller, Key, Mods, Scene, find, os_message};
use crate::ui::draw::picture_place;
use crate::ui::hit::{Hit, hit, pixel_at};
use crate::ui::layout::{Parts, Placed};
use crate::ui::view_state::WidgetKey;

impl Controller {
    pub(super) fn press_on_picture(
        &mut self,
        key: WidgetKey,
        (x, y): (i32, i32),
        is_double: bool,
    ) -> Message {
        let clicks = if is_double { 2 } else { 1 };
        let message = message(&key, &Touch::Press { x, y, clicks });
        self.view.focus = Some(key.clone());
        self.hold(Grab::Picture(key));
        message
    }

    pub(super) fn drag_on_picture(&self, key: &WidgetKey, scene: Scene) -> Option<Message> {
        let (x, y) = self.pixel_under_mouse(key, scene)?;
        Some(message(key, &Touch::Drag { x, y }))
    }

    pub(super) fn release_picture(&self, key: &WidgetKey, scene: Scene) -> Option<Message> {
        let (x, y) = self.pixel_under_mouse(key, scene)?;
        Some(message(key, &Touch::Release { x, y }))
    }

    /// The mouse can be beside the picture that it holds.
    fn pixel_under_mouse(&self, key: &WidgetKey, scene: Scene) -> Option<(i32, i32)> {
        let placed = page_in(&key.window, scene)?;
        pixel_at(placed, picture_place(placed)?, self.mouse.0, self.mouse.1)
    }

    /// `None` when the mouse is not on the picture of a page.
    pub(super) fn wheel_on_picture(&self, dy: i32, scene: Scene) -> Option<Message> {
        match hit(scene.layout, self.mouse.0, self.mouse.1)? {
            Hit::Picture { key, at: (x, y) } => Some(message(&key, &Touch::Wheel { x, y, dy })),
            _ => None,
        }
    }

    /// `None` when no page has the keyboard.
    pub(super) fn picture_key(&self, key: Key, mods: Mods, scene: Scene) -> Option<Vec<Message>> {
        let picture = self.focused_picture(scene)?;
        let touch = match key {
            Key::Char('v') if mods.ctrl && self.clipboard.is_empty() => return Some(Vec::new()),
            Key::Char('v') if mods.ctrl => Touch::Text(self.clipboard.clone()),
            key => Touch::Key(keys(key, mods)),
        };
        Some(vec![message(&picture, &touch)])
    }

    pub(super) fn text_for_picture(&self, text: &str, scene: Scene) -> Option<Vec<Message>> {
        let picture = self.focused_picture(scene)?;
        Some(vec![message(&picture, &Touch::Text(text.into()))])
    }

    fn focused_picture(&self, scene: Scene) -> Option<WidgetKey> {
        let key = self.view.focus.clone()?;
        is_page(find::node(scene.desktop, &key)?).then_some(key)
    }

    /// Tells the page in the front window how much space it has, whenever that is news.
    pub(super) fn tell_page_size(&mut self, scene: Scene) -> Option<Message> {
        let picture = page_in(scene.desktop.focused.as_deref()?, scene);
        let size = picture.map(|it| (find::placed_key(it), (it.rect.w, it.rect.h)));
        if size == self.told_page_size {
            return None;
        }
        self.told_page_size = size;
        let (key, (w, h)) = self.told_page_size.as_ref()?;
        let (w, h) = (u32::try_from(*w).ok()?, u32::try_from(*h).ok()?);
        Some(message(key, &Touch::Size { w, h }))
    }
}

fn message(key: &WidgetKey, touch: &Touch) -> Message {
    os_message(&key.window, "os.touch", json!({ "touch": touch }))
}

/// The picture of the page in this window. The ground around it is no part of it.
fn page_in<'s>(window: &str, scene: Scene<'s>) -> Option<&'s Placed<'s>> {
    let is_picture = |placed: &&Placed| {
        placed.window == window && is_page(&placed.node) && !matches!(placed.parts, Parts::Around)
    };
    scene.layout.all().find(is_picture)
}

fn is_page(node: &UiNode) -> bool {
    matches!(node, UiNode::BitmapBox { id, .. } if !id.is_empty())
}

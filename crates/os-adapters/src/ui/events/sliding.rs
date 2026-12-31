//! Moving a slider. The thumb follows the mouse at once, but the app only hears where it was let
//! go: every message is a step in the history, and nobody wants to undo a slide pixel by pixel.

use os_core::{Desktop, Interaction, Message, UiNode};

use super::mouse::Grab;
use super::{Controller, Key, PATIENCE_MS, Scene, find, message};
use crate::ui::layout::{Parts, SliderPart};
use crate::ui::view_state::WidgetKey;

/// A slider that was let go.
pub struct Slid {
    at_ms: u64,
    /// The value that it still has in the desktop.
    from: f64,
}

impl Controller {
    pub(super) fn slide_to_mouse(&mut self, key: &WidgetKey, scene: Scene) {
        if let Some(slider) = slider_part(key, scene) {
            self.slid = None;
            self.view.sliding = Some((key.clone(), slider.value_at(self.mouse.0)));
        }
    }

    /// Tells the app, if the value is another one now.
    pub(super) fn let_slider_go(&mut self, key: &WidgetKey, scene: Scene) -> Option<Message> {
        let (_, value) = self.view.sliding.clone()?;
        let from = value_of(scene.desktop, key).filter(|from| *from != value);
        self.slid = from.map(|from| Slid { at_ms: scene.now_ms, from });
        from.map(|_| message(scene.desktop, key, Interaction::Slide(value)))
    }

    pub(super) fn slider_key(
        &mut self,
        key: Key,
        slider: &WidgetKey,
        scene: Scene,
    ) -> Option<Message> {
        let part = slider_part(slider, scene)?;
        let value = match key {
            Key::Left | Key::Down => part.moved(-1.0),
            Key::Right | Key::Up => part.moved(1.0),
            Key::Home => part.ends().0,
            Key::End => part.ends().1,
            Key::Enter => return self.press_main_button(scene),
            _ => return None,
        };
        self.slide_to(slider, value, scene)
    }

    /// A value beyond its ends or between two steps becomes the nearest one that it can have.
    pub(super) fn slide_to(
        &mut self,
        slider: &WidgetKey,
        value: f64,
        scene: Scene,
    ) -> Option<Message> {
        let part = slider_part(slider, scene)?;
        let value = part.nearest(value);
        if value == part.value {
            return None;
        }
        self.view.sliding = Some((slider.clone(), value));
        self.let_slider_go(slider, scene)
    }

    /// The thumb stays where it was let go until the desktop has the new value.
    pub(super) fn follow_slider(&mut self, desktop: &Desktop, now_ms: u64) {
        let Some((key, _)) = &self.view.sliding else { return };
        let is_held =
            self.press.as_ref().is_some_and(|press| press.grab == Grab::Slider(key.clone()));
        let is_waiting = self.slid.as_ref().is_some_and(|slid| {
            value_of(desktop, key) == Some(slid.from) && now_ms < slid.at_ms + PATIENCE_MS
        });
        if !is_held && !is_waiting {
            self.slid = None;
            self.view.sliding = None;
        }
    }
}

fn slider_part<'s>(key: &WidgetKey, scene: Scene<'s>) -> Option<&'s SliderPart> {
    match &find::placed(scene.layout, key)?.parts {
        Parts::Slider(part) => Some(part),
        _ => None,
    }
}

fn value_of(desktop: &Desktop, key: &WidgetKey) -> Option<f64> {
    match find::node(desktop, key)? {
        UiNode::Slider { value, .. } => Some(*value),
        _ => None,
    }
}

//! The line between the two sides of a `SplitPane`. Where a person leaves it, it stays on their screen. An app
//! hears of it only when the widget has an id.

use os_core::{Interaction, Message, UiNode};

use super::mouse::Grab;
use super::{Controller, Scene, find, message};
use crate::ui::layout::split::Moved;
use crate::ui::layout::{Parts, SplitPart};
use crate::ui::view_state::WidgetKey;

impl Controller {
    /// A second click puts the line back to where the app wants it.
    pub(super) fn press_on_line(&mut self, key: WidgetKey, is_double: bool, scene: Scene) {
        if is_double {
            self.view.panes.remove(&key);
        } else if let Some(part) = part_of(&key, scene) {
            let offset = self.mouse.0 - part.left;
            self.hold(Grab::Line { key, offset });
        }
    }

    pub(super) fn drag_line(&mut self, key: &WidgetKey, offset: i32, scene: Scene) {
        let Some(part) = part_of(key, scene) else { return };
        let share = part.share_of(self.mouse.0 - offset);
        self.view.panes.insert(key.clone(), Moved { declared: part.declared, share });
        self.view.hovered_line = Some(key.clone());
    }

    pub(super) fn let_line_go(&self, key: &WidgetKey, scene: Scene) -> Option<Message> {
        let share = self.view.panes.get(key)?.share;
        let is_heard = matches!(find::node(scene.desktop, key)?, UiNode::SplitPane { .. });
        // An `f32` has digits at its end that nobody meant.
        let share = (f64::from(share) * 1000.0).round() / 1000.0;
        is_heard.then(|| message(scene.desktop, key, Interaction::Slide(share)))
    }
}

fn part_of<'s>(key: &WidgetKey, scene: Scene<'s>) -> Option<&'s SplitPart> {
    scene.layout.all().find_map(|placed| match &placed.parts {
        Parts::Split(part) if key.is(placed.window, &part.name) => Some(part),
        _ => None,
    })
}

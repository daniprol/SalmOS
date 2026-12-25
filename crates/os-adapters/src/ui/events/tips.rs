//! Tips: while the mouse rests on a button, a small label says what the button does.

use os_core::UiNode;

use super::{Controller, Scene, find};
use crate::ui::hit::widget_at;
use crate::ui::view_state::WidgetKey;

/// How long the mouse has to rest.
const TIP_MS: u64 = 600;

/// The mouse is on a button with a tip.
pub struct Rest {
    key: WidgetKey,
    /// When the tip shows. `None` when it shows already, or was hidden: then it only comes back
    /// after the mouse was somewhere else.
    due_ms: Option<u64>,
}

impl Controller {
    /// After each move of the mouse. Disabled buttons have tips too: they say why.
    pub(super) fn rest_on_button(&mut self, scene: Scene) {
        let is_busy = self.press.is_some() || self.view.open.is_some();
        let widget = widget_at(scene.layout, self.mouse.0, self.mouse.1).filter(|key| {
            let node = find::placed(scene.layout, key).map(|placed| &*placed.node);
            matches!(node, Some(UiNode::Button { tip, .. }) if !tip.is_empty())
        });
        let Some(key) = widget.filter(|_| !is_busy) else {
            self.rest = None;
            self.view.tip = None;
            return;
        };
        match &mut self.rest {
            Some(rest) if rest.key == key => {
                // It has not come to rest yet.
                rest.due_ms = rest.due_ms.map(|_| scene.now_ms + TIP_MS);
            }
            _ => {
                self.view.tip = None;
                self.rest = Some(Rest { key, due_ms: Some(scene.now_ms + TIP_MS) });
            }
        }
    }

    /// The person does something else now.
    pub(super) fn hide_tip(&mut self) {
        self.view.tip = None;
        if let Some(rest) = &mut self.rest {
            rest.due_ms = None;
        }
    }

    pub(super) fn follow_tip(&mut self, now_ms: u64) {
        if let Some(rest) = &mut self.rest
            && rest.due_ms.is_some_and(|due| now_ms >= due)
        {
            rest.due_ms = None;
            self.view.tip = Some(rest.key.clone());
        }
    }

    /// When the screen has to be drawn again to show a tip.
    pub fn tip_due_ms(&self) -> Option<u64> {
        self.rest.as_ref()?.due_ms
    }
}

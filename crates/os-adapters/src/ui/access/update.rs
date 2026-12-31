//! Keeps what the screen reader heard, and finds out what the person wants to do with it.

use accesskit::{
    Action, ActionData, ActionRequest, NodeId, TextPosition, TreeId, TreeInfo, TreeUpdate,
};
use os_core::{Desktop, Spot};

use super::{Goal, Heard, ROOT, Told, describe};
use crate::ui::events::Assist;
use crate::ui::layout::ScreenLayout;
use crate::ui::view_state::{ViewState, WidgetKey};

/// One screen reader.
#[derive(Default)]
pub struct Reader {
    /// `None` before it heard anything.
    pub(super) told: Option<Told>,
    heard: Heard,
}

impl Reader {
    /// The whole screen, or `None` when nothing is new. AccessKit finds out by itself which parts are new, and
    /// after an update with only some of them it could miss the others when the screen reader starts again.
    pub fn update(
        &mut self,
        desktop: &Desktop,
        layout: &ScreenLayout,
        view: &ViewState,
        scale: f32,
    ) -> Option<TreeUpdate> {
        self.heard.listen(desktop, view);
        let told = describe(desktop, layout, view, &self.heard, scale);
        if self.told.as_ref() == Some(&told) {
            return None;
        }
        let (nodes, focus) = (told.nodes.clone(), told.focus);
        self.told = Some(told);
        Some(TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus })
    }

    fn goal(&self, id: NodeId) -> Option<&Goal> {
        self.told.as_ref()?.goals.get(&id)
    }

    /// What the person wants with a part of the screen. `None` for one that is gone, or for something that it
    /// can't do.
    pub fn assist(&self, request: ActionRequest) -> Option<Assist> {
        if let Some(ActionData::SetTextSelection(selection)) = &request.data {
            let (key, from) = self.letter(selection.anchor)?;
            let (same, to) = self.letter(selection.focus)?;
            return (key == same).then(|| Assist::Select { key: key.clone(), from, to });
        }
        let goal = self.goal(request.target_node)?.clone();
        match (request.action, request.data) {
            (Action::Click | Action::Expand | Action::Collapse, _) => Some(Assist::Press(goal)),
            (Action::Focus, _) => Some(Assist::Focus(goal)),
            (Action::Increment, _) => Some(Assist::Step { goal, up: true }),
            (Action::Decrement, _) => Some(Assist::Step { goal, up: false }),
            (Action::SetValue, Some(ActionData::NumericValue(value))) => {
                Some(Assist::Slide { goal, value })
            }
            (action, Some(ActionData::Value(text))) => {
                let replaces_all = action == Action::SetValue;
                Some(Assist::Write { goal, text: text.into(), replaces_all })
            }
            _ => None,
        }
    }

    fn letter(&self, position: TextPosition) -> Option<(&WidgetKey, Spot)> {
        let Goal::Letters { key, line, letters } = self.goal(position.node)? else {
            return None;
        };
        let letter = *letters.get(position.character_index)?;
        Some((key, Spot { line: *line, letter }))
    }
}

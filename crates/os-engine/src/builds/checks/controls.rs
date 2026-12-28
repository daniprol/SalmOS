//! Finds widgets that forget what the person did with them. The model of the app has to keep it, and the view has
//! to show it: an app that misses one of the two works without an error, and nobody can choose or type anything.

use os_core::{Interaction, UiNode};

use super::widgets::{Action, nodes};

/// What a widget should have kept after `action`, and didn't. `after` is what the person sees then.
pub fn forgotten(action: &Action, before: &UiNode, after: &UiNode) -> Option<String> {
    let id = &action.id;
    let find = |view| nodes(view).into_iter().find(|node| node.id() == Some(id));
    let (before, after) = (find(before)?, find(after)?);
    match &action.interaction {
        Interaction::Pick(wanted) => {
            let (was, is) = (chosen(before)?, chosen(after)?);
            if is == *wanted {
                return None;
            }
            Some(if is == was {
                format!(
                    "the choice in `{id}` is lost. `update` has to keep `msg.index` in the model, and `view` to \
                     give it to `selected_index`"
                )
            } else {
                format!(
                    "`{id}` shows choice {} then. `msg.index` and `selected_index` both count from 1, so give \
                     one to the other as it is",
                    is + 1
                )
            })
        }
        Interaction::Toggle(wanted) if !id.contains(':') => {
            let UiNode::Checkbox { checked, .. } = after else { return None };
            (checked != wanted).then(|| {
                format!(
                    "`{id}` is as it was. `update` has to keep `msg.checked` in the model, and `view` to give \
                     it to `checked`"
                )
            })
        }
        Interaction::Type(wanted) => {
            let (was, is) = (typed(before)?, typed(after)?);
            (is != wanted && is == was).then(|| {
                format!(
                    "what is typed into `{id}` is lost. `update` has to keep `msg.value` in the model, and \
                     `view` to give it to `value`"
                )
            })
        }
        _ => None,
    }
}

fn typed(node: &UiNode) -> Option<&str> {
    match node {
        UiNode::Input { value, .. } => Some(value),
        _ => None,
    }
}

/// The choice that counts, from 0.
fn chosen(node: &UiNode) -> Option<usize> {
    match node {
        UiNode::Select { selected_index, .. }
        | UiNode::Radio { selected_index, .. }
        | UiNode::Tabs { selected_index, .. } => Some(*selected_index),
        _ => None,
    }
}

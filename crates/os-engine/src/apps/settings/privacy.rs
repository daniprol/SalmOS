//! The page of the settings about what the agent may see without being asked.

use os_core::{SystemInfo, UiNode};

use crate::apps::widgets::{dim, spaced};

pub fn view(system: &SystemInfo) -> Vec<UiNode> {
    let suggestions = spaced(
        6,
        vec![
            UiNode::Checkbox {
                id: "os.setting:suggestions".into(),
                label: "Look at what I do and offer suggestions".into(),
                checked: system.settings.suggestions,
                done_style: false,
            },
            dim("After you do something in a window, the agent sees its content. Not in Files, \
                 Terminal, History and Settings."),
        ],
    );
    vec![spaced(22, vec![suggestions])]
}

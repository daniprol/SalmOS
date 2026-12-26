//! The page of the settings about what the agent may see without being asked.

use os_core::{SystemInfo, UiNode, tr};

use crate::apps::widgets::{dim, spaced};

pub fn view(system: &SystemInfo) -> Vec<UiNode> {
    let suggestions = switch(
        "suggestions",
        tr("Look at what I do and offer suggestions"),
        system.settings.suggestions,
        tr("After you do something in a window, the agent sees its content. Not in Files, \
         Terminal, History and Settings."),
    );
    let clipboard = switch(
        "clipboard",
        tr("Watch the clipboard"),
        system.settings.clipboard,
        tr("Then the agent sees what you copy, in any program, and can offer to work with it. \
         SalmOS leaves out what looks like a password, but it can miss one."),
    );
    let mail = switch(
        "mail_hints",
        tr("Suggest the next step for new mail"),
        system.settings.mail_hints,
        tr(
            "Then the text of each new letter goes to the company of your model, which costs a little \
         each time. Mail finds codes, invoices and invitations without that.",
        ),
    );
    vec![spaced(22, vec![suggestions, clipboard, mail])]
}

/// A setting that is on or off, and what it means.
fn switch(setting: &str, label: &str, checked: bool, meaning: &str) -> UiNode {
    let (id, label) = (format!("os.setting:{setting}"), label.into());
    spaced(6, vec![UiNode::Checkbox { id, label, checked, done_style: false }, dim(meaning)])
}

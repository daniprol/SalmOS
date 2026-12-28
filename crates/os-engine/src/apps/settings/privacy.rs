//! The page of the settings about what the agent may see without being asked.

use os_core::{SystemInfo, UiNode, tr};

use crate::apps::widgets::{checkbox, dim, spaced};

pub fn view(system: &SystemInfo) -> Vec<UiNode> {
    let clipboard = switch(
        "clipboard",
        tr("Watch the clipboard"),
        system.settings.clipboard,
        tr("Then the agent gets what you copied last, in any program, with what you ask it. \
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
    vec![spaced(22, vec![clipboard, mail])]
}

/// A setting that is on or off, and what it means.
fn switch(setting: &str, label: &str, checked: bool, meaning: &str) -> UiNode {
    let id = format!("os.setting:{setting}");
    spaced(6, vec![checkbox(&id, label, checked), dim(meaning)])
}

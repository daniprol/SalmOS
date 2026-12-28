//! How much the agent may do without a question.

use serde::{Deserialize, Serialize};

use crate::language::{to_translate, tr};

/// Belongs to one conversation or one of its agents, never to the whole OS. Only the person at this
/// computer changes it, with `os.mode`. `os-engine/src/permissions.rs` has the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    // The more it allows, the later it is here.
    #[default]
    Ask,
    Auto,
    /// Ends with the conversation, and is not kept over a restart.
    Yolo,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Ask, Mode::Auto, Mode::Yolo];

    /// For people.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Ask => to_translate("Ask"),
            Mode::Auto => to_translate("Auto"),
            Mode::Yolo => "YOLO",
        }
    }

    /// What it means, in one line.
    pub fn about(self) -> &'static str {
        match self {
            Mode::Ask => {
                to_translate("Asks before it changes your files, runs a command or sends something")
            }
            Mode::Auto => {
                to_translate("Edits files and runs commands that only read. Asks about the rest")
            }
            Mode::Yolo => to_translate("Does everything without asking, also commands of any kind"),
        }
    }
}

/// What the person must read before YOLO begins. Every place that offers it shows these sentences.
/// `is_confined` tells whether this computer keeps the commands in the workspace.
pub fn yolo_warning(is_confined: bool) -> [&'static str; 5] {
    let commands = if is_confined {
        tr(
            "Commands are confined to your SalmOS folder. They can read, change and delete everything in \
         it, and use the network.",
        )
    } else {
        tr(
            "This computer can't confine commands to your SalmOS folder. They can read, change and delete \
         every file that you can, and use the network.",
        )
    };
    [
        commands,
        tr(
            "Undo brings back files in your SalmOS folder, except very large ones. It can't bring back \
         files anywhere else, and nothing that was sent or uploaded.",
        ),
        tr(
            "It still asks after it has read something that is not from you, such as a web page, and \
         about private files that it recognises. That helps against mistakes, but it is no wall.",
        ),
        tr(
            "It also asks before it changes or sends something with a service that you connected, such as \
         GitHub.",
        ),
        tr(
            "It is only for this conversation and the agents that it starts. It ends when you clear the \
         conversation, close its window or restart SalmOS.",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_mode_is_one_word() {
        assert_eq!(json!(Mode::ALL), json!(["ask", "auto", "yolo"]));
        assert_eq!(Mode::default(), Mode::Ask);
    }
}

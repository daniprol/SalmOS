//! The items of a `Steps` widget: what an agent does, step by step, or agents and their helpers.

use serde::{Deserialize, Serialize};

/// One line. `depth` puts it below another one, such as a helper below the agent that started it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StepItem {
    pub stage: Stage,
    pub label: String,
    /// Something short at the right, such as `12 s`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub depth: u8,
}

/// How far it is. Each one has a sign of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    #[default]
    Waiting,
    Working,
    Paused,
    /// A person has to answer first.
    Asking,
    Done,
    Stopped,
    Failed,
}

impl Stage {
    /// For everybody who can't see the sign.
    pub fn word(self) -> &'static str {
        match self {
            Stage::Waiting => "waiting",
            Stage::Working => "working",
            Stage::Paused => "paused",
            Stage::Asking => "asking",
            Stage::Done => "done",
            Stage::Stopped => "stopped",
            Stage::Failed => "failed",
        }
    }
}

fn is_zero(depth: &u8) -> bool {
    *depth == 0
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_step_needs_only_its_stage_and_its_label() {
        let short = json!({ "stage": "done", "label": "Read a.txt" });
        let step: StepItem = serde_json::from_value(short.clone()).unwrap();
        assert_eq!((step.stage.word(), step.depth), ("done", 0));
        assert_eq!(serde_json::to_value(step).unwrap(), short);
    }
}

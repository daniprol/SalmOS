//! The agent of the demo. No language model is behind it: it knows the recorded answers, and tells
//! whoever asks for something else.

use os_core::{AgentRequest, BouncerDecision, Brain, EventRecord, OsError, Progress, ToolCall};
use serde_json::Value;

use crate::scenes::SCENES;

const NO_ANSWER: &str = "this demo has no live AI. It only has recorded answers to the examples above \
                         the desktop";

pub struct RecordedBrain;

impl Brain for RecordedBrain {
    fn name(&self) -> String {
        "a recording".into()
    }

    fn classify_event(&mut self, _: &EventRecord, _: &Value) -> Result<BouncerDecision, OsError> {
        Ok(BouncerDecision::Ignore)
    }

    fn reason(
        &mut self,
        request: &AgentRequest,
        _: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        // The answer was given already, and there is no second one.
        if !request.history.is_empty() {
            return Ok(Vec::new());
        }
        let asked = request.prompt.trim();
        let scene = SCENES.iter().find(|scene| scene.request.eq_ignore_ascii_case(asked));
        let scene = scene.ok_or_else(|| OsError::Brain(NO_ANSWER.into()))?;
        Ok(serde_json::from_str(scene.answer)?)
    }

    fn another(&self) -> Option<Box<dyn Brain>> {
        Some(Box::new(RecordedBrain))
    }
}

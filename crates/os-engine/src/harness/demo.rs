//! A brain without a language model, for trying the desktop without an API key. It recognises a
//! few words in a request and answers with real tool calls, which go through everything that a
//! model's calls go through.

use os_core::{AgentRequest, BouncerDecision, Brain, EventRecord, OsError, ToolCall};
use serde_json::{Value, json};

const HELP: &str = "this is a demo without a language model. Try \"add a word count\" in the notes, \
                    \"make a timer\", \"use the windows 95 theme\" or \"run date\"";

const WORD_COUNT: &str = r#"local old = view
function view(m, default)
  local window = old(m, default)
  local _, words = (m.body or ""):gsub("%S+", "")
  table.insert(window.children, Text("Words: " .. words, "dim"))
  return window
end"#;

const TIMER: &str = r#"app = { title = "Timer", icon = "info", messages = { "tick" } }

function init() return { seconds = 0, running = false, round = 0 } end

function update(m, msg)
  if msg.type == "start" then
    if m.running then return m end
    m.running, m.round = true, m.round + 1
    return m, { cmd.schedule(1000, "tick", { round = m.round }) }
  elseif msg.type == "stop" then
    m.running = false
  elseif msg.type == "reset" then
    m.seconds = 0
  elseif msg.type == "tick" and m.running and msg.round == m.round then
    m.seconds = m.seconds + 1
    return m, { cmd.schedule(1000, "tick", { round = m.round }) }
  end
  return m
end

function view(m)
  return Window("Timer", {
    w = 180, h = 110,
    Text(string.format("%02d:%02d", m.seconds // 60, m.seconds % 60), "heading"),
    Row {
      Button { id = "start", label = "Start", kind = "primary", disabled = m.running },
      Button { id = "stop", label = "Stop", disabled = not m.running },
      Button { id = "reset", label = "Reset" },
    },
  })
end"#;

/// Its one suggestion is a word count, after the person wrote a few words.
#[derive(Default)]
pub struct DemoBrain {
    suggested: bool,
    /// The task that already got its tool calls.
    answered: String,
}

impl Brain for DemoBrain {
    fn classify_event(&mut self, _event: &EventRecord, state: &Value) -> BouncerDecision {
        let text = state["model"]["body"].as_str().unwrap_or_default();
        if self.suggested || text.split_whitespace().count() < 5 {
            return BouncerDecision::Ignore;
        }
        self.suggested = true;
        BouncerDecision::ShowGhostHint {
            label: "Count the words".into(),
            msg_type: "os.ask".into(),
            payload: json!({ "prompt": "add a word count" }),
        }
    }

    fn reason(&mut self, request: &AgentRequest) -> Result<Vec<ToolCall>, OsError> {
        if self.answered == request.task_id {
            return Ok(Vec::new());
        }
        self.answered = request.task_id.clone();
        let prompt = request.prompt.to_lowercase();
        let call = if prompt.contains("word") && prompt.contains("count") {
            patch(&request.window_id, WORD_COUNT, false)
        } else if prompt.contains("timer") {
            patch("timer", TIMER, true)
        } else if prompt.contains("95") {
            ToolCall::SendMessage {
                window_id: "desktop".into(),
                msg_type: "os.theme".into(),
                payload: json!({ "id": "win95" }),
            }
        } else if let Some(command) = request.prompt.strip_prefix("run ") {
            ToolCall::RunCommand { command: command.into() }
        } else {
            return Err(OsError::Brain(HELP.into()));
        };
        Ok(vec![call])
    }
}

fn patch(window_id: &str, lua: &str, new_window: bool) -> ToolCall {
    ToolCall::PatchWindow { window_id: window_id.into(), lua: lua.into(), new_window }
}

#[cfg(test)]
mod tests {
    use os_core::App;

    use super::*;
    use crate::lua::load;

    #[test]
    fn the_word_count_fits_the_notes_app() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/notes.lua");
        let mut notes = load("notes", &std::fs::read_to_string(path).unwrap()).unwrap();
        notes.apply_lua_patch(WORD_COUNT).unwrap();
        assert!(format!("{:?}", notes.view()).contains("Words: 0"));
    }
}

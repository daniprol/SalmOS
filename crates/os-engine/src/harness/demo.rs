//! A brain without a language model, for trying the desktop without an API key. It recognises a
//! few words in a request and answers with real tool calls, which go through everything that a
//! model's calls go through.

use os_core::{AgentRequest, BouncerDecision, Brain, EventRecord, OsError, Progress, ToolCall};
use serde_json::{Value, json};

/// The examples come first, because a window shows only the beginning of a long error.
const HELP: &str = "try \"make a timer\", \"add a word count\", \"use the windows 95 theme\" or \
                    \"run date\".";

/// It also leaves a mark in the model, where [`DemoBrain`] sees that the words are counted.
const WORD_COUNT: &str = r#"local old_init, old_view = init, view
function init()
  local m = old_init()
  m.counts_words = true
  return m
end
function view(m, default)
  local window = old_view(m, default)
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
    w = 280,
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
    fn name(&self) -> String {
        "the demo".into()
    }

    fn classify_event(&mut self, _event: &EventRecord, state: &Value) -> BouncerDecision {
        let model = &state["model"];
        let text = model["body"].as_str().unwrap_or_default();
        let is_counted = model["counts_words"] == true;
        if self.suggested || is_counted || text.split_whitespace().count() < 5 {
            return BouncerDecision::Ignore;
        }
        self.suggested = true;
        BouncerDecision::ShowGhostHint {
            label: "Count the words".into(),
            msg_type: "os.ask".into(),
            payload: json!({ "prompt": "add a word count" }),
        }
    }

    fn reason(
        &mut self,
        request: &AgentRequest,
        _tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        if self.answered == request.task_id {
            return Ok(Vec::new());
        }
        self.answered = request.task_id.clone();
        let prompt = request.prompt.to_lowercase();
        let (call, reply) = if prompt.contains("word") && prompt.contains("count") {
            let call = patch(&request.window_id, WORD_COUNT, false);
            (call, "The number of words is at the bottom of the window now.")
        } else if prompt.contains("timer") {
            (patch("timer", TIMER, true), "Here is a timer. Press Start.")
        } else if prompt.contains("95") {
            let theme = ToolCall::SendMessage {
                window_id: "desktop".into(),
                msg_type: "os.theme".into(),
                payload: json!({ "id": "win95" }),
            };
            (theme, "Welcome back to 1995.")
        } else if let Some(command) = request.prompt.strip_prefix("run ") {
            (ToolCall::RunCommand { command: command.into(), network: false }, "It ran.")
        } else {
            return Err(OsError::Brain(HELP.into()));
        };
        Ok(vec![call, ToolCall::Reply { text: reply.into() }])
    }
}

fn patch(window_id: &str, lua: &str, new_window: bool) -> ToolCall {
    ToolCall::PatchWindow { window_id: window_id.into(), lua: lua.into(), new_window }
}

#[cfg(test)]
mod tests {
    use os_core::{Actor, App, Message};

    use super::*;
    use crate::lua::load;

    #[test]
    fn the_word_count_fits_the_notes_app() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/notes.lua");
        let mut notes = load("notes", &std::fs::read_to_string(path).unwrap()).unwrap();
        let words = json!({ "value": "now I have written enough" });
        notes.update(Message::new(Actor::Human, "notes", "body", words));
        assert!(suggests_something(&notes));
        notes.apply_lua_patch(WORD_COUNT).unwrap();
        assert!(format!("{:?}", notes.view()).contains("Words: 5"));
        assert!(!suggests_something(&notes), "there is a word count already");
    }

    /// Asks a brain that has just started, as after a restart.
    fn suggests_something(app: &dyn App) -> bool {
        let message = Message::new(Actor::Human, "notes", "body", json!({}));
        let event = EventRecord { seq: 1, at_ms: 1, message };
        let state = json!({ "model": app.state_json(), "messages": app.available_messages() });
        DemoBrain::default().classify_event(&event, &state) != BouncerDecision::Ignore
    }
}

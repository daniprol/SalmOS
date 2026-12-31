//! A brain without a language model, for trying the desktop without an API key. It recognises a
//! few words in a request and answers with real tool calls, which go through everything that a
//! model's calls go through.

use std::fmt::Display;

use os_core::{
    AgentRequest, Brain, Idea, OsError, PictureForModel, Progress, Quick, QuickAnswer, ToolCall,
    to_translate, tr, tr_with,
};
use serde_json::{Value, json};

/// The requests that it knows in every language. In English a few words of them are enough.
const COUNT_WORDS: &str = to_translate("add a word count");
const MAKE_A_TIMER: &str = to_translate("make a timer");
const USE_95: &str = to_translate("use the windows 95 theme");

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
  table.insert(window.children, Text(tr("Words: {count}", { count = words }), "dim"))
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
  return Window(tr("Timer"), {
    w = 280,
    Text(string.format("%02d:%02d", m.seconds // 60, m.seconds % 60), "heading"),
    Row {
      Button { id = "start", label = tr("Start"), kind = "primary", disabled = m.running },
      Button { id = "stop", label = tr("Stop"), disabled = not m.running },
      Button { id = "reset", label = tr("Reset") },
    },
  })
end"#;

/// Its ideas are its examples: a word count for a window with a text, and a timer.
#[derive(Default)]
pub struct DemoBrain {
    /// The task that already got its tool calls.
    answered: String,
}

impl Brain for DemoBrain {
    fn name(&self) -> String {
        "the demo".into()
    }

    fn quick(
        &mut self,
        about: Quick,
        state: &Value,
        _: &[PictureForModel],
    ) -> Result<QuickAnswer, OsError> {
        let model = &state["model"];
        let has_words = model["body"].as_str().is_some_and(|body| !body.trim().is_empty());
        let mut ideas = Vec::new();
        if matches!(about, Quick::GoOn | Quick::Fill) {
            return Err(OsError::Brain("the demo can't do this".into()));
        }
        if about == Quick::Letter {
            return Ok(QuickAnswer::Ideas(ideas));
        }
        let mut add = |label: &str, prompt: &str| {
            let payload = json!({ "prompt": prompt });
            ideas.push(Idea { label: label.into(), msg_type: "os.ask".into(), payload });
        };
        if has_words && model["counts_words"] != true {
            add(tr("Count the words"), tr(COUNT_WORDS));
        }
        add(tr("Make a timer"), tr(MAKE_A_TIMER));
        Ok(QuickAnswer::Ideas(ideas))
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
        let is = |known: &'static str| prompt.contains(&tr(known).to_lowercase());
        let counts = prompt.contains("word") && prompt.contains("count");
        let (call, reply) = if counts || is(COUNT_WORDS) {
            let call = patch(&request.window_id, WORD_COUNT, false);
            (call, tr("The number of words is at the bottom of the window now."))
        } else if prompt.contains("timer") || is(MAKE_A_TIMER) {
            (patch("timer", TIMER, true), tr("Here is a timer. Press Start."))
        } else if prompt.contains("95") {
            let theme = ToolCall::SendMessage {
                window_id: "desktop".into(),
                msg_type: "os.theme".into(),
                payload: json!({ "id": "win95" }),
            };
            (theme, tr("Welcome back to 1995."))
        } else if let Some(command) = request.prompt.strip_prefix("run ") {
            (ToolCall::RunCommand { command: command.into(), network: false }, tr("It ran."))
        } else {
            return Err(OsError::Brain(help()));
        };
        Ok(vec![call, ToolCall::Reply { text: reply.into() }])
    }
}

/// The examples come first, because a window shows only the beginning of a long error.
fn help() -> String {
    let examples: [(&str, &dyn Display); 3] =
        [("timer", &tr(MAKE_A_TIMER)), ("count", &tr(COUNT_WORDS)), ("theme", &tr(USE_95))];
    tr_with("try \"{timer}\", \"{count}\", \"{theme}\" or \"run date\".", &examples)
}

fn patch(window_id: &str, lua: &str, new_window: bool) -> ToolCall {
    ToolCall::PatchWindow {
        window_id: window_id.into(),
        lua: lua.into(),
        new_window,
        old: String::new(),
    }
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
        assert_eq!(ideas(&notes), 2);
        notes.apply_lua_patch(WORD_COUNT).unwrap();
        assert!(format!("{:?}", notes.view()).contains("Words: 5"));
        assert_eq!(ideas(&notes), 1, "there is a word count already");
    }

    fn ideas(app: &dyn App) -> usize {
        let state = json!({ "model": app.state_json(), "messages": app.available_messages() });
        DemoBrain::default().quick(Quick::Window, &state, &[]).unwrap().ideas().len()
    }
}

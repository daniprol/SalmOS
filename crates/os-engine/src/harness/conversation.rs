//! What the person sees of the agent's work: every request, what was done for it, and the answer.
//! All of it is in the agent box and nowhere else, whatever window a request is about.

use os_core::agent::FsOp;
use os_core::ui::{AgentStatus, Exchange, Outcome};
use os_core::{Actor, Message, ToolCall, ToolResult};
use serde_json::json;

use super::AgentPrompt;
use crate::compare::has_text;
use crate::desktop::DESKTOP_ID;
use crate::permissions::is_from_person;
use crate::runtime::{Origin, Runtime};

/// How many requests the box remembers.
const MAX_EXCHANGES: usize = 20;
const MAX_COMMAND: usize = 40;
/// Tells an app what became of its question.
const DONE: &str = "agent_done";

impl Runtime {
    pub(crate) fn agent_status(&self) -> AgentStatus {
        let mut exchanges: Vec<_> = self.harness.exchanges.iter().cloned().collect();
        if let Some((id, from)) = &self.harness.last_task
            && self.can_undo_task(*from)
            && let Some(exchange) = exchanges.iter_mut().find(|exchange| exchange.id == *id)
        {
            let to = self.history.position();
            exchange.undo_to = Some(*from);
            exchange.compare_to = self.history.part(*from..to).iter().any(has_text).then_some(to);
        }
        AgentStatus { connected: self.has_agent(), paused: self.harness.paused.clone(), exchanges }
    }

    /// Whether going back to `from` takes back what the agent did, and nothing that a person did.
    fn can_undo_task(&self, from: usize) -> bool {
        let by_person = |seq| {
            let event = self.events.iter().rfind(|event| event.seq == seq);
            event.is_some_and(|event| is_from_person(&event.message.actor))
        };
        let changes = self.history.infos();
        let since = changes.get(from..self.history.position()).unwrap_or_default();
        !since.is_empty() && !since.iter().any(|change| by_person(change.seq))
    }

    pub(super) fn add_exchange(&mut self, id: &str, prompt: &AgentPrompt, by_app: bool) {
        let window_title = self.title_of(&prompt.window_id);
        let window = self.windows.get(&prompt.window_id);
        self.harness.exchanges.push_back(Exchange {
            id: id.into(),
            window_id: prompt.window_id.clone(),
            window_title,
            request: prompt.prompt.clone(),
            steps: Vec::new(),
            reply: String::new(),
            outcome: Outcome::Waiting,
            shown_in_window: by_app && window.is_some_and(|window| window.wants(DONE)),
            undo_to: None,
            compare_to: None,
        });
        if self.harness.exchanges.len() > MAX_EXCHANGES {
            self.harness.exchanges.pop_front();
        }
        self.version += 1;
    }

    pub(super) fn change_exchange(&mut self, id: &str, change: impl FnOnce(&mut Exchange)) {
        let mut exchanges = self.harness.exchanges.iter_mut();
        if let Some(exchange) = exchanges.find(|exchange| exchange.id == id) {
            change(exchange);
            self.version += 1;
        }
    }

    /// A request is over. An app that shows the answer itself, as the terminal does, gets it as a
    /// message, and a scheduled task remembers it.
    pub(super) fn end_exchange(&mut self, id: &str, scheduled: Option<u64>, outcome: Outcome) {
        let mut answer = String::new();
        self.change_exchange(id, |exchange| {
            exchange.outcome = outcome.clone();
            answer = exchange.reply.clone();
        });
        self.scheduled_task_ended(scheduled, outcome, answer);
        let mut exchanges = self.harness.exchanges.iter();
        let exchange = exchanges.find(|exchange| exchange.id == id && exchange.shown_in_window);
        let Some(Exchange { window_id, request, steps, reply, outcome, .. }) = exchange else {
            return;
        };
        let mut payload = json!({ "request": request, "steps": steps, "reply": reply });
        match outcome {
            Outcome::Failed(problem) => payload["problem"] = json!(problem),
            Outcome::Stopped => payload["problem"] = json!("stopped"),
            _ => {}
        }
        let message = Message::new(Actor::System, window_id, DONE, payload);
        if self.app(&message.window_id).is_some() {
            self.enqueue(message, Origin::PartOf(None));
        }
    }

    /// Removes everything from the box that is over. The agent forgets its earlier steps too, so
    /// that the next request starts fresh.
    pub(crate) fn clear_conversation(&mut self) {
        self.harness.exchanges.retain(|exchange| exchange.outcome.is_open());
        self.harness.threads.clear();
        self.version += 1;
    }

    /// Tells the person about a step, once it worked. What the agent only looked at is no news,
    /// and what failed it tries again.
    pub(super) fn show_step(&mut self, task_id: &str, call: &ToolCall, result: &ToolResult) {
        if !result.ok {
            return;
        }
        let Some(step) = self.in_words(call) else { return };
        self.change_exchange(task_id, |exchange| {
            if exchange.steps.last() != Some(&step) {
                exchange.steps.push(step);
            }
        });
    }

    fn in_words(&self, call: &ToolCall) -> Option<String> {
        Some(match call {
            ToolCall::InspectUi { .. } | ToolCall::Reply { .. } => return None,
            ToolCall::SendMessage { window_id, msg_type, payload } => {
                let title = self.title_or_id(window_id);
                match msg_type.as_str() {
                    "os.open" => {
                        let app = payload["app"].as_str().unwrap_or_default();
                        let known = self.registry.infos().into_iter().find(|info| info.id == app);
                        format!("Opened {}", known.map_or(app.into(), |info| info.title))
                    }
                    "os.theme" => "Changed the theme".into(),
                    "os.close" => format!("Closed {title}"),
                    name if name.starts_with("os.") => format!("Arranged {title}"),
                    _ => format!("Used {title}"),
                }
            }
            ToolCall::PatchWindow { window_id, new_window: true, .. } => {
                format!("Made the app {}", self.title_or_id(window_id))
            }
            ToolCall::PatchWindow { window_id, .. } => {
                format!("Changed {}", self.title_or_id(window_id))
            }
            ToolCall::FsOps { op, path, .. } => match op {
                FsOp::List => {
                    format!("Looked into {}", if path == "." { "your folder" } else { path })
                }
                FsOp::Read => format!("Read {path}"),
                FsOp::Write => format!("Wrote {path}"),
                FsOp::Delete => format!("Deleted {path}"),
            },
            ToolCall::RunCommand { command } => format!("Ran {}", cut_line(command, MAX_COMMAND)),
            ToolCall::ScheduleEvent { window_id, .. } => {
                format!("Set a timer for {}", self.title_or_id(window_id))
            }
        })
    }

    fn title_or_id(&self, window_id: &str) -> String {
        match self.title_of(window_id) {
            title if title.is_empty() && window_id == DESKTOP_ID => "the desktop".into(),
            title if title.is_empty() => window_id.into(),
            title => title,
        }
    }

    fn title_of(&self, window_id: &str) -> String {
        self.app(window_id).map(|app| app.title().to_string()).unwrap_or_default()
    }
}

/// The start of the first line.
pub(super) fn cut_line(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    let short: String = line.chars().take(max).collect();
    if short.len() < text.len() { format!("{short}…") } else { short }
}

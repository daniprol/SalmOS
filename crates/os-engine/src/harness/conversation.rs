//! What the person sees of the agent's work: every request, what was done for it, and the answer.
//! All of it is in the agent box and nowhere else, whatever window a request is about.

use os_core::agent::FsOp;
use os_core::ui::{AgentStatus, Exchange, Outcome};
use os_core::{ToolCall, ToolResult};

use super::AgentPrompt;
use crate::desktop::DESKTOP_ID;
use crate::runtime::Runtime;

/// How many requests the box remembers.
const MAX_EXCHANGES: usize = 20;
const MAX_COMMAND: usize = 40;

impl Runtime {
    pub(crate) fn agent_status(&self) -> AgentStatus {
        AgentStatus {
            connected: self.has_agent(),
            exchanges: self.harness.exchanges.iter().cloned().collect(),
        }
    }

    pub(super) fn add_exchange(&mut self, id: &str, prompt: &AgentPrompt, outcome: Outcome) {
        let window_title = self.title_of(&prompt.window_id);
        self.harness.exchanges.push_back(Exchange {
            id: id.into(),
            window_id: prompt.window_id.clone(),
            window_title,
            request: prompt.prompt.clone(),
            steps: Vec::new(),
            reply: String::new(),
            outcome,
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

    /// Removes everything from the box that is over. The agent forgets its earlier steps too, so
    /// that the next request starts fresh.
    pub(crate) fn clear_conversation(&mut self) {
        let is_open =
            |exchange: &Exchange| matches!(exchange.outcome, Outcome::Waiting | Outcome::Working);
        self.harness.exchanges.retain(is_open);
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
            ToolCall::RunCommand { command } => format!("Ran {}", cut_line(command)),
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

/// One line that fits in the box.
fn cut_line(command: &str) -> String {
    let line = command.lines().next().unwrap_or_default();
    let short: String = line.chars().take(MAX_COMMAND).collect();
    if short.len() < command.len() { format!("{short}…") } else { short }
}

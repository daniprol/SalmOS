//! What becomes of the commands of a [`Running`] app: the same as on the desktop, but at once, and with
//! prepared answers instead of a shell and an agent.

use os_core::{Actor, Capability, Command, KNOWN_SERVICES, Message, Notice, OsError};
use serde_json::{Value, json};

use super::running::{Running, Trouble};
use crate::effects::pass_on::{check_told, is_page};
use crate::effects::{OPENED, Outcome, command_name, files_changed};
use crate::permissions::Access;
use crate::runtime::MAX_TIMERS;
use crate::services::{ANSWERED, catalog};

impl Running {
    /// `depth` is the number of messages that led to `cause`. Fails only when the view does.
    pub fn run(&mut self, cause: &Message, command: Command, depth: usize) -> Result<(), String> {
        if let Command::ReportError { error } = command {
            self.troubles.push(Trouble::Reported(error));
            return Ok(());
        }
        if let Command::OpenDocument { path } = &command {
            self.documents.insert(path.clone());
        }
        // The desktop shows the app while these run.
        if matches!(
            command,
            Command::RunShell { .. }
                | Command::AskAgent { .. }
                | Command::FindFiles { .. }
                | Command::Compute { .. }
        ) {
            self.look()?;
        }
        match self.carry_out(cause, &command, depth) {
            Ok(outcome) => {
                if !outcome.msg_type.is_empty() {
                    self.reply(outcome.msg_type, outcome.payload, depth);
                }
                if outcome.files_changed {
                    self.announce_changed_files(depth);
                }
            }
            Err(error) => {
                let name = command_name(&command);
                let payload = json!({ "cmd": name, "error": error.to_string() });
                self.troubles.push(Trouble::Failed(name, error));
                self.reply("effect_failed", payload, depth);
            }
        }
        Ok(())
    }

    /// Like the desktop with the app of an agent, when the person agrees to everything.
    fn carry_out(
        &mut self,
        cause: &Message,
        command: &Command,
        depth: usize,
    ) -> Result<Outcome, OsError> {
        // The same rules as in the room of a trial, for whoever caused the command.
        let access = self.access(command);
        let allowed = self.room.allows(&cause.actor, &self.id, command, self.app.app(), access);
        if let Err(error) = allowed {
            let may_ask = self.capabilities.contains(&Capability::AskAgent);
            return Err(match command {
                Command::AskAgent { .. } if may_ask => OsError::Denied(
                    "an app can ask the agent only right when the person does something, not after \
                     a result or a timer"
                        .into(),
                ),
                _ => error,
            });
        }
        let to_itself = |msg_type: &str, payload: &Value| {
            let actor = Actor::Agent(self.id.clone());
            Message::new(actor, &self.id, msg_type, payload.clone())
        };
        match command {
            Command::Send { window_id, msg_type, payload }
                if window_id.as_ref().is_none_or(|id| *id == self.id)
                    && !msg_type.starts_with("os.") =>
            {
                self.queue.push_back((to_itself(msg_type, payload), depth + 1));
                Ok(Outcome::default())
            }
            Command::Schedule { delay_ms, msg_type, payload } => {
                if self.timers.len() >= MAX_TIMERS {
                    let text = format!("the app waits for {MAX_TIMERS} timers already");
                    return Err(OsError::Invalid(text));
                }
                // At least a millisecond, so that a timer without a delay can't stop the clock.
                let due = self.clock.get().saturating_add((*delay_ms).max(1));
                self.timers.push((due, to_itself(msg_type, payload)));
                Ok(Outcome::default())
            }
            Command::Notify { title, text } => {
                let (title, text) = Notice::words(title, text);
                if title.is_empty() {
                    return Err(OsError::Invalid("a notification needs a title".into()));
                }
                self.notified = Some((title, text));
                Ok(Outcome::default())
            }
            Command::Tell { event, fields } => {
                check_told(&self.app.app().tells(), event, fields)?;
                self.told = Some((event.clone(), json!(fields)));
                Ok(Outcome::default())
            }
            // Nothing else opens here. The test sees what the app wanted, and also when it isn't there.
            Command::OpenPath { path, line } => {
                self.opened = Some((path.clone(), *line));
                if is_page(path) || self.room.workspace().exists(path) {
                    Ok(Outcome::default())
                } else {
                    Err(OsError::File(format!("{path} is not there")))
                }
            }
            Command::RunShell { command, .. } => {
                let payload = self.shell_answers.get(command).cloned().ok_or_else(|| {
                    OsError::Invalid(format!(
                        "no commands run here. A test prepares what `{command}` prints, with \
                         app:answer_shell(command, text)"
                    ))
                })?;
                Ok(Outcome {
                    msg_type: "shell_done",
                    payload,
                    files_changed: true,
                    ..Outcome::default()
                })
            }
            Command::AskAgent { prompt, .. } => {
                let reply = self.agent_answers.pop_front().ok_or_else(|| {
                    let text = "there is no agent here. A test prepares what it answers, with \
                                app:answer_agent(text)";
                    OsError::Invalid(text.into())
                })?;
                let is_heard = self.listed.iter().any(|name| name == "agent_done");
                Ok(Outcome {
                    msg_type: if is_heard { "agent_done" } else { "" },
                    payload: json!({ "request": prompt, "steps": [], "reply": reply }),
                    ..Outcome::default()
                })
            }
            Command::UseService { tool, arguments } => {
                let answer = self.service_answers.get(tool).ok_or_else(|| {
                    OsError::Invalid(format!(
                        "no services are here. A test prepares what `{tool}` answers, with \
                         app:answer_service(tool, answer)"
                    ))
                })?;
                Ok(Outcome {
                    msg_type: ANSWERED,
                    payload: json!({ "tool": tool, "arguments": arguments, "answer": answer }),
                    ..Outcome::default()
                })
            }
            Command::Fetch { address } => {
                let mut payload = self.fetch_answers.get(address).cloned().ok_or_else(|| {
                    OsError::Invalid(format!(
                        "no websites are here. A test prepares what `{address}` gives, with \
                         app:answer_fetch(address, data)"
                    ))
                })?;
                payload["address"] = json!(address);
                Ok(Outcome { msg_type: "fetched", payload, ..Outcome::default() })
            }
            _ => self.room.run(&self.id, command, self.app.app()),
        }
    }

    /// Whether the person switched a tool on is not known here, and neither are the servers that they added.
    fn access(&self, command: &Command) -> Access {
        let Command::UseService { tool, .. } = command else { return Access::default() };
        let service = tool.split('.').next().unwrap_or_default();
        let is_known = !KNOWN_SERVICES.contains(&service)
            || catalog().iter().any(|service| service.tool(tool).is_some());
        match self.app.app().services().contains(tool) {
            _ if !is_known => Access::Unknown,
            true => Access::Reads,
            false => Access::NotListed,
        }
    }

    fn reply(&mut self, msg_type: &str, payload: Value, depth: usize) {
        let message = Message::new(Actor::System, &self.id, msg_type, payload);
        self.queue.push_back((message, depth + 1));
    }

    /// Tells an app that asked for it that its window opened.
    pub fn announce_opened(&mut self) {
        if self.listed.iter().any(|name| name == OPENED) {
            self.queue.push_back((Message::new(Actor::System, &self.id, OPENED, json!({})), 1));
        }
    }

    /// Tells an app that asked for it to look at the files again.
    pub fn announce_changed_files(&mut self, depth: usize) {
        let will_look = self.queue.iter().any(|(message, _)| message.msg_type == "files_changed");
        if !will_look && self.listed.iter().any(|name| name == "files_changed") {
            self.queue.push_back((files_changed(&self.id), depth + 1));
        }
    }
}

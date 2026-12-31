//! The tools. Each error says what would have worked, because the next thing that reads it
//! is a model that tries again.

use os_core::agent::FsOp;
use os_core::{Command, Message, OsError, ShellMode, ToolCall};
use serde_json::{Value, json};

use super::handing::HandedOver;
use super::trying::AppChange;
use super::{AGENT_CAPABILITIES, agent};
use crate::builds::build_of;
use crate::desktop::DESKTOP_ID;
use crate::effects::paper::{is_paper, reading};
use crate::history::Author;
use crate::people::answer_of;
use crate::permissions::may_send;
use crate::reviews::review_of;
use crate::runtime::Runtime;
use crate::runtime::schedule::changes_schedule;
use crate::runtime::shortcuts::KeyChange;

/// Of one request. Some providers refuse a question that is larger than 20 to 32 MB.
const MAX_PICTURES: usize = 40;

/// How a tool call went that a special run handles first, such as the one of a build or of an answer to
/// somebody else's agent.
pub(crate) enum ToolAnswer {
    Now(Value),
    /// The result comes later, under this ticket.
    Later(u64),
    /// It is no matter of the special run: the usual tool does it.
    Usual,
}

/// How a tool call that didn't fail went.
pub(crate) enum Ran {
    Now(Value),
    /// The result comes later, under this ticket: a program has to end or a person to answer.
    Later(u64),
    /// An app got a message. The result is there when everything that followed from it is done.
    Followed,
    /// These runs work on it.
    Helpers(Vec<String>),
}

fn shell(command: String, network: bool) -> Command {
    Command::RunShell { command, ask_first: false, network, mode: ShellMode::Quick }
}

impl Runtime {
    /// Runs one tool call for the task `id`, which is about `window_id`.
    pub(super) fn run_tool(
        &mut self,
        id: &str,
        window_id: &str,
        call: &ToolCall,
    ) -> Result<Ran, String> {
        // An agent sees what the person has typed up to now.
        self.save_all_documents();
        if let Some(build) = build_of(window_id) {
            match self.run_build_tool(build, call)? {
                ToolAnswer::Now(output) => return Ok(Ran::Now(output)),
                ToolAnswer::Later(ticket) => return Ok(Ran::Later(ticket)),
                ToolAnswer::Usual => {}
            }
        }
        if let Some(talk) = answer_of(window_id) {
            match self.run_answer_tool(id, talk, call)? {
                ToolAnswer::Now(output) => return Ok(Ran::Now(output)),
                ToolAnswer::Later(ticket) => return Ok(Ran::Later(ticket)),
                ToolAnswer::Usual => {}
            }
        }
        if let Some(review) = review_of(window_id) {
            return self.run_review_tool(review, call).map(Ran::Now);
        }
        if self.harness.task(id).is_some_and(|task| task.caller.is_some())
            && let Some(ran) = self.run_caller_tool(id, call)?
        {
            return Ok(ran);
        }
        self.check_on_copy(id, call)?;
        match call.clone() {
            ToolCall::InspectUi { window_id: Some(window_id), code_lines: Some(lines) } => {
                self.lines_of_code(&window_id, lines).map(Ran::Now)
            }
            ToolCall::InspectUi { window_id, .. } => {
                let look = self.inspect(window_id.as_deref().unwrap_or(DESKTOP_ID));
                look.map(Ran::Now).map_err(|error| self.explain(error))
            }
            ToolCall::SendMessage { msg_type, payload, .. } if is_proposal(&msg_type, &payload) => {
                let (msg_type, payload) = with_arg(&msg_type, payload)?;
                let window_id = Some(DESKTOP_ID.into());
                self.start_command(id, DESKTOP_ID, Command::Send { window_id, msg_type, payload })
            }
            ToolCall::SendMessage { window_id, msg_type, payload } => {
                let message = self.message_from_agent(&window_id, &msg_type, payload)?;
                self.send_message(id, message)
            }
            ToolCall::HandOver { from, widget, rows, only, to, names } => {
                self.hand_over_rows(id, HandedOver { from, widget, rows, only, to, names })
            }
            ToolCall::PatchWindow { window_id, lua, new_window, old } => self
                .change_app(AppChange { run: id.into(), window_id, lua, old, is_new: new_window }),
            ToolCall::FsOps { op, path, content, old, lines, to, words, page } => {
                if matches!(op, FsOp::Read | FsOp::Look) && is_paper(&path) {
                    self.check_pictures(id)?;
                }
                let missing = match op {
                    FsOp::Move | FsOp::Copy if to.is_empty() => Some("the new path in `to`"),
                    FsOp::Find if words.trim().is_empty() => Some("what to look for in `words`"),
                    _ => None,
                };
                if let Some(what) = missing {
                    return Err(format!("this needs {what}"));
                }
                let command = match op {
                    FsOp::List => Command::ListDir { path },
                    FsOp::Read => reading(path, lines),
                    FsOp::Look if !is_paper(&path) => {
                        return Err("only a picture or a PDF can be looked at. Use `read`".into());
                    }
                    FsOp::Look => {
                        let page = page.unwrap_or(1).saturating_sub(1);
                        Command::OpenPicture { path, page }
                    }
                    FsOp::Write => Command::WriteFile { path, content },
                    FsOp::Edit => self.edit_of_file(id, path, &old, &content)?,
                    FsOp::Delete => Command::DeletePath { path },
                    FsOp::Move => Command::RenamePath { path, new_path: to },
                    FsOp::Copy => Command::CopyPath { path, new_path: to },
                    FsOp::Find => Command::FindFiles { path, words, every_line: false },
                };
                self.start_command(id, window_id, command)
            }
            ToolCall::RunCommand { command, network } => {
                self.start_command(id, window_id, shell(command, network))
            }
            ToolCall::ScheduleEvent { window_id, delay_ms, msg_type, payload } => {
                let message = self.message_from_agent(&window_id, &msg_type, payload)?;
                let Message { msg_type, payload, .. } = message;
                self.start_command(
                    id,
                    &window_id,
                    Command::Schedule { delay_ms, msg_type, payload },
                )
            }
            ToolCall::UseService { name, arguments } => {
                self.start_command(id, window_id, Command::UseService { tool: name, arguments })
            }
            ToolCall::LetProgram { name, what, is_command } => {
                self.start_command(id, window_id, Command::LetProgram { name, what, is_command })
            }
            ToolCall::LetIn { .. } => Err("only SalmOS itself can ask this".into()),
            ToolCall::FindTools { query } => self.find_tools(id, &query).map(Ran::Now),
            ToolCall::AskPeople { people, question } => {
                self.people_named(&people).map_err(|error| error.to_string())?;
                if question.trim().is_empty() {
                    return Err("`question` is empty".into());
                }
                self.start_command(id, window_id, Command::AskPeople { people, question })
            }
            ToolCall::UseSkill { name, file, part } => {
                self.use_skill(&name, file.as_deref(), part).map(Ran::Now)
            }
            ToolCall::ReadPage { .. } => self.read_page(id, window_id, call),
            ToolCall::StartBuild { .. } => {
                let started = self.start_build_tool(id, call);
                started.map(Ran::Now).map_err(|error| error.to_string())
            }
            ToolCall::ChangeLines { path, changes } => {
                let command = self.change_lines(id, &path, &changes)?;
                self.start_command(id, window_id, command)
            }
            ToolCall::FillCells { fill, cells } => {
                let command = self.command_to_fill(id, &fill, &cells)?;
                self.start_command(id, window_id, command)
            }
            ToolCall::CheckApp {} => {
                Err("only the agent of a build can use this. Start one with `start_build`".into())
            }
            ToolCall::Plan { steps } => {
                self.change_run(id, |run| run.plan = steps);
                Ok(Ran::Now(json!("the person can see it")))
            }
            ToolCall::StartAgents { agents } => self.start_helpers(id, agents).map(Ran::Helpers),
            ToolCall::WorkOnCopy { attempts } => self.start_copy(id, attempts),
            // The step itself says it to the person.
            ToolCall::Reply { text } if text.trim().is_empty() => Err("`text` is empty".into()),
            ToolCall::Reply { .. }
                if self.harness.task(id).is_some_and(|task| task.speaks_too_early) =>
            {
                Err("the person did not get this, because you wrote it before you saw what you read in the \
                     same answer. Look at it, and then reply"
                    .into())
            }
            ToolCall::Reply { .. } if let Some(warning) = self.warning_before_end(id) => Err(warning),
            ToolCall::WaitFor(round) => self.wait_for_tool(id, round),
            ToolCall::Reply { .. } => Ok(Ran::Now(json!("the person can read it"))),
        }
    }

    /// Every picture goes to the model again with each question, and a provider takes only so many.
    fn check_pictures(&mut self, id: &str) -> Result<(), String> {
        let history = self.harness.task(id).map_or(&[][..], |task| &task.history);
        if history.iter().map(|(_, result)| result.pictures.len()).sum::<usize>() < MAX_PICTURES {
            return Ok(());
        }
        Err(format!(
            "you have seen {MAX_PICTURES} pictures in this request, and more don't fit. Finish what you know \
             now, and let helpers look at the others with `start_agents`"
        ))
    }

    pub(crate) fn start_command(
        &mut self,
        id: &str,
        window_id: &str,
        command: Command,
    ) -> Result<Ran, String> {
        let ticket = self.request(Author::run(id), window_id, command, &AGENT_CAPABILITIES);
        ticket.map(Ran::Later).map_err(|error| error.to_string())
    }

    /// Checks a message before it is sent. An app ignores a message that it doesn't know, and
    /// then the agent would believe that something happened.
    fn message_from_agent(
        &self,
        window_id: &str,
        msg_type: &str,
        payload: Value,
    ) -> Result<Message, String> {
        let (msg_type, payload) = with_arg(msg_type, payload)?;
        let msg_type = msg_type.as_str();
        if msg_type.starts_with("os.") {
            if !may_send(&agent(), msg_type) {
                return Err(format!("only a person can send `{msg_type}`"));
            }
            return Ok(Message::new(agent(), window_id, msg_type, payload));
        }
        let Some(app) = self.app(window_id) else {
            return Err(self.explain(OsError::UnknownWindow(window_id.into())));
        };
        let known = app.available_messages();
        if !known.iter().any(|name| name == msg_type) {
            let known = known.join(", ");
            return Err(format!(
                "`{window_id}` has no message `{msg_type}`. Its messages are: {known}"
            ));
        }
        Ok(Message::new(agent(), window_id, msg_type, payload))
    }

    /// The error in words, with the names that would have worked.
    pub(crate) fn explain(&self, error: OsError) -> String {
        let (names, kind): (Vec<String>, _) = match &error {
            OsError::UnknownWindow(_) => {
                (self.windows.iter().map(|window| window.id.clone()).collect(), "open windows")
            }
            OsError::UnknownApp(_) => (self.app_ids(), "apps"),
            _ => return error.to_string(),
        };
        let names = if names.is_empty() { "(none)".into() } else { names.join(", ") };
        format!("{error}. The {kind} are: {names}")
    }
}

/// The message that the id of a widget stands for.
pub(crate) fn name_of(id: &str) -> &str {
    id.split(':').next().unwrap_or_default()
}

/// Whether the person is asked before this message does something.
fn is_proposal(msg_type: &str, payload: &Value) -> bool {
    changes_schedule(name_of(msg_type))
        || with_arg(msg_type, payload.clone())
            .is_ok_and(|(msg_type, payload)| KeyChange::read(&msg_type, &payload).is_some())
}

/// The type and the payload of a message, as an app expects them. A model that saw the button
/// `remove:3` may well send `remove:3`.
pub(super) fn with_arg(msg_type: &str, mut payload: Value) -> Result<(String, Value), String> {
    if payload.is_null() {
        payload = json!({});
    }
    if !payload.is_object() {
        return Err(r#"`payload` must be an object, such as { "value": "text" }"#.into());
    }
    if let Some((_, arg)) = msg_type.split_once(':') {
        payload["arg"] = json!(arg);
    }
    Ok((name_of(msg_type).into(), payload))
}

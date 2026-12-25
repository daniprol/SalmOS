//! Carries out the commands that apps and agents return.
//!
//! Every command becomes a [`Request`] and passes the gate in [`crate::permissions`]. Then it
//! runs, now or on a background thread, and `finish` reports the result: to the window as a
//! message, or to the agent that waits for it. Results come from [`Actor::System`], so what an
//! app does next because of a result gets no person's rights.

mod picture;
mod safe_write;
mod shell;
mod web;
mod workspace;

use std::time::Duration;

use os_core::{Actor, Capability, ChangeKind, Command, Message, OsError, ToolResult};
use serde_json::{Value, json};

use crate::harness::{AgentPrompt, brief};
use crate::history::{Step, in_the_past};
use crate::jobs::JobResult;
use crate::permissions::{Attempt, Verdict, check};
use crate::question::{Question, refusal};
use crate::runtime::{MAX_TIMERS, Origin, Runtime};
use crate::search::files;
use shell::Shell;

pub(crate) use shell::Stopper;
pub use workspace::Workspace;

/// How long a shell command may run.
const SHELL_TIMEOUT: Duration = Duration::from_secs(30);

/// How many files one search of an app can find.
const MAX_FOUND_FILES: usize = 200;

/// A command together with who wants it and who gets the result.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// Who caused it.
    pub actor: Actor,
    /// The window it comes from.
    pub window_id: String,
    pub command: Command,
    /// An agent wrote some of the window's code.
    pub code_was_patched: bool,
    /// What it is part of in the history. `None` when the OS started it.
    pub step: Option<Step>,
    /// Set when an agent's tool waits for the result. Then the window hears nothing.
    pub ticket: Option<u64>,
}

impl Request {
    /// The actor for everything that follows from this request. Nobody knows what code that an
    /// agent wrote does with a click, a result or a message, so it always acts for itself, as an
    /// agent with the window's name.
    pub fn acting_as(&self) -> Actor {
        if self.code_was_patched {
            Actor::Agent(self.window_id.clone())
        } else {
            self.actor.clone()
        }
    }

    /// Whether the event with this number led to it, directly or through results.
    pub fn belongs_to(&self, seq: u64) -> bool {
        self.step.as_ref().is_some_and(|step| step.seq == seq)
    }
}

/// What a command that worked has to say.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outcome {
    /// The message for the window. Empty for commands that need no answer.
    pub msg_type: &'static str,
    pub payload: Value,
    /// What undo has to take back.
    pub change: Option<ChangeKind>,
    /// Files may be different now, so file lists should refresh.
    pub files_changed: bool,
}

impl Runtime {
    /// The gate: runs the request, puts it before a person, or refuses it.
    pub(crate) fn submit(&mut self, request: Request, capabilities: &[Capability]) {
        let overwrites = matches!(&request.command,
            Command::WriteFile { path, .. } if self.workspace.exists(path));
        let verdict = check(&Attempt {
            actor: &request.actor,
            window_id: &request.window_id,
            command: &request.command,
            capabilities,
            code_was_patched: request.code_was_patched,
            overwrites,
        });
        match verdict {
            // The answer to a question is a decision of its own, so nothing is asked in vain.
            Verdict::Allow | Verdict::Ask if self.would_end_future(&request) => {
                self.finish(request, Err(in_the_past()));
            }
            Verdict::Allow => self.execute(request),
            Verdict::Ask if self.is_granted(&request) => {
                self.execute(Request { code_was_patched: false, ..request });
            }
            Verdict::Ask if self.is_refused(&request) => {
                self.report_failure(&request, &refusal());
            }
            Verdict::Ask => match self.workspace.check(&request.command) {
                Ok(()) => {
                    let id = self.next_id();
                    self.questions.push_back(Question { id, request });
                }
                Err(error) => self.finish(request, Err(error)),
            },
            Verdict::Deny(reason) => self.finish(request, Err(OsError::Denied(reason))),
        }
    }

    /// Whether a file would change although no person did anything new, while they look at the
    /// past.
    fn would_end_future(&self, request: &Request) -> bool {
        let changes_file = matches!(
            request.command,
            Command::WriteFile { .. } | Command::DeletePath { .. } | Command::RenamePath { .. }
        );
        let is_by_itself = request.step.as_ref().is_none_or(|step| step.from_timer)
            || self.check_moment(&request.acting_as()).is_err();
        changes_file && is_by_itself && self.history.keeps_future()
    }

    /// Runs a request that is allowed.
    pub(crate) fn execute(&mut self, request: Request) {
        let result = match &request.command {
            Command::RunShell { command, .. } => {
                let (command, folder) = (command.clone(), self.workspace.root().to_path_buf());
                let shell = Shell::new();
                self.shells.push((request.clone(), shell.stopper()));
                return self.run_in_background(request, move || {
                    shell.run(&command, &folder, SHELL_TIMEOUT).map(|payload| Outcome {
                        msg_type: "shell_done",
                        payload,
                        files_changed: true,
                        ..Outcome::default()
                    })
                });
            }
            Command::Browse { action, .. } => {
                let action = action.clone();
                return self.browse(request, action);
            }
            Command::OpenPicture { path, page } => {
                let (path, page) = (path.clone(), *page);
                return self.open_picture(request, path, page);
            }
            Command::ListDir { path } => self.workspace.list(path).map(|payload| Outcome {
                msg_type: "dir_listed",
                payload,
                ..Outcome::default()
            }),
            Command::ReadFile { path } => self.workspace.read(path).map(|content| Outcome {
                msg_type: "file_read",
                payload: json!({ "path": path, "content": content }),
                ..Outcome::default()
            }),
            Command::FindFiles { path, words } => {
                let (path, words) = (path.clone(), words.clone());
                match self.workspace.folder(&path) {
                    Ok(()) => {
                        let root = self.workspace.root().to_path_buf();
                        return self.run_in_background(request, move || {
                            let found = files::find(&root, &path, &words, MAX_FOUND_FILES);
                            Ok(Outcome {
                                msg_type: "files_found",
                                payload: json!({ "path": path, "words": words, "found": found }),
                                ..Outcome::default()
                            })
                        });
                    }
                    Err(error) => Err(error),
                }
            }
            Command::WriteFile { path, content } => {
                self.workspace.write(path, content).map(|change| Outcome {
                    msg_type: "file_written",
                    payload: json!({ "path": path }),
                    files_changed: change.is_some(),
                    change,
                })
            }
            Command::DeletePath { path } => self.workspace.delete(path).map(|change| Outcome {
                msg_type: "path_deleted",
                payload: json!({ "path": path }),
                files_changed: true,
                change: Some(change),
            }),
            Command::RenamePath { path, new_path } => {
                self.workspace.rename(path, new_path).map(|change| Outcome {
                    msg_type: "path_renamed",
                    payload: json!({ "path": path, "new_path": new_path }),
                    files_changed: true,
                    change: Some(change),
                })
            }
            Command::Send { .. }
            | Command::Schedule { .. }
            | Command::AskAgent { .. }
            | Command::ReportError { .. } => self.pass_on(&request),
        };
        self.finish(request, result);
    }

    /// Stops the shell commands that a window runs. Their results come as always, with
    /// `stopped`. What an agent's tool runs for the window goes on.
    pub(crate) fn stop_shells(&self, window_id: &str) {
        let is_ours =
            |request: &Request| request.window_id == window_id && request.ticket.is_none();
        let ours = self.shells.iter().filter(|(request, _)| is_ours(request));
        ours.for_each(|(_, stopper)| stopper.stop());
    }

    /// Does slow work for a request on a thread of its own. `finish_job` gets the result.
    fn run_in_background(
        &mut self,
        request: Request,
        work: impl FnOnce() -> Result<Outcome, OsError> + Send + 'static,
    ) {
        self.running.extend(request.step.as_ref().map(|step| step.seq));
        self.jobs.spawn(work, move |result| {
            let result = result.unwrap_or_else(|crash| Err(OsError::Invalid(crash)));
            JobResult::Command { request: Box::new(request), result }
        });
    }

    /// The commands that only hand something to another part of the OS.
    fn pass_on(&mut self, request: &Request) -> Result<Outcome, OsError> {
        let window_id = &request.window_id;
        match request.command.clone() {
            Command::Send { window_id: target, msg_type, payload } => {
                let target = target.unwrap_or_else(|| window_id.clone());
                self.check_target(&target, &msg_type)?;
                let message = Message::new(request.acting_as(), target, msg_type, payload);
                let from_timer = request.step.as_ref().is_some_and(|step| step.from_timer);
                self.enqueue(message, if from_timer { Origin::Timer } else { Origin::Action });
            }
            Command::Schedule { delay_ms, msg_type, payload } => {
                self.check_target(window_id, &msg_type)?;
                if self.store.timers_of(window_id)?.len() >= MAX_TIMERS {
                    let text = format!("`{window_id}` waits for {MAX_TIMERS} timers already");
                    return Err(OsError::Invalid(text));
                }
                let due_ms = (self.clock)().saturating_add(delay_ms);
                let message =
                    Message::new(request.acting_as(), window_id.clone(), msg_type, payload);
                self.store.add_timer(due_ms, &message)?;
            }
            Command::AskAgent { prompt } => {
                let window_id = window_id.clone();
                self.ask_agent(AgentPrompt { window_id, prompt, target: None })?;
            }
            Command::ReportError { error } => self.set_error(window_id, Some(error)),
            _ => {}
        }
        Ok(Outcome::default())
    }

    fn check_target(&self, window_id: &str, msg_type: &str) -> Result<(), OsError> {
        if msg_type.starts_with("os.") || self.app(window_id).is_some() {
            return Ok(());
        }
        Err(OsError::UnknownWindow(window_id.into()))
    }

    /// Reports the result of a request to whoever waits for it, and records what it changed.
    pub(crate) fn finish(&mut self, request: Request, result: Result<Outcome, OsError>) {
        self.version += 1;
        let result = result.and_then(|mut outcome| {
            if let Some(change) = outcome.change.take() {
                self.record_file_change(&request, change)?;
            }
            // No window shows what the agent's commands print, so the person finds it in History.
            if request.ticket.is_some() && matches!(request.command, Command::RunShell { .. }) {
                let output = brief(&outcome.payload);
                self.log(Message::new(Actor::System, &request.window_id, "os.result", output))?;
            }
            Ok(outcome)
        });
        match result {
            Ok(outcome) => {
                match request.ticket {
                    Some(ticket) => {
                        self.results.push_back((ticket, ToolResult::ok(outcome.payload)));
                    }
                    None if outcome.msg_type.is_empty() => {}
                    None => self.reply(&request, outcome.msg_type, outcome.payload),
                }
                if outcome.files_changed {
                    self.announce_changed_files();
                }
            }
            Err(error) => {
                if request.ticket.is_none() {
                    self.set_error(&request.window_id, Some(error.to_string()));
                }
                self.report_failure(&request, &error);
            }
        }
    }

    /// Tells the app or the agent that its command did not happen.
    pub(crate) fn report_failure(&mut self, request: &Request, error: &OsError) {
        match request.ticket {
            Some(ticket) => self.results.push_back((ticket, ToolResult::error(error))),
            None => {
                self.tell_agent(request, error);
                let cmd = command_name(&request.command);
                let payload = json!({ "cmd": cmd, "error": error.to_string() });
                self.reply(request, "effect_failed", payload);
            }
        }
    }

    /// Tells every window that shows files to look again. Those windows understand
    /// `files_changed`, and answer it with a new `ListDir`.
    pub(crate) fn announce_changed_files(&mut self) {
        self.forget_files();
        let windows = self.windows.iter().filter(|window| window.wants_files_changed());
        let ids: Vec<String> = windows.map(|window| window.id.clone()).collect();
        for id in ids {
            if !self.will_refresh(&id) {
                self.enqueue(files_changed(&id), Origin::PartOf(None));
            }
        }
    }

    /// Takes in what a background job brought back.
    pub(crate) fn finish_job(&mut self, job: JobResult) {
        match job {
            JobResult::Command { request, result } => {
                let mut running = self.running.iter();
                if let Some(index) = running.position(|seq| request.belongs_to(*seq)) {
                    self.running.swap_remove(index);
                }
                if let Some(index) = self.shells.iter().position(|(ran, _)| *ran == *request) {
                    self.shells.swap_remove(index);
                }
                self.finish(*request, result);
            }
            JobResult::Answer { task_id, window_id, answer, usage } => {
                self.note_costs(&window_id, Some(&task_id), usage);
                self.take_answer(&task_id, answer);
            }
            JobResult::Decision { window_id, decision, usage } => {
                self.note_costs(&window_id, None, usage);
                self.take_decision(&window_id, decision);
            }
            JobResult::Secret { name, is_there, result } => {
                self.secret_kept(name, is_there, result);
            }
            JobResult::Files(files) => self.take_files(files),
            JobResult::Lines { number, lines } => self.take_lines(number, lines),
        }
    }

    fn reply(&mut self, request: &Request, msg_type: &str, payload: Value) {
        if self.app(&request.window_id).is_some() {
            let message = Message::new(Actor::System, &request.window_id, msg_type, payload);
            self.enqueue(message, Origin::PartOf(request.step.clone()));
        }
    }
}

pub(crate) fn files_changed(window_id: &str) -> Message {
    Message::new(Actor::System, window_id, "files_changed", json!({}))
}

/// The name of a command in Lua and JSON, such as `run_shell`.
pub(crate) fn command_name(command: &Command) -> String {
    serde_json::to_value(command)
        .ok()
        .and_then(|json| Some(json.get("cmd")?.as_str()?.to_string()))
        .unwrap_or_default()
}

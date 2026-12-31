//! Shell commands: starting them, showing their output while they run, passing on what the person
//! types, and stopping them.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use os_core::{Actor, ChangeKind, Command, Message, OsError, ShellMode, tr, tr_with};
use serde_json::json;

use super::confine::Confinement;
use super::copies::{self, Copies};
use super::shell::{Handle, Screen, Shell, Typed};
use super::{Outcome, Request};
use crate::jobs::JobResult;
use crate::permissions::may_send;
use crate::runtime::{Cause, Runtime};

/// How long a command may run that is quick, or that the person did not write.
const TIME_LIMIT: Duration = Duration::from_secs(30);
/// Ten years, for the others.
const NO_LIMIT: Duration = Duration::from_secs(10 * 365 * 24 * 3600);
/// The clock of a file system is a little late.
const LATE: Duration = Duration::from_millis(10);
/// The message with the live output of a program. It is not stored: `shell_done` has all of it.
pub(crate) const SHELL_OUTPUT: &str = "shell_output";

/// A shell command that runs now.
pub(crate) struct Program {
    /// For `os.stop`.
    pub id: u64,
    pub since_ms: u64,
    pub request: Request,
    handle: Handle,
    /// The same for the times of files.
    began: SystemTime,
    /// The files that others changed while it runs.
    touched: Vec<String>,
    /// Something was to be seen in its terminal.
    has_shown: bool,
}

/// The newest picture of a program's terminal. When the OS is busy, it skips the older ones.
#[derive(Clone, Default)]
pub struct Latest(Arc<Mutex<Option<Screen>>>);

impl Latest {
    fn take(&self) -> Option<Screen> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// Returns whether the OS has seen the one before, so that it needs to hear about this one.
    fn put(&self, screen: Screen) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).replace(screen).is_none()
    }
}

impl Program {
    /// Whether this is what a window shows. What an agent's tool runs for the window is not.
    fn belongs_to(&self, window_id: &str) -> bool {
        self.request.window_id == window_id && self.request.ticket.is_none()
    }

    fn has_terminal(&self) -> bool {
        matches!(self.request.command, Command::RunShell { mode: ShellMode::Terminal { .. }, .. })
    }
}

impl Runtime {
    /// Starts a command that was allowed, on a thread of its own.
    pub(super) fn run_shell(&mut self, request: Request) {
        let Command::RunShell { command, ask_first, network, mode } = request.command.clone()
        else {
            return;
        };
        let workspace = match self.workspace_of(&request) {
            Ok(workspace) => workspace.clone(),
            Err(error) => return self.finish(request, Err(error)),
        };
        // Undo has nothing to do there.
        let needs_copies = ask_first && !self.is_on_copy(&request);
        let shell = Shell::new();
        let (id, since_ms) = (self.next_id(), (self.clock)());
        self.programs.push(Program {
            id,
            since_ms,
            request: request.clone(),
            handle: shell.handle(),
            began: SystemTime::now(),
            touched: Vec::new(),
            has_shown: false,
        });
        self.remember_private(&request);
        let has_limit = ask_first || mode == ShellMode::Quick;
        let limit = if has_limit { TIME_LIMIT } else { NO_LIMIT };
        let (report, latest) = (self.jobs.reporter(), Latest::default());
        let shown = Box::new(request.clone());
        // The person's own commands do what the person can do. After a yes to somebody else's,
        // `ask_first` is still set.
        let is_own = !ask_first && request.is_for_person() == Some(true);
        let is_confined = self.confines && !is_own;
        // A skill can have scripts. The command can read and run them, but not change them.
        let skills = self.skill_shelf.folder().to_path_buf();
        self.run_in_background(request, move || {
            let folder = workspace.root();
            let limits =
                is_confined.then(|| Confinement::new(folder, &skills, network)).transpose();
            let limits = limits.map_err(|error| {
                OsError::Invalid(tr_with(
                    "the command did not run, as nothing could confine it: {error}",
                    &[("error", &error)],
                ))
            })?;
            let copies = needs_copies.then(|| Copies::new(&workspace));
            let done = match mode {
                ShellMode::Quick | ShellMode::Piped => {
                    shell.run(&command, folder, limits.as_ref(), limit)
                }
                ShellMode::Terminal { cols, rows } => {
                    let show = |screen| {
                        if latest.put(screen) {
                            let (request, latest) = (shown.clone(), latest.clone());
                            report(JobResult::Output { request, latest });
                        }
                    };
                    shell.run_in_terminal(
                        &command,
                        folder,
                        limits.as_ref(),
                        (cols, rows),
                        limit,
                        show,
                    )
                }
            };
            done.map(|payload| Outcome {
                msg_type: "shell_done",
                payload,
                files_changed: true,
                change: copies.and_then(|it| it.map_or(Some(copies::no_copies()), Copies::finish)),
                ..Outcome::default()
            })
        });
    }

    /// A program has something new to show.
    pub(super) fn show_output(&mut self, request: &Request, latest: &Latest) {
        let Some(screen) = latest.take() else { return };
        if screen.lines.iter().any(|line| !line.text.trim().is_empty())
            && let Some(program) = self.programs.iter_mut().find(|it| it.request == *request)
        {
            program.has_shown = true;
        }
        if self.app(&request.window_id).is_some() {
            let screen = json!(screen);
            let message = Message::new(Actor::System, &request.window_id, SHELL_OUTPUT, screen);
            self.enqueue(message, Cause::PartOf(request.step.clone()));
        }
    }

    /// Returns the files that others changed while it ran.
    pub(super) fn program_ended(&mut self, request: &Request) -> Vec<String> {
        let index = self.programs.iter().position(|it| it.request == *request);
        index.map(|index| self.programs.swap_remove(index).touched).unwrap_or_default()
    }

    /// The commands that still run and may have changed a file or folder. Only those that the person
    /// did not write, as those are the ones whose files get copies and marks.
    pub(crate) fn writers_of(&self, path: &str) -> impl Iterator<Item = &Request> {
        let details = self.workspace.root().join(path).metadata();
        let changed = details.and_then(|details| details.modified()).ok();
        let programs = self.programs.iter().filter(move |it| {
            let Command::RunShell { ask_first: true, .. } = it.request.command else {
                return false;
            };
            changed.is_some_and(|at| at + LATE >= it.began)
                && !self.is_on_copy(&it.request)
                && !it.touched.iter().any(|touched| touched == path)
        });
        programs.map(|program| &program.request)
    }

    /// Something else than a command changed files.
    pub(crate) fn touch(&mut self, change: &ChangeKind) {
        for program in &mut self.programs {
            program.touched.extend(copies::paths(change).into_iter().cloned());
        }
    }

    /// `os.type`: the person's keys for the program that runs in a window. Only the person at this
    /// computer can type there, because a program does whatever it is told. The keys go neither to
    /// the app nor into the memory of the OS, because they can be a password.
    pub(crate) fn type_in_program(&mut self, message: &Message) -> Result<(), OsError> {
        if !may_send(&message.actor, &message.msg_type) {
            let text = "only the person at this computer can type into a running program";
            return Err(OsError::Denied(text.into()));
        }
        let typed = Typed::from_message(message);
        let typed = typed.ok_or_else(|| OsError::Invalid("the message needs `text`".into()))?;
        let mut programs = self.programs.iter();
        // The program may have ended just before the last key.
        if let Some(it) = programs.find(|it| it.belongs_to(&message.window_id) && it.has_terminal())
        {
            it.handle.type_keys(typed);
        }
        Ok(())
    }

    /// Stops the shell commands that a window runs. Their results come as always, with
    /// `stopped`. What an agent's tool runs for the window goes on.
    pub(crate) fn stop_programs(&self, window_id: &str) {
        let ours = self.programs.iter().filter(|program| program.belongs_to(window_id));
        ours.for_each(|program| program.handle.stop());
    }

    /// Stops the shell commands that belong to a run of the agent.
    pub(crate) fn stop_programs_of_run(&self, run: &str) {
        let ours = self.programs.iter().filter(|program| program.request.run() == Some(run));
        ours.for_each(|program| program.handle.stop());
    }

    /// Stops one shell command, whoever started it. An agent that waits for it gets the result.
    pub(crate) fn stop_program(&self, id: &str) -> Result<(), OsError> {
        let program = self.programs.iter().find(|program| program.id.to_string() == id);
        let program =
            program.ok_or_else(|| OsError::Invalid(tr("this command has ended").into()))?;
        program.handle.stop();
        Ok(())
    }

    /// Whether all that still runs is a program in a terminal. It may be waiting for the person,
    /// so nobody should wait for it.
    pub fn runs_only_terminals(&self) -> bool {
        let terminals = self.programs.iter().filter(|program| program.has_terminal()).count();
        terminals > 0 && terminals == self.jobs.pending()
    }

    /// Whether all that still runs can go on for ever: programs in a terminal, and web pages that move.
    pub fn runs_only_endless(&self) -> bool {
        let terminals = self.programs.iter().filter(|program| program.has_terminal()).count();
        let endless = terminals + self.looks();
        endless > 0 && endless == self.jobs.pending()
    }

    /// Whether all that still runs are agents that think about their next step.
    pub fn waits_only_for_models(&self) -> bool {
        let thinking = self.harness.thinking();
        thinking > 0 && thinking == self.jobs.pending()
    }

    /// Whether a program in a terminal has shown nothing yet, and began less than `patience` ago.
    /// Then it may still be starting.
    pub fn has_starting_terminal(&self, patience: Duration) -> bool {
        self.programs.iter().any(|program| {
            program.has_terminal()
                && !program.has_shown
                && program.began.elapsed().is_ok_and(|elapsed| elapsed < patience)
        })
    }
}

/// Nothing goes on after SalmOS ends, and what was typed is in the files.
impl Drop for Runtime {
    fn drop(&mut self) {
        self.save_all_documents();
        self.harness.end_programs();
        self.programs.iter().for_each(|program| program.handle.kill());
        let windows: Vec<String> = self.windows.iter().map(|window| window.id.clone()).collect();
        windows.iter().for_each(|id| self.stop_computing(id));
    }
}

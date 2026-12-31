//! Agents of others, such as Claude Code and Codex, that do a request instead of the agent of SalmOS.
//!
//! For the harness such a program is a [`os_core::Brain`]: its calls to windows are the usual tool calls, with the
//! same gate, history and Undo. What is different is here:
//!
//! - It works on a copy of the files, always. There is no way to start one without a copy, or on a computer
//!   that can't confine it, see [`running`].
//! - It takes steps of its own, such as a command. The system keeps them in the copy, and the person is asked
//!   about those that the program itself asks about.
//! - It has a process that ends with the request, before anybody compares the copy.

mod running;

use os_core::agent::OwnStep;
use os_core::{
    AgentProgram, OsError, OtherAgent, OtherState, Progress, RunStep, Source, StepKind, StepState,
    tr, tr_with,
};

use crate::harness::{AgentPrompt, cut_line, cut_middle};
use crate::runtime::Runtime;

pub(crate) use running::Running;

/// How often such a program may use a tool of SalmOS for one request.
const MAX_TURNS: usize = 400;

impl Runtime {
    /// Looks again which of them can work here. The person may have got one in the terminal in the meantime.
    pub(crate) fn look_at_other_agents(&mut self) {
        let now = |program: &AgentProgram| match (program.look)() {
            other if self.confines => other,
            other => OtherAgent { state: OtherState::NotHere, ..other },
        };
        let now: Vec<OtherAgent> = self.other_programs.iter().map(now).collect();
        if now != self.other_agents {
            self.other_agents = now;
            self.version += 1;
        }
    }

    /// Those that a request can go to.
    pub(crate) fn ready_agents(&self) -> Vec<OtherAgent> {
        let is_ready = |it: &&OtherAgent| it.state == OtherState::Ready;
        self.other_agents.iter().filter(is_ready).cloned().collect()
    }

    /// Prepares a request for the program that it names, and returns the name for people.
    pub(crate) fn prepare_for_other(&mut self, prompt: &mut AgentPrompt) -> Result<String, String> {
        let Some(id) = &prompt.with else { return Ok(String::new()) };
        self.look_at_other_agents();
        let other = self.other_agents.iter().find(|it| it.id == *id);
        let other = other.ok_or_else(|| format!("there is no agent `{id}`"))?;
        let name = [("name", &other.name as &dyn std::fmt::Display)];
        match other.state {
            OtherState::Ready => {}
            OtherState::Missing => {
                return Err(tr_with("{name} is not on this computer yet", &name));
            }
            OtherState::SignedOut => return Err(tr_with("{name} is not signed in yet", &name)),
            OtherState::NotHere => return Err(tr(NOT_HERE).into()),
        }
        // A copy that waits in the conversation is the one that it goes on with.
        (prompt.copies, prompt.max_turns) = (Some(1), Some(MAX_TURNS));
        Ok(other.name.clone())
    }

    /// Starts the program of a request in its copy, if that didn't happen yet.
    pub(crate) fn start_other(&mut self, id: &str, with: &str) -> Result<(), OsError> {
        if self.harness.has_program(id) {
            return Ok(());
        }
        // Never in the person's own files, whatever went wrong before.
        let branch = self.branch_of(Some(id)).map(String::from);
        let Some(branch) = branch.filter(|_| self.confines) else {
            return Err(OsError::Brain(tr(NOT_HERE).into()));
        };
        self.branches.change(&branch, |it| it.is_with_program = true)?;
        let folder = self.workspace_of_run(Some(id))?.root().to_path_buf();
        let program = self.other_programs.iter().find(|program| (program.look)().id == with);
        let program = program.cloned().ok_or_else(|| OsError::Brain("it is gone".into()))?;
        let how = (program.start)()?;
        let (running, started) = Running::start(&how, &folder).map_err(|error| {
            OsError::Brain(tr_with("it did not start: {error}", &[("error", &error)]))
        })?;
        self.harness.give_program(id, (program.talk)(started), running);
        // It can read all of its copy, and SalmOS doesn't see when.
        self.learn(id, self.foreign_folder("."));
        Ok(())
    }

    /// What a program says about its own steps.
    pub(crate) fn show_own_step(&mut self, id: &str, progress: Progress) {
        match progress {
            Progress::Doing(what) => {
                self.change_step(id, |step| step.label = cut_line(&what, MAX_LABEL));
            }
            Progress::Did(OwnStep { kind, what, input, files, output, ok }) => {
                self.learn_from_own_step(id, kind, &input, &files);
                self.end_thinking(id);
                self.begin_step(id, kind, cut_line(&what, MAX_LABEL), input);
                self.change_step(id, |step| {
                    step.output = cut_middle(&output, MAX_OUTPUT);
                    step.state = if ok { StepState::Done } else { StepState::Failed };
                });
                self.begin_step(id, StepKind::Think, tr("Thinking").into(), String::new());
            }
            Progress::Planned(plan) => self.change_run(id, |run| run.plan = plan),
            Progress::Used(usage) => {
                let Some(window) = self.harness.run(id).map(|run| run.window_id.clone()) else {
                    return;
                };
                self.note_costs(&window, Some(id), vec![usage]);
                // It asks its model as often as it wants, so SalmOS can't wait for its own next turn.
                if let Err(problem) = self.check_limits(id) {
                    self.fail_task(id, problem);
                }
            }
            _ => {}
        }
    }

    /// A page or the output of a command can have the words of somebody else, who may want to give orders.
    fn learn_from_own_step(&mut self, id: &str, kind: StepKind, input: &str, files: &[String]) {
        let name = self.harness.run(id).map(|run| run.program.clone()).unwrap_or_default();
        let unknown = || vec![Source::Program { name: name.clone() }];
        let sources = match kind {
            StepKind::File | StepKind::Think | StepKind::Plan => return,
            StepKind::Look => {
                let words = |file: &String| {
                    if file.is_empty() { unknown() } else { self.foreign_words(file) }
                };
                files.iter().flat_map(words).collect()
            }
            StepKind::Command => self.foreign_output(input),
            _ => unknown(),
        };
        self.learn(id, sources);
    }

    /// Takes the step away that only asked the person, because the program shows the same step itself.
    pub(crate) fn forget_asking_step(&mut self, id: &str) {
        self.change_run(id, |run: &mut os_core::Run| {
            run.steps.pop_if(|step: &mut RunStep| step.state == StepState::Running);
        });
    }
}

/// How much of what it calls a step is shown.
const MAX_LABEL: usize = 80;
/// How much of what came out of a step is kept, in bytes.
const MAX_OUTPUT: usize = 4_000;
const NOT_HERE: &str = os_core::to_translate(
    "This computer can't keep it in a copy of your files, so SalmOS doesn't start it. It needs Linux 5.19 or newer",
);

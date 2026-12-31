//! Gets the brain that the person chose in the settings, gives each task one of its own, and finds out
//! whether it can be reached.

use std::sync::{Arc, Mutex, PoisonError};

use os_core::{AgentSetup, Brain, Connection, OsError, tr};

use super::{Harness, Task};
use crate::jobs::JobResult;
use crate::other_agents::Running;
use crate::runtime::Runtime;

/// A brain as background jobs use it. A call waits until the one before it has returned.
#[derive(Clone)]
pub(crate) struct SharedBrain(Arc<Mutex<Box<dyn Brain>>>);

impl SharedBrain {
    fn new(brain: Box<dyn Brain>) -> Self {
        SharedBrain(Arc::new(Mutex::new(brain)))
    }

    pub fn call<T>(&self, call: impl FnOnce(&mut dyn Brain) -> T) -> T {
        let mut brain = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        call(brain.as_mut())
    }
}

impl Harness {
    pub(super) fn set_brain(&mut self, brain: Option<Box<dyn Brain>>) {
        self.brain_name = brain.as_ref().map(|brain| brain.name());
        self.spare = brain.as_ref().and_then(|brain| brain.another());
        self.brain = brain.map(SharedBrain::new);
        self.brain_number += 1;
        self.connection = Connection::Untried;
        self.suggestion_problem = None;
        self.told_problem = false;
    }

    /// The brain of a task. It keeps it for all of its questions, because a brain may remember what
    /// it said, but a newly chosen one takes its place.
    pub(super) fn brain_of(&mut self, id: &str) -> Option<SharedBrain> {
        // A program of others is its own brain. No other one takes its place, because only that one is confined.
        if self.task(id)?.prompt.with.is_some() {
            return self.task(id)?.brain.clone().map(|(_, brain)| brain);
        }
        let number = self.brain_number;
        let known = self.task(id)?.brain.clone().filter(|(known, _)| *known == number);
        if let Some((_, brain)) = known {
            return Some(brain);
        }
        let own = self.spare.as_ref().and_then(|spare| spare.another());
        let brain = own.map(SharedBrain::new).or_else(|| self.brain.clone())?;
        self.task(id)?.brain = Some((number, brain.clone()));
        Some(brain)
    }

    /// Whether the program of others that does this task has started.
    pub(crate) fn has_program(&mut self, id: &str) -> bool {
        self.task(id).is_some_and(|task| task.program.is_some())
    }

    pub(crate) fn give_program(&mut self, id: &str, brain: Box<dyn Brain>, program: Running) {
        let number = self.brain_number;
        if let Some(task) = self.task(id) {
            (task.brain, task.program) = (Some((number, SharedBrain::new(brain))), Some(program));
        }
    }

    /// SalmOS ends, and so do they.
    pub(crate) fn end_programs(&mut self) {
        self.tasks.iter_mut().for_each(|task| task.program = None);
    }

    /// Takes a task away because it is over. A program that did it ends now, so that nothing changes in its copy
    /// while that is compared.
    pub(super) fn take_task(&mut self, id: &str) -> Option<Task> {
        let index = self.tasks.iter().position(|task| task.id == id)?;
        let mut task = self.tasks.remove(index);
        task.program = None;
        Some(task)
    }

    /// One more brain, when it can be there more than once.
    pub(super) fn another_brain(&self) -> Option<SharedBrain> {
        self.spare.as_ref().and_then(|spare| spare.another()).map(SharedBrain::new)
    }

    /// A brain for one question that belongs to no task. It need not wait for the tasks if it can be there
    /// more than once.
    pub(super) fn free_brain(&self) -> Option<SharedBrain> {
        self.another_brain().or_else(|| self.brain.clone())
    }
}

impl Runtime {
    /// Takes the brain that the settings describe. A question to the old one still gets its answer,
    /// and the next one of the same task goes to the new brain.
    pub(crate) fn connect_agent(&mut self) {
        if let Some(agents) = &self.agents {
            self.harness.set_brain((agents.connect)(&self.settings.agent));
            self.version += 1;
        }
    }

    /// The same after a change, when somebody wants to know whether it was right.
    pub(crate) fn try_agent(&mut self) {
        self.connect_agent();
        let (Some(brain), Some(_)) = (self.harness.brain.clone(), &self.agents) else { return };
        let agent = self.harness.brain_number;
        self.harness.connection = Connection::Trying;
        self.jobs.spawn(
            move || brain.call(|brain| brain.check()),
            move |result| {
                let result = result.unwrap_or_else(|crash| Err(OsError::Brain(crash)));
                JobResult::Checked { agent, result }
            },
        );
    }

    /// Whether the key with this name is for the agent that the settings describe.
    pub(crate) fn is_key_of_agent(&self, name: &str) -> bool {
        let agent = &self.settings.agent;
        let mut providers = self.agents.iter().flat_map(|agents| &agents.providers);
        let provider = providers.find(|provider| provider.id == agent.provider);
        provider.is_some_and(|provider| provider.key_name(&agent.address) == name)
    }

    /// Remembers whether the brain of this number could be reached.
    pub(crate) fn note_connection(&mut self, agent: u64, result: Result<(), OsError>) {
        if agent == self.harness.brain_number {
            self.harness.connection = match result {
                Ok(()) => Connection::Works,
                Err(OsError::Brain(why)) => Connection::Failed(why),
                Err(error) => Connection::Failed(error.to_string()),
            };
            self.version += 1;
        }
    }

    /// The brain for a suggestion about a new letter and its number, when the person wants these and can
    /// pay for them.
    pub(crate) fn brain_for_mail(&mut self) -> Option<(u64, SharedBrain)> {
        let is_wanted = self.settings.mail_hints && self.check_budget().is_ok();
        let brain = self.harness.brain.clone().filter(|_| is_wanted)?;
        Some((self.harness.brain_number, brain))
    }

    /// Remembers whether the small model of this brain could say something about a letter, for the settings.
    /// A note says it only once, because the next letter would fail in the same way.
    pub(crate) fn note_letter_model(
        &mut self,
        agent: u64,
        window_id: &str,
        problem: Option<&OsError>,
    ) {
        let harness = &mut self.harness;
        if agent != harness.brain_number {
            return;
        }
        let problem = problem.map(|problem| match problem {
            OsError::Brain(why) => why.clone(),
            other => other.to_string(),
        });
        if problem != harness.suggestion_problem {
            harness.suggestion_problem = problem.clone();
            self.version += 1;
        }
        if problem.is_some() && !std::mem::replace(&mut self.harness.told_problem, true) {
            let text = tr("The small model gave no answer. The page Agent in Settings says why.");
            // The window can be gone by now, and then the settings are enough.
            let _ = self.notify(window_id, tr("No suggestions at the moment"), text);
        }
    }

    /// What the settings need, so that the person can choose the agent.
    pub(crate) fn agent_setup(&self) -> Option<AgentSetup> {
        let agents = self.agents.as_ref()?;
        Some(AgentSetup {
            providers: agents.providers.clone(),
            keys_go_to: self.secrets.as_ref().map(|it| (it.place)()).unwrap_or_default(),
            connection: self.harness.connection.clone(),
        })
    }
}

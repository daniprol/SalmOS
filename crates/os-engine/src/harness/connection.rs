//! Gets the brain that the person chose in the settings, gives each task one of its own, and finds out
//! whether it can be reached.

use std::sync::{Arc, Mutex, PoisonError};

use os_core::{AgentSetup, Brain, Connection, OsError};

use super::Harness;
use crate::jobs::JobResult;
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

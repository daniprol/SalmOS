//! Gets the brain that the person chose in the settings, and finds out whether it can be reached.

use os_core::{AgentSetup, Connection, OsError};

use crate::jobs::JobResult;
use crate::runtime::Runtime;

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
            keys_go_to: self.secrets.as_ref().map(|it| it.place.clone()).unwrap_or_default(),
            connection: self.harness.connection.clone(),
        })
    }
}

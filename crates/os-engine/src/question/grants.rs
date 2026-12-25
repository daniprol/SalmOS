//! What the person agreed to for longer than one answer, so that nobody asks them again and again
//! about the same thing.

use os_core::{Actor, Command};

use crate::effects::Request;
use crate::harness::agent;
use crate::runtime::Runtime;

/// A window may go on overwriting one file.
#[derive(Debug, PartialEq)]
pub struct Grant {
    window_id: String,
    path: String,
    pub(super) until: Until,
    /// Only this text, and only once: the person saw it in a question about several files.
    text: Option<String>,
}

/// When a [`Grant`] ends.
#[derive(Debug, PartialEq)]
pub(super) enum Until {
    /// For what the person does in an app that an agent changed: when its code is not this
    /// anymore. The person has not seen what other code does.
    OtherCode(Vec<String>),
    /// For what the agent does: when it is done with this task.
    EndOfTask(String),
}

impl Grant {
    fn is_for_run(&self, run: &str) -> bool {
        matches!(&self.until, Until::EndOfTask(id) if id == run)
    }
}

impl Runtime {
    /// What "always" would mean for this request. Most requests are too dangerous for it.
    pub(super) fn lasting_grant(&self, request: &Request) -> Option<Grant> {
        let Command::WriteFile { path, .. } = &request.command else { return None };
        let until = match &request.actor {
            // The person is asked by the window's own code, whether a click or a timer runs it.
            actor if *actor == Actor::Human || is_own_code(actor, &request.window_id) => {
                let window = self.windows.get(&request.window_id)?;
                let mut code = window.app.snapshot().patches;
                code.extend(window.source.clone());
                Until::OtherCode(code)
            }
            actor if *actor == agent() => Until::EndOfTask(request.run()?.into()),
            _ => return None,
        };
        let (window_id, path) = (request.window_id.clone(), path.clone());
        Some(Grant { window_id, path, until, text: None })
    }

    /// The same for exactly the text that the person saw.
    pub(super) fn single_grant(&self, request: &Request) -> Option<Grant> {
        let Command::WriteFile { content, .. } = &request.command else { return None };
        Some(Grant { text: Some(content.clone()), ..self.lasting_grant(request)? })
    }

    /// Whether the person agreed to this before. A yes to one text is used up by it.
    pub(crate) fn use_grant(&mut self, request: &Request) -> bool {
        if self.lasting_grant(request).is_some_and(|grant| self.grants.contains(&grant)) {
            return true;
        }
        let single = self.single_grant(request);
        let used = self.grants.iter().position(|grant| Some(grant) == single.as_ref());
        used.map(|index| self.grants.swap_remove(index)).is_some()
    }

    /// The agent thinks again in this run. What the person agreed to in its last answer and what did
    /// not happen is over.
    pub(crate) fn forget_single_grants(&mut self, run: &str) {
        self.grants.retain(|grant| grant.text.is_none() || !grant.is_for_run(run));
    }

    /// Something from elsewhere came into a window. The person agreed to what its code did without.
    pub(crate) fn forget_grants_of_window(&mut self, window_id: &str) {
        let is_its_code = |it: &Grant| matches!(it.until, Until::OtherCode(_));
        self.grants.retain(|grant| grant.window_id != window_id || !is_its_code(grant));
    }

    /// A run is over, or has read something new that is not from the person. So is what the person
    /// agreed to for it.
    pub(crate) fn forget_grants(&mut self, run: &str) {
        self.grants.retain(|grant| !grant.is_for_run(run));
    }
}

/// True for what a window that an agent changed does when one of its timers goes off.
fn is_own_code(actor: &Actor, window_id: &str) -> bool {
    matches!(actor, Actor::Agent(name) if name == window_id)
}

//! What the person agreed to for longer than one answer, so that nobody asks them again and again
//! about the same thing.

use os_core::{Actor, Command, Invite, Role, Scope, Source};

use crate::callers::caller_of;
use crate::effects::{Request, site_in};
use crate::harness::agent;
use crate::runtime::Runtime;
use crate::services::Reading;

/// A window may go on doing one thing.
#[derive(Debug, PartialEq)]
pub struct Grant {
    window_id: String,
    what: What,
    pub(super) until: Until,
    /// Only this text, and only once: the person saw it in a question about several files.
    text: Option<String>,
}

#[derive(Debug, PartialEq)]
enum What {
    /// Overwrite the file with this path, or change it.
    File(String),
    /// Let a program of others take steps of its own, in the copy that it has.
    OwnSteps,
    /// Read with this tool of an outside service.
    Tool(String),
    /// Get data from this website, which the code of the app lists.
    Site(String),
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
        let what = match &request.command {
            Command::WriteFile { path, .. } | Command::EditDocument { path, .. } => {
                What::File(path.clone())
            }
            Command::LetProgram { .. } => What::OwnSteps,
            // What changes something at a service asks each time. And an agent chooses what it asks
            // for as it goes, so nobody could know what they agree to.
            Command::UseService { tool, .. }
                if request.actor != agent()
                    && self.links.find(tool).is_some_and(|(_, tool)| tool.only_reads) =>
            {
                What::Tool(tool.clone())
            }
            Command::Fetch { .. } if request.actor != agent() => {
                What::Site(site_in(&request.command)?)
            }
            _ => return None,
        };
        let only_reads = matches!(what, What::Tool(_) | What::Site(_));
        // An app that shows the news when its window opens began by itself.
        let is_by_itself = only_reads && request.actor == Actor::System && request.step.is_none();
        // The code can read on after an answer. Then the OS runs it, for whoever began.
        let actor = match (&request.actor, &request.step) {
            (Actor::System, Some(step)) if only_reads => &step.actor,
            (actor, _) => actor,
        };
        let until = match actor {
            // The person is asked by the window's own code, whether a click or a timer runs it.
            actor if is_by_itself || actor.is_owner() || is_own_code(actor, &request.window_id) => {
                let window = self.windows.get(&request.window_id)?;
                let mut code = window.app.snapshot().patches;
                code.extend(window.source.clone());
                Until::OtherCode(code)
            }
            actor if *actor == agent() => Until::EndOfTask(request.run()?.into()),
            _ => return None,
        };
        Some(Grant { window_id: request.window_id.clone(), what, until, text: None })
    }

    /// What an app would read at a service, when the question is about all of it. `None` for the agent and for
    /// guests, whose questions are about one time.
    pub(super) fn reading_to_ask(&self, request: &Request) -> Option<Reading> {
        self.lasting_grant(request).and_then(|_| self.reading(request))
    }

    /// Lets a window use all of these tools.
    pub(super) fn grants_to_read(&self, request: &Request, reading: &Reading) -> Vec<Grant> {
        let grant = |tool: &String| {
            Some(Grant { what: What::Tool(tool.clone()), ..self.lasting_grant(request)? })
        };
        reading.tools.iter().filter_map(grant).collect()
    }

    /// The same for exactly the text that the person saw.
    pub(super) fn single_grant(&self, request: &Request) -> Option<Grant> {
        let Command::WriteFile { content, .. } = &request.command else { return None };
        Some(Grant { text: Some(content.clone()), ..self.lasting_grant(request)? })
    }

    /// Whether the person agreed to this before. A yes to one text is used up by it.
    pub(crate) fn use_grant(&mut self, request: &Request) -> bool {
        if self.is_with_guest(request) {
            return true;
        }
        if self
            .lasting_grant(request)
            .is_some_and(|grant| self.grants.contains(&grant) || self.may_always_read(request))
        {
            return true;
        }
        let single = self.single_grant(request);
        let used = self.grants.iter().position(|grant| Some(grant) == single.as_ref());
        used.map(|index| self.grants.swap_remove(index)).is_some()
    }

    /// Whether an original app saves what a guest changed in it. The person agreed to that when they shared the
    /// window with `Use it with me`, and Undo brings the old file back.
    fn is_with_guest(&self, request: &Request) -> bool {
        let mut windows = self.views_of(&request.window_id);
        windows.push(request.window_id.clone());
        let is_shared = |scope: &Scope| windows.iter().any(|id| scope.has_window(id, &self.spaces));
        let may_use = |it: &Invite| {
            it.role == Role::Editor && it.scope != Scope::Desktop && is_shared(&it.scope)
        };
        let reach = self.workspace.reach(&request.command);
        matches!(request.actor, Actor::Remote(_))
            && matches!(request.command, Command::WriteFile { .. } | Command::EditDocument { .. })
            && request.ticket.is_none()
            && request.run().is_none()
            && !request.code_was_patched
            && !reach.is_private
            && !reach.is_hidden
            && self.invites.iter().any(may_use)
    }

    /// The agent thinks again in this run. What the person agreed to in its last answer and what did
    /// not happen is over.
    pub(crate) fn forget_single_grants(&mut self, run: &str) {
        self.grants.retain(|grant| grant.text.is_none() || !grant.is_for_run(run));
    }

    /// Something from elsewhere came into a window. The person agreed to what its code did without.
    /// But they knew that a tool brings answers, and those may lead to the next question to the same
    /// service.
    pub(crate) fn forget_grants_of_window(&mut self, window_id: &str, sources: &[Source]) {
        let mut grants = std::mem::take(&mut self.grants);
        grants.retain(|grant| {
            let is_its_code = matches!(grant.until, Until::OtherCode(_));
            let goes_on = match &grant.what {
                What::Tool(id) => self.is_from(id, sources),
                What::Site(site) => *sources == [Source::Page { site: site.clone() }],
                What::File(_) | What::OwnSteps => false,
            };
            grant.window_id != window_id || !is_its_code || goes_on
        });
        self.grants = grants;
    }

    /// A run has read something new that is not from the person, and may want something else now. A yes to one text
    /// stays: the run wrote it before, and the yes counts for nothing else and only until it thinks again.
    ///
    /// An agent outside of SalmOS can read anything at any time, without SalmOS knowing. Its questions say so, and a yes that
    /// lasts for one file was given with that in mind.
    pub(crate) fn forget_lasting_grants(&mut self, run: &str) {
        if self.harness.run(run).is_some_and(|run| caller_of(&run.conversation).is_some()) {
            return;
        }
        self.grants.retain(|grant| grant.text.is_some() || !grant.is_for_run(run));
    }

    /// A run is over, and so is what the person agreed to for it.
    pub(crate) fn forget_grants(&mut self, run: &str) {
        self.grants.retain(|grant| !grant.is_for_run(run));
    }
}

/// True for what a window that an agent changed does when one of its timers goes off.
fn is_own_code(actor: &Actor, window_id: &str) -> bool {
    matches!(actor, Actor::Agent(name) if name == window_id)
}

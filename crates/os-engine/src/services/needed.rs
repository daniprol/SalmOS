//! A service that an agent wanted to use and that doesn't work now. The agent box then has a button to connect it. It
//! never has words of the agent or of a server on it: only SalmOS knows which services there are.

use os_core::{Command, NeededService, NeededState, Run, Service};

use super::well_known::WELL_KNOWN;
use crate::effects::Request;
use crate::runtime::Runtime;

impl Runtime {
    /// The agent used a tool in vain. When its service is why, the run remembers that.
    pub(crate) fn note_needed_by(&mut self, request: &Request) {
        let Command::UseService { tool, .. } = &request.command else { return };
        let Some(run) = request.run() else { return };
        let id = tool.split('.').next().unwrap_or_default().to_string();
        let words = id.replace(['_', '-'], " ");
        self.note_needed(run, &words);
    }

    /// The same for words with the name of a service in them. Returns the name.
    pub(super) fn note_needed(&mut self, run: &str, words: &str) -> Option<String> {
        let words = format!(" {} ", in_plain(words));
        let is_named = |name: &str| words.contains(&format!(" {} ", in_plain(name)));
        let is_meant = |service: &&Service| is_named(&service.name) || is_named(&service.id);
        let needed = match self.links.all().find(is_meant) {
            Some(service) if self.is_connected(service) => return None,
            Some(service) => (service.id.clone(), service.name.clone()),
            None => {
                let server = WELL_KNOWN.iter().find(|server| is_named(server.name))?;
                (server.id(), server.name.to_string())
            }
        };
        self.links.way.as_ref()?;
        let (service, name) = needed;
        let state = NeededState::NotConnected;
        let needs = NeededService { service, name: name.clone(), state };
        self.change_run(run, |run| run.needs = Some(needs));
        Some(name)
    }

    /// How the service is now. The person may have connected it in the meantime.
    pub(crate) fn mark_needed(&self, run: &mut Run) {
        let Some(needs) = &mut run.needs else { return };
        let service = self.links.all().find(|service| service.id == needs.service);
        let wants_sign_in = service
            .and_then(Service::added)
            .is_some_and(|added| added.was_reached && added.wants_sign_in);
        needs.state = match service {
            Some(service) if self.is_connected(service) => NeededState::Works,
            _ if wants_sign_in => NeededState::SignInAgain,
            _ => NeededState::NotConnected,
        };
    }
}

/// Only small letters, digits and single spaces.
fn in_plain(words: &str) -> String {
    let words = words.to_lowercase();
    let words = words.split(|it: char| !it.is_alphanumeric()).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

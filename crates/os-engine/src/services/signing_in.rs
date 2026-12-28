//! Signing in at a service, and trying a key: the person asks for it, and an adapter does it in the background.

use std::collections::BTreeSet;
use std::sync::Arc;

use os_core::{Connection, OsError, SignIn, SignInPage, TellPage};
use serde_json::json;

use crate::jobs::JobResult;
use crate::runtime::Runtime;

impl Runtime {
    /// `os.sign_in`: opens the page of the service in the person's web browser, or tries their key again.
    pub(crate) fn sign_in(&mut self, id: &str) -> Result<(), OsError> {
        let service = self.links.service(id)?.clone();
        let way = self.links.way.clone();
        let way = way.ok_or_else(|| OsError::Denied("this SalmOS can't reach services".into()))?;
        // The person may have closed the page and wants another one.
        let (id, number) = (id.to_string(), self.next_id());
        self.links.tries.insert(id.clone(), (number, Connection::Trying));
        self.links.pages.remove(&id);
        let (report, asked) = (self.jobs.reporter(), id.clone());
        let tell: TellPage = Arc::new(move |page| {
            report(JobResult::SignInOpened { service: asked.clone(), number, page });
        });
        // The service hears only what the person switched on.
        let on = service.tools.iter().filter(|tool| self.is_on(tool));
        let scopes: BTreeSet<String> = on.map(|tool| tool.scope.clone()).collect();
        let scopes: Vec<String> = scopes.into_iter().filter(|scope| !scope.is_empty()).collect();
        self.jobs.spawn(
            move || match &service.sign_in {
                SignIn::Browser(_) | SignIn::Added(_) => (way.sign_in)(&service, &scopes, tell),
                SignIn::Key { try_with, .. } => {
                    let tool = service.tools.iter().find(|tool| tool.name() == try_with);
                    let tool = tool.ok_or_else(|| OsError::Invalid("nothing to try".into()))?;
                    (way.call)(&service, tool, &json!({})).map(|_| ())
                }
            },
            move |result| {
                let result = result.unwrap_or_else(|crash| Err(OsError::Web(crash)));
                JobResult::SignedIn { service: id, number, result }
            },
        );
        Ok(())
    }

    /// There is a page now where the person signs in.
    pub(crate) fn sign_in_opened(&mut self, id: String, number: u64, page: SignInPage) {
        if self.links.tries.get(&id).is_some_and(|(latest, _)| *latest == number) {
            self.links.pages.insert(id, page);
            self.version += 1;
        }
    }

    /// Whether all that still runs waits for the person, who signs in with their web browser.
    pub fn waits_only_for_sign_in(&self) -> bool {
        !self.links.pages.is_empty() && self.links.pages.len() == self.jobs.pending()
    }

    /// `os.copy_sign_in`: puts the address of that page on the clipboard, for another web browser on this computer.
    pub(super) fn copy_sign_in(&mut self, id: &str) -> Result<(), OsError> {
        let page = self.links.pages.get(id);
        let page = page.ok_or_else(|| OsError::Invalid("there is no page to sign in".into()))?;
        self.to_copy = Some(page.address.clone());
        Ok(())
    }

    /// A sign-in or a try is over.
    pub(crate) fn signed_in(&mut self, id: &str, number: u64, result: Result<(), OsError>) {
        self.version += 1;
        let Ok(service) = self.links.service(id).cloned() else { return };
        if service.added().is_some() {
            // Now its tools are known.
            self.read_servers();
            self.note_sign_in(id);
        }
        let latest = self.links.tries.get(id).map(|(latest, _)| *latest);
        // Without a latest try the person signed out in the meantime.
        let is_browser = matches!(service.sign_in, SignIn::Browser(_));
        let is_new = is_browser && result.is_ok() && latest.is_some();
        if let Some(secrets) = self.secrets.as_mut().filter(|_| is_new) {
            // The adapter keeps what it got under this name.
            secrets.names.retain(|name| *name != service.key_name());
            secrets.names.push(service.key_name());
        }
        if latest != Some(number) {
            return;
        }
        self.links.pages.remove(id);
        let connection = match result {
            Ok(()) => Connection::Works,
            Err(OsError::Web(why)) => Connection::Failed(why),
            Err(error) => Connection::Failed(error.to_string()),
        };
        self.links.tries.insert(id.into(), (number, connection));
    }

    /// The person entered or removed a key, which may be one of a service.
    pub(crate) fn service_key_kept(&mut self, name: &str, is_there: bool) {
        if let Some(server) = name.strip_prefix("server.").and_then(|rest| rest.split('.').next()) {
            return self.server_key_kept(server, is_there);
        }
        let service = self.links.known.iter().find(|service| service.key_name() == name);
        let Some(service) = service.map(|service| service.id.clone()) else { return };
        self.links.tries.remove(&service);
        if is_there && let Err(error) = self.sign_in(&service) {
            self.show_error("", error.to_string());
        }
    }
}

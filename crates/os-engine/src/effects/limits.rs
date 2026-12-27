//! The folders and websites that an app says it keeps to. The gate holds it to that: `App::folders` and
//! `App::sites` come from the `app` table and from the first line of its file, see [`crate::lua::pin`], and
//! neither a patch nor an update can add to them.

use os_core::{App, Command, OsError, tr};
use serde_json::{Value, json};

use super::{Outcome, Request, Workspace};
use crate::permissions::Limits;
use crate::runtime::Runtime;

/// The answer to [`os_core::Command::Fetch`].
pub(super) const FETCHED: &str = "fetched";

impl Limits {
    /// What this command of an app has to do with its limits.
    pub fn of(app: &dyn App, workspace: &Workspace, command: &Command) -> Limits {
        Limits::within(&app.folders(), app, workspace, command)
    }

    fn within(
        folders: &[String],
        app: &dyn App,
        workspace: &Workspace,
        command: &Command,
    ) -> Limits {
        let site = site_in(command);
        Limits {
            in_folder: (!folders.is_empty()).then(|| is_in(workspace, command, folders)),
            from_site: site.is_some_and(|site| app.sites().contains(&site)),
            is_agreed: false,
        }
    }
}

/// Whether all files of a command are in these folders, also after following links.
fn is_in(workspace: &Workspace, command: &Command, folders: &[String]) -> bool {
    match command {
        // It could reach anything, and the bin has things from everywhere.
        Command::RunShell { .. } | Command::ListBin | Command::EmptyBin { .. } => false,
        _ => workspace.paths_of(command).iter().all(|path| {
            let Some(path) = workspace.real(path) else { return false };
            folders.iter().filter_map(|folder| workspace.real(folder)).any(|folder| {
                path.strip_prefix(&folder).is_some_and(|it| it.is_empty() || it.starts_with('/'))
            })
        }),
    }
}

/// Where a [`Command::Fetch`] goes to.
pub(crate) fn site_in(command: &Command) -> Option<String> {
    let Command::Fetch { address } = command else { return None };
    site_of(address)
}

/// The name of the website of an https address. Everything that could hide another name, such as a user or
/// a port, is no such address. The adapter reads it again in its own way, and has to agree.
fn site_of(address: &str) -> Option<String> {
    let rest = address.strip_prefix("https://")?;
    let site = rest.split(['/', '?', '#']).next().unwrap_or_default().to_lowercase();
    let is_letter = |it: char| it.is_ascii_alphanumeric() || "-.".contains(it);
    (!site.is_empty() && site.chars().all(is_letter)).then_some(site)
}

impl Runtime {
    /// The limits for a request. The agent's own tools have a ticket, and none.
    pub(super) fn limits(&self, request: &Request) -> Limits {
        let window = self.windows.get(&request.window_id).filter(|_| request.ticket.is_none());
        let Some(window) = window else { return Limits::default() };
        let is_agreed = match &window.source {
            Some(source) => self.saved_as(source, window).is_some(),
            None => !request.code_was_patched,
        };
        // In a workspace of the person, they are folders of that workspace, as in the command.
        let folders = window.app.folders();
        let folders: Vec<String> =
            folders.iter().map(|folder| self.whole_path(&request.window_id, folder)).collect();
        let limits =
            Limits::within(&folders, window.app.as_ref(), &self.workspace, &request.command);
        Limits { is_agreed, ..limits }
    }

    pub(crate) fn fetch(&mut self, request: Request, address: String) {
        let sites = self.app(&request.window_id).map(|app| app.sites()).unwrap_or_default();
        let Some(fetcher) = self.fetcher.clone() else {
            let error = OsError::Web(tr("this SalmOS can't get anything from websites").into());
            return self.finish(request, Err(error));
        };
        self.run_in_background(request, move || {
            let text = fetcher(&address, &sites)?;
            let payload = match serde_json::from_str::<Value>(&text) {
                Ok(data) => json!({ "address": address, "data": data }),
                Err(_) => json!({ "address": address, "text": text }),
            };
            Ok(Outcome { msg_type: FETCHED, payload, ..Outcome::default() })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_has_one_website_and_nothing_hides_it() {
        for address in ["https://a.example", "https://A.example/x?y=1", "https://a.example#x"] {
            assert_eq!(site_of(address).as_deref(), Some("a.example"), "{address}");
        }
        for address in [
            "http://a.example/",
            "https://a.example@evil.example/",
            "https://a.example:81/",
            "https://evil.example\\.a.example/",
            "https:///x",
            "a.example",
        ] {
            assert_eq!(site_of(address), None, "{address}");
        }
    }
}

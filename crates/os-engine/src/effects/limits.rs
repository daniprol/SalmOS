//! The folders and websites that an app says it keeps to. The gate holds it to that: `App::folders` and
//! `App::sites` come from the `app` table and from the first line of its file, see [`crate::lua::pin`], and
//! neither a patch nor an update can add to them.

use os_core::{App, Command, Fetched, May, Message, OsError, tr, tr_with};
use serde_json::{Value, json};

use super::{Outcome, Request, Workspace};
use crate::apps::VIEWER_ID;
use crate::drawer::read;
use crate::lua::pin::pin;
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
        let is_listed = site_in(command).map(|site| app.sites().contains(&site));
        Limits {
            in_folder: (!folders.is_empty()).then(|| is_in(workspace, command, folders)),
            from_site: is_listed == Some(true),
            from_new_site: is_listed == Some(false) && May::of(app).takes_sites(),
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
        // The person agreed to what this app does by itself, and not to what new code of an agent shows of it.
        let around = self.window_around(&request.window_id).and_then(|id| self.windows.get(id));
        let is_agreed = is_agreed && !around.is_some_and(|window| self.is_unsaved(window));
        // In a workspace of the person, they are folders of that workspace, as in the command.
        // Viewer shows whatever the window around it names, so there it has the folders of that window.
        let keeps_to = around.filter(|_| window.app_id == VIEWER_ID).unwrap_or(window);
        let folders = keeps_to.app.folders();
        let folders: Vec<String> =
            folders.iter().map(|folder| self.whole_path(&request.window_id, folder)).collect();
        let limits =
            Limits::within(&folders, window.app.as_ref(), &self.workspace, &request.command);
        // Nobody waits for it when a timer goes off, so it is no moment for the question.
        let is_by_itself = request.step.as_ref().is_none_or(|step| step.from_timer);
        let from_new_site = limits.from_new_site && !is_by_itself;
        Limits { is_agreed, from_new_site, ..limits }
    }

    /// The website that a yes to this request adds to an app in the drawer, and the name of the app there.
    pub(crate) fn site_to_add(&self, request: &Request) -> Option<(String, String)> {
        if !self.limits(request).from_new_site {
            return None;
        }
        let window = self.windows.get(&request.window_id)?;
        let app = self.saved_as(window.source.as_ref()?, window)?;
        Some((app.into(), site_in(&request.command)?))
    }

    /// Lets an app in the drawer use one more website from now on, because the person said so.
    pub(crate) fn add_site(
        &mut self,
        message: &Message,
        app: &str,
        site: &str,
    ) -> Result<(), OsError> {
        let (head, code) = self.drawer.text(app).map(read).unwrap_or_default();
        let saved = self.drawer.apps().find(|it| it.info.id == app);
        let Some((title, mut may)) = saved.map(|it| (it.info.title.clone(), it.may.clone())) else {
            return Err(OsError::UnknownApp(app.into()));
        };
        may.sites.push(site.into());
        let (old, new) = (code.to_string(), pin(code, &may));
        let label = tr_with("Added {site} to {title}", &[("site", &site), ("title", &title)]);
        self.put_in_drawer(message, app, Some(head.above(&new)), label)?;
        self.renew_windows(&old, &new);
        Ok(())
    }

    pub(crate) fn fetch(&mut self, request: Request, address: String) {
        let app = self.app(&request.window_id);
        let mut sites = app.map(|app| app.sites()).unwrap_or_default();
        let takes_sites = app.is_some_and(|app| May::of(app).takes_sites());
        // The gate let it through: the app lists the website, or the person said yes to it just now.
        let asked = site_of(&address);
        if let Some(site) = asked.clone().filter(|site| !sites.contains(site)) {
            sites.push(site);
        }
        let Some(fetcher) = self.fetcher.clone() else {
            let error = OsError::Web(tr("this SalmOS can't get anything from websites").into());
            return self.finish(request, Err(error));
        };
        self.run_in_background(request, move || {
            let payload = match fetcher(&address, &sites)? {
                Fetched::Text(text) => match serde_json::from_str::<Value>(&text) {
                    Ok(data) => json!({ "address": address, "data": data }),
                    Err(_) => json!({ "address": address, "text": text }),
                },
                // The app can try it there, and then the person is asked.
                Fetched::Moved { address: moved, .. }
                    if takes_sites && site_of(&moved).is_some_and(|it| Some(it) != asked) =>
                {
                    json!({ "address": address, "moved": moved })
                }
                Fetched::Moved { site, .. } => {
                    return Err(OsError::Web(tr_with(
                        "the answer is at {site}, and the app may not get data from there",
                        &[("site", &site)],
                    )));
                }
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

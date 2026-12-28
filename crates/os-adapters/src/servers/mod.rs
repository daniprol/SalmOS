//! The servers that the person adds: any that speaks MCP, see [`os_core::Servers`]. What an agent may do there is
//! decided in `os-engine`. This only does what it is told, once.
//!
//! - `pasted`, `command_line`, `secret_parts`: understand what people copy from the page of a server.
//! - `saved`: the file with the servers. Their secrets are with the keys.
//! - `session`: an open connection. `programs` starts a server that is a program, `signing_in` is OAuth.
//! - `open`: opens connections when somebody needs them, and closes them.
//! - `find`: looks for servers in the public list.

mod command_line;
mod find;
mod open;
mod pasted;
mod programs;
mod saved;
mod secret_parts;
mod session;
mod signing_in;
#[cfg(test)]
mod tests;
mod trouble;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use os_core::{KNOWN_SERVICES, OsError, Servers, tr};

use crate::lock::lock;
use crate::secrets::Keys;
pub(crate) use open::Open;
use saved::{Server, Shelf};

/// Opens a page in the web browser of the person.
type OpenPage = Arc<dyn Fn(&str) -> Result<(), OsError> + Send + Sync>;

/// Where the servers are kept, and what a connection needs of this computer.
pub(crate) struct Place {
    keys: Arc<Keys>,
    open: OpenPage,
    /// The folder where agents work.
    workspace: PathBuf,
    /// Whoever changes the file holds this.
    shelf: Mutex<Shelf>,
}

impl Place {
    pub fn new(keys: Arc<Keys>, open: OpenPage, workspace: PathBuf) -> Self {
        let shelf = Mutex::new(Shelf::beside(&keys));
        Place { keys, open, workspace, shelf }
    }

    fn server(&self, id: &str) -> Result<Server, OsError> {
        let found = lock(&self.shelf).load()?.into_iter().find(|server| server.id == id);
        found.ok_or_else(gone)
    }

    /// Changes one server in the file, and returns it as it is now.
    fn change(&self, id: &str, change: impl FnOnce(&mut Server)) -> Result<Server, OsError> {
        let shelf = lock(&self.shelf);
        let mut servers = shelf.load()?;
        let server = servers.iter_mut().find(|server| server.id == id);
        let server = server.ok_or_else(gone)?;
        change(server);
        let changed = server.clone();
        shelf.save(servers)?;
        Ok(changed)
    }

    fn add(&self, text: &str) -> Result<Vec<String>, OsError> {
        let new = pasted::read(text)?;
        self.keep(new)
    }

    /// Gives new servers their ids, and puts their secrets with the keys.
    fn keep(&self, new: Vec<Server>) -> Result<Vec<String>, OsError> {
        let shelf = lock(&self.shelf);
        let mut servers = shelf.load()?;
        let mut ids = Vec::new();
        for mut server in new {
            let is_taken = |id: &str| {
                KNOWN_SERVICES.contains(&id) || servers.iter().any(|server| server.id == id)
            };
            server.id = free_id(&server.name, is_taken);
            server.name = clean_name(&server.name);
            let prefix = Server::key_prefix(&server.id);
            let holes = server.values_mut().into_iter().filter_map(|value| value.hole.as_mut());
            for (index, hole) in holes.enumerate() {
                hole.key = format!("{prefix}{}", index + 1);
                if let Some(secret) = hole.secret.take() {
                    self.keys.keep(&hole.key, &secret)?;
                }
            }
            ids.push(server.id.clone());
            servers.push(server);
        }
        shelf.save(servers)?;
        Ok(ids)
    }

    fn remove(&self, id: &str) -> Result<(), OsError> {
        let shelf = lock(&self.shelf);
        let mut servers = shelf.load()?;
        servers.retain(|server| server.id != id);
        shelf.save(servers)?;
        self.forget_keys(id)
    }

    fn forget_keys(&self, id: &str) -> Result<(), OsError> {
        let prefix = Server::key_prefix(id);
        let names = self.keys.names()?;
        names
            .iter()
            .filter(|name| name.starts_with(&prefix))
            .try_for_each(|it| self.keys.keep(it, ""))
    }
}

fn gone() -> OsError {
    OsError::Web(tr("this server is not there any more").into())
}

/// The way to them for the rest of SalmOS.
pub(crate) fn connect(place: &Arc<Place>, sessions: Arc<Open>) -> Servers {
    let (list, add, remove) = (place.clone(), place.clone(), place.clone());
    Servers {
        list: Arc::new(move || {
            let names = list.keys.names()?;
            let servers = lock(&list.shelf).load()?;
            Ok(servers.iter().map(|server| server.as_service(&names)).collect())
        }),
        add: Arc::new(move |text| add.add(text)),
        remove: Arc::new(move |id| {
            remove.remove(id)?;
            sessions.close(id);
            Ok(())
        }),
        find: Arc::new(find::find),
    }
}

/// An id for the tools of a server, from its name: `My Notes` is `my_notes`.
fn free_id(name: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let letters = name.to_lowercase();
    let words = letters.split(|it: char| !it.is_ascii_alphanumeric()).filter(|it| !it.is_empty());
    let mut id: String = words.collect::<Vec<_>>().join("_").chars().take(30).collect();
    if !id.starts_with(|it: char| it.is_ascii_lowercase()) {
        id = format!("server_{id}").trim_end_matches('_').into();
    }
    let others = (2..).map(|number| format!("{id}_{number}"));
    std::iter::once(id.clone()).chain(others).find(|id| !is_taken(id)).unwrap_or(id)
}

/// People see this name in questions, so it is short and has nothing that hides or moves other text.
fn clean_name(name: &str) -> String {
    let is_plain = |it: &char| it.is_alphanumeric() || " -_.&+'()".contains(*it);
    let name: String = name.chars().filter(is_plain).take(40).collect();
    if name.trim().is_empty() { tr("a server").into() } else { name.trim().into() }
}

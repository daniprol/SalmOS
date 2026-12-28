//! The servers that the person added: keeping the list of them up to date, and adding and removing them. Only the
//! person at this computer can do that, because a new one is a new way out of SalmOS, or a program with all of
//! their rights.

use os_core::{ChangeKind, Message, OsError, Servers, Service, ServiceTool, Settings, tr, tr_with};

use super::Links;
use crate::desktop::text;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// The name under which the person pastes a new server. It is with the keys, because there can be one in it, and
/// then it must never be in an event.
const NEW: &str = "server.new";

impl Links {
    /// Reads again which servers there are. Their names are for people, so none can look like another service.
    pub(super) fn read_added(&mut self, settings: &Settings) -> Result<(), OsError> {
        let Some(servers) = self.servers() else { return Ok(()) };
        let mut added: Vec<Service> = (servers.list)()?;
        let mut names: Vec<String> = self.known.iter().map(|it| it.name.to_lowercase()).collect();
        for server in &mut added {
            let own = server.name.clone();
            let mut number = 2;
            while names.contains(&server.name.to_lowercase()) {
                server.name = format!("{own} {number}");
                number += 1;
            }
            names.push(server.name.to_lowercase());
        }
        self.added = added;
        self.judge(settings);
        Ok(())
    }

    /// What a server says about its tools decides nothing. Only the person can say that one only reads, and that
    /// counts for the tool as it was then. When the server itself says that it changes something, nobody can.
    pub(super) fn judge(&mut self, settings: &Settings) {
        for tool in self.added.iter_mut().flat_map(|server| &mut server.tools) {
            let agreed = settings.tools_that_read.get(&tool.id);
            let now = tool.said.as_ref().filter(|said| !said.changes).map(|said| &said.version);
            tool.only_reads = agreed.is_some() && agreed == now;
        }
    }

    fn servers(&self) -> Option<&Servers> {
        self.way.as_ref()?.servers.as_ref()
    }
}

impl Runtime {
    /// Somebody can add servers with the `salmos` command while the desktop is open, and a server can have other
    /// tools than before.
    pub(crate) fn read_servers(&mut self) {
        if let Err(error) = self.links.read_added(&self.settings) {
            self.show_error("", error.to_string());
        }
        self.version += 1;
    }

    /// The settings are different now, and with them what the person says about tools.
    pub(crate) fn judge_tools(&mut self) {
        self.links.judge(&self.settings);
    }

    /// A tool of an added server that its server calls harmless, while the person has not said so.
    pub(crate) fn claim(&self, tool: &str) -> Option<(&Service, &ServiceTool)> {
        let (service, tool) = self.links.find(tool)?;
        let claims = tool.said.as_ref().is_some_and(|said| said.only_reads);
        (claims && !tool.only_reads).then_some((service, tool))
    }

    /// The person says that a tool only reads, so nobody asks them about it from now on.
    pub(crate) fn believe(&mut self, tool: &str) -> Result<(), OsError> {
        let version =
            self.claim(tool).and_then(|(_, tool)| Some(tool.said.as_ref()?.version.clone()));
        if let Some(version) = version {
            self.settings.tools_that_read.insert(tool.into(), version);
            self.save_settings()?;
        }
        Ok(())
    }

    /// Whether a key is no key, but a new server.
    pub(crate) fn is_new_server(name: &str) -> bool {
        name == NEW
    }

    /// Adds what the person pasted, or found in the public list. Nothing is started or reached.
    pub(crate) fn add_server(&mut self, config: String, connect: bool) -> Result<(), OsError> {
        let servers = self.links.servers().cloned();
        let servers = servers
            .ok_or_else(|| OsError::Denied(tr("this SalmOS can't reach services").into()))?;
        self.jobs.spawn(
            move || (servers.add)(&config),
            move |result| JobResult::ServersAdded {
                result: result.unwrap_or_else(|crash| Err(OsError::Web(crash))),
                connect,
            },
        );
        Ok(())
    }

    pub(crate) fn servers_added(&mut self, result: Result<Vec<String>, OsError>, connect: bool) {
        self.read_servers();
        let adding = &mut self.links.adding;
        adding.number += 1;
        (adding.added, adding.problem) = match result {
            Ok(ids) => (ids, String::new()),
            Err(OsError::Invalid(why) | OsError::Web(why)) => (Vec::new(), why),
            Err(error) => (Vec::new(), error.to_string()),
        };
        // One click for a server on the web. A program needs a yes to its whole command first.
        if let ([id], true) = (adding.added.as_slice(), connect) {
            let id = id.clone();
            if self.links.is_open(&id)
                && let Err(error) = self.sign_in(&id)
            {
                self.show_error("", error.to_string());
            }
        }
    }

    /// `os.add_server`, `os.remove_server`, `os.copy_sign_in` and `os.find_servers`.
    pub(crate) fn change_servers(&mut self, message: &Message) -> Result<(), OsError> {
        match message.msg_type.as_str() {
            "os.add_server" => {
                let connect = message.payload["connect"] == true;
                self.add_server(text(message, "config")?.into(), connect)
            }
            "os.remove_server" => self.remove_server(message),
            "os.copy_sign_in" => self.copy_sign_in(text(message, "service")?),
            _ => self.find_servers(text(message, "words")?.trim().to_string()),
        }
    }

    /// Forgets the server, its secrets, and what the person decided about its tools. Undo brings back the server alone.
    fn remove_server(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "service")?;
        let server = self.links.added.iter().find(|server| server.id == id);
        let server =
            server.ok_or_else(|| OsError::Invalid(format!("there is no server `{id}`")))?;
        let label = tr_with("Removed the connection {name}", &[("name", &server.name)]);
        self.take_server_away(id)?;
        let kind = ChangeKind::ServerRemoved { server: id.into() };
        self.record(self.last_seq(), &message.actor.clone().into(), &message.window_id, label, kind)
    }

    pub(crate) fn take_server_away(&mut self, id: &str) -> Result<(), OsError> {
        let servers = self.links.servers().cloned();
        let servers = servers.ok_or_else(|| OsError::Invalid("there are no servers".into()))?;
        (servers.remove)(id)?;
        let is_its = |tool: &String| tool.split('.').next() == Some(id);
        self.settings.tools.retain(|tool, _| !is_its(tool));
        self.settings.tools_that_read.retain(|tool, _| !is_its(tool));
        self.save_settings()?;
        self.links.tries.remove(id);
        let prefix = format!("server.{id}.");
        if let Some(secrets) = &mut self.secrets {
            secrets.names.retain(|name| !name.starts_with(&prefix));
        }
        self.read_servers();
        Ok(())
    }

    pub(crate) fn bring_server_back(&mut self, id: &str) -> Result<(), OsError> {
        let servers = self.links.servers().cloned();
        let servers = servers.ok_or_else(|| OsError::Invalid("there are no servers".into()))?;
        (servers.restore)(id)?;
        self.read_servers();
        Ok(())
    }

    /// Without words it only reads again what is there.
    fn find_servers(&mut self, words: String) -> Result<(), OsError> {
        self.read_servers();
        if words.is_empty() {
            return Ok(());
        }
        let Some(servers) = self.links.servers().cloned() else { return Ok(()) };
        let adding = &mut self.links.adding;
        (adding.words, adding.found) = (words.clone(), None);
        adding.find_problem.clear();
        let sought = words.clone();
        self.jobs.spawn(
            move || (servers.find)(&sought),
            move |result| JobResult::ServersFound {
                words,
                result: result.unwrap_or_else(|crash| Err(OsError::Web(crash))),
            },
        );
        Ok(())
    }

    pub(crate) fn servers_found(
        &mut self,
        words: &str,
        result: Result<Vec<os_core::FoundServer>, OsError>,
    ) {
        let adding = &mut self.links.adding;
        // Only the last search counts.
        if adding.words != words {
            return;
        }
        match result {
            Ok(found) => adding.found = Some(found),
            Err(error) => {
                (adding.found, adding.find_problem) = (Some(Vec::new()), error.to_string());
            }
        }
        self.version += 1;
    }

    /// The person entered or removed a value for a server. When it was the last one, SalmOS tries it at once. But a
    /// program waits for a yes to its command.
    pub(super) fn server_key_kept(&mut self, id: &str, is_there: bool) {
        self.read_servers();
        self.links.tries.remove(id);
        if is_there
            && self.links.is_open(id)
            && let Err(error) = self.sign_in(id)
        {
            self.show_error("", error.to_string());
        }
    }

    /// The names of the keys that are there, after a server got its own.
    pub(super) fn note_sign_in(&mut self, id: &str) {
        let is_signed_in =
            self.links.service(id).is_ok_and(|it| it.added().is_some_and(|it| it.is_signed_in));
        let name = format!("server.{id}.sign_in");
        if let Some(secrets) = &mut self.secrets {
            secrets.names.retain(|known| *known != name);
            secrets.names.extend(is_signed_in.then_some(name));
        }
    }
}

impl Links {
    /// Whether nothing keeps SalmOS from reaching this server now.
    fn is_open(&self, id: &str) -> bool {
        let server = self.added.iter().find(|server| server.id == id);
        server
            .and_then(Service::added)
            .is_some_and(|it| !it.lacks_value() && (it.may_start || !it.is_program))
    }
}

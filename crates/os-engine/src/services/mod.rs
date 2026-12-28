//! Outside services with an account of the person, such as GitHub: which tools they have switched on,
//! who may use one, and what an answer means for everything after it.
//!
//! [`catalog`] is the fixed list of services and tools, [`added`] is about the servers that the person adds
//! themselves, `permissions/services.rs` has the rules, and an adapter does the work, see
//! [`os_core::Services`]. An answer is never the person's own words, because
//! others write issues, mails and invitations. So whoever gets one is marked, see [`crate::origin`].
//! [`reading`] has what a yes to an app counts for, [`finding`] how an agent gets to know a tool, and [`needed`] what
//! happens when the service of one doesn't work. [`well_known`] has addresses that nobody has to look for.

mod added;
mod arguments;
mod catalog;
mod finding;
mod needed;
mod reading;
mod schema;
mod signing_in;
#[cfg(test)]
pub(crate) mod tests;
pub(crate) mod well_known;

use std::collections::BTreeMap;

use os_core::{
    Adding, Command, Connection, OsError, Service, ServiceInfo, ServiceTool, Services, Settings,
    SignInPage, Source, tr_with,
};
use serde_json::json;

use crate::apps::app_words::for_people;
use crate::effects::{Outcome, Request};
use crate::permissions::Access;
use crate::question::visible;
use crate::runtime::Runtime;

pub(crate) use arguments::arguments_in_words;
use arguments::fields;
pub use catalog::catalog;
pub(crate) use reading::Reading;

/// The message with an answer.
pub(crate) const ANSWERED: &str = "service_answered";
/// The longest answer, in bytes. More would make the window slow, and its history large.
const MAX_ANSWER: usize = 1_000_000;

/// What the runtime knows about the services.
pub(crate) struct Links {
    /// Those that SalmOS knows itself.
    known: Vec<Service>,
    /// Those that the person added. Their tools only read when the person said so, see [`added`].
    added: Vec<Service>,
    pub adding: Adding,
    /// `None` when this SalmOS can't reach any.
    way: Option<Services>,
    /// The number of the last try and what came of it, by the id of the service.
    tries: BTreeMap<String, (u64, Connection)>,
    /// Where the person signs in now, by the id of the service.
    pages: BTreeMap<String, SignInPage>,
}

impl Links {
    pub fn new(way: Option<Services>) -> Self {
        let (added, adding, tries, pages) = Default::default();
        Links { known: catalog(), added, adding, way, tries, pages }
    }

    fn all(&self) -> impl Iterator<Item = &Service> {
        self.known.iter().chain(&self.added)
    }

    /// A tool by its id, with its service.
    pub fn find(&self, tool: &str) -> Option<(&Service, &ServiceTool)> {
        self.all().find_map(|service| Some((service, service.tool(tool)?)))
    }

    /// A tool in words, such as `GitHub: list issues`, and whether it only reads.
    pub fn words(&self, tool: &str) -> Option<(String, bool)> {
        let (service, tool) = self.find(tool)?;
        Some((format!("{}: {}", service.name, name_in_words(service, tool)), tool.only_reads))
    }

    fn service(&self, id: &str) -> Result<&Service, OsError> {
        let found = self.all().find(|service| service.id == id);
        found.ok_or_else(|| OsError::Invalid(format!("there is no service `{id}`")))
    }
}

/// The name of a tool for people: `notion-create-pages` of Notion is `create pages`.
pub(crate) fn name_in_words(service: &Service, tool: &ServiceTool) -> String {
    let name = tool.name();
    let own = name.strip_prefix(&service.id).filter(|it| it.starts_with(['-', '_', '.']));
    let mut words = String::new();
    for letter in own.unwrap_or(name).trim_matches(['-', '_', '.']).chars() {
        match letter {
            '-' | '_' | '.' => words.push(' '),
            // `createPages`
            letter
                if letter.is_ascii_uppercase()
                    && words.ends_with(|it: char| it.is_ascii_lowercase()) =>
            {
                words.push(' ');
                words.push(letter.to_ascii_lowercase());
            }
            letter => words.push(letter),
        }
    }
    words
}

/// What a tool is called on the screen: in SalmOS's own words, or by its name when a server chose the words.
pub(crate) fn title_of(service: &Service, tool: &ServiceTool) -> String {
    if tool.said.is_none() {
        return for_people(&tool.about).into();
    }
    let name = visible(&name_in_words(service, tool));
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// The names of the arguments of an added tool.
pub(crate) fn argument_names(tool: &ServiceTool) -> Vec<&str> {
    let names = tool.said.as_ref().and_then(|said| schema::names(&said.schema)).unwrap_or_default();
    names.into_iter().filter(|name| schema::is_name(name)).collect()
}

/// Whether a tool can be used. Those that only read are on until the person switches them off, and all others are
/// off. But whoever adds a server wants its tools, so there all are on, and ask.
pub(crate) fn is_on(settings: &Settings, tool: &ServiceTool) -> bool {
    let usual = tool.only_reads || tool.said.is_some();
    settings.tools.get(&tool.id).copied().unwrap_or(usual)
}

impl Runtime {
    fn is_on(&self, tool: &ServiceTool) -> bool {
        is_on(&self.settings, tool)
    }

    fn is_connected(&self, service: &Service) -> bool {
        if let Some(added) = service.added() {
            return added.is_ready();
        }
        self.secrets.as_ref().is_some_and(|it| it.names.contains(&service.key_name()))
    }

    /// What the gate has to know about a command.
    pub(crate) fn access(&self, request: &Request) -> Access {
        let Command::UseService { tool: id, .. } = &request.command else {
            return Access::default();
        };
        let Some((_, tool)) = self.links.find(id) else { return Access::Unknown };
        let is_listed = || {
            let app = self.app(&request.window_id);
            app.is_some_and(|app| app.services().contains(id))
        };
        // The agent has the tools of the person, one by one like an app.
        let is_tool_of_agent = request.ticket.is_some();
        match tool.only_reads {
            _ if !self.is_on(tool) => Access::Off,
            _ if !is_tool_of_agent && !is_listed() => Access::NotListed,
            true => Access::Reads,
            false => Access::Changes,
        }
    }

    /// Whether a tool could be used now, so that nobody is asked in vain.
    pub(crate) fn check_service(&self, command: &Command) -> Result<(), OsError> {
        let Command::UseService { tool: id, arguments } = command else { return Ok(()) };
        let Some((service, tool)) = self.links.find(id) else {
            return Err(OsError::Invalid(format!("there is no tool `{id}`")));
        };
        if self.links.way.is_none() || !self.is_connected(service) || !self.is_on(tool) {
            return Err(OsError::Denied(tr_with(
                "{service} is not connected. The person can do that in the App drawer, under Connections",
                &[("service", &service.name)],
            )));
        }
        if let Some(said) = &tool.said {
            return schema::check_arguments(tool, &said.schema, &fields(arguments));
        }
        // The person sees the names in a question, so nobody may write what they like there.
        let known: Vec<&str> =
            tool.arguments.split(|it: char| !it.is_alphanumeric() && it != '_').collect();
        let is_known = |name: &String| known.contains(&name.as_str());
        if fields(arguments).as_object().is_some_and(|fields| fields.keys().all(is_known)) {
            return Ok(());
        }
        let wanted = if tool.arguments.is_empty() { "nothing" } else { &tool.arguments };
        Err(OsError::Invalid(format!("the `arguments` of `{id}` are: {wanted}")))
    }

    /// The work of a command that uses a tool, for a background thread.
    pub(crate) fn service_work(
        &self,
        command: &Command,
    ) -> Result<impl FnOnce() -> Result<Outcome, OsError> + Send + use<>, OsError> {
        self.check_service(command)?;
        let found = match command {
            Command::UseService { tool, arguments } => {
                self.links.find(tool).map(|found| (found, fields(arguments)))
            }
            _ => None,
        };
        let way = self.links.way.as_ref();
        let (((service, tool), arguments), way) =
            found.zip(way).ok_or_else(|| OsError::Invalid("this is no tool".into()))?;
        let (service, tool, call) = (service.clone(), tool.clone(), way.call.clone());
        Ok(move || {
            let answer = call(&service, &tool, &arguments)?;
            if answer.to_string().len() > MAX_ANSWER {
                let text = format!("the answer of {} is too long. Ask for less", service.name);
                return Err(OsError::Web(text));
            }
            Ok(Outcome {
                msg_type: ANSWERED,
                payload: json!({ "tool": tool.id, "arguments": arguments, "answer": answer }),
                ..Outcome::default()
            })
        })
    }

    /// Somebody gets an answer of a service, which can also be an error in its words.
    pub(crate) fn mark_answer(&mut self, request: &Request, result: &Result<Outcome, OsError>) {
        if let (Command::Mail { .. }, Ok(outcome)) = (&request.command, result) {
            let kept = outcome.payload["answer"]["path"].as_str();
            self.mark_files(kept, &[Source::service("Mail", &outcome.payload.to_string())]);
        }
        let Command::UseService { tool, .. } = &request.command else { return };
        let Some((service, _)) = self.links.find(tool) else { return };
        let (name, id) = (service.name.clone(), service.id.clone());
        let is_added = service.added().is_some();
        let text = match result {
            Ok(outcome) => outcome.payload["answer"].to_string(),
            Err(error) => error.to_string(),
        };
        if is_added && result.is_err() {
            // It may want a new sign-in, or have other tools than before.
            self.read_servers();
            self.note_sign_in(&id);
        }
        let source = [Source::service(&name, &text)];
        match request.run() {
            Some(run) if request.ticket.is_some() => {
                let run = run.to_string();
                self.learn(&run, source.to_vec());
            }
            _ => self.mark_window(&request.window_id, &source),
        }
    }

    /// Whether all of these are from the service of a tool. When the tool only reads there, it tells
    /// nobody anything new.
    pub(crate) fn is_from(&self, tool: &str, sources: &[Source]) -> bool {
        let Some((service, _)) = self.links.find(tool) else { return false };
        let is_same =
            |it: &Source| matches!(it, Source::Service { name, .. } if *name == service.name);
        sources.iter().all(is_same)
    }

    /// The tools that an agent can use now, each in a line.
    pub(crate) fn tools_in_words(&self) -> Vec<String> {
        let services =
            self.links.known.iter().filter(|it| self.links.way.is_some() && self.is_connected(it));
        let tools = services.flat_map(|service| &service.tools).filter(|tool| self.is_on(tool));
        let line = |tool: &ServiceTool| {
            let asks = if tool.only_reads { "" } else { " (the person is asked)" };
            format!("{} {{ {} }}: {}{asks}", tool.id, tool.arguments, tool.about)
        };
        tools.map(line).chain(self.servers_in_words()).collect()
    }

    /// Everything that the settings show. Empty when this SalmOS can't reach any service.
    pub(crate) fn service_infos(&self) -> Vec<ServiceInfo> {
        if self.links.way.is_none() {
            return Vec::new();
        }
        let info = |service: &Service| ServiceInfo {
            is_connected: self.is_connected(service),
            connection: self.links.tries.get(&service.id).cloned().unwrap_or_default().1,
            has_open_page: self.links.pages.get(&service.id).map(|page| page.is_open),
            service: service.clone(),
        };
        self.links.all().map(info).collect()
    }
}

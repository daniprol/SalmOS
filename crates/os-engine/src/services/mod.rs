//! Outside services with an account of the person, such as GitHub: which tools they have switched on,
//! who may use one, and what an answer means for everything after it.
//!
//! [`catalog`] is the fixed list of services and tools, `permissions/services.rs` has the rules, and an
//! adapter does the work, see [`os_core::Services`]. An answer is never the person's own words, because
//! others write issues, mails and invitations. So whoever gets one is marked, see [`crate::origin`].

mod catalog;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::{BTreeMap, BTreeSet};

use os_core::{
    Command, Connection, OsError, Service, ServiceInfo, ServiceTool, Services, SignIn, Source,
    tr_with,
};
use serde_json::{Value, json};

use crate::effects::{Outcome, Request};
use crate::jobs::JobResult;
use crate::permissions::Access;
use crate::question::visible;
use crate::runtime::Runtime;

pub use catalog::catalog;

/// The message with an answer.
pub(crate) const ANSWERED: &str = "service_answered";
/// The longest answer, in bytes. More would make the window slow, and its history large.
const MAX_ANSWER: usize = 1_000_000;

/// What the runtime knows about the services.
pub(crate) struct Links {
    catalog: Vec<Service>,
    /// `None` when this SalmOS can't reach any.
    way: Option<Services>,
    /// The number of the last try and what came of it, by the id of the service.
    tries: BTreeMap<String, (u64, Connection)>,
}

impl Links {
    pub fn new(way: Option<Services>) -> Self {
        Links { catalog: catalog(), way, tries: BTreeMap::new() }
    }

    /// A tool by its id, with its service.
    pub fn find(&self, tool: &str) -> Option<(&Service, &ServiceTool)> {
        self.catalog.iter().find_map(|service| Some((service, service.tool(tool)?)))
    }

    /// A tool in words, such as `GitHub: list issues`, and whether it only reads.
    pub fn words(&self, tool: &str) -> Option<(String, bool)> {
        let (service, tool) = self.find(tool)?;
        let name = tool.name().replace('_', " ");
        Some((format!("{}: {name}", service.name), tool.only_reads))
    }

    fn service(&self, id: &str) -> Result<&Service, OsError> {
        let found = self.catalog.iter().find(|service| service.id == id);
        found.ok_or_else(|| OsError::Invalid(format!("there is no service `{id}`")))
    }
}

impl Runtime {
    /// Tools that only read are on until the person switches them off, and all others are off.
    fn is_on(&self, tool: &ServiceTool) -> bool {
        self.settings.tools.get(&tool.id).copied().unwrap_or(tool.only_reads)
    }

    fn is_connected(&self, service: &Service) -> bool {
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
                "{service} is not connected. The person can do that in Settings, on the page Connections",
                &[("service", &service.name)],
            )));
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
        let text = match result {
            Ok(outcome) => outcome.payload["answer"].to_string(),
            Err(error) => error.to_string(),
        };
        let source = [Source::service(&service.name, &text)];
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
        let services = self
            .links
            .catalog
            .iter()
            .filter(|it| self.links.way.is_some() && self.is_connected(it));
        let tools = services.flat_map(|service| &service.tools).filter(|tool| self.is_on(tool));
        let line = |tool: &ServiceTool| {
            let asks = if tool.only_reads { "" } else { " (the person is asked)" };
            format!("{} {{ {} }}: {}{asks}", tool.id, tool.arguments, tool.about)
        };
        tools.map(line).collect()
    }

    /// Everything that the settings show. Empty when this SalmOS can't reach any service.
    pub(crate) fn service_infos(&self) -> Vec<ServiceInfo> {
        if self.links.way.is_none() {
            return Vec::new();
        }
        let info = |service: &Service| ServiceInfo {
            is_connected: self.is_connected(service),
            connection: self.links.tries.get(&service.id).cloned().unwrap_or_default().1,
            service: service.clone(),
        };
        self.links.catalog.iter().map(info).collect()
    }

    /// `os.sign_in`: opens the page of the service in the person's web browser, or tries their key again.
    pub(crate) fn sign_in(&mut self, id: &str) -> Result<(), OsError> {
        let service = self.links.service(id)?.clone();
        let way = self.links.way.clone();
        let way = way.ok_or_else(|| OsError::Denied("this SalmOS can't reach services".into()))?;
        // The person may have closed the page and wants another one.
        let (id, number) = (id.to_string(), self.next_id());
        self.links.tries.insert(id.clone(), (number, Connection::Trying));
        // The service hears only what the person switched on.
        let on = service.tools.iter().filter(|tool| self.is_on(tool));
        let scopes: BTreeSet<String> = on.map(|tool| tool.scope.clone()).collect();
        let scopes: Vec<String> = scopes.into_iter().filter(|scope| !scope.is_empty()).collect();
        self.jobs.spawn(
            move || match &service.sign_in {
                SignIn::Browser(_) => (way.sign_in)(&service, &scopes),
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

    /// A sign-in or a try is over.
    pub(crate) fn signed_in(&mut self, id: &str, number: u64, result: Result<(), OsError>) {
        self.version += 1;
        let Ok(service) = self.links.service(id).cloned() else { return };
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
        let connection = match result {
            Ok(()) => Connection::Works,
            Err(OsError::Web(why)) => Connection::Failed(why),
            Err(error) => Connection::Failed(error.to_string()),
        };
        self.links.tries.insert(id.into(), (number, connection));
    }

    /// The person entered or removed a key, which may be one of a service.
    pub(crate) fn service_key_kept(&mut self, name: &str, is_there: bool) {
        let service = self.links.catalog.iter().find(|service| service.key_name() == name);
        let Some(service) = service.map(|service| service.id.clone()) else { return };
        self.links.tries.remove(&service);
        if is_there && let Err(error) = self.sign_in(&service) {
            self.show_error("", error.to_string());
        }
    }
}

/// A long list of people is no long text.
fn has_long_text(value: &Value) -> bool {
    const LONG: usize = 80;
    match value {
        Value::String(text) => text.len() > LONG || text.contains('\n'),
        Value::Array(items) => items.iter().any(has_long_text),
        Value::Object(fields) => fields.values().any(has_long_text),
        _ => false,
    }
}

/// In Lua an empty table can also be a list, and nobody has to write arguments when there are none.
fn fields(arguments: &Value) -> Value {
    match arguments {
        Value::Null => json!({}),
        Value::Array(items) if items.is_empty() => json!({}),
        arguments => arguments.clone(),
    }
}

/// The arguments of a tool for the person who decides: each with all of its text, and the lines of a text
/// a little to the right, so that no text can look like another argument.
pub(crate) fn arguments_in_words(arguments: &Value) -> String {
    let Value::Object(fields) = arguments else { return visible(&arguments.to_string()) };
    let line = |(name, value): (&String, &Value)| match value {
        Value::String(text) if text.contains('\n') => {
            let lines: Vec<String> = text.lines().map(|line| format!("    {line}")).collect();
            format!("{name}:\n{}", lines.join("\n"))
        }
        Value::String(text) => format!("{name}: {text}"),
        value => format!("{name}: {value}"),
    };
    // The long texts come last, so that nobody has to scroll to see where they go.
    let (long, short): (Vec<_>, Vec<_>) =
        fields.iter().partition(|(_, value)| has_long_text(value));
    visible(&short.into_iter().chain(long).map(line).collect::<Vec<_>>().join("\n"))
}

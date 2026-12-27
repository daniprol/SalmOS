//! One question for everything that an app reads at a service, with the list of it, as services themselves ask
//! when somebody signs in with them.
//!
//! A yes counts for the tools in the list and no others: when the app wants to read something new, or the
//! person switches something on, SalmOS asks again. What changes something at the service is never in the list.
//!
//! A yes for always is in the first lines of the app in the drawer, see [`crate::drawer::Head`]. It counts
//! only while the window has exactly that app.

use os_core::{Command, Message, OsError, SavedApp, Source, tr_with};

use crate::apps::app_words::for_people;
use crate::drawer::read;
use crate::effects::Request;
use crate::runtime::Runtime;

/// What an app would read at a service.
pub(crate) struct Reading {
    pub service: String,
    /// Their ids.
    pub tools: Vec<String>,
    /// Each tool in words, one in a line.
    pub list: String,
    /// The app in the drawer that a yes for always is about.
    pub app: Option<String>,
}

impl Runtime {
    /// Everything that the app of a request may read at the service that the request is about.
    pub(crate) fn reading(&self, request: &Request) -> Option<Reading> {
        let Command::UseService { tool, .. } = &request.command else { return None };
        let (service, _) = self.links.find(tool)?;
        let listed = self.app(&request.window_id)?.services();
        let is_asked = |id: &String| listed.contains(id);
        let tools = service.tools.iter();
        let tools: Vec<_> = tools
            .filter(|tool| tool.only_reads && is_asked(&tool.id) && self.is_on(tool))
            .collect();
        let line = |about: &str| format!("• {}", for_people(about));
        let list: Vec<String> = tools.iter().map(|tool| line(&tool.about)).collect();
        Some(Reading {
            service: service.name.clone(),
            tools: tools.iter().map(|tool| tool.id.clone()).collect(),
            list: list.join("\n"),
            app: self.app_that_reads(request, tool).map(|app| app.info.id.clone()),
        })
    }

    /// Whether the person said yes for always to this app and tool.
    pub(crate) fn may_always_read(&self, request: &Request) -> bool {
        let Command::UseService { tool, .. } = &request.command else { return false };
        self.app_that_reads(request, tool).is_some_and(|app| app.agreed.contains(tool))
    }

    /// The app in the drawer that a window has without any change. `None` when there is something in the window
    /// that is neither from the app itself nor from the services that the person lets it read: they agreed
    /// without that.
    fn app_that_reads(&self, request: &Request, tool: &String) -> Option<&SavedApp> {
        let window = self.windows.get(&request.window_id)?;
        let id = self.saved_as(window.source.as_ref()?, window)?;
        let app = self.drawer.apps().find(|app| app.info.id == id)?;
        let own = self.marks.of_app(id);
        let tools = || app.agreed.iter().chain([tool]);
        let is_expected = |source: &Source| {
            own.contains(source)
                || tools().any(|tool| self.is_from(tool, std::slice::from_ref(source)))
        };
        self.foreign_in(&request.window_id).iter().all(is_expected).then_some(app)
    }

    /// Lets an app in the drawer read all of this from now on, because the person said so.
    pub(crate) fn let_read(
        &mut self,
        message: &Message,
        app: &str,
        reading: &Reading,
    ) -> Result<(), OsError> {
        let saved = self.drawer.apps().find(|it| it.info.id == app);
        let title = saved.map(|it| it.info.title.clone());
        let title = title.ok_or_else(|| OsError::UnknownApp(app.into()))?;
        let (mut head, code) = self.drawer.text(app).map(read).unwrap_or_default();
        head.agreed.retain(|tool| !reading.tools.contains(tool));
        head.agreed.extend(reading.tools.iter().cloned());
        let new = head.above(code);
        let names: [(&str, &dyn std::fmt::Display); 2] =
            [("title", &title), ("service", &reading.service)];
        let label = tr_with("{title} may read your data at {service}", &names);
        self.put_in_drawer(message, app, Some(new), label)
    }
}

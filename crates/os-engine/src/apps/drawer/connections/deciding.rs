//! What the person decides on the page of a connection: to connect it, to remove it, and what its tools may do.

use os_core::{Command, tr};
use serde_json::{Value, json};

use super::Page;
use super::tools::May;
use crate::apps::drawer::Drawer;
use crate::apps::widgets::{change_setting, forget_secret, send};
use crate::services::well_known;

impl Drawer {
    /// The person wants what is on the page. A program is only added by that, and starts after another click, when its
    /// whole command is there.
    pub fn connect(&self) -> Vec<Command> {
        let config = match &self.model.connections.page {
            Page::One(id) => well_known::named(id).map(well_known::WellKnown::config),
            Page::Found(index) => self.found_server(*index).map(|server| server.config.clone()),
            Page::All | Page::Add => None,
        };
        let add = |config| send("os.add_server", json!({ "config": config, "connect": true }));
        config.map(add).into_iter().collect()
    }

    pub fn remove_connection(&mut self) -> Vec<Command> {
        let Some(info) = self.open_connection() else { return Vec::new() };
        let id = info.service.id.clone();
        let (remove, news) = match info.service.added() {
            Some(_) => (
                send("os.remove_server", json!({ "service": &id })),
                tr("Removed. Undo brings it back, without its keys"),
            ),
            None => (
                forget_secret(&info.service.key_name()),
                tr("Removed. To use it again, connect it again"),
            ),
        };
        self.model.connections.go(Page::All);
        self.model.connections.removed = Some((id, false));
        self.model.news = news.into();
        vec![remove]
    }

    /// The person chose what the open tool may do.
    pub fn let_tool(&self, index: usize) -> Vec<Command> {
        let info = self.open_connection();
        let tool = info.and_then(|info| self.chosen_tool(info));
        let chosen = tool.and_then(|tool| Some((tool, *May::choices(tool).get(index)?)));
        self.decide(chosen)
    }

    pub fn decide<'a>(
        &self,
        tools: impl IntoIterator<Item = (&'a os_core::ServiceTool, May)>,
    ) -> Vec<Command> {
        let settings = &self.system.settings;
        let (mut on, mut read) = (settings.tools.clone(), settings.tools_that_read.clone());
        for (tool, may) in tools {
            on.insert(tool.id.clone(), may != May::Off);
            match &tool.said {
                Some(said) if may == May::Run => read.insert(tool.id.clone(), said.version.clone()),
                _ => read.remove(&tool.id),
            };
        }
        let change =
            |key: &str, old: Value, new: Value| (old != new).then(|| change_setting(key, new));
        let changes = [
            change("tools", json!(settings.tools), json!(on)),
            change("tools_that_read", json!(settings.tools_that_read), json!(read)),
        ];
        changes.into_iter().flatten().collect()
    }
}

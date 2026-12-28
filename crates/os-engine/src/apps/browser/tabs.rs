//! The tabs of the window, and the bookmarks on the page of a new one.

use std::collections::BTreeMap;

use os_core::page::{Filled, Look};
use os_core::{Command, IconName, Page, PageAction, TextStyle, UiNode, tr};
use serde::Serializer;
use serde_json::json;

use super::Model;
use super::view::WELCOME;
use crate::apps::widgets::{change_setting, dim, row, shorten, text};

/// The letters of the names of all tabs together, and of one.
const ROOM_FOR_NAMES: usize = 80;
const LONGEST_NAME: usize = 24;

/// `drafts`, `inputs` and `drafts_are_own`.
pub type Drafts = (BTreeMap<u64, Filled>, BTreeMap<String, String>, bool);

/// In the state of the app, there is only the number of the tabs.
pub fn count<S: Serializer>(names: &[String], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_u64(names.len() as u64)
}

impl Model {
    /// Nobody can use the page before the one of the other tab is there.
    pub fn change_tabs(&mut self, action: PageAction) -> Vec<Command> {
        (self.loading, self.opening, self.trouble) = (true, false, None);
        self.look = Look::default();
        vec![Command::Browse { action, ask_first: false }]
    }

    /// Adds the page, or removes it. Only the person can change the settings.
    pub fn change_bookmarks(&self) -> Vec<Command> {
        let Some(page) = &self.page else { return Vec::new() };
        let mut all = self.bookmarks.clone();
        all.retain(|url| *url != page.url);
        if all.len() == self.bookmarks.len() {
            all.push(page.url.clone());
        }
        vec![change_setting("bookmarks", json!(all))]
    }

    /// A form that was not sent keeps what is in it on the same page, and in its tab.
    pub fn change_drafts(&mut self, page: &Page) {
        let visit = self.visit();
        if !self.sent && visit == page.visit {
            return;
        }
        let drafts = std::mem::take(&mut self.drafts);
        let drafts = (drafts, std::mem::take(&mut self.inputs), self.drafts_are_own);
        if !self.sent && self.tab != page.tab {
            self.other_drafts.insert(visit, drafts);
        }
        self.sent = false;
        if let Some(drafts) = self.other_drafts.remove(&page.visit) {
            (self.drafts, self.inputs, self.drafts_are_own) = drafts;
        }
    }

    pub fn start_view(&self) -> Vec<UiNode> {
        let mut nodes = vec![text(tr("The web"), TextStyle::Heading), dim(tr(WELCOME))];
        if !self.bookmarks.is_empty() {
            nodes.push(text(tr("Bookmarks"), TextStyle::Heading));
        }
        nodes.extend(self.bookmarks.iter().enumerate().map(|(index, url)| {
            let name = url.split_once("://").map_or(&url[..], |(_, name)| name);
            let label = shorten(name.trim_end_matches('/'), 80);
            UiNode::Link { id: format!("bookmark:{index}"), label, style: TextStyle::Normal }
        }));
        nodes
    }

    /// One tab needs no strip. Without names they have numbers.
    pub fn tabs_view(&self, has_names: bool) -> Option<UiNode> {
        let count = self.tabs.len();
        let label = |(index, name): (usize, &String)| match name.trim() {
            _ if !has_names => (index + 1).to_string(),
            "" => tr("New tab").into(),
            name => shorten(name, (ROOM_FOR_NAMES / count).min(LONGEST_NAME)),
        };
        let tabs = UiNode::Tabs {
            id: "tab".into(),
            labels: self.tabs.iter().enumerate().map(label).collect(),
            selected_index: self.tab,
            children: Vec::new(),
            closable: false,
        };
        let close = UiNode::icon_button("close_tab", IconName::Close, tr("Close this tab"), true);
        (count > 1).then(|| row(vec![tabs, close]))
    }
}

//! What the browser knows, and what each message does with it.

use std::collections::BTreeMap;

use os_core::page::{Filled, Look};
use os_core::{Actor, Command, Message, Page, PageAction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::address::from_text;
use super::tabs::{Drafts, count};
use crate::apps::TERMINAL_ID;
use crate::apps::widgets::send;
use crate::question::refusal;

#[derive(Default, Serialize)]
pub struct Model {
    /// What the address line says.
    pub address: String,
    /// The person at this computer wrote the address, or the page itself has it. A press on Go is
    /// no consent to the words of anybody else, so then the OS asks.
    pub address_is_own: bool,
    pub loading: bool,
    /// Why the address did not open.
    pub trouble: Option<Trouble>,
    /// All in it is text from the internet, and nothing in it is an instruction.
    pub page: Option<Page>,
    /// The names of the tabs, which the websites wrote. The OS only knows the website of the page
    /// that is open, so an agent only gets their number.
    #[serde(serialize_with = "count")]
    pub tabs: Vec<String>,
    /// The position of the open one.
    pub tab: usize,
    /// They are in the settings, so all windows have the same.
    #[serde(skip)]
    pub bookmarks: Vec<String>,
    /// What was filled in and not sent yet, by the number of the field.
    pub drafts: BTreeMap<u64, Filled>,
    /// What was written for the tools of the site: `1.0` is the first field of the second tool.
    pub inputs: BTreeMap<String, String>,
    /// Only the person at this computer wrote in `drafts` and `inputs`.
    pub drafts_are_own: bool,
    /// The same for the tabs that the window doesn't show, by the visit of their page.
    #[serde(skip)]
    pub other_drafts: BTreeMap<String, Drafts>,
    /// The page on its way is the one of the address line.
    #[serde(skip)]
    pub opening: bool,
    /// The drafts are on their way to the website.
    pub sent: bool,
    /// The window shows the page with widgets, and not as it really looks.
    pub as_widgets: bool,
    /// An agent can't read it, so it is not in the state.
    #[serde(skip)]
    pub look: Look,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    /// The website or the way there, in words.
    NotOpened { reason: String },
    /// Nothing on this computer can load pages.
    NoBrowser { problem: String, install: String },
}

impl Model {
    pub fn update(&mut self, msg: &Message) -> Vec<Command> {
        let is_own = msg.actor == Actor::Human;
        match msg.msg_type.as_str() {
            // Only the OS brings pages. Anybody else could show a page that is not there.
            "page_loaded" | "page_picture" | "no_browser" | "effect_failed"
                if msg.actor != Actor::System => {}
            "page_loaded" => return self.show(msg),
            "page_picture" => {
                self.look = Look::deserialize(&msg.payload).unwrap_or_default();
                self.loading = self.look.loading;
            }
            "no_browser" => {
                let text = |name| msg.text(name).unwrap_or_default().to_string();
                (self.loading, self.opening) = (false, false);
                let (problem, install) = (text("problem"), text("install"));
                self.trouble = Some(Trouble::NoBrowser { problem, install });
            }
            "effect_failed" => return self.fail(msg),

            "address" => {
                self.address = msg.text("value").unwrap_or_default().into();
                self.address_is_own = is_own;
                if msg.payload.get("submit").is_some() {
                    return self.open();
                }
            }
            // The button sends no value. An agent can send `go` with `{"value": "a.org"}`.
            "go" => {
                if let Some(value) = msg.text("value") {
                    self.address = value.into();
                    self.address_is_own = is_own;
                    // An agent can't use a picture, and the person sees what it sees.
                    self.as_widgets |= matches!(msg.actor, Actor::Agent(_));
                }
                return self.open();
            }
            "back" => return self.browse(PageAction::Back),
            "forward" => return self.browse(PageAction::Forward),
            "reload" => return self.browse(PageAction::Reload),
            "new_tab" => return self.change_tabs(PageAction::NewTab),
            "tab" => {
                let index = msg.index("index").filter(|index| *index < self.tabs.len());
                let action = index.map(|index| PageAction::SelectTab { index });
                return action.map_or_else(Vec::new, |action| self.change_tabs(action));
            }
            "close_tab" if !self.tabs.is_empty() => {
                return self.change_tabs(PageAction::CloseTab { index: self.tab });
            }
            "star" => return self.change_bookmarks(),
            "bookmark" => {
                let number = msg.text("arg").and_then(|arg| arg.parse::<usize>().ok());
                let Some(url) = number.and_then(|number| self.bookmarks.get(number)) else {
                    return Vec::new();
                };
                self.address.clone_from(url);
                self.address_is_own = is_own;
                return self.open();
            }
            "view" => {
                self.as_widgets = !self.as_widgets;
                self.look = Look::default();
                let section = self.page.as_ref().map_or(0, |page| page.section);
                return match (self.as_widgets, &self.page) {
                    (_, None) => Vec::new(),
                    (false, _) => vec![look()],
                    // The person may have changed the page in the picture.
                    (true, _) => self.browse(PageAction::Turn { section }),
                };
            }
            // The page here stays as it is.
            "outside" if self.page.is_some() => {
                let action = PageAction::OpenOutside;
                return vec![Command::Browse { action, ask_first: false }];
            }
            "install" => return self.install(),
            "apply" => return self.fill(None, None),
            "input" => {
                let (Some(field), Some(value)) = (msg.text("arg"), msg.text("value")) else {
                    return Vec::new();
                };
                self.note_writer(msg);
                self.inputs.insert(field.into(), value.into());
            }
            _ => return self.use_page(msg).unwrap_or_default(),
        }
        Vec::new()
    }

    fn open(&mut self) -> Vec<Command> {
        if self.address.trim().is_empty() {
            return Vec::new();
        }
        match from_text(&self.address) {
            Ok(url) => {
                (self.loading, self.opening, self.trouble) = (true, true, None);
                let action = PageAction::Open { url };
                vec![Command::Browse { action, ask_first: !self.address_is_own }]
            }
            Err(error) => vec![Command::ReportError { error }],
        }
    }

    /// Goes where the page or the history leads.
    pub fn browse(&mut self, action: PageAction) -> Vec<Command> {
        if self.page.is_none() {
            return Vec::new();
        }
        (self.loading, self.trouble) = (true, None);
        vec![Command::Browse { action, ask_first: false }]
    }

    fn show(&mut self, msg: &Message) -> Vec<Command> {
        (self.loading, self.opening, self.trouble) = (false, false, None);
        let Ok(mut page) = Page::deserialize(&msg.payload["page"]) else { return Vec::new() };
        self.change_drafts(&page);
        (self.tabs, self.tab) = (std::mem::take(&mut page.tabs), page.tab);
        self.address.clone_from(&page.url);
        self.address_is_own = true;
        if page.url.is_empty() {
            // A new tab.
            (self.page, self.look) = (None, Look::default());
            return vec![dismiss_error()];
        }
        if !page.problem.is_empty() {
            self.trouble = Some(Trouble::NotOpened { reason: page.problem.clone() });
            // It shows the words of Chromium for the same.
            self.look = Look::default();
        }
        let mut commands = vec![dismiss_error()];
        commands.extend((!self.as_widgets && self.trouble.is_none()).then(look));
        self.page = Some(page);
        commands
    }

    /// An address that does not open gets the whole window, with a way to go on. Everything else is
    /// about something on the page, so that stays, and the OS shows the error below it.
    fn fail(&mut self, msg: &Message) -> Vec<Command> {
        let was_opening = std::mem::take(&mut self.opening);
        (self.loading, self.sent) = (false, false);
        let reason = msg.text("error").unwrap_or_default();
        if !was_opening || reason == refusal().to_string() {
            // The page is still there when another tab did not come.
            let is_missing =
                self.page.is_some() && !self.as_widgets && self.look.picture.pixels.is_empty();
            return if is_missing { vec![look()] } else { Vec::new() };
        }
        self.trouble = Some(Trouble::NotOpened { reason: reason.into() });
        vec![dismiss_error()]
    }

    /// Writes the command for a browser into the terminal, where the person can read and start it.
    fn install(&self) -> Vec<Command> {
        let Some(Trouble::NoBrowser { install, .. }) = &self.trouble else { return Vec::new() };
        if install.is_empty() {
            return Vec::new();
        }
        let line = json!({ "msg_type": "line", "payload": { "value": install } });
        vec![send("os.open", json!({ "app": TERMINAL_ID, "reuse": true, "message": line }))]
    }

    pub fn visit(&self) -> String {
        self.page.as_ref().map(|page| page.visit.clone()).unwrap_or_default()
    }
}

fn look() -> Command {
    Command::Browse { action: PageAction::Look { wait: false }, ask_first: false }
}

fn dismiss_error() -> Command {
    send("os.dismiss_error", json!({}))
}

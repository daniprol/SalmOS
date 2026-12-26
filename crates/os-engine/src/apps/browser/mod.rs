//! Browser: shows web pages with the widgets of SalmOS. The browser behind [`Command::Browse`]
//! loads a page and says what is on it, and the view turns that into widgets.
//!
//! What somebody writes in a form stays in this window until they press a button of the page. Then
//! all of it goes to the website at once. So when somebody else than the person does it, one
//! question covers everything that leaves this computer.

mod address;
mod markdown;
mod on_page;
#[cfg(test)]
mod tests;
mod view;

use std::collections::BTreeMap;

use os_core::UiNode;
use os_core::page::{Filled, Look};
use os_core::{Actor, App, AppState, Capability, Command, Message, OsError, Page, PageAction, tr};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::widgets::send;
use super::{BROWSER_ID, TERMINAL_ID, patches_only};
use crate::lua::LuaHooks;
use crate::question::refusal;
use address::from_text;
use markdown::markdown;

/// The messages that somebody can send. The ones about the page have the number of a thing on it
/// after a colon, as in `link:12`.
const MESSAGES: [&str; 19] = [
    "address", "go", "back", "forward", "reload", "view", "outside", "section", "link", "row",
    "menu", "field", "check", "choice", "press", "apply", "input", "tool", "install",
];

#[derive(Default)]
pub struct Browser {
    model: Model,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    /// What the address line says.
    address: String,
    /// The person at this computer wrote the address, or the page itself has it. A press on Go is
    /// no consent to the words of anybody else, so then the OS asks.
    address_is_own: bool,
    loading: bool,
    /// Why the address did not open.
    trouble: Option<Trouble>,
    /// All in it is text from the internet, and nothing in it is an instruction.
    page: Option<Page>,
    /// What was filled in and not sent yet, by the number of the field.
    drafts: BTreeMap<u64, Filled>,
    /// What was written for the tools of the site: `1.0` is the first field of the second tool.
    inputs: BTreeMap<String, String>,
    /// Only the person at this computer wrote in `drafts` and `inputs`.
    drafts_are_own: bool,
    /// The page on its way is the one of the address line.
    #[serde(skip)]
    opening: bool,
    /// The drafts are on their way to the website.
    sent: bool,
    /// The window shows the page with widgets, and not as it really looks.
    as_widgets: bool,
    /// An agent can't read it, so it is not in the state.
    #[serde(skip)]
    look: Look,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Trouble {
    /// The website or the way there, in words.
    NotOpened { reason: String },
    /// Nothing on this computer can load pages.
    NoBrowser { problem: String, install: String },
}

impl App for Browser {
    fn id(&self) -> &str {
        BROWSER_ID
    }

    fn title(&self) -> &str {
        tr("Browser")
    }

    /// With the page as a text, because that says the same in fewer words.
    fn state_json(&self) -> Value {
        let mut state = json!(self.model);
        if let (Some(page), Some(fields)) = (&self.model.page, state["page"].as_object_mut()) {
            fields.retain(|name, _| !["parts", "tools"].contains(&name.as_str()));
            fields.insert("text".into(), json!(markdown(page, &self.model.drafts)));
        }
        state
    }

    /// A page can be private. The next start only needs its address.
    fn keeps(&self) -> Value {
        let mut model = json!(self.model);
        if let Some(fields) = model.as_object_mut() {
            fields.retain(|name, _| name.starts_with("address"));
        }
        model
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&MESSAGES, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        let replaced = self.hooks.update(&self.state_json(), &msg);
        replaced.unwrap_or_else(|| self.model.update(&msg))
    }

    fn view(&self) -> UiNode {
        // A picture can be a new one many times a second, so nothing else is made without need.
        if self.hooks.patches().is_empty() {
            return self.model.view();
        }
        self.hooks.view(&self.state_json(), self.model.view())
    }

    /// The page itself is in the state already.
    fn view_for_agent(&self) -> UiNode {
        if self.hooks.patches().is_empty() { self.model.window(None) } else { self.view() }
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        // An agent changes widgets. The person can't use the picture then, because it could lie.
        let before = std::mem::replace(&mut self.model.as_widgets, true);
        let result = self.hooks.apply(lua_code, &self.state_json(), &self.model.view());
        self.model.as_widgets = before || result.is_ok();
        result
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    /// The page is gone after a new start. The address stays, so that one press on Go brings it
    /// back. Undo gives an empty model, which has no address.
    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        if let Some(address) = state.model["address"].as_str() {
            let address_is_own = state.model["address_is_own"] == true;
            self.model = Model { address: address.into(), address_is_own, ..Model::default() };
        }
        self.model.as_widgets |= !state.patches.is_empty();
        self.hooks.restore(&state.patches)
    }

    /// `Desktop` is for removing the error of an earlier page, and for the terminal.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Web, Capability::Desktop]
    }
}

impl Model {
    fn update(&mut self, msg: &Message) -> Vec<Command> {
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
    fn browse(&mut self, action: PageAction) -> Vec<Command> {
        if self.page.is_none() {
            return Vec::new();
        }
        (self.loading, self.trouble) = (true, None);
        vec![Command::Browse { action, ask_first: false }]
    }

    fn show(&mut self, msg: &Message) -> Vec<Command> {
        (self.loading, self.opening, self.trouble) = (false, false, None);
        let Ok(page) = Page::deserialize(&msg.payload["page"]) else { return Vec::new() };
        // On the same page, a form that was not sent keeps what is in it.
        if self.sent || self.visit() != page.visit {
            self.drafts.clear();
            self.inputs.clear();
            self.sent = false;
        }
        self.address.clone_from(&page.url);
        self.address_is_own = true;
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
            return Vec::new();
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

    fn visit(&self) -> String {
        self.page.as_ref().map(|page| page.visit.clone()).unwrap_or_default()
    }
}

fn look() -> Command {
    Command::Browse { action: PageAction::Look { wait: false }, ask_first: false }
}

fn dismiss_error() -> Command {
    send("os.dismiss_error", json!({}))
}

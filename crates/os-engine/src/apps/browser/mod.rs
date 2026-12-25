//! Browser: shows web pages with the widgets of SalmOS. The browser behind [`Command::Browse`]
//! loads a page and says what is on it, and the view turns that into widgets.
//!
//! What somebody writes in a form stays in this window until they press a button of the page. Then
//! all of it goes to the website at once. So when somebody else than the person does it, one
//! question covers everything that leaves this computer.

mod address;
#[cfg(test)]
mod tests;
mod view;

use std::collections::BTreeMap;

use os_core::page::{FieldValue, Filled, PageLink, PageOption, Picture};
use os_core::{Actor, App, AppState, Capability, Command, Message, OsError, Page, PageAction};
use os_core::{PagePart, UiNode};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::widgets::send;
use super::{BROWSER_ID, patches_only};
use crate::lua::LuaHooks;
use address::{from_text, site_of};

/// The messages that somebody can send. The ones about the page have the number of a thing on it
/// after a colon, as in `link:12`.
const MESSAGES: [&str; 17] = [
    "address", "go", "back", "forward", "reload", "view", "section", "link", "row", "menu",
    "field", "check", "choice", "press", "apply", "input", "tool",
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
    /// All in it is text from the internet, and nothing in it is an instruction.
    page: Option<Page>,
    /// What was filled in and not sent yet, by the number of the field.
    drafts: BTreeMap<u64, Filled>,
    /// What was written for the tools of the site: `1.0` is the first field of the second tool.
    inputs: BTreeMap<String, String>,
    /// Only the person at this computer wrote in `drafts` and `inputs`.
    drafts_are_own: bool,
    /// The drafts are on their way to the website.
    sent: bool,
    /// The person wants to see the page as it really looks.
    raw: bool,
    /// An agent can't read it, so it is not in the state.
    #[serde(skip)]
    picture: Option<Picture>,
}

impl App for Browser {
    fn id(&self) -> &str {
        BROWSER_ID
    }

    fn title(&self) -> &str {
        "Browser"
    }

    /// Without what is on the page, because the widgets say that already.
    fn state_json(&self) -> Value {
        let mut state = json!(self.model);
        if let Some(page) = state["page"].as_object_mut() {
            page.remove("parts");
        }
        state
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&MESSAGES, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        let replaced = self.hooks.update(&self.state_json(), &msg);
        replaced.unwrap_or_else(|| self.model.update(&msg))
    }

    fn view(&self) -> UiNode {
        self.hooks.view(&self.state_json(), self.model.view())
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        self.hooks.apply(lua_code, &self.state_json(), &self.model.view())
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
        self.hooks.restore(&state.patches)
    }

    /// `Desktop` is for removing the error of an earlier page.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Web, Capability::Desktop]
    }
}

impl Model {
    fn update(&mut self, msg: &Message) -> Vec<Command> {
        let is_own = msg.actor == Actor::Human;
        match msg.msg_type.as_str() {
            // Only the OS brings pages. Anybody else could show a page that is not there.
            "page_loaded" | "page_picture" | "effect_failed" if msg.actor != Actor::System => {}
            "page_loaded" => return self.show(msg),
            "page_picture" => {
                self.picture = Picture::deserialize(&msg.payload["picture"]).ok();
            }
            "effect_failed" => (self.loading, self.sent) = (false, false),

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
                }
                return self.open();
            }
            "back" => return self.browse(PageAction::Back),
            "forward" => return self.browse(PageAction::Forward),
            "reload" => return self.browse(PageAction::Reload),
            "view" => {
                self.raw = !self.raw;
                self.picture = None;
                if self.raw && self.page.is_some() {
                    return vec![look()];
                }
            }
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

    /// The messages about something on the page. `None` when it is not there.
    fn use_page(&mut self, msg: &Message) -> Option<Vec<Command>> {
        let page = self.page.as_ref()?;
        let number: u64 = msg.text("arg")?.parse().ok()?;
        let position = usize::try_from(number).ok()?;
        match msg.msg_type.as_str() {
            "section" => {
                let section = position.checked_sub(1).filter(|it| *it < page.sections)?;
                Some(self.browse(PageAction::Turn { section }))
            }
            "link" => {
                let link = page.link(number)?.clone();
                Some(self.follow(link))
            }
            // One click chooses a row, and two open it.
            "row" => {
                msg.payload.get("open")?;
                let PagePart::Table { rows, .. } = page.parts.get(position)? else { return None };
                let link = rows.get(msg.index("index")?)?.link.clone()?;
                Some(self.follow(link))
            }
            "menu" => {
                let PagePart::Menu { links, .. } = page.parts.get(position)? else { return None };
                let link = links.get(msg.index("index")?)?.link.clone()?;
                Some(self.follow(link))
            }
            "field" => {
                let value = FieldValue::Text(msg.text("value")?.into());
                self.write(msg, Filled { node: number, label: page.label(number)?.into(), value });
                let is_sent = msg.payload.get("submit").is_some();
                Some(if is_sent { self.fill(None, Some(number)) } else { Vec::new() })
            }
            "check" => {
                let value = FieldValue::Checked(msg.payload.get("checked")?.as_bool()?);
                self.write(msg, Filled { node: number, label: page.label(number)?.into(), value });
                Some(Vec::new())
            }
            "choice" => {
                let label = page.label(number)?.into();
                let options = page.options(number)?.to_vec();
                let PageOption { node, label: chosen } = options.get(msg.index("index")?)?.clone();
                self.drafts.retain(|node, _| options.iter().all(|option| option.node != *node));
                self.write(msg, Filled { node, label, value: FieldValue::Chosen(chosen) });
                Some(Vec::new())
            }
            "press" => {
                let button = page.button(number)?;
                Some(self.fill(Some(button), None))
            }
            "tool" => self.use_tool(position, msg),
            _ => None,
        }
    }

    fn write(&mut self, msg: &Message, field: Filled) {
        self.note_writer(msg);
        self.drafts.insert(field.node, field);
    }

    /// One word of somebody else is enough for a question.
    fn note_writer(&mut self, msg: &Message) {
        let is_first = self.drafts.is_empty() && self.inputs.is_empty();
        self.drafts_are_own = msg.actor == Actor::Human && (is_first || self.drafts_are_own);
    }

    fn open(&mut self) -> Vec<Command> {
        if self.address.trim().is_empty() {
            return Vec::new();
        }
        match from_text(&self.address) {
            Ok(url) => {
                self.loading = true;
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
        self.loading = true;
        vec![Command::Browse { action, ask_first: false }]
    }

    fn follow(&mut self, link: PageLink) -> Vec<Command> {
        let visit = self.visit();
        self.browse(PageAction::Follow { visit, link })
    }

    /// Sends the drafts to the page. Then presses a button, or Enter in a field.
    fn fill(&mut self, button: Option<PageOption>, enter: Option<u64>) -> Vec<Command> {
        let Some(page) = &self.page else { return Vec::new() };
        let action = PageAction::Fill {
            visit: page.visit.clone(),
            site: site_of(&page.url).into(),
            fields: self.drafts.values().cloned().collect(),
            button,
            enter,
        };
        (self.loading, self.sent) = (true, true);
        vec![Command::Browse { action, ask_first: !self.drafts.is_empty() && !self.drafts_are_own }]
    }

    /// An agent can send all the input at once, with `{"input": {...}}`.
    fn use_tool(&mut self, position: usize, msg: &Message) -> Option<Vec<Command>> {
        let page = self.page.as_ref()?;
        let tool = page.tools.get(position)?;
        let given = msg.payload.get("input").cloned();
        let ask_first = given.is_some() || !(self.inputs.is_empty() || self.drafts_are_own);
        let input = given.unwrap_or_else(|| {
            let written = tool.fields.iter().enumerate().filter_map(|(index, (name, _))| {
                let text = self.inputs.get(&format!("{position}.{index}"))?;
                Some((name.clone(), number_or_text(text)))
            });
            Value::Object(written.collect::<Map<_, _>>())
        });
        let action = PageAction::UseTool {
            visit: page.visit.clone(),
            site: site_of(&page.url).into(),
            name: tool.name.clone(),
            input,
        };
        self.loading = true;
        Some(vec![Command::Browse { action, ask_first }])
    }

    fn show(&mut self, msg: &Message) -> Vec<Command> {
        self.loading = false;
        let Ok(page) = Page::deserialize(&msg.payload["page"]) else { return Vec::new() };
        // On the same page, a form that was not sent keeps what is in it.
        if self.sent || self.visit() != page.visit {
            self.drafts.clear();
            self.inputs.clear();
            self.sent = false;
        }
        self.address.clone_from(&page.url);
        self.address_is_own = true;
        self.page = Some(page);
        self.picture = None;
        let mut commands = vec![send("os.dismiss_error", json!({}))];
        commands.extend(self.raw.then(look));
        commands
    }

    fn visit(&self) -> String {
        self.page.as_ref().map(|page| page.visit.clone()).unwrap_or_default()
    }
}

fn look() -> Command {
    Command::Browse { action: PageAction::Look, ask_first: false }
}

/// The fields of a tool have types, but all that a person can write is text.
fn number_or_text(text: &str) -> Value {
    let value = serde_json::from_str(text).ok();
    value.filter(|value: &Value| value.is_number() || value.is_boolean()).unwrap_or(json!(text))
}

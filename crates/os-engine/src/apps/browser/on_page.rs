//! What somebody does with the widgets of a page: follows links, fills in forms, uses tools.

use os_core::page::{FieldValue, Filled, PageLink, PageOption, Words};
use os_core::{Actor, Command, Message, PageAction, PagePart};
use serde_json::{Map, Value, json};

use super::Model;
use super::address::site_of;

impl Model {
    /// The messages about something on the page. `None` when it is not there.
    pub fn use_page(&mut self, msg: &Message) -> Option<Vec<Command>> {
        let page = self.page.as_ref()?;
        let number: u64 = msg.text("arg")?.parse().ok()?;
        let position = usize::try_from(number).ok()?;
        match msg.msg_type.as_str() {
            "section" => {
                let section = position.checked_sub(1).filter(|it| *it < page.sections)?;
                Some(self.browse(PageAction::Turn { section }))
            }
            "link" => {
                if let Some(link) = page.row_link(number).cloned() {
                    return Some(self.follow(link));
                }
                let words = page.link(number)?.clone();
                self.click(words)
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
                let words = links.get(msg.index("index")?)?.clone();
                self.click(words)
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
    pub fn note_writer(&mut self, msg: &Message) {
        let is_first = self.drafts.is_empty() && self.inputs.is_empty();
        self.drafts_are_own = msg.actor == Actor::Human && (is_first || self.drafts_are_own);
    }

    /// A link that only runs a script can do what a button does, so it has the rules of one.
    fn click(&mut self, words: Words) -> Option<Vec<Command>> {
        let link = words.link?;
        if link.url.is_empty() {
            return Some(self.fill(Some(PageOption { node: link.node, label: words.text }), None));
        }
        Some(self.follow(link))
    }

    fn follow(&mut self, link: PageLink) -> Vec<Command> {
        let visit = self.visit();
        self.browse(PageAction::Follow { visit, link, click: false })
    }

    /// Sends the drafts to the page. Then presses a button, or Enter in a field.
    pub fn fill(&mut self, button: Option<PageOption>, enter: Option<u64>) -> Vec<Command> {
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
}

/// The fields of a tool have types, but all that a person can write is text.
fn number_or_text(text: &str) -> Value {
    let value = serde_json::from_str(text).ok();
    value.filter(|value: &Value| value.is_number() || value.is_boolean()).unwrap_or(json!(text))
}

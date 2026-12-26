//! Web pages that an agent reads by itself, in the background. The windows of the person stay as they
//! are, and such a page has no cookies of theirs.
//!
//! Each run has one page at a time. The same rules as in the app Browser decide what the person is asked
//! about: a new address, but not where the links of a page lead.

use std::collections::BTreeMap;

use os_core::{Command, Page, PageAction, ToolCall, ToolResult};
use serde_json::{Value, json};

use super::tools::Ran;
use crate::apps::browser::{from_text, markdown};
use crate::runtime::Runtime;

/// The browser knows the page of a run by this name. No window has a colon in its id.
pub(crate) fn page_of_run(run: &str) -> String {
    format!("run:{run}")
}

impl Runtime {
    pub(super) fn read_page(
        &mut self,
        id: &str,
        window_id: &str,
        call: &ToolCall,
    ) -> Result<Ran, String> {
        let page = self.harness.task(id).and_then(|task| task.page.as_ref());
        let action = match call {
            ToolCall::ReadPage { url: Some(url), link: None, part: None } => {
                PageAction::Open { url: from_text(url)? }
            }
            ToolCall::ReadPage { url: None, link: Some(node), part: None } => {
                let page = page.ok_or(NO_PAGE)?;
                let link = page.link(*node).and_then(|words| words.link.as_ref());
                let link = link.or_else(|| page.row_link(*node));
                let link =
                    link.ok_or(format!("there is no link {node} on this part of the page"))?;
                if link.url.is_empty() {
                    return Err(
                        "this link only runs a script. Open the page in the app `browser` \
                                to press it"
                            .into(),
                    );
                }
                PageAction::Follow { visit: page.visit.clone(), link: link.clone(), click: false }
            }
            ToolCall::ReadPage { url: None, link: None, part: Some(part) } => {
                let count = page.ok_or(NO_PAGE)?.sections;
                let section = part.checked_sub(1).filter(|section| *section < count);
                let section = section.ok_or(format!("the page has the parts 1 to {count}"))?;
                PageAction::Turn { section }
            }
            _ => return Err("give one of `url`, `link` and `part`".into()),
        };
        self.start_command(id, window_id, Command::Browse { action, ask_first: true })
    }

    /// What the agent gets of a page. The next call can be about its links.
    pub(super) fn keep_page(&mut self, id: &str, result: &mut ToolResult) {
        if !result.ok {
            return;
        }
        let Ok(page) = serde_json::from_value::<Page>(result.output["page"].take()) else {
            *result = ToolResult::error("this computer has no browser that can load pages");
            return;
        };
        result.output = json!({
            "url": page.url,
            "title": page.title,
            "text": markdown(&page, &BTreeMap::new()),
        });
        if !page.problem.is_empty() {
            *result = ToolResult::error(format!("{}: {}", page.url, page.problem));
        }
        if let Some(task) = self.harness.task(id) {
            task.page = Some(page);
        }
    }
}

/// What stays of a page when the agent has read it. The text of a page is never stored.
pub(super) fn address_only(output: &Value) -> Value {
    output["url"].clone()
}

const NO_PAGE: &str = "read a page with `url` first";

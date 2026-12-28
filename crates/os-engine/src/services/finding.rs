//! Finds tools of the servers that the person added. One server can have a hundred, so the agent gets only their names
//! with each request, and asks for the rest with `find_tools` when it needs one.

use os_core::{Service, ServiceTool, Source};
use serde_json::{Value, json};

use super::schema::{example, signature};
use crate::runtime::Runtime;

/// How many tools an answer has, and how much of what a server says about one.
const MAX_TOOLS: usize = 8;
const MAX_ABOUT: usize = 600;
/// How many names of one server are in a request.
const MAX_NAMES: usize = 40;

impl Runtime {
    /// The servers that work now, with the names of their tools: one line for each.
    pub(super) fn servers_in_words(&self) -> Vec<String> {
        let line = |server: &Service| {
            let mut names: Vec<&str> =
                server.tools.iter().filter(|it| self.is_on(it)).map(ServiceTool::name).collect();
            let more = names.len().saturating_sub(MAX_NAMES);
            names.truncate(MAX_NAMES);
            let more = if more == 0 { String::new() } else { format!(" and {more} more") };
            format!(
                "{}.* (ask `find_tools` for the arguments first): {}{more}",
                server.id,
                names.join(", ")
            )
        };
        self.links.added.iter().filter(|it| self.is_connected(it)).map(line).collect()
    }

    /// What the agent gets to know about the tools that fit. What a server says about them is not from the
    /// person, so the run is marked with it.
    pub(crate) fn find_tools(&mut self, run: &str, query: &str) -> Result<Value, String> {
        let query = query.trim().to_lowercase();
        let servers = self.links.added.iter().filter(|it| self.is_connected(it));
        let mut found: Vec<(usize, &Service, &ServiceTool)> = servers
            .flat_map(|server| server.tools.iter().map(move |tool| (server, tool)))
            .filter(|(_, tool)| self.is_on(tool))
            .map(|(server, tool)| (hits(&query, server, tool), server, tool))
            .filter(|(hits, ..)| *hits > 0)
            .collect();
        if found.is_empty() {
            if let Some(name) = self.note_needed(run, &query) {
                return Err(format!(
                    "{name} is not connected. SalmOS shows the person a button to connect it below your answer, so \
                     say in one sentence that you need it. After that they press \"Try again\" there, so don't tell them \
                     to ask again"
                ));
            }
            let known = self.servers_in_words();
            return Err(if known.is_empty() {
                "no added service works now. The others are complete under SERVICES".into()
            } else {
                format!("nothing fits `{query}`. There is:\n{}", known.join("\n"))
            });
        }
        // Stable, so tools that fit as well stay in the order of their server.
        found.sort_by_key(|(hits, ..)| std::cmp::Reverse(*hits));
        let more: Vec<&str> = found.iter().skip(MAX_TOOLS).map(|(.., it)| it.id.as_str()).collect();
        found.truncate(MAX_TOOLS);
        let tools: Vec<Value> = found.iter().map(|(.., tool)| self.in_full(tool)).collect();
        let first = found[0].2;
        let schema = first.said.as_ref().map(|said| &said.schema).unwrap_or(&Value::Null);
        let call = json!({ "name": first.id, "arguments": example(schema) });
        let mut answer = json!({ "tools": tools, "example for use_service": call });
        if !more.is_empty() {
            answer["also"] = json!(more);
        }
        let mut sources: Vec<Source> = Vec::new();
        for (_, server, tool) in &found {
            sources.push(Source::service(&server.name, &tool.about));
        }
        self.learn(run, sources);
        Ok(answer)
    }

    fn in_full(&self, tool: &ServiceTool) -> Value {
        let about: String = tool.about.chars().take(MAX_ABOUT).collect();
        let schema = tool.said.as_ref().map(|said| &said.schema).unwrap_or(&Value::Null);
        json!({
            "name": tool.id,
            "arguments": signature(schema, true),
            "about": about,
            "asks": !tool.only_reads,
        })
    }
}

/// How well a tool fits. A whole server fits its id, and each word counts, most of all in a name.
fn hits(query: &str, server: &Service, tool: &ServiceTool) -> usize {
    if query == tool.id.to_lowercase() || query == tool.name().to_lowercase() {
        return 1_000;
    }
    if query == server.id || query.trim_end_matches(".*") == server.id {
        return 1;
    }
    let (id, about) = (tool.id.to_lowercase(), tool.about.to_lowercase());
    let words = query.split(|it: char| !it.is_alphanumeric()).filter(|word| word.len() > 1);
    words
        .map(|word| {
            // `pages` also finds `create-page`.
            let word = word.strip_suffix('s').filter(|it| it.len() > 2).unwrap_or(word);
            3 * usize::from(id.contains(word)) + usize::from(about.contains(word))
        })
        .sum()
}

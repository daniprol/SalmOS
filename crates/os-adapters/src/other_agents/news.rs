//! What a program says about its own work, in the words of the harness: its thinking, its steps, its plan, and what
//! each call to its model used.

use std::collections::HashMap;
use std::path::{Component, Path};

use os_core::agent::OwnStep;
use os_core::{CallStatus, PlanItem, Progress, StepKind, Tier, Usage};
use serde_json::Value;

use super::offer;
use crate::gateway::{Provider, Tokens, estimate};

/// Follows the work of one session.
#[derive(Default)]
pub struct News {
    /// The steps that are not over, by their id.
    steps: HashMap<String, Step>,
    /// What it said since its last step. At the end, this is the answer.
    pub words: String,
    /// Where it works.
    folder: String,
    /// The model, for programs that don't name it with each call.
    pub model: String,
}

/// One tool call of the program. Its parts come one after the other, and the newest counts.
#[derive(Debug, Clone, Default)]
pub struct Step {
    kind: String,
    title: String,
    /// The command, when it is one.
    command: String,
    /// The changed lines of a file, or what a terminal showed. Codex sends that in parts.
    shown: String,
    has_failed: bool,
    /// The files that it is about.
    files: Vec<String>,
    /// It uses the tools of SalmOS, which show and check it themselves.
    pub is_ours: bool,
}

impl Step {
    /// Takes in what is new.
    fn learn(&mut self, update: &Value) {
        for (field, new) in [(&mut self.kind, &update["kind"]), (&mut self.title, &update["title"])]
        {
            if let Some(new) = new.as_str() {
                *field = new.into();
            }
        }
        let input = &update["rawInput"];
        match &input["command"] {
            Value::String(command) => self.command = without_shell(command, &self.title),
            Value::Array(words) => {
                let words: Vec<&str> = words.iter().filter_map(Value::as_str).collect();
                self.command = words.join(" ");
            }
            _ => {}
        }
        if let Some(places) = update["locations"].as_array() {
            let path = |place: &Value| place["path"].as_str().map(String::from);
            self.files = places.iter().filter_map(path).collect();
        }
        let parts = update["content"].as_array().into_iter().flatten();
        let changes: String = parts.filter(|part| part["type"] == "diff").map(change_of).collect();
        if !changes.is_empty() {
            self.shown = changes;
        }
        let own = &update["_meta"];
        self.shown += own["terminal_output_delta"]["data"].as_str().unwrap_or_default();
        self.has_failed |= own["terminal_exit"]["exit_code"].as_i64().is_some_and(|it| it != 0);
        let tool = [&update["name"], &update["_meta"]["claudeCode"]["toolName"]];
        let prefix = format!("mcp__{}__", offer::NAME);
        let is_ours = tool.iter().any(|it| it.as_str().is_some_and(|it| it.starts_with(&prefix)));
        self.is_ours |= is_ours || input["server"] == offer::NAME;
    }

    pub fn is_command(&self) -> bool {
        self.kind == "execute"
    }

    /// Whether it can only touch what the computer lets it touch, which is its copy, and brings nothing in.
    pub fn stays_in_copy(&self) -> bool {
        self.command.is_empty()
            && matches!(&*self.kind, "read" | "edit" | "delete" | "move" | "search" | "think")
    }

    /// What it is, for the person.
    pub fn what(&self) -> String {
        if self.is_command() && !self.command.is_empty() {
            return self.command.clone();
        }
        self.title.trim_matches('`').into()
    }

    fn step_kind(&self) -> StepKind {
        match &*self.kind {
            "read" | "search" => StepKind::Look,
            "edit" | "delete" | "move" => StepKind::File,
            "think" => StepKind::Think,
            "switch_mode" => StepKind::Plan,
            "execute" => StepKind::Command,
            _ => StepKind::Use,
        }
    }
}

impl News {
    pub fn new(folder: String) -> News {
        News { folder, ..News::default() }
    }

    /// The step with everything that is known about it, for a question about it.
    pub fn step(&mut self, update: &Value) -> Step {
        let id = update["toolCallId"].as_str().unwrap_or_default();
        let mut step = self.steps.get(id).cloned().unwrap_or_default();
        step.learn(update);
        step
    }

    /// Takes in a `session/update`.
    pub fn take(&mut self, update: &Value, provider: Provider, tell: &mut dyn FnMut(Progress)) {
        let text = || update["content"]["text"].as_str().unwrap_or_default().to_string();
        match update["sessionUpdate"].as_str().unwrap_or_default() {
            "agent_message_chunk" => {
                self.words += &text();
                tell(Progress::Saying(text()));
            }
            "agent_thought_chunk" => tell(Progress::Thinking(text())),
            "tool_call" | "tool_call_update" => self.take_step(update, tell),
            "plan" => {
                let entries = update["entries"].as_array().into_iter().flatten();
                let item = |it: &Value| PlanItem {
                    text: it["content"].as_str().unwrap_or_default().into(),
                    done: it["status"] == "completed",
                };
                tell(Progress::Planned(entries.map(item).collect()));
            }
            "token_usage" => tell(Progress::Used(self.usage(update, provider))),
            _ => {}
        }
    }

    fn take_step(&mut self, update: &Value, tell: &mut dyn FnMut(Progress)) {
        let id = update["toolCallId"].as_str().unwrap_or_default().to_string();
        let is_new = !self.steps.contains_key(&id);
        if is_new && update["sessionUpdate"] != "tool_call" {
            // The end of a step that was told already.
            return;
        }
        let step = self.steps.entry(id.clone()).or_default();
        step.learn(update);
        if is_new {
            self.words.clear();
        }
        if step.is_ours {
            return;
        }
        let status = update["status"].as_str().unwrap_or_default();
        if !matches!(status, "completed" | "failed") {
            return tell(Progress::Doing(step.what().replace(&format!("{}/", self.folder), "")));
        }
        let Some(step) = self.steps.remove(&id) else { return };
        tell(Progress::Did(OwnStep {
            kind: step.step_kind(),
            what: step.what().replace(&format!("{}/", self.folder), ""),
            input: step.command.clone(),
            files: step.files.iter().map(|file| inside(file, &self.folder)).collect(),
            output: if step.shown.is_empty() { output_of(update) } else { step.shown },
            ok: status == "completed" && !step.has_failed,
        }));
    }

    /// One call to a model.
    fn usage(&self, update: &Value, provider: Provider) -> Usage {
        let count = |name: &str| update["usage"][name].as_u64().unwrap_or_default();
        let tokens = Tokens {
            model: update["model"].as_str().unwrap_or(&self.model).into(),
            input: count("inputTokens"),
            cached: count("cachedReadTokens"),
            cache_write: count("cachedWriteTokens"),
            output: count("outputTokens"),
        };
        Usage {
            tier: Tier::Architect,
            provider: provider.id().into(),
            cost_usd: estimate(provider, &tokens),
            model: tokens.model,
            input_tokens: tokens.input,
            cached_tokens: tokens.cached,
            cache_write_tokens: tokens.cache_write,
            output_tokens: tokens.output,
            first_token_ms: None,
            latency_ms: 0,
            status: CallStatus::Ok,
        }
    }
}

/// Codex puts each command into one of a shell, such as `/bin/bash -lc "ls"`, and has the short one as the title. The
/// person reads the short one, but only when it is surely the same.
fn without_shell(command: &str, title: &str) -> String {
    let plain = |text: &str| text.replace(['\\', '"', '\''], "");
    let inner = command.split_once("sh -lc ").filter(|(shell, _)| !shell.contains(' '));
    let is_same = inner.is_some_and(|(_, inner)| plain(inner) == plain(title));
    if is_same { title.into() } else { command.into() }
}

/// The path inside of the copy, and nothing for a file that is somewhere else, such as a page that it stored in its
/// home.
fn inside(path: &str, folder: &str) -> String {
    let path = Path::new(path);
    let path = if path.is_absolute() { path.strip_prefix(folder).ok() } else { Some(path) };
    let is_plain = |it: &&Path| it.components().all(|part| matches!(part, Component::Normal(_)));
    path.filter(is_plain).map(|it| it.to_string_lossy().into()).unwrap_or_default()
}

/// The lines that go out of a file and come in.
fn change_of(part: &Value) -> String {
    let lines = |sign: &str, text: &Value| {
        let lines = text.as_str().unwrap_or_default().lines();
        lines.map(|line| format!("{sign} {line}\n")).collect::<String>()
    };
    lines("-", &part["oldText"]) + &lines("+", &part["newText"])
}

/// The text that came out of a step.
fn output_of(update: &Value) -> String {
    let parts = update["content"].as_array().into_iter().flatten();
    let text = parts.filter_map(|part| part["content"]["text"].as_str());
    let text = text.collect::<Vec<_>>().join("\n");
    let output = &update["rawOutput"];
    if text.is_empty() {
        let known = ["formatted_output", "aggregated_output", "stdout"];
        let text = output.as_str().or_else(|| known.iter().find_map(|name| output[name].as_str()));
        return text.unwrap_or_default().into();
    }
    // Claude Code writes it as a block of Markdown.
    let is_fence = |line: &&str| line.starts_with("```");
    text.lines().filter(|line| !is_fence(line)).collect::<Vec<_>>().join("\n")
}

/// Links to files in the copy are of no use when it is gone, so `[a.txt](/copy/a.txt)` becomes `a.txt`.
pub fn without_links(text: &str, folder: &str) -> String {
    let target = format!("]({folder}/");
    let mut text = text.to_string();
    while let Some(at) = text.find(&target) {
        let start = text[..at].rfind('[');
        let path = at + target.len();
        let (Some(start), Some(length)) = (start, text[path..].find(')')) else { break };
        let name = text[path..path + length].to_string();
        text.replace_range(start..=path + length, &name);
    }
    text.replace(&format!("{folder}/"), "")
}

/// The model of a new session, which some programs say only here.
pub fn model_of(session: &Value) -> String {
    let options = session["configOptions"].as_array().into_iter().flatten();
    let chosen = options.into_iter().find(|option| option["id"] == "model");
    let model = chosen.map_or(&session["models"]["currentModelId"], |it| &it["currentValue"]);
    // Some add how much it thinks, such as `gpt-6-luna[high]`.
    model.as_str().unwrap_or_default().split('[').next().unwrap_or_default().into()
}

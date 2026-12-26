//! What the agent of a build sees before each answer: the live files, and what the last check said.
//!
//! The code is not in the agent's earlier steps, only here. So it is always the code as it is now, and
//! a long piece of work doesn't get longer with every version of a file.

use os_core::agent::FsOp;
use os_core::{OsError, ToolCall, ToolResult};
use serde_json::{Map, Value, json};

use super::Project;
use super::code::MAIN;
use crate::harness::brief_widgets;
use crate::runtime::Runtime;

/// How much text of the files the agent sees at once. Of the others it sees what is in them.
const MAX_OPEN_BYTES: usize = 48_000;
/// How much of an edit its earlier steps show.
const MAX_EDIT: usize = 160;
/// Stands for a text that is not repeated. Nobody would write such a file, so it is easy to refuse one
/// that a model copied from its own steps.
const LEFT_OUT: &str = "<<now in STATE>>";

impl Runtime {
    /// The state and the first view of the app of a build.
    pub(crate) fn look_at_build(&self, id: &str) -> Result<(Value, Value), OsError> {
        let project = self.builds.get(id)?;
        let build = &project.build;
        let mut state = json!({ "build": id, "goal": build.goal, "files": files(project) });
        if let Some(app) = &build.replaces {
            state["new_version_of"] = json!(app);
        }
        state["last_check"] = match &build.checks {
            Some(checks) => json!({ "passed": checks.passed, "problems": checks.problems }),
            None => json!("the code has changed since the last check"),
        };
        let planned: Vec<_> = build.parts.iter().filter(|part| part.lines == 0).collect();
        if !planned.is_empty() {
            state["not_written_yet"] = planned.iter().map(|part| json!(part.name)).collect();
        }
        Ok((state, project.view.as_ref().map_or(Value::Null, brief_widgets)))
    }
}

/// The files that the agent used last, as many as fit.
fn open_files(project: &Project) -> Vec<&String> {
    let by_use = project.used.iter().rev().filter_map(|path| project.files.get_key_value(path));
    let main = project.files.get_key_value(MAIN);
    let mut open: Vec<&String> = Vec::new();
    let mut left = MAX_OPEN_BYTES;
    for (path, text) in by_use.chain(main).chain(&project.files) {
        if !open.contains(&path) && text.len() <= left {
            left -= text.len();
            open.push(path);
        }
    }
    open
}

/// The text of the open files, and the functions of the others.
fn files(project: &Project) -> Map<String, Value> {
    let open = open_files(project);
    let shown = |(path, text): (&String, &String)| {
        let shown = if open.contains(&path) { json!(text) } else { outline(text) };
        (path.clone(), shown)
    };
    project.files.iter().map(shown).collect()
}

/// What is in a file, without the code.
fn outline(text: &str) -> Value {
    let name = |line: &str| Some(line.strip_prefix("function ")?.trim_end().to_string());
    let functions: Vec<String> = text.lines().filter_map(name).collect();
    json!({
        "lines": text.lines().count(),
        "functions": functions,
        "note": if text.len() > MAX_OPEN_BYTES { "too long to be here" } else { "read it to see its text" },
    })
}

/// Takes out of the agent's earlier steps what the state shows anyway: the texts of files, and all
/// reports but the last one.
pub(crate) fn shorten_steps(project: &Project, steps: &mut [(ToolCall, ToolResult)]) {
    let open = open_files(project);
    let last_check = steps.iter().rposition(|(call, _)| *call == ToolCall::CheckApp {});
    for (index, (call, result)) in steps.iter_mut().enumerate() {
        match call {
            ToolCall::FsOps { op: FsOp::Write, content, .. } if result.ok => {
                *content = LEFT_OUT.into();
            }
            ToolCall::FsOps { op: FsOp::Read, path, .. } if result.ok && open.contains(&&*path) => {
                result.output = json!(LEFT_OUT);
            }
            ToolCall::FsOps { op: FsOp::Edit, content, old, .. } if result.ok => {
                (*content, *old) = (short(content), short(old));
            }
            ToolCall::CheckApp {} if Some(index) != last_check => {
                if let Some(problems) = result.output["problems"].as_array() {
                    result.output = json!({ "problems": problems.len() });
                }
            }
            _ => {}
        }
    }
}

/// Whether a model copied the mark from its earlier steps instead of writing the text.
pub(crate) fn is_left_out(text: &str) -> bool {
    text.trim() == LEFT_OUT
}

fn short(text: &str) -> String {
    match text.char_indices().nth(MAX_EDIT) {
        Some((end, _)) => format!("{} …", &text[..end]),
        None => text.into(),
    }
}

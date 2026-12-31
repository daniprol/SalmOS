//! The tools of an agent that works on a build. It has the usual ones, but `fs_ops` means the files of
//! the build, `check_app` runs its tests, and `reply` ends the work only when the tests pass. What
//! reaches the person's windows, files or programs is not possible here, not even looking at them.

use os_core::agent::FsOp;
use os_core::{BuildState, OsError, Outcome, ToolCall};
use serde_json::{Value, json};

use super::Report;
use super::code::mistakes_in;
use super::look::is_left_out;
use crate::harness::ToolAnswer;
use crate::runtime::Runtime;

/// How often the model is asked for one request about a build. A usual request has 12 turns or so.
pub(super) const MAX_TURNS: usize = 80;

impl Runtime {
    /// Runs a tool call of the agent that works on this build.
    pub(crate) fn run_build_tool(
        &mut self,
        build: &str,
        call: &ToolCall,
    ) -> Result<ToolAnswer, String> {
        match call {
            ToolCall::FsOps { op, path, content, old, .. } => {
                self.build_file(build, *op, path, old, content).map(ToolAnswer::Now)
            }
            ToolCall::CheckApp {} => {
                let ticket = self.next_id();
                let checks = self.check_build(build, Some(ticket));
                checks.map(|_| ToolAnswer::Later(ticket)).map_err(|error| error.to_string())
            }
            ToolCall::Reply { text } => {
                self.finish_build(build, text)?;
                Ok(ToolAnswer::Usual)
            }
            // What a tool of a service takes, for the code. Using it is for the installed app.
            ToolCall::Plan { .. } | ToolCall::FindTools { .. } | ToolCall::UseSkill { .. } => {
                Ok(ToolAnswer::Usual)
            }
            _ => Err(
                "you work on a build now, and not on the desktop of the person. Use `fs_ops` for \
                      the files of the app, `check_app` to run it, and `reply` at the end"
                    .into(),
            ),
        }
    }

    /// One `fs_ops` call on the files of a build.
    fn build_file(
        &mut self,
        build: &str,
        op: FsOp,
        path: &str,
        old: &str,
        content: &str,
    ) -> Result<Value, String> {
        let changed = match op {
            FsOp::List => return self.list_build_files(build),
            FsOp::Read => return self.read_build_file(build, path),
            FsOp::Write if is_left_out(content) => {
                return Err(
                    "write the whole text of the file. The mark in your steps only stands for \
                            a text that is in STATE"
                        .into(),
                );
            }
            FsOp::Write => self.write_build_file(build, path, content),
            FsOp::Edit => self.edit_build_file(build, path, old, content),
            FsOp::Delete => self.delete_build_file(build, path),
            FsOp::Move | FsOp::Copy | FsOp::Find | FsOp::Look => {
                return Err(
                    "in a build there is only `list`, `read`, `write`, `edit` and `delete`".into(),
                );
            }
        };
        changed.map_err(|error| error.to_string())?;
        self.builds.use_file(build, path);
        let text = self.builds.get(build).ok().and_then(|project| project.files.get(path));
        let Some(text) = text else { return Ok(json!("deleted")) };
        let mut result = json!({ "lines": text.lines().count() });
        // A mistake in the grammar is cheapest to repair right away.
        let mistakes = mistakes_in(path, text);
        if !mistakes.is_empty() {
            result["mistakes"] = json!(mistakes);
        }
        Ok(result)
    }

    /// The files of a build, with how long each one is.
    fn list_build_files(&self, build: &str) -> Result<Value, String> {
        let files = &self.builds.get(build).map_err(|error| error.to_string())?.files;
        let mut bytes = serde_json::Map::new();
        for (path, text) in files {
            bytes.insert(path.clone(), json!(text.len()));
        }
        Ok(json!({ "bytes": bytes }))
    }

    fn read_build_file(&mut self, build: &str, path: &str) -> Result<Value, String> {
        let text = self.builds.get(build).and_then(|it| it.file(path)).map(String::from);
        let text = text.map_err(|error| error.to_string())?;
        self.builds.use_file(build, path);
        Ok(json!(text))
    }

    /// The agent says that it is done. That is only true when the last check found nothing. An agent
    /// that insists may end without a finished app, for example because the person has to decide
    /// something: then nobody can install it.
    fn finish_build(&mut self, build: &str, text: &str) -> Result<(), String> {
        let in_words = |error: OsError| error.to_string();
        let project = self.builds.get(build).map_err(in_words)?;
        if text.trim().is_empty() {
            return Err("`text` is empty".into());
        }
        let has_code = !project.build.parts.iter().all(|part| part.lines == 0);
        let problem = match &project.build.checks {
            Some(checks) if checks.problems.is_empty() => None,
            Some(checks) => {
                Some(format!("the last check found {} problems", checks.problems.len()))
            }
            None => Some("the code was not checked since its last change".to_string()),
        };
        if let Some(problem) = problem
            && has_code
            && project.refused != Some(project.build.version)
        {
            self.builds.set_refused(build, true);
            return Err(format!(
                "{problem}, so the app is not done. Use `check_app` and repair what it finds. If you \
                 can't go on without the person, reply again and say what you need"
            ));
        }
        self.set_build_summary(build, text.trim()).map_err(in_words)
    }

    /// The run of a build is over, one way or the other.
    pub(crate) fn build_ended(&mut self, build: &str, outcome: &Outcome) {
        let why = match outcome {
            Outcome::Waiting | Outcome::Working => return,
            Outcome::Done => "the agent ended before all checks passed",
            Outcome::Stopped => "you stopped it",
            Outcome::Failed(problem) => problem,
        };
        let is_ready = self.set_build_state(build, BuildState::Ready).is_ok();
        if !(is_ready && *outcome == Outcome::Done) {
            // Fails only when the build is gone, and then nobody waits for it.
            let _ = self.set_build_state(build, BuildState::Stopped { why: why.into() });
        }
    }
}

impl Report {
    /// What the agent gets as the result of `check_app`. It sees the first view with the next look.
    pub(crate) fn for_agent(&self) -> Value {
        let mut result = json!({ "passed": self.passed, "problems": self.problems });
        if !self.printed.is_empty() {
            result["printed"] = json!(self.printed);
        }
        result
    }
}

/// The same result for people, one problem after the other.
pub(crate) fn check_in_words(result: &Value) -> String {
    let passed = result["passed"].as_u64().unwrap_or_default();
    let problems = result["problems"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let mut text = format!("{passed} tests passed");
    problems.for_each(|problem| text += &format!("\n\n{problem}"));
    text
}

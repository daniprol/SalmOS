//! Makes an app from a finished task: the agent did something well once, and the app does it again
//! without the agent. It is a build like any other. What is special is only what it begins with: a
//! record of the steps, copies of the files that they needed, and the files that came of them.

use os_core::agent::FsOp;
use os_core::{Actor, Command, JournalStep, Message, OsError, Run, ShellMode, ToolCall, tr_with};
use serde_json::{Value, json};

use super::code::{SAMPLES, STEPS, WROTE};
use super::request::Order;
use super::task_files::TaskFiles;
use crate::harness::shorten_texts;
use crate::origin::add_all;
use crate::runtime::Runtime;

/// How much of each text in the record there is, in characters. The next number counts when the record
/// is still too long with the one before.
const TEXT_SIZES: [usize; 3] = [4_000, 1_000, 200];
/// How long the record should be, in bytes, so that the agent sees it together with its own code.
const MAX_RECORD: usize = 20_000;
const PRIVATE: &str = "left out, because it is about private files";

impl Runtime {
    /// The build that was made from this run.
    pub(crate) fn build_from(&self, run: &str) -> Option<&str> {
        let mut builds = self.builds.iter().map(|project| &project.build);
        builds.find(|build| build.from_run.as_deref() == Some(run)).map(|build| &*build.id)
    }

    /// `os.build` with `run`: the person wants an app that does this again. `wish` is what should be
    /// different each time, in their words.
    pub(super) fn build_from_task(
        &mut self,
        message: &Message,
        id: &str,
        wish: Option<&str>,
    ) -> Result<(), OsError> {
        if message.actor != Actor::Human {
            let problem = "only the person at this computer can make an app from a task";
            return Err(OsError::Denied(problem.into()));
        }
        if self.build_from(id).is_some() {
            // The second click of two.
            return Ok(());
        }
        let run = self.harness.run(id).filter(|run| run.can_be_app()).cloned();
        let run = run.ok_or_else(|| {
            OsError::Invalid(format!("`{id}` is no finished task that an app could do again"))
        })?;
        let mut steps = Vec::new();
        for id in self.harness.family(id) {
            steps.extend(self.store.steps(&id)?);
        }
        let kept = self.files_of_task(&run.id, &steps);
        let mut foreign = run.foreign.clone();
        for path in kept.samples.keys() {
            add_all(&mut foreign, self.foreign_file(path));
        }
        let mut files = kept.in_build();
        files.insert(STEPS.into(), self.task_record(&run, &steps, &kept)?);

        let request = run.request.trim();
        let mut goal = tr_with(
            "Make an app that does this again without the agent: {request}",
            &[("request", &request)],
        );
        if let Some(wish) = wish {
            goal += "\n\n";
            goal += &tr_with("Different each time: {wish}", &[("wish", &wish)]);
        }
        let name = message.text("name").map_or_else(|| first_words(request), String::from);
        let order = Order { name, goal, app: None, files, from_run: Some(run.id), foreign };
        self.begin_build(order).map(drop)
    }

    /// What the agent and its helpers did, as JSON.
    fn task_record(
        &self,
        run: &Run,
        steps: &[JournalStep],
        kept: &TaskFiles,
    ) -> Result<String, OsError> {
        let steps_of = |id: &str| -> Vec<Value> {
            let own = steps.iter().filter(|step| step.task_id == id);
            own.filter_map(|step| self.recorded(step, kept)).collect()
        };
        let helper = |id: &String| {
            let helper = self.harness.run(id)?;
            Some(json!({
                "name": helper.name,
                "goal": helper.request,
                "steps": steps_of(id),
                "reply": helper.reply,
            }))
        };
        let family = self.harness.family(&run.id);
        let helpers: Vec<Value> = family[1..].iter().filter_map(helper).collect();
        let mut record = json!({
            "request": run.request,
            "steps": steps_of(&run.id),
            "reply": run.reply,
        });
        if !helpers.is_empty() {
            record["helpers"] = json!(helpers);
        }
        if !kept.left_out.is_empty() {
            record["files_not_copied"] = json!(kept.left_out);
        }
        let mut text = String::new();
        for size in TEXT_SIZES {
            text = serde_json::to_string_pretty(&shorten_texts(&record, size))?;
            if text.len() <= MAX_RECORD {
                break;
            }
        }
        Ok(text)
    }

    /// One step that worked. The texts of files are files of their own in the build.
    fn recorded(&self, step: &JournalStep, kept: &TaskFiles) -> Option<Value> {
        let result = step.result.as_ref().filter(|result| result.ok)?;
        let (mut call, mut output) = (step.call.clone(), result.output.clone());
        match &mut call {
            // The helpers are in the record themselves.
            ToolCall::Plan { .. } | ToolCall::Reply { .. } | ToolCall::StartAgents { .. } => {
                return None;
            }
            ToolCall::FsOps { op: FsOp::Read, path, .. } => {
                let path = self.workspace.from_root(path);
                if kept.samples.contains_key(path) {
                    output = json!(format!("the text is in {SAMPLES}{path}"));
                } else if self.is_private_file(path) {
                    output = json!(PRIVATE);
                }
            }
            ToolCall::FsOps { op: FsOp::Write | FsOp::Edit, path, content, old } => {
                let path = self.workspace.from_root(path);
                if self.is_private_file(path) {
                    (*content, *old) = (PRIVATE.into(), String::new());
                } else if kept.wrote.contains_key(path) && old.is_empty() {
                    *content = format!("the text at the end of the task is in {WROTE}{path}");
                }
            }
            ToolCall::RunCommand { command, .. } => {
                let run = Command::RunShell {
                    command: command.clone(),
                    ask_first: false,
                    network: false,
                    mode: ShellMode::Quick,
                };
                if self.workspace.reach(&run).is_private {
                    output = json!(PRIVATE);
                }
            }
            _ => {}
        }
        Some(json!({ "call": call, "result": output }))
    }
}

/// The name of an app until it has one of its own.
pub(super) fn first_words(goal: &str) -> String {
    const NAME_WORDS: usize = 4;
    goal.split_whitespace().take(NAME_WORDS).collect::<Vec<_>>().join(" ")
}

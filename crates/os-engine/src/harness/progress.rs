//! The steps of a run while they happen: first what the model is about to do, and then each tool call
//! from its start to its result.

use os_core::agent::Helper;
use os_core::{
    PlanItem, Progress, RunStep, StepKind, StepState, ToolCall, ToolResult, tr, tr_with,
};
use serde_json::Value;

use super::cut_middle;
use crate::builds::agent::check_in_words;
use crate::runtime::Runtime;
use crate::services::arguments_in_words;

/// How much of what went into a step and came out of it is kept, in bytes.
const MAX_DETAIL: usize = 4_000;

/// What the model writes now.
#[derive(Default)]
pub(super) struct Writing {
    tool: String,
    /// The JSON of the call, as far as it is there.
    input: String,
}

impl Runtime {
    pub(crate) fn begin_step(&mut self, id: &str, kind: StepKind, label: String, input: String) {
        let (at_ms, state) = ((self.clock)(), StepState::Running);
        let input = cut_middle(&input, MAX_DETAIL);
        let step =
            RunStep { kind, label, state, at_ms, took_ms: None, input, output: String::new() };
        self.change_run(id, |run| run.steps.push(step));
    }

    /// Changes the step that a run is at.
    pub(crate) fn change_step(&mut self, id: &str, change: impl FnOnce(&mut RunStep)) {
        self.change_run(id, |run| {
            let step = run.steps.last_mut();
            if let Some(step) = step.filter(|step| step.state == StepState::Running) {
                change(step);
            }
        });
    }

    /// A tool call begins.
    pub(super) fn show_call(&mut self, id: &str, call: &ToolCall) {
        let words = self.in_words(call);
        if let Some(task) = self.harness.task(id) {
            task.did = words.did();
        }
        self.begin_step(id, words.kind, words.doing(), input_of(call));
        self.store_run(id);
    }

    /// A tool call has its result.
    pub(super) fn show_result(&mut self, id: &str, call: &ToolCall, result: &ToolResult) {
        if result.ok && matches!(call, ToolCall::LetProgram { .. } | ToolCall::LetIn { .. }) {
            return self.forget_asking_step(id);
        }
        let now = (self.clock)();
        // Only now a new app has its title.
        let did = match call {
            ToolCall::PatchWindow { new_window: true, .. } => Some(self.in_words(call).did()),
            _ => self.harness.task(id).map(|task| std::mem::take(&mut task.did)),
        };
        let output = cut_middle(&output_of(call, &result.output), MAX_DETAIL);
        self.change_step(id, |step| {
            step.took_ms = Some(now.saturating_sub(step.at_ms));
            step.output = output;
            step.state = if result.ok { StepState::Done } else { StepState::Failed };
            if let Some(did) = did.filter(|_| result.ok) {
                step.label = did;
            }
        });
        self.store_run(id);
    }

    /// The model does something while it answers.
    pub(super) fn show_progress(&mut self, id: &str, progress: Progress) {
        match progress {
            Progress::Thinking(text) => self.change_step(id, |step| {
                step.label = tr("Thinking").into();
                step.output.push_str(&text);
                // The newest thoughts are the interesting ones.
                if step.output.len() > MAX_DETAIL {
                    let start = step.output.len() - MAX_DETAIL;
                    step.output.drain(..step.output.ceil_char_boundary(start));
                }
            }),
            Progress::Saying(text) => {
                self.change_step(id, |step| step.label = tr("Answering").into());
                self.change_run(id, |run| run.reply.push_str(&text));
            }
            Progress::Calling { tool, input } => {
                let Some(task) = self.harness.task(id) else { return };
                if input.is_empty() || task.writing.tool != tool {
                    task.writing = Writing { tool, input: String::new() };
                }
                task.writing.input.push_str(&input);
                let Writing { tool, input } = std::mem::take(&mut task.writing);
                let label = self.writing_in_words(&tool, &input);
                self.change_step(id, |step| step.label = label);
                if tool == "reply"
                    && let Some((text, _)) = peek(&input, "text")
                {
                    self.change_run(id, |run| run.reply = text);
                }
                if let Some(task) = self.harness.task(id) {
                    task.writing = Writing { tool, input };
                }
            }
            own => self.show_own_step(id, own),
        }
    }

    /// The model has answered. What it thought stays, if there is something to read.
    pub(crate) fn end_thinking(&mut self, id: &str) {
        let now = (self.clock)();
        if let Some(task) = self.harness.task(id) {
            task.writing = Writing::default();
        }
        self.change_run(id, |run| {
            let is_thinking = |step: &mut RunStep| {
                step.kind == StepKind::Think && step.state == StepState::Running
            };
            let Some(mut step) = run.steps.pop_if(is_thinking) else { return };
            // The call says it again, once the answer is complete.
            run.reply.clear();
            if !step.output.trim().is_empty() {
                (step.label, step.state) = (tr("Thought").into(), StepState::Done);
                step.took_ms = Some(now.saturating_sub(step.at_ms));
                run.steps.push(step);
            }
        });
    }

    /// What the model is writing, as soon as the start of the call says it.
    fn writing_in_words(&self, tool: &str, input: &str) -> String {
        let complete = |key| peek(input, key).filter(|(_, is_complete)| *is_complete);
        let about = |key| complete(key).map(|(text, _)| text);
        match tool {
            "reply" => tr("Answering").into(),
            "patch_window" => match about("window_id").map(|id| self.title_of(&id)) {
                Some(title) if !title.is_empty() => {
                    tr_with("Writing a change for {title}", &[("title", &title)])
                }
                Some(_) => tr("Writing an app").into(),
                None => tr("Writing code").into(),
            },
            "fs_ops" => match about("path")
                .filter(|_| about("op").is_some_and(|op| op == "write" || op == "edit"))
            {
                Some(path) => tr_with("Writing the text of {path}", &[("path", &path)]),
                None => tr("Thinking").into(),
            },
            "run_command" => tr("Writing a command").into(),
            "use_service" => match about("name").and_then(|id| self.links.words(&id)) {
                Some((words, _)) => tr_with("Writing what goes to {words}", &[("words", &words)]),
                None => tr("Thinking").into(),
            },
            "use_skill" => tr("Choosing a skill").into(),
            "read_page" => tr("Choosing a web page").into(),
            "ask_people" => tr("Writing a question").into(),
            "start_build" => tr("Describing an app").into(),
            "plan" => tr("Planning").into(),
            "wait_for" => tr("Writing down how it goes on").into(),
            "start_agents" => tr("Writing down what helpers have to do").into(),
            _ => tr("Thinking").into(),
        }
    }
}

/// What exactly the agent wants, for people.
fn input_of(call: &ToolCall) -> String {
    match call {
        ToolCall::SendMessage { msg_type, payload, .. } if payload.is_object() => {
            format!("{msg_type} {payload}")
        }
        ToolCall::SendMessage { msg_type, .. } => msg_type.clone(),
        ToolCall::HandOver { from, widget, .. } => format!("{from} {widget}"),
        ToolCall::ScheduleEvent { msg_type, delay_ms, .. } => tr_with(
            "{message} in {count} seconds",
            &[("message", &msg_type), ("count", &(delay_ms / 1000))],
        ),
        ToolCall::PatchWindow { lua, .. } => lua.clone(),
        ToolCall::FsOps { content, .. } => content.clone(),
        ToolCall::RunCommand { command, network: true } => {
            format!("{command}\n{}", tr("(with the network)"))
        }
        ToolCall::RunCommand { command, .. } => command.clone(),
        ToolCall::StartBuild { goal, .. } => goal.clone(),
        ToolCall::Plan { steps } => {
            let sign = |step: &PlanItem| if step.done { "✓" } else { "○" };
            let line = |step: &PlanItem| format!("{} {}", sign(step), step.text);
            steps.iter().map(line).collect::<Vec<_>>().join("\n")
        }
        ToolCall::WaitFor(round) => round.note.clone(),
        ToolCall::StartAgents { agents } => {
            let line = |helper: &Helper| format!("{}: {}", helper.name, helper.goal);
            agents.iter().map(line).collect::<Vec<_>>().join("\n")
        }
        ToolCall::AskPeople { question, .. } => question.clone(),
        ToolCall::ReadPage { url, .. } => url.clone().unwrap_or_default(),
        ToolCall::LetProgram { what, .. } => what.clone(),
        ToolCall::UseService { arguments, .. } => arguments_in_words(arguments),
        ToolCall::FindTools { query } => query.clone(),
        ToolCall::UseSkill { file, .. } => file.clone().unwrap_or_default(),
        ToolCall::InspectUi { .. }
        | ToolCall::LetIn { .. }
        | ToolCall::ChangeLines { .. }
        | ToolCall::FillCells { .. }
        | ToolCall::CheckApp {}
        | ToolCall::WorkOnCopy { .. }
        | ToolCall::Reply { .. } => String::new(),
    }
}

/// What came out of a step, for people.
fn output_of(call: &ToolCall, output: &Value) -> String {
    match (call, output) {
        // It is the answer of the run.
        (ToolCall::Reply { .. } | ToolCall::Plan { .. } | ToolCall::WaitFor(_), _) => String::new(),
        (ToolCall::StartAgents { .. }, Value::Array(helpers)) => {
            let text = |it: &Value, name: &str| it[name].as_str().unwrap_or_default().to_string();
            let line = |it: &Value| {
                let said = [text(it, "reply"), text(it, "problem")].join(" ");
                format!("{}: {}", text(it, "name"), said.trim())
            };
            helpers.iter().map(line).collect::<Vec<_>>().join("\n")
        }
        (ToolCall::AskPeople { .. }, answers) => {
            let text = |it: &Value, name: &str| it[name].as_str().unwrap_or_default().to_string();
            let line = |it: &Value| {
                format!("{}: {}", text(it, "agent"), text(it, "answer") + &text(it, "problem"))
            };
            let answers = answers["answers"].as_array().into_iter().flatten();
            answers.map(line).collect::<Vec<_>>().join("\n")
        }
        (_, Value::String(text)) => text.clone(),
        (ToolCall::CheckApp {}, report) => check_in_words(report),
        (_, Value::Object(fields)) => {
            let text = |name: &str| fields.get(name).and_then(Value::as_str).map(str::trim_end);
            let texts: Vec<&str> = ["stdout", "stderr", "content", "instructions", "text"]
                .into_iter()
                .filter_map(text)
                .collect();
            if texts.is_empty() { output.to_string() } else { texts.join("\n").trim().into() }
        }
        _ => output.to_string(),
    }
}

/// The text of a field in JSON that may not be complete yet, and whether the text is.
fn peek(json: &str, key: &str) -> Option<(String, bool)> {
    let (_, rest) = json.split_once(&format!("\"{key}\""))?;
    let rest = rest.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut end = None;
    let mut is_escaped = false;
    for (index, letter) in rest.char_indices() {
        match letter {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '"' => {
                end = Some(index);
                break;
            }
            _ => {}
        }
    }
    let text = &rest[..end.unwrap_or(rest.len())];
    // The end can be in the middle of an escaped letter, which has at most six.
    let texts = (0..=6).filter_map(|less| text.get(..text.len().checked_sub(less)?));
    let mut texts = texts.filter_map(|text| serde_json::from_str(&format!("\"{text}\"")).ok());
    Some((texts.next()?, end.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_can_be_read_before_the_json_is_complete() {
        let peeked = |json| peek(json, "text");
        assert_eq!(peeked(r#"{ "te"#), None);
        assert_eq!(peeked(r#"{ "text": "#), None);
        assert_eq!(peeked(r#"{ "text": "a \"b"#), Some(("a \"b".into(), false)));
        assert_eq!(peeked(r#"{ "text": "a\"#), Some(("a".into(), false)));
        assert_eq!(peeked(r#"{ "text": "a\u00"#), Some(("a".into(), false)));
        assert_eq!(peeked(r#"{ "text": "aé\n" }"#), Some(("aé\n".into(), true)));
    }
}

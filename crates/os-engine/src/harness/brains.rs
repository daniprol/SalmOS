//! Brains for tests and experiments: one with scripted answers, one that writes down what
//! another brain says, and one that says it again.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use os_core::{
    AgentRequest, Brain, Cells, Changes, Idea, OsError, PictureForModel, Progress, Quick,
    QuickAnswer, Tier, ToolCall, Usage,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Gives scripted answers in order. After the last one it has nothing more to say: it
/// has no ideas, and requests are done.
#[derive(Default)]
pub struct MockBrain {
    answers: VecDeque<Vec<ToolCall>>,
    /// The answers to each request, for several agents at once. Shared by all brains for them.
    scripts: Arc<Mutex<Vec<Script>>>,
    quick: VecDeque<Result<QuickAnswer, OsError>>,
    /// What each call costs.
    usage: Option<Usage>,
    unpaid: Vec<Usage>,
    seen: Arc<Mutex<Seen>>,
}

/// The words of a request, and the answers to it.
type Script = (String, VecDeque<Vec<ToolCall>>);

/// What a [`MockBrain`] was asked.
#[derive(Debug, Default)]
pub struct Seen {
    pub requests: Vec<AgentRequest>,
    /// The quick questions, with their state.
    pub wishes: Vec<(Quick, Value)>,
}

impl MockBrain {
    pub fn new(answers: Vec<Vec<ToolCall>>) -> Self {
        MockBrain { answers: answers.into(), ..MockBrain::default() }
    }

    /// Gives each request its own answers, so that several agents can work at the same time and it
    /// doesn't matter which of them is faster.
    pub fn for_requests(scripts: Vec<(&str, Vec<Vec<ToolCall>>)>) -> Self {
        let scripts = scripts.into_iter().map(|(prompt, answers)| (prompt.into(), answers.into()));
        MockBrain { scripts: Arc::new(Mutex::new(scripts.collect())), ..MockBrain::default() }
    }

    /// What it says when somebody wants ideas, one list for each time.
    pub fn with_ideas(mut self, ideas: Vec<Vec<Idea>>) -> Self {
        self.quick.extend(ideas.into_iter().map(|ideas| Ok(QuickAnswer::Ideas(ideas))));
        self
    }

    /// What it changes when somebody has a quick question for changes. They come in one order with the ideas.
    pub fn with_changes(mut self, changes: Changes) -> Self {
        self.quick.push_back(Ok(QuickAnswer::Changes(changes)));
        self
    }

    /// The same with cells for a column.
    pub fn with_cells(mut self, cells: Cells) -> Self {
        self.quick.push_back(Ok(QuickAnswer::Cells(cells)));
        self
    }

    /// After these answers it fails once like this.
    pub fn with_failure(mut self, why: &str) -> Self {
        self.quick.push_back(Err(OsError::Brain(why.into())));
        self
    }

    /// Makes every call cost this.
    pub fn with_usage(mut self, usage: Usage) -> Self {
        self.usage = Some(usage);
        self
    }

    /// Keep this to look at the requests after the runtime took the brain.
    pub fn seen(&self) -> Arc<Mutex<Seen>> {
        self.seen.clone()
    }
}

impl Brain for MockBrain {
    fn another(&self) -> Option<Box<dyn Brain>> {
        let (scripts, seen) = (self.scripts.clone(), self.seen.clone());
        let is_empty = scripts.lock().unwrap_or_else(PoisonError::into_inner).is_empty();
        let usage = self.usage.clone();
        (!is_empty)
            .then(|| Box::new(MockBrain { scripts, seen, usage, ..MockBrain::default() }) as _)
    }

    fn quick(
        &mut self,
        about: Quick,
        state: &Value,
        pictures: &[PictureForModel],
    ) -> Result<QuickAnswer, OsError> {
        let names: Vec<&str> = pictures.iter().map(|picture| picture.name.as_str()).collect();
        let mut state = state.clone();
        if !names.is_empty() {
            state["pictures"] = json!(names);
        }
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.wishes.push((about, state));
        self.unpaid.extend(self.usage.clone());
        self.quick.pop_front().unwrap_or(Ok(QuickAnswer::Ideas(Vec::new())))
    }

    fn reason(
        &mut self,
        request: &AgentRequest,
        _tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.requests.push(request.clone());
        self.unpaid.extend(self.usage.clone());
        let mut scripts = self.scripts.lock().unwrap_or_else(PoisonError::into_inner);
        let script = scripts.iter_mut().find(|(prompt, _)| *prompt == request.prompt);
        let answers = script.map_or(&mut self.answers, |(_, answers)| answers);
        Ok(answers.pop_front().unwrap_or_default())
    }

    fn take_usage(&mut self) -> Vec<Usage> {
        std::mem::take(&mut self.unpaid)
    }
}

/// One line of a trace file.
#[derive(Serialize, Deserialize)]
struct Line {
    tier: Tier,
    /// `{ about, state }` for a quick question, an [`AgentRequest`] for the architect.
    request: Value,
    /// A [`QuickAnswer`], or the architect's [`Answer`].
    response: Value,
}

/// The architect's response: a list of tool calls, or `{ "error": "..." }`.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Answer {
    Calls(Vec<ToolCall>),
    Failed { error: String },
}

/// Passes every call to another brain and writes it to a file, one JSON object per line. The
/// file has everything that the brain saw, so it may contain private text.
pub struct RecordingBrain {
    inner: Box<dyn Brain>,
    file: File,
}

impl RecordingBrain {
    /// Starts a new trace. An old one at the same path is replaced.
    pub fn new(inner: Box<dyn Brain>, path: &Path) -> Result<Self, OsError> {
        let file = File::create(path).map_err(|error| trace_error(path, error))?;
        Ok(RecordingBrain { inner, file })
    }

    fn write(&mut self, tier: Tier, request: Value, response: Value) -> Result<(), OsError> {
        let line = serde_json::to_string(&Line { tier, request, response })?;
        writeln!(self.file, "{line}")
            .map_err(|error| OsError::Brain(format!("can't write the trace: {error}")))
    }
}

impl Brain for RecordingBrain {
    fn name(&self) -> String {
        self.inner.name()
    }

    /// Answers that can't be written are not used: the trace must tell the whole story.
    fn quick(
        &mut self,
        about: Quick,
        state: &Value,
        pictures: &[PictureForModel],
    ) -> Result<QuickAnswer, OsError> {
        let answer = self.inner.quick(about, state, pictures);
        let request = json!({ "about": about, "state": state });
        let written = match &answer {
            Ok(answer) => json!(answer),
            Err(OsError::Brain(error)) => json!({ "error": error }),
            Err(error) => json!({ "error": error.to_string() }),
        };
        self.write(Tier::Bouncer, request, written)?;
        answer
    }

    fn reason(
        &mut self,
        request: &AgentRequest,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        let result = self.inner.reason(request, tell);
        let answer = match &result {
            Ok(calls) => Answer::Calls(calls.clone()),
            Err(OsError::Brain(error)) => Answer::Failed { error: error.clone() },
            Err(error) => Answer::Failed { error: error.to_string() },
        };
        self.write(Tier::Architect, json!(request), json!(answer))?;
        result
    }

    fn take_usage(&mut self) -> Vec<Usage> {
        self.inner.take_usage()
    }

    fn check(&mut self) -> Result<(), OsError> {
        self.inner.check()
    }
}

/// Gives the answers of a recorded trace again, in order, without looking at the requests.
pub struct ReplayBrain {
    quick: VecDeque<Result<QuickAnswer, OsError>>,
    answers: VecDeque<Answer>,
}

impl ReplayBrain {
    pub fn from_file(path: &Path) -> Result<Self, OsError> {
        let text = fs::read_to_string(path).map_err(|error| trace_error(path, error))?;
        let mut brain = ReplayBrain { quick: VecDeque::new(), answers: VecDeque::new() };
        for (number, line) in (1..).zip(text.lines()).filter(|(_, line)| !line.trim().is_empty()) {
            brain
                .add(line)
                .map_err(|error| trace_error(path, format!("line {number}: {error}")))?;
        }
        Ok(brain)
    }

    fn add(&mut self, line: &str) -> Result<(), OsError> {
        let Line { tier, response, .. } = serde_json::from_str(line)?;
        match tier {
            Tier::Bouncer => self.quick.push_back(match response["error"].as_str() {
                Some(error) => Err(OsError::Brain(error.into())),
                None => Ok(serde_json::from_value(response)?),
            }),
            Tier::Architect => self.answers.push_back(serde_json::from_value(response)?),
        }
        Ok(())
    }
}

impl Brain for ReplayBrain {
    fn name(&self) -> String {
        "a recording".into()
    }

    fn quick(
        &mut self,
        _about: Quick,
        _state: &Value,
        _: &[PictureForModel],
    ) -> Result<QuickAnswer, OsError> {
        self.quick.pop_front().unwrap_or(Ok(QuickAnswer::Ideas(Vec::new())))
    }

    fn reason(
        &mut self,
        _request: &AgentRequest,
        _tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        match self.answers.pop_front() {
            Some(Answer::Calls(calls)) => Ok(calls),
            Some(Answer::Failed { error }) => Err(OsError::Brain(error)),
            None => Err(OsError::Brain("the recorded trace has no more answers".into())),
        }
    }
}

fn trace_error(path: &Path, error: impl ToString) -> OsError {
    OsError::Brain(format!("trace {}: {}", path.display(), error.to_string()))
}

#[cfg(test)]
mod tests {
    use os_core::Mode;

    use super::*;

    fn request() -> AgentRequest {
        AgentRequest {
            task_id: "task-1".into(),
            window_id: "notes".into(),
            prompt: "help".into(),
            now: String::new(),
            language: Default::default(),
            about_person: String::new(),
            background: false,
            mode: Mode::default(),
            on_copy: None,
            target: None,
            given: Vec::new(),
            small_model: false,
            just_did: Vec::new(),
            input: None,
            copied: None,
            state: json!({}),
            ui_tree: json!({}),
            code: Vec::new(),
            desktop: json!(null),
            files: Vec::new(),
            services: Vec::new(),
            skills: Vec::new(),
            people: Vec::new(),
            messages: vec![],
            fields: Default::default(),
            work: Value::Null,
            happened: Value::Null,
            earlier: vec![],
            history: vec![],
        }
    }

    #[test]
    fn a_trace_repeats_both_tiers_and_the_errors() {
        let folder = tempfile::tempdir().unwrap();
        let (first, second) = (folder.path().join("1.jsonl"), folder.path().join("2.jsonl"));
        let call = ToolCall::RunCommand { command: "ls".into(), network: false };
        let idea = Idea { label: "Save".into(), msg_type: "save".into(), payload: json!({}) };
        let (about, ideas) = (Quick::Window, vec![idea]);

        let mock = MockBrain::new(vec![vec![call.clone()]])
            .with_ideas(vec![ideas.clone()])
            .with_failure("HTTP 404");
        let mut brain: Box<dyn Brain> =
            Box::new(RecordingBrain::new(Box::new(mock), &first).unwrap());
        for path in [None, Some(&first), Some(&second)] {
            if let Some(path) = path {
                brain = Box::new(ReplayBrain::from_file(path).unwrap());
            }
            if path == Some(&first) {
                brain = Box::new(RecordingBrain::new(brain, &second).unwrap());
            }
            assert_eq!(brain.quick(about, &json!({}), &[]), Ok(QuickAnswer::Ideas(ideas.clone())));
            let failure = Err(OsError::Brain("HTTP 404".into()));
            assert_eq!(brain.quick(about, &json!({}), &[]), failure);
            assert_eq!(brain.reason(&request(), &mut |_| {}), Ok(vec![call.clone()]));
            match path {
                None => assert_eq!(brain.reason(&request(), &mut |_| {}), Ok(vec![])),
                Some(_) => {
                    assert_eq!(brain.reason(&request(), &mut |_| {}), Ok(vec![]));
                    let error = brain.reason(&request(), &mut |_| {}).unwrap_err().to_string();
                    assert_eq!(error, "brain error: the recorded trace has no more answers");
                }
            }
        }
    }

    #[test]
    fn a_broken_trace_names_the_line() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("trace.jsonl");
        fs::write(&path, "\n{ \"tier\": \"poet\" }\n").unwrap();
        let error = ReplayBrain::from_file(&path).err().unwrap().to_string();
        assert!(error.contains("trace.jsonl: line 2"), "{error}");
        assert!(ReplayBrain::from_file(Path::new("/nowhere")).is_err());
    }
}

//! Brains for tests and experiments: one with scripted answers, one that writes down what
//! another brain says, and one that says it again.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use os_core::{
    AgentRequest, BouncerDecision, Brain, EventRecord, OsError, Progress, Tier, ToolCall, Usage,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Gives scripted answers in order. After the last one it has nothing more to say: tier 2
/// ignores everything, and tier 3 is done.
#[derive(Default)]
pub struct MockBrain {
    answers: VecDeque<Vec<ToolCall>>,
    /// The answers to each request, for several agents at once. Shared by all brains for them.
    scripts: Arc<Mutex<Vec<Script>>>,
    decisions: VecDeque<Result<BouncerDecision, OsError>>,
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
    pub events: Vec<(EventRecord, Value)>,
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

    /// What tier 2 says next.
    pub fn with_decisions(mut self, decisions: Vec<BouncerDecision>) -> Self {
        self.decisions.extend(decisions.into_iter().map(Ok));
        self
    }

    /// Then tier 2 fails once like this.
    pub fn with_failure(mut self, why: &str) -> Self {
        self.decisions.push_back(Err(OsError::Brain(why.into())));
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

    fn classify_event(
        &mut self,
        event: &EventRecord,
        state: &Value,
    ) -> Result<BouncerDecision, OsError> {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.events.push((event.clone(), state.clone()));
        self.unpaid.extend(self.usage.clone());
        self.decisions.pop_front().unwrap_or(Ok(BouncerDecision::Ignore))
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
    /// `{ event, state }` for the bouncer, an [`AgentRequest`] for the architect.
    request: Value,
    /// A [`BouncerDecision`], or the architect's [`Answer`].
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

    /// A decision that can't be written is not used: the trace must tell the whole story.
    fn classify_event(
        &mut self,
        event: &EventRecord,
        state: &Value,
    ) -> Result<BouncerDecision, OsError> {
        let decision = self.inner.classify_event(event, state);
        let request = json!({ "event": event, "state": state });
        let answer = match &decision {
            Ok(decision) => json!(decision),
            Err(OsError::Brain(error)) => json!({ "error": error }),
            Err(error) => json!({ "error": error.to_string() }),
        };
        self.write(Tier::Bouncer, request, answer)?;
        decision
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
    decisions: VecDeque<Result<BouncerDecision, OsError>>,
    answers: VecDeque<Answer>,
}

impl ReplayBrain {
    pub fn from_file(path: &Path) -> Result<Self, OsError> {
        let text = fs::read_to_string(path).map_err(|error| trace_error(path, error))?;
        let mut brain = ReplayBrain { decisions: VecDeque::new(), answers: VecDeque::new() };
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
            Tier::Bouncer => self.decisions.push_back(match response["error"].as_str() {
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

    fn classify_event(
        &mut self,
        _event: &EventRecord,
        _state: &Value,
    ) -> Result<BouncerDecision, OsError> {
        self.decisions.pop_front().unwrap_or(Ok(BouncerDecision::Ignore))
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
    use os_core::{Actor, Message, Mode};

    use super::*;

    fn request() -> AgentRequest {
        AgentRequest {
            task_id: "task-1".into(),
            window_id: "notes".into(),
            prompt: "help".into(),
            now: String::new(),
            language: Default::default(),
            background: false,
            mode: Mode::default(),
            on_copy: None,
            target: None,
            small_model: false,
            input: None,
            copied: None,
            state: json!({}),
            ui_tree: json!({}),
            code: Vec::new(),
            desktop: json!(null),
            files: Vec::new(),
            services: Vec::new(),
            people: Vec::new(),
            messages: vec![],
            fields: Default::default(),
            earlier: vec![],
            history: vec![],
        }
    }

    #[test]
    fn a_trace_repeats_both_tiers_and_the_errors() {
        let folder = tempfile::tempdir().unwrap();
        let (first, second) = (folder.path().join("1.jsonl"), folder.path().join("2.jsonl"));
        let call = ToolCall::RunCommand { command: "ls".into(), network: false };
        let decision = BouncerDecision::WakeLlm { prompt: "tidy up".into() };
        let message = Message::new(Actor::Human, "notes", "save", json!({}));
        let event = EventRecord { seq: 1, at_ms: 1, message };

        let mock = MockBrain::new(vec![vec![call.clone()]])
            .with_decisions(vec![decision.clone()])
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
            assert_eq!(brain.classify_event(&event, &json!({})), Ok(decision.clone()));
            let failure = Err(OsError::Brain("HTTP 404".into()));
            assert_eq!(brain.classify_event(&event, &json!({})), failure);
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

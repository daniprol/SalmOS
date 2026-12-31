//! A program of others as a [`Brain`]. It works on its own for minutes, and the harness asks it for the next tool
//! call. So [`Brain::reason`] waits until the program wants something from SalmOS, gives that to the harness as a
//! tool call, and hands the result back the next time.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use os_core::{
    AgentRequest, Brain, OsError, Progress, Quick, QuickAnswer, Started, ToolCall, ToolResult, tr,
    tr_with,
};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::lines::{Event, Lines};
use super::news::{News, Step};
use super::offer::Offer;
use crate::gateway::Provider;

/// The first start can take a while on a slow disk.
const START: Duration = Duration::from_secs(90);
/// Of the protocol. Newer ones are still a draft.
const PROTOCOL: u64 = 1;

/// What the brain has to know about its program, and what the program has to know about SalmOS.
#[derive(Clone)]
pub struct Manner {
    /// For people.
    pub name: &'static str,
    /// Whose models it uses, for the prices.
    pub provider: Provider,
    /// The person has a plan for it, so a call costs nothing more.
    pub has_plan: bool,
    /// How it signs in with a key, if it doesn't find that itself.
    pub sign_in: Option<Value>,
    /// The mode in which it changes files without asking, because it works on a copy.
    pub mode: &'static str,
    /// More about the session that only this program understands.
    pub session: Value,
    pub teach: Teach,
}

/// What the harness gives to a model. The programs get it too.
#[derive(Clone)]
pub struct Teach {
    /// The tools, as [`crate::gateway::GatewayConfig`] has them.
    pub tools: Value,
    /// How SalmOS works.
    pub guide: String,
    /// A request as text.
    pub render: fn(&AgentRequest) -> String,
}

/// What the last tool call was for.
enum Waiting {
    Tool(oneshot::Sender<ToolResult>),
    /// The question with this number, and what can be answered.
    Question(Value, Value),
}

pub struct ProgramBrain {
    manner: Manner,
    folder: String,
    last_words: Arc<dyn Fn() -> String + Send + Sync>,
    lines: Lines,
    events: Receiver<Event>,
    /// What came while it started.
    early: VecDeque<Event>,
    /// It ends with the brain. `None` when it could not start.
    offer: Result<Offer, OsError>,
    session: Option<String>,
    /// The number of the request that it works on.
    turn: Option<u64>,
    waiting: Option<Waiting>,
    news: News,
    _in_use: Arc<()>,
}

impl ProgramBrain {
    /// `in_use` is held for as long as it works.
    pub fn new(manner: Manner, started: Started, in_use: Arc<()>) -> ProgramBrain {
        let (sender, events) = channel();
        let Teach { tools, guide, .. } = &manner.teach;
        ProgramBrain {
            offer: Offer::start(tools, guide.clone(), sender.clone()),
            lines: Lines::open(started.input, started.output, sender),
            folder: started.folder.to_string_lossy().into(),
            last_words: started.last_words,
            manner,
            events,
            early: VecDeque::new(),
            session: None,
            turn: None,
            waiting: None,
            news: News::default(),
            _in_use: in_use,
        }
    }

    /// Asks for something that comes at once, and waits for it.
    fn get(&mut self, method: &str, params: Value) -> Result<Value, OsError> {
        let id = self.lines.ask(method, params)?;
        loop {
            match self.events.recv_timeout(START) {
                Ok(Event::Said(message)) if is_answer(&message, id) => {
                    return self.result(message);
                }
                Ok(Event::Ended) => return Err(self.ended()),
                Ok(event) => self.early.push_back(event),
                Err(_) => return Err(self.problem(tr("it doesn't answer"))),
            }
        }
    }

    fn open(&mut self) -> Result<String, OsError> {
        let server = self.offer.as_ref().map_err(Clone::clone)?.for_program();
        let own = json!({ "name": "SalmOS", "version": env!("CARGO_PKG_VERSION") });
        let can = json!({
            "fs": { "readTextFile": false, "writeTextFile": false },
            "terminal": false,
            "session": { "tokenUsage": {} },
        });
        let params =
            json!({ "protocolVersion": PROTOCOL, "clientInfo": own, "clientCapabilities": can });
        let about = self.get("initialize", params)?;
        if about["protocolVersion"] != PROTOCOL {
            return Err(self.problem(tr("it speaks another version of the protocol")));
        }
        if let Some(sign_in) = self.manner.sign_in.clone() {
            self.get("authenticate", sign_in)?;
        }
        let mut params = json!({ "cwd": self.folder, "mcpServers": [server] });
        if let (Some(params), Some(own)) = (params.as_object_mut(), self.manner.session.as_object())
        {
            params.extend(own.clone());
        }
        let session = self.get("session/new", params)?;
        let id = session["sessionId"].as_str().unwrap_or_default().to_string();
        self.news.model = model_of(&session);
        if session["modes"]["currentModeId"] != self.manner.mode {
            let params = json!({ "sessionId": id, "modeId": self.manner.mode });
            self.get("session/set_mode", params)?;
        }
        Ok(id)
    }

    fn prompt(&mut self, text: String) -> Result<(), OsError> {
        let session = match &self.session {
            Some(session) => session.clone(),
            None => self.open()?,
        };
        let prompt = [json!({ "type": "text", "text": text })];
        let params = json!({ "sessionId": session, "prompt": prompt });
        self.session = Some(session);
        self.news.words.clear();
        self.turn = Some(self.lines.ask("session/prompt", params)?);
        Ok(())
    }

    /// Gives the program what it waits for, or a new request.
    fn go_on(&mut self, request: &AgentRequest) -> Result<(), OsError> {
        let last = request.history.last().map(|(_, result)| result);
        match (self.waiting.take(), last) {
            (Some(Waiting::Tool(answer)), Some(result)) => {
                // It fails when the program doesn't want it anymore.
                let _ = answer.send(result.clone());
                Ok(())
            }
            (Some(Waiting::Question(id, options)), Some(result)) => {
                self.lines.answer(&id, choice(&options, result.ok))
            }
            // What it said was no good answer.
            (None, Some(result)) if self.session.is_some() => {
                self.prompt(result.output.as_str().unwrap_or_default().into())
            }
            _ => self.prompt((self.manner.teach.render)(request)),
        }
    }

    /// The next thing that the harness has to do. `None` when there is nothing yet.
    fn take(
        &mut self,
        event: Event,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Option<ToolCall>, OsError> {
        let message = match event {
            Event::Ended => return Err(self.ended()),
            Event::Called(call, answer) => {
                self.waiting = Some(Waiting::Tool(answer));
                return Ok(Some(call));
            }
            Event::Said(message) => message,
        };
        if self.turn.is_some_and(|turn| is_answer(&message, turn)) {
            self.turn = None;
            return self.end_turn(message).map(Some);
        }
        let (id, params) = (&message["id"], &message["params"]);
        match message["method"].as_str() {
            Some("session/update") => {
                let has_plan = self.manner.has_plan;
                let mut tell = |progress| match progress {
                    Progress::Used(mut usage) if has_plan => {
                        usage.cost_usd = Some(0.0);
                        tell(Progress::Used(usage));
                    }
                    progress => tell(progress),
                };
                self.news.take(&params["update"], self.manner.provider, &mut tell);
            }
            Some("session/request_permission") => {
                let step = self.news.step(&params["toolCall"]);
                if step.is_ours || step.stays_in_copy() {
                    self.lines.answer(id, choice(&params["options"], true))?;
                    return Ok(None);
                }
                self.waiting = Some(Waiting::Question(id.clone(), params["options"].clone()));
                return Ok(Some(self.question(&step)));
            }
            Some(method) if !id.is_null() => self.lines.refuse(id, method)?,
            _ => {}
        }
        Ok(None)
    }

    fn question(&self, step: &Step) -> ToolCall {
        ToolCall::LetProgram {
            name: self.manner.name.into(),
            what: step.what(),
            is_command: step.is_command(),
        }
    }

    /// It has nothing more to do. Its last words are the answer.
    fn end_turn(&mut self, message: Value) -> Result<ToolCall, OsError> {
        let result = self.result(message)?;
        let words = std::mem::take(&mut self.news.words);
        let problem = match result["stopReason"].as_str().unwrap_or_default() {
            "refusal" => tr("it refused"),
            "max_tokens" | "max_turn_requests" => tr("it reached a limit of its own"),
            "cancelled" => tr("it was stopped"),
            _ => "",
        };
        if !problem.is_empty() {
            return Err(self.problem(problem));
        }
        let words = without_links(words.trim(), &self.folder);
        Ok(ToolCall::Reply { text: if words.is_empty() { tr("Done.").into() } else { words } })
    }

    fn result(&self, mut message: Value) -> Result<Value, OsError> {
        if message["error"].is_null() {
            return Ok(message["result"].take());
        }
        let error = &message["error"];
        let more = [&error["data"]["message"], &error["data"]["details"], &error["data"]];
        let more = more.iter().find_map(|it| it.as_str());
        let text = error["message"].as_str().unwrap_or_default();
        let text = more.map_or(text.to_string(), |more| format!("{text}: {more}"));
        Err(self.problem(&text))
    }

    fn ended(&self) -> OsError {
        let words = (self.last_words)();
        // Node.js says after the error where it was, and which Node.js it is.
        let mut lines = words.lines().map(str::trim).filter(|line| !line.is_empty());
        let last = lines.clone().rfind(|line| line.contains("Error: ")).or(lines.next_back());
        self.problem(last.unwrap_or(tr("it ended")))
    }

    fn problem(&self, why: &str) -> OsError {
        OsError::Brain(tr_with("{name}: {why}", &[("name", &self.manner.name), ("why", &why)]))
    }
}

impl Brain for ProgramBrain {
    /// These programs work on requests, and nobody asks them for ideas.
    fn quick(&mut self, _: Quick, _: &Value) -> Result<QuickAnswer, OsError> {
        Err(self.problem("it has no quick answers"))
    }

    fn reason(
        &mut self,
        request: &AgentRequest,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        self.go_on(request)?;
        loop {
            let event = match self.early.pop_front() {
                Some(event) => event,
                // It may think for as long as it wants. The person can stop it, and then its streams end.
                None => self.events.recv().unwrap_or(Event::Ended),
            };
            if let Some(call) = self.take(event, tell)? {
                return Ok(vec![call]);
            }
        }
    }

    fn name(&self) -> String {
        self.manner.name.into()
    }
}

fn is_answer(message: &Value, id: u64) -> bool {
    message["id"] == id && message["method"].is_null()
}

/// The answer to a question, for this time only: SalmOS remembers itself what the person allowed for longer.
fn choice(options: &Value, is_allowed: bool) -> Value {
    let kind = if is_allowed { "allow_once" } else { "reject_once" };
    let option = options.as_array().into_iter().flatten().find(|option| option["kind"] == kind);
    match option {
        Some(option) => {
            json!({ "outcome": { "outcome": "selected", "optionId": option["optionId"] } })
        }
        None => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}

/// Links to files in the copy are of no use when it is gone, so `[a.txt](/copy/a.txt)` becomes `a.txt`.
fn without_links(text: &str, folder: &str) -> String {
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
fn model_of(session: &Value) -> String {
    let options = session["configOptions"].as_array().into_iter().flatten();
    let chosen = options.into_iter().find(|option| option["id"] == "model");
    let model = chosen.map_or(&session["models"]["currentModelId"], |it| &it["currentValue"]);
    // Some add how much it thinks, such as `gpt-6-luna[high]`.
    model.as_str().unwrap_or_default().split('[').next().unwrap_or_default().into()
}

//! Who answers for the agent: a recording, a program with a live model, or a model over the gateway of SalmOS.

use std::collections::{HashMap, VecDeque};
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;

use os_adapters::gateway::{Gateway, GatewayConfig, Provider};
use os_core::{AgentRequest, Brain, PictureForModel, Quick, QuickAnswer};
use os_engine::harness::prompt;
use serde_json::{Value, json};

pub enum Model {
    /// The answers in order, one per line, without looking at the questions.
    Recorded(VecDeque<Value>),
    Program(Program),
    Gateway(Box<Live>),
}

/// A real model that is asked in the same way as on the desktop of a person.
pub struct Live {
    config: GatewayConfig,
    /// One for each request, as in SalmOS.
    brains: HashMap<String, Gateway>,
    recording: File,
    pub spent: Spent,
}

/// What a live model needed.
#[derive(Default, Clone, Copy)]
pub struct Spent {
    pub seconds: f64,
    pub input: u64,
    pub cached: u64,
    pub output: u64,
    pub dollars: f64,
}

/// It gets a question of SalmOS on each line, and answers each with one line.
pub struct Program {
    child: Child,
    questions: ChildStdin,
    answers: BufReader<ChildStdout>,
    recording: File,
}

impl Model {
    pub fn recorded(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
        let answers =
            text.lines().map(|line| serde_json::from_str(line).map_err(|e| e.to_string()));
        Ok(Model::Recorded(answers.collect::<Result<_, _>>()?))
    }

    /// `words` is a command with arguments. In `folder` it leaves the recording, `answers.jsonl`.
    pub fn program(words: &str, folder: &Path) -> Result<Self, String> {
        let mut words = words.split_whitespace();
        let mut command = Command::new(words.next().ok_or("SALMOS_EVAL_MODEL is empty")?);
        command.args(words).env("SALMOS_EVAL_FOLDER", folder);
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().map_err(|error| format!("the model: {error}"))?;
        Ok(Model::Program(Program {
            questions: child.stdin.take().unwrap(),
            answers: BufReader::new(child.stdout.take().unwrap()),
            recording: File::create(folder.join("answers.jsonl")).map_err(|e| e.to_string())?,
            child,
        }))
    }

    /// The model that the variables name which `salmos --help` lists for `--brain http`.
    pub fn gateway(folder: &Path) -> Result<Self, String> {
        let variable = |name: &str| env::var(name).ok().filter(|value| !value.is_empty());
        let address = variable("SALMOS_BRAIN_URL").ok_or("SALMOS_BRAIN_URL is missing")?;
        let key = variable("SALMOS_BRAIN_KEY");
        let mut config =
            GatewayConfig::new(Provider::of_address(&address), Arc::new(move || Ok(key.clone())));
        config.base_url = address;
        config.architect_model = variable("SALMOS_MODEL").ok_or("SALMOS_MODEL is missing")?;
        config.architect_effort = variable("SALMOS_EFFORT").unwrap_or_default();
        config.system_prompt = prompt::system_prompt();
        config.tools = prompt::tool_schemas();
        config.quick_prompt = prompt::quick_prompt;
        config.render = |request| {
            prompt::render_request(&AgentRequest { history: Vec::new(), ..request.clone() })
        };
        let recording = File::create(folder.join("answers.jsonl"));
        Ok(Model::Gateway(Box::new(Live {
            config,
            brains: HashMap::new(),
            recording: recording.map_err(|error| error.to_string())?,
            spent: Spent::default(),
        })))
    }

    /// What a live model needed so far.
    pub fn spent(&self) -> Option<Spent> {
        if let Model::Gateway(live) = self { Some(live.spent) } else { None }
    }

    /// The answer to a question, with its number.
    pub fn answer(&mut self, question: &Value) -> Result<Value, String> {
        let mut answer = match self {
            Model::Recorded(answers) => {
                answers.pop_front().ok_or("the recording has no more answers")?
            }
            Model::Program(program) => program.answer(question)?,
            Model::Gateway(live) => live.answer(question)?,
        };
        answer["id"] = question["id"].clone();
        Ok(answer)
    }
}

impl Live {
    fn answer(&mut self, question: &Value) -> Result<Value, String> {
        let wrong = |error| format!("the question {question}: {error}");
        let config = &self.config;
        let brains = &mut self.brains;
        let new = || Gateway::new(config.clone());
        // A quick question has no request, see `os_core::Quick`.
        let (brain, answer) = if question["request"].is_null() {
            let about: Quick = serde_json::from_value(question["about"].clone()).map_err(wrong)?;
            let pictures: Vec<PictureForModel> = match &question["pictures"] {
                Value::Null => Vec::new(),
                all => serde_json::from_value(all.clone()).map_err(wrong)?,
            };
            let brain = brains.entry(String::new()).or_insert_with(new);
            let answer =
                brain.quick(about, &question["state"], &pictures).map(|answer| match answer {
                    QuickAnswer::Ideas(ideas) => json!({ "ideas": ideas }),
                    QuickAnswer::Changes(changes) => json!(changes),
                    QuickAnswer::Cells(cells) => json!(cells),
                });
            (brain, answer)
        } else {
            let request: AgentRequest =
                serde_json::from_value(question["request"].clone()).map_err(wrong)?;
            let brain = brains.entry(request.task_id.clone()).or_insert_with(new);
            let calls = brain.reason(&request, &mut |_| {});
            (brain, calls.map(|calls| json!({ "tools": calls })))
        };
        for usage in brain.take_usage() {
            self.spent.seconds += usage.latency_ms as f64 / 1000.0;
            self.spent.input += usage.input_tokens;
            self.spent.cached += usage.cached_tokens;
            self.spent.output += usage.output_tokens;
            self.spent.dollars += usage.cost_usd.unwrap_or_default();
        }
        let answer = answer.map_err(|error| error.to_string())?;
        writeln!(self.recording, "{answer}").map_err(|error| error.to_string())?;
        Ok(answer)
    }
}

impl Program {
    fn answer(&mut self, question: &Value) -> Result<Value, String> {
        writeln!(self.questions, "{question}").map_err(|error| format!("the model: {error}"))?;
        let mut line = String::new();
        self.answers.read_line(&mut line).map_err(|error| format!("the model: {error}"))?;
        let mut answer: Value = serde_json::from_str(&line)
            .map_err(|error| format!("the model said {line:?}: {error}"))?;
        answer.as_object_mut().ok_or("the model's answer is no object")?.remove("id");
        writeln!(self.recording, "{answer}").map_err(|error| error.to_string())?;
        Ok(answer)
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

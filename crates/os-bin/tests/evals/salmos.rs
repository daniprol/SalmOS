//! The real program without a window. The runner types what the person does, and passes the questions for the
//! model on.

use std::fmt::{self, Display};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::model::{Model, Spent};
use crate::widgets::with_ids;

/// What SalmOS says about the calls after one that failed.
const SKIPPED: &str = "did not run, because a call before it in the same answer failed";
/// Longer than a live model needs for an answer.
const PATIENCE: Duration = Duration::from_secs(20 * 60);
/// How many times the person answers questions about one request at most.
const MOST_QUESTIONS: usize = 40;

pub struct Salmos {
    program: Child,
    stdin: ChildStdin,
    lines: Receiver<Value>,
    model: Model,
    log: File,
    /// A question of the agent that waits until the person has done something.
    open: Option<Value>,
    /// Whether the person works while the agent thinks.
    beside: bool,
    /// What the last command printed.
    output: String,
    /// How many calls the last answer of the model had.
    last_calls: usize,
    /// The last question for the model.
    question: Value,
    pub report: Report,
}

/// What happened, for the checks and for people.
#[derive(Default)]
pub struct Report {
    /// How often the model was asked.
    pub rounds: usize,
    /// All calls of the model.
    pub calls: Vec<Value>,
    /// Those that did not work, with the reason.
    pub failed: Vec<String>,
    /// What the agent asked the person.
    pub questions: Vec<String>,
    /// What it said at the end of each request.
    pub replies: Vec<String>,
    /// The letters of all questions for the model, without its instructions.
    letters: usize,
    /// How many seconds the person waited for the agent, with the time of SalmOS itself.
    waited: f64,
    /// What a live model needed, without the time of SalmOS itself.
    pub spent: Option<Spent>,
}

impl Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Report { rounds, calls, failed, questions, letters, waited, .. } = self;
        let (calls, failed, questions) = (calls.len(), failed.len(), questions.len());
        let size = letters / 1000;
        write!(
            f,
            "{rounds} rounds, {calls} calls, {failed} failed, {questions} questions, {size} kB read, \
             {waited:.1} s in all"
        )?;
        let Some(Spent { seconds, input, cached, output, dollars }) = self.spent else {
            return Ok(());
        };
        write!(
            f,
            ", {seconds:.1} s, {input} tokens in ({cached} cached), {output} out, ${dollars:.4}"
        )?;
        self.failed.iter().try_for_each(|problem| write!(f, "\n    {problem}"))
    }
}

impl Salmos {
    /// Its own files, such as the history, go into `folder`.
    pub fn start(files: &Path, folder: &Path, model: Model) -> Result<Self, String> {
        fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps");
        // Another build of it, to compare two versions while somebody works on the code.
        let program = std::env::var("SALMOS_EVAL_PROGRAM");
        let program = program.unwrap_or_else(|_| env!("CARGO_BIN_EXE_salmos").into());
        let mut command = Command::new(program);
        command.args(["--headless", "--brain", "stdio", "--allow-permit"]);
        command.arg("--apps").arg(apps).current_dir(folder);
        command.arg("--workspace").arg(files);
        for (flag, name) in [
            ("--data", "salmos.db"),
            ("--keys", "keys.json"),
            ("--drawer", "drawer"),
            ("--builds", "builds"),
        ] {
            command.arg(flag).arg(folder.join(name));
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut program = command.spawn().map_err(|error| error.to_string())?;
        let stdout = BufReader::new(program.stdout.take().unwrap());
        let (sender, lines) = channel();
        thread::spawn(move || {
            let lines = stdout.lines().map_while(Result::ok);
            lines
                .map_while(|line| serde_json::from_str(&line).ok())
                .all(|it| sender.send(it).is_ok())
        });
        Ok(Salmos {
            stdin: program.stdin.take().unwrap(),
            program,
            lines,
            model,
            log: File::create(folder.join("log.txt")).map_err(|error| error.to_string())?,
            open: None,
            beside: false,
            output: String::new(),
            last_calls: 0,
            question: Value::Null,
            report: Report::default(),
        })
    }

    /// One line of a task.
    pub fn step(&mut self, line: &str) -> Result<(), String> {
        let is_person = !line.starts_with("ask ") && !line.starts_with("start ");
        if is_person && line.contains('{') && !line.contains("{\"") {
            self.command("json")?;
            let desktop = serde_json::from_str(&self.output).map_err(|error| error.to_string())?;
            return self.step(&with_ids(line, &desktop)?);
        }
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let begin = Instant::now();
        let done = self.do_step(line, word, rest);
        if ["ask", "allow", "allow-all"].contains(&word) {
            self.report.waited += begin.elapsed().as_secs_f64();
        }
        done
    }

    fn do_step(&mut self, line: &str, word: &str, rest: &str) -> Result<(), String> {
        match word {
            "allow" => self.answer_questions("permit", rest),
            "allow-all" => self.answer_questions("permit always", rest),
            "round" => self.round(),
            "keep" => self.keep(),
            "install" => self.install(),
            "gone" => {
                self.command("tree")?;
                let is_there = self.output.to_lowercase().contains(&rest.to_lowercase());
                if is_there { Err(format!("{rest} is there\n{}", self.output)) } else { Ok(()) }
            }
            _ => {
                self.beside = word == "start" || self.beside && line != "wait";
                self.command(line)
            }
        }
    }

    /// Says yes to what has these words in it, and no to everything else, until the agent is done.
    fn answer_questions(&mut self, yes: &str, words: &str) -> Result<(), String> {
        for _ in 0..MOST_QUESTIONS {
            let Some((_, question)) = self.output.split_once("question: ") else { return Ok(()) };
            let is_fine = question.to_lowercase().contains(&words.to_lowercase());
            self.report.questions.push(question.to_string());
            self.command(if is_fine { yes } else { "deny" })?;
        }
        Err("the agent asks and asks".into())
    }

    /// Lets the agent think once and do what it wants, and then goes on beside it.
    fn round(&mut self) -> Result<(), String> {
        let question = match self.open.take() {
            Some(question) => question,
            None => self.next()?,
        };
        self.think(&question)?;
        loop {
            self.command("wait 0.1")?;
            let is_over = ["question: ", "agent: ", "agent failed: "];
            if self.open.is_some() || is_over.iter().any(|it| self.output.contains(it)) {
                return Ok(());
            }
        }
    }

    /// Keeps what the agent did on a copy, if it chose to work on one.
    fn keep(&mut self) -> Result<(), String> {
        if !self.report.calls.iter().any(|call| call["tool"] == "work_on_copy") {
            return Ok(());
        }
        ["open agents", "click agents copies", "click agents keep", "wait"]
            .iter()
            .try_for_each(|line| self.command(line))
    }

    /// Puts the new app into the drawer and opens it, if the agent chose to make it in the background.
    fn install(&mut self) -> Result<(), String> {
        if !self.report.calls.iter().any(|call| call["tool"] == "start_build") {
            return Ok(());
        }
        let clicks = ["install", "confirm", "open"].map(|id| format!("click agents {id}"));
        ["wait", "open agents", "click agents builds"]
            .into_iter()
            .chain(clicks.iter().map(String::as_str))
            .try_for_each(|line| self.command(line))
    }

    /// Types a command, and answers for the agent until the command is done.
    fn command(&mut self, line: &str) -> Result<(), String> {
        self.note(">", line);
        writeln!(self.stdin, "{line}").map_err(|error| error.to_string())?;
        if !self.beside
            && let Some(question) = self.open.take()
        {
            self.think(&question)?;
        }
        loop {
            let news = self.next()?;
            if let Some(output) = news["output"].as_str() {
                self.output = output.into();
                return if output.starts_with("error: ") { Err(output.into()) } else { Ok(()) };
            }
            if self.beside { self.open = Some(news) } else { self.think(&news)? }
        }
    }

    fn think(&mut self, question: &Value) -> Result<(), String> {
        let report = &mut self.report;
        if let Some(problem) = question["error"].as_str() {
            report.failed.push(problem.into());
        } else {
            report.rounds += 1;
            report.letters += question.to_string().len();
            // The history has all calls, and those of the last round are new.
            let history = question["request"]["history"].as_array().cloned().unwrap_or_default();
            let new = history.iter().rev().take(self.last_calls).rev();
            let failed = new.filter(|step| step[1]["ok"] == false && step[1]["output"] != SKIPPED);
            report
                .failed
                .extend(failed.map(|step| format!("{} -> {}", step[0], step[1]["output"])));
            self.question = question.clone();
        }
        let answer = self.model.answer(question)?;
        let calls = answer["tools"].as_array().cloned().unwrap_or_default();
        let replies = calls.iter().filter(|call| call["tool"] == "reply");
        self.report.replies.extend(replies.filter_map(|it| Some(it["text"].as_str()?.into())));
        // SalmOS shows the doubts about the cells of a table with the number of the row.
        let rows = answer["cells"].as_array().into_iter().flatten();
        let doubts = rows.filter_map(|row| Some((&row["row"], row["unsure"].as_str()?)));
        let doubts = doubts.filter(|(_, why)| !why.is_empty());
        self.report.replies.extend(doubts.map(|(row, why)| format!("{row}: {why}")));
        self.last_calls = calls.len();
        self.report.calls.extend(calls);
        self.note(">", &answer.to_string());
        writeln!(self.stdin, "{answer}").map_err(|error| error.to_string())
    }

    fn next(&mut self) -> Result<Value, String> {
        let line = self.lines.recv_timeout(PATIENCE).map_err(|error| match error {
            RecvTimeoutError::Timeout => "SalmOS says nothing".to_string(),
            RecvTimeoutError::Disconnected => "SalmOS has ended".to_string(),
        })?;
        self.note("<", line["output"].as_str().unwrap_or(&line.to_string()));
        Ok(line)
    }

    fn note(&mut self, sign: &str, text: &str) {
        let _ = writeln!(self.log, "{sign} {text}");
    }

    /// Reads a file as an agent does: an Excel file as text, with its formulas and their results. Only for a
    /// recorded model.
    pub fn read(&mut self, path: &str) -> Result<String, String> {
        let Model::Recorded(answers) = &mut self.model else { return Err("a live model".into()) };
        answers.push_back(json!({ "tools": [{ "tool": "fs_ops", "op": "read", "path": path }] }));
        answers.push_back(json!({ "tools": [{ "tool": "reply", "text": "read" }] }));
        self.command("ask desktop read")?;
        let result = &self.question["request"]["history"][0][1]["output"];
        result["content"].as_str().map(String::from).ok_or_else(|| result.to_string())
    }

    /// Ends the program, so that everything is saved.
    pub fn end(mut self) -> Result<Report, String> {
        self.command("wait")?;
        writeln!(self.stdin, "quit").map_err(|error| error.to_string())?;
        self.program.wait().map_err(|error| error.to_string())?;
        self.report.spent = self.model.spent();
        Ok(std::mem::take(&mut self.report))
    }
}

impl Drop for Salmos {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

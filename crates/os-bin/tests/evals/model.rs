//! Who answers for the agent: a recording, or a program with a live model.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::Value;

pub enum Model {
    /// The answers in order, one per line, without looking at the questions.
    Recorded(VecDeque<Value>),
    Program(Program),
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

    /// The answer to a question, with its number.
    pub fn answer(&mut self, question: &Value) -> Result<Value, String> {
        let mut answer = match self {
            Model::Recorded(answers) => {
                answers.pop_front().ok_or("the recording has no more answers")?
            }
            Model::Program(program) => program.answer(question)?,
        };
        answer["id"] = question["id"].clone();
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

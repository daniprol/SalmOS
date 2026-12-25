//! What the terminal shows and does: a line goes through its stages one after the other, and their
//! output is added to the lines above.

use std::collections::VecDeque;

use os_core::terminal::Cursor;
use os_core::ui::{LineStyle, TerminalLine};
use os_core::{Actor, Command, Message, ShellMode, UiNode, WindowInfo};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::folder::{ROOT, after_cd, in_folder, prompt};
use super::line::Line;
use super::pipe::{Stage, stages};
use crate::apps::OUTPUT_ID;
use crate::apps::plain_text::{plain_lines, wrapped};
use crate::apps::widgets::{page, send};
use crate::lua::console::{Answer, evaluate};

const WELCOME: &str = "Type a command. Up brings back earlier ones.";
const MAX_LINES: usize = 500;
/// How much of the output goes into the error that the agent gets.
const ERROR_LINES: usize = 3;
/// A command that took longer says so.
const LONG_SECONDS: u64 = 10;
/// The code of a program that Ctrl+C ended.
const STOPPED: i64 = 130;

/// The part that survives a new start.
#[derive(Serialize, Deserialize)]
pub struct Session {
    /// Where commands run, relative to the workspace. `.` is the workspace itself.
    pub folder: String,
    #[serde(flatten)]
    line: Line,
    lines: Vec<TerminalLine>,
    /// What was entered and has not finished, or waits for a person's permission.
    pub running: Option<String>,
    /// The exit code of the last command. `None` before the first one, and when it never ran.
    #[serde(default)]
    code: Option<i64>,
    #[serde(skip)]
    work: Work,
}

/// What goes on for the entered line.
#[derive(Default)]
struct Work {
    is_own: bool,
    stages: VecDeque<Stage>,
    /// The program that runs in the terminal, once it showed something.
    program: Option<Program>,
    /// What the agent was asked, until it answers.
    question: Option<String>,
    /// The size of the terminal, in letters.
    size: Option<(u16, u16)>,
}

struct Program {
    /// Its output starts at this line.
    from: usize,
    cursor: Option<Cursor>,
    /// All that shows while it has the whole terminal.
    screen: Option<Vec<TerminalLine>>,
}

impl Default for Session {
    fn default() -> Self {
        Session {
            folder: ROOT.into(),
            line: Line::default(),
            lines: vec![TerminalLine::new(WELCOME, LineStyle::Dim)],
            running: None,
            code: None,
            work: Work::default(),
        }
    }
}

impl Session {
    pub fn update(&mut self, msg: &Message, windows: &[WindowInfo]) -> Vec<Command> {
        let is_person = msg.actor == Actor::Human;
        match msg.msg_type.as_str() {
            // Only the OS brings results. Anybody else could put the person in another folder.
            "shell_output" | "shell_done" | "dir_listed" | "effect_failed" | "agent_done"
                if msg.actor != Actor::System => {}
            "line" => {
                if let Some(key) = msg.text("key") {
                    return self.press(key, is_person);
                }
                self.line.write(msg.text("value").unwrap_or_default(), is_person);
                // While a command runs, the next one waits on the line.
                if msg.payload.get("submit").is_some() && self.running.is_none() {
                    let size = |name| Some(msg.index(name)?.clamp(1, 500) as u16);
                    self.work.size = size("cols").zip(size("rows"));
                    let (command, is_own) = self.line.take();
                    return self.enter(&command, is_own, windows);
                }
            }
            // For agents: it leaves alone what the person is typing.
            "run" if self.running.is_none() => {
                return self.enter(msg.text("value").unwrap_or_default(), is_person, windows);
            }
            "shell_output" => self.show(msg),
            "shell_done" => return self.finish_command(msg, windows),
            // `cd` asked for this listing, to find out whether the folder exists.
            "dir_listed" => {
                self.end(0);
                self.folder = msg.text("path").unwrap_or(ROOT).into();
            }
            "agent_done" if msg.text("request") == self.work.question.as_deref() => {
                self.finish_question(msg);
            }
            "effect_failed" if self.running.is_some() => return self.fail(msg),
            _ => {}
        }
        Vec::new()
    }

    /// The keys that do more than change the text.
    fn press(&mut self, key: &str, is_person: bool) -> Vec<Command> {
        match key {
            "up" | "down" => self.line.recall(key == "up", is_person),
            "clear" => return self.clear(),
            "stop" if self.work.question.is_some() => return vec![send("os.cancel", json!({}))],
            "stop" if self.running.is_some() => return vec![send("os.stop", json!({}))],
            "stop" => drop(self.line.take()),
            _ => {}
        }
        Vec::new()
    }

    /// `is_own` tells whether the person at this computer wrote the line. The OS asks them before it
    /// runs the words of anybody else.
    fn enter(&mut self, line: &str, is_own: bool, windows: &[WindowInfo]) -> Vec<Command> {
        let line = line.trim();
        let entered = format!("{} {line}", prompt(&self.folder));
        self.add([TerminalLine::new(entered, LineStyle::Command)]);
        if line.is_empty() {
            return vec![clear_error()];
        }
        // Commands of others stay out, because bringing one back makes it the person's.
        if is_own {
            self.line.remember(line);
        }
        if line == "clear" {
            return self.clear();
        }
        let stages = stages(line);
        let mut commands = vec![clear_error()];
        self.code = None;
        let asks_agent = matches!(stages.back(), Some(Stage::Agent(_)));
        if asks_agent && !is_own {
            // Otherwise the agent could give itself work.
            self.print("only the person at this computer can ask the agent here", LineStyle::Error);
            self.code = Some(1);
            return commands;
        }
        self.running = Some(line.into());
        self.work = Work { is_own, stages, size: self.work.size, ..Work::default() };
        commands.extend(self.next_stage(None, windows));
        commands
    }

    /// Starts what comes next. `input` is the output of the stage before. After the last one it is
    /// printed.
    fn next_stage(&mut self, input: Option<String>, windows: &[WindowInfo]) -> Vec<Command> {
        let Some(stage) = self.work.stages.pop_front() else {
            self.print(&input.unwrap_or_default(), LineStyle::Output);
            self.end(self.code.unwrap_or(0));
            return Vec::new();
        };
        let is_last = self.work.stages.is_empty();
        match stage {
            Stage::Shell(command) => {
                if let Some(path) = after_cd(&command, &self.folder).filter(|_| is_last) {
                    return vec![Command::ListDir { path }];
                }
                let (cols, rows) = self.work.size.unwrap_or((80, 24));
                // Programs that write into a pipe leave out colors and don't wait for keys.
                let mode =
                    if is_last { ShellMode::Terminal { cols, rows } } else { ShellMode::Piped };
                let (command, ask_first) = (in_folder(&command, &self.folder), !self.work.is_own);
                vec![Command::RunShell { command, ask_first, mode }]
            }
            Stage::Lua(code) => match evaluate(&code, input.as_deref(), windows) {
                Ok(Answer::Text { text, value }) => {
                    let value = value.filter(|_| !is_last).map(|value| value.to_string());
                    self.next_stage(Some(value.unwrap_or(text)), windows)
                }
                Ok(Answer::Window(_)) if !is_last => {
                    self.print("a window can't go through a pipe", LineStyle::Error);
                    self.end(1);
                    Vec::new()
                }
                Ok(Answer::Window(view)) => {
                    self.end(0);
                    let show = json!({ "msg_type": "show", "payload": { "view": view } });
                    vec![send("os.open", json!({ "app": OUTPUT_ID, "message": show }))]
                }
                Err(error) => {
                    self.print(&error.to_string(), LineStyle::Error);
                    self.end(1);
                    Vec::new()
                }
            },
            Stage::Agent(request) if request.is_empty() => {
                self.print("what do you want to know? Write it after the `?`", LineStyle::Error);
                self.end(1);
                Vec::new()
            }
            Stage::Agent(request) => {
                self.work.question = Some(request.clone());
                vec![Command::AskAgent { prompt: request, input }]
            }
        }
    }

    /// Live output. It replaces what the program showed before, because programs also change what is
    /// on the screen already.
    fn show(&mut self, msg: &Message) {
        if self.running.is_none() {
            return;
        }
        let lines = lines_of(msg);
        let from = self.work.program.as_ref().map_or(self.lines.len(), |program| program.from);
        let cursor = Option::deserialize(&msg.payload["cursor"]).unwrap_or_default();
        let mut program = Program { from, cursor, screen: None };
        if msg.payload["full_screen"] == true {
            program.screen = Some(lines);
        } else {
            self.lines.truncate(from);
            let dropped = self.add(lines);
            program.from = from.saturating_sub(dropped);
            let line = |cursor: Cursor| (from + cursor.line).checked_sub(dropped);
            program.cursor = cursor.and_then(|it| Some(Cursor { line: line(it)?, ..it }));
        }
        self.work.program = Some(program);
    }

    fn finish_command(&mut self, msg: &Message, windows: &[WindowInfo]) -> Vec<Command> {
        let code = msg.payload.get("code").and_then(Value::as_i64).unwrap_or(1);
        let was_stopped = msg.payload["stopped"] == true || code == STOPPED;
        self.code = Some(code);
        let mut output = msg.text("stdout").unwrap_or_default().to_string();
        let problems = msg.text("stderr").unwrap_or_default();
        if msg.payload.get("lines").is_some() {
            if let Some(program) = self.work.program.take() {
                self.lines.truncate(program.from);
            }
            let lines = lines_of(msg);
            let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
            output = texts.join("\n");
            self.add(lines);
        }
        let seconds = msg.payload["seconds"].as_u64().unwrap_or_default();
        if seconds >= LONG_SECONDS {
            let (minutes, seconds) = (seconds / 60, seconds % 60);
            let minutes = if minutes > 0 { format!("{minutes} min ") } else { String::new() };
            self.print(&format!("took {minutes}{seconds} s"), LineStyle::Dim);
        }
        if was_stopped {
            self.print("stopped", LineStyle::Dim);
            self.end(STOPPED);
            return Vec::new();
        }
        if matches!(self.work.stages.front(), Some(Stage::Agent(_))) {
            // What went wrong is often all that the question is about.
            let failure = (code != 0).then(|| format!("(exit code {code})"));
            let parts = [Some(output), Some(problems.into()), failure].into_iter().flatten();
            let parts: Vec<String> = parts.filter(|part| !part.trim().is_empty()).collect();
            return self.next_stage(Some(parts.join("\n")), windows);
        }
        self.print(problems, if code == 0 { LineStyle::Output } else { LineStyle::Error });
        if !self.work.stages.is_empty() {
            return self.next_stage(Some(output), windows);
        }
        let command = self.running.clone().unwrap_or_else(|| "The command".into());
        self.end(code);
        if code == 0 {
            return Vec::new();
        }
        // The OS puts the Fix button behind this line, because the error below contains it.
        let failure = format!("failed with code {code}");
        self.print(&failure, LineStyle::Dim);
        let output = plain_lines(output.trim_end());
        let last = output.len().saturating_sub(ERROR_LINES);
        let mut error = format!("`{command}` {failure}");
        for line in &output[last..] {
            error = format!("{error}\n{line}");
        }
        vec![Command::ReportError { error }]
    }

    fn finish_question(&mut self, msg: &Message) {
        let columns = self.work.size.map_or(80, |(cols, _)| usize::from(cols));
        let reply = wrapped(msg.text("reply").unwrap_or_default(), columns);
        self.print(&reply, LineStyle::Output);
        let problem = msg.text("problem");
        self.print(problem.unwrap_or_default(), LineStyle::Error);
        self.end(i64::from(problem.is_some()));
    }

    /// Something that the line needs did not happen: the person said no, or a folder is missing.
    fn fail(&mut self, msg: &Message) -> Vec<Command> {
        let what = msg.text("cmd");
        if !matches!(what, Some("run_shell" | "list_dir" | "ask_agent")) {
            return Vec::new();
        }
        let line = self.running.clone().unwrap_or_default();
        self.end(1);
        self.code = None;
        let error = msg.text("error").unwrap_or("this did not work");
        self.print(error, LineStyle::Error);
        // It came at once, so `clear_error` has removed the one from the OS.
        let is_quick = what != Some("run_shell");
        let error = format!("`{line}`: {error}");
        if is_quick { vec![Command::ReportError { error }] } else { Vec::new() }
    }

    /// The line is done, and there is a prompt again.
    fn end(&mut self, code: i64) {
        self.running = None;
        self.code = Some(code);
        self.work = Work { size: self.work.size, ..Work::default() };
    }

    fn print(&mut self, output: &str, style: LineStyle) {
        self.add(plain_lines(output).into_iter().map(|text| TerminalLine::new(text, style)));
    }

    /// Returns how many of the oldest lines had to go.
    fn add(&mut self, lines: impl IntoIterator<Item = TerminalLine>) -> usize {
        self.lines.extend(lines);
        let too_many = self.lines.len().saturating_sub(MAX_LINES);
        self.lines.drain(..too_many);
        too_many
    }

    fn clear(&mut self) -> Vec<Command> {
        self.lines.clear();
        vec![clear_error()]
    }

    pub fn view(&self) -> UiNode {
        let program = self.work.program.as_ref();
        let screen = program.and_then(|program| program.screen.clone());
        let mut lines = screen.unwrap_or_else(|| self.lines.clone());
        if self.work.question.is_some() {
            lines.push(TerminalLine::new("asking the agent...", LineStyle::Dim));
        }
        let terminal = UiNode::Terminal {
            id: "line".into(),
            lines,
            prompt: prompt(&self.folder),
            value: self.line.draft.clone(),
            busy: self.running.is_some(),
            program: program.is_some(),
            cursor: program.and_then(|program| program.cursor),
            fix: false,
        };
        page("Terminal", 640, 360, vec![terminal])
    }
}

/// The lines in a message of the OS.
fn lines_of(msg: &Message) -> Vec<TerminalLine> {
    Vec::deserialize(&msg.payload["lines"]).unwrap_or_default()
}

/// The error belongs to the last command, so it goes away with the next one.
fn clear_error() -> Command {
    send("os.dismiss_error", json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_lines_are_kept() {
        let mut session = Session::default();
        let numbers: Vec<String> = (1..=600).map(|number| number.to_string()).collect();
        session.print(&numbers.join("\n"), LineStyle::Output);
        assert_eq!(session.lines.len(), MAX_LINES);
        assert_eq!(session.lines[0].text, "101");
    }
}

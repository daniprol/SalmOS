//! What an entered line does: it goes through its stages one after the other, and the output of the last
//! one is printed.

use os_core::ui::{LineStyle, TerminalLine};
use os_core::{Command, Message, ShellMode, WindowInfo, tr, tr_with};
use serde_json::{Value, json};

use super::folder::{after_cd, in_folder, prompt};
use super::pipe::{Stage, stages};
use super::session::{Session, Work, lines_of};
use crate::apps::OUTPUT_ID;
use crate::apps::plain_text::{plain_lines, wrapped};
use crate::apps::widgets::{dismiss_error, open_app, send};
use crate::lua::console::{Answer, evaluate};

/// How much of the output goes into the error that the agent gets.
const ERROR_LINES: usize = 3;
/// A command that took longer says so.
const LONG_SECONDS: u64 = 10;
/// The code of a program that Ctrl+C ended.
const STOPPED: i64 = 130;

/// `exit` or `exit 1`, alone on the line. Every command has a shell of its own, so as a part of a longer
/// command it ends only that one.
fn is_exit(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let code = |word: &str| word.parse::<i32>().is_ok();
    words.next() == Some("exit") && words.next().is_none_or(code) && words.next().is_none()
}

impl Session {
    /// `is_own` tells whether the person at this computer wrote the line. The OS asks them before it
    /// runs the words of anybody else.
    pub(super) fn enter(
        &mut self,
        line: &str,
        is_own: bool,
        windows: &[WindowInfo],
    ) -> Vec<Command> {
        let line = line.trim();
        let entered = format!("{} {line}", prompt(&self.folder));
        self.add([TerminalLine::new(entered, LineStyle::Command)]);
        // The error belongs to the last command, so it goes away with the next one.
        if line.is_empty() {
            return vec![dismiss_error()];
        }
        // Commands of others stay out, because bringing one back makes it the person's.
        if is_own {
            self.line.remember(line);
        }
        if line == "clear" {
            return self.clear();
        }
        if is_exit(line) {
            return vec![dismiss_error(), send("os.close", json!({}))];
        }
        let stages = stages(line);
        let mut commands = vec![dismiss_error()];
        self.code = None;
        let asks_agent = matches!(stages.back(), Some(Stage::Agent(_)));
        if asks_agent && !is_own {
            // Otherwise the agent could give itself work.
            self.print(
                tr("only the person at this computer can ask the agent here"),
                LineStyle::Error,
            );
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
                // Nobody can say in a line whether it needs the network. The question for a line of
                // somebody else says that it can use it.
                vec![Command::RunShell { command, ask_first, network: true, mode }]
            }
            Stage::Lua(code) => match evaluate(&code, input.as_deref(), windows) {
                Ok(Answer::Text { text, value }) => {
                    let value = value.filter(|_| !is_last).map(|value| value.to_string());
                    self.next_stage(Some(value.unwrap_or(text)), windows)
                }
                Ok(Answer::Window(_)) if !is_last => {
                    self.print(tr("a window can't go through a pipe"), LineStyle::Error);
                    self.end(1);
                    Vec::new()
                }
                Ok(Answer::Window(view)) => {
                    self.end(0);
                    vec![open_app(OUTPUT_ID, "show", json!({ "view": view }), false)]
                }
                Err(error) => {
                    self.print(&error.to_string(), LineStyle::Error);
                    self.end(1);
                    Vec::new()
                }
            },
            Stage::Agent(request) if request.is_empty() => {
                self.print(
                    tr("what do you want to know? Write it after the `?`"),
                    LineStyle::Error,
                );
                self.end(1);
                Vec::new()
            }
            Stage::Agent(request) => {
                self.work.question = Some(request.clone());
                vec![Command::AskAgent { prompt: request, input }]
            }
        }
    }

    pub(super) fn finish_command(&mut self, msg: &Message, windows: &[WindowInfo]) -> Vec<Command> {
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
            let took = if minutes > 0 {
                tr_with(
                    "took {minutes} min {seconds} s",
                    &[("minutes", &minutes), ("seconds", &seconds)],
                )
            } else {
                tr_with("took {seconds} s", &[("seconds", &seconds)])
            };
            self.print(&took, LineStyle::Dim);
        }
        if was_stopped {
            self.print(tr("stopped"), LineStyle::Dim);
            self.end(STOPPED);
            return Vec::new();
        }
        if matches!(self.work.stages.front(), Some(Stage::Agent(_))) {
            // What went wrong is often all that the question is about.
            let failure = (code != 0).then(|| tr_with("(exit code {code})", &[("code", &code)]));
            let parts = [Some(output), Some(problems.into()), failure].into_iter().flatten();
            let parts: Vec<String> = parts.filter(|part| !part.trim().is_empty()).collect();
            return self.next_stage(Some(parts.join("\n")), windows);
        }
        self.print(problems, if code == 0 { LineStyle::Output } else { LineStyle::Error });
        if !self.work.stages.is_empty() {
            return self.next_stage(Some(output), windows);
        }
        let command = self.running.clone().unwrap_or_else(|| tr("The command").into());
        self.end(code);
        if code == 0 {
            return Vec::new();
        }
        // The OS puts the Fix button behind this line, because the error below contains it.
        let failure = tr_with("failed with code {code}", &[("code", &code)]);
        self.print(&failure, LineStyle::Dim);
        let output = plain_lines(output.trim_end());
        let last = output.len().saturating_sub(ERROR_LINES);
        let mut error = format!("`{command}` {failure}");
        for line in &output[last..] {
            error = format!("{error}\n{line}");
        }
        vec![Command::ReportError { error }]
    }

    pub(super) fn finish_question(&mut self, msg: &Message) {
        let columns = self.work.size.map_or(80, |(cols, _)| usize::from(cols));
        let reply = wrapped(msg.text("reply").unwrap_or_default(), columns);
        self.print(&reply, LineStyle::Output);
        let problem = msg.text("problem");
        self.print(problem.unwrap_or_default(), LineStyle::Error);
        self.end(i64::from(problem.is_some()));
    }

    /// Something that the line needs did not happen: the person said no, or a folder is missing.
    pub(super) fn fail(&mut self, msg: &Message) -> Vec<Command> {
        let what = msg.text("cmd");
        if !matches!(what, Some("run_shell" | "list_dir" | "ask_agent")) {
            return Vec::new();
        }
        let line = self.running.clone().unwrap_or_default();
        self.end(1);
        self.code = None;
        let error = msg.text("error").unwrap_or(tr("this did not work"));
        self.print(error, LineStyle::Error);
        // It came at once, so `dismiss_error` has removed the one from the OS.
        let is_quick = what != Some("run_shell");
        let error = format!("`{line}`: {error}");
        if is_quick { vec![Command::ReportError { error }] } else { Vec::new() }
    }

    /// The line is done, and there is a prompt again.
    pub(super) fn end(&mut self, code: i64) {
        self.running = None;
        self.code = Some(code);
        self.work = Work { size: self.work.size, ..Work::default() };
    }
}

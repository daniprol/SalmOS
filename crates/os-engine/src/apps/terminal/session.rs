//! What the terminal shows: the lines above, and the live output of a program. What an entered line
//! does is in [`super::run`].

use std::collections::VecDeque;

use os_core::terminal::Cursor;
use os_core::ui::{LineStyle, TerminalLine};
use os_core::{Actor, Command, Message, UiNode, WindowInfo, to_translate, tr};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::folder::{ROOT, prompt};
use super::line::Line;
use super::pipe::Stage;
use crate::apps::plain_text::plain_lines;
use crate::apps::widgets::{page, send};

const WELCOME: &str = to_translate("Type a command. Up brings back earlier ones.");
const MAX_LINES: usize = 500;

/// The part that survives a new start.
#[derive(Serialize, Deserialize)]
pub struct Session {
    /// Where commands run, relative to the workspace. `.` is the workspace itself.
    pub folder: String,
    #[serde(flatten)]
    pub(super) line: Line,
    pub(super) lines: Vec<TerminalLine>,
    /// What was entered and has not finished, or waits for a person's permission.
    pub running: Option<String>,
    /// The exit code of the last command. `None` before the first one, and when it never ran.
    #[serde(default)]
    pub(super) code: Option<i64>,
    #[serde(skip)]
    pub(super) work: Work,
}

/// What goes on for the entered line.
#[derive(Default)]
pub(super) struct Work {
    pub(super) is_own: bool,
    pub(super) stages: VecDeque<Stage>,
    /// The program that runs in the terminal, once it showed something.
    pub(super) program: Option<Program>,
    /// What the agent was asked, until it answers.
    pub(super) question: Option<String>,
    /// The size of the terminal, in letters.
    pub(super) size: Option<(u16, u16)>,
}

pub(super) struct Program {
    /// Its output starts at this line.
    pub(super) from: usize,
    cursor: Option<Cursor>,
    /// All that shows while it has the whole terminal.
    screen: Option<Vec<TerminalLine>>,
}

impl Default for Session {
    fn default() -> Self {
        Session {
            folder: ROOT.into(),
            line: Line::default(),
            lines: vec![TerminalLine::new(tr(WELCOME), LineStyle::Dim)],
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

    pub(super) fn print(&mut self, output: &str, style: LineStyle) {
        self.add(plain_lines(output).into_iter().map(|text| TerminalLine::new(text, style)));
    }

    /// Returns how many of the oldest lines had to go.
    pub(super) fn add(&mut self, lines: impl IntoIterator<Item = TerminalLine>) -> usize {
        self.lines.extend(lines);
        let too_many = self.lines.len().saturating_sub(MAX_LINES);
        self.lines.drain(..too_many);
        too_many
    }

    pub(super) fn clear(&mut self) -> Vec<Command> {
        self.lines.clear();
        vec![clear_error()]
    }

    pub fn view(&self) -> UiNode {
        let program = self.work.program.as_ref();
        let screen = program.and_then(|program| program.screen.clone());
        let mut lines = screen.unwrap_or_else(|| self.lines.clone());
        if self.work.question.is_some() {
            lines.push(TerminalLine::new(tr("asking the agent..."), LineStyle::Dim));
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
        page(tr("Terminal"), 640, 360, vec![terminal])
    }
}

/// The lines in a message of the OS.
pub(super) fn lines_of(msg: &Message) -> Vec<TerminalLine> {
    Vec::deserialize(&msg.payload["lines"]).unwrap_or_default()
}

/// The error belongs to the last command, so it goes away with the next one.
pub(super) fn clear_error() -> Command {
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

//! Terminal: runs shell commands in the workspace and keeps their last lines of output.
//!
//! - [`line`]: the line that is being typed, and the earlier commands.
//! - [`folder`]: `cd` and the prompt.

mod folder;
mod line;

use os_core::ui::{LineStyle, TerminalLine};
use os_core::{Actor, App, AppState, Capability, Command, Message, OsError, UiNode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::plain_text::plain_lines;
use super::widgets::{send, window};
use super::{TERMINAL_ID, patches_only};
use crate::lua::LuaHooks;
use folder::{ROOT, after_cd, in_folder, prompt};
use line::Line;

const WELCOME: &str = "Type a command. Up brings back earlier ones.";
const MAX_LINES: usize = 200;
/// How much of the output goes into the error that the agent gets.
const ERROR_LINES: usize = 3;

#[derive(Default)]
pub struct Terminal {
    model: Model,
    hooks: LuaHooks,
}

#[derive(Serialize, Deserialize)]
struct Model {
    /// Where commands run, relative to the workspace. `.` is the workspace itself.
    folder: String,
    #[serde(flatten)]
    line: Line,
    lines: Vec<TerminalLine>,
    /// The command that has not finished, or waits for a person's permission.
    running: Option<String>,
    /// The exit code of the last command. `None` before the first one, and when it never ran.
    #[serde(default)]
    code: Option<i64>,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            folder: ROOT.into(),
            line: Line::default(),
            lines: vec![TerminalLine { text: WELCOME.into(), style: LineStyle::Dim }],
            running: None,
            code: None,
        }
    }
}

impl App for Terminal {
    fn id(&self) -> &str {
        TERMINAL_ID
    }

    fn title(&self) -> &str {
        "Terminal"
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&["line", "run"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        let replaced = self.hooks.update(&self.state_json(), &msg);
        replaced.unwrap_or_else(|| self.model.update(&msg))
    }

    fn view(&self) -> UiNode {
        self.hooks.view(&self.state_json(), self.model.view())
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        self.hooks.apply(lua_code, &self.state_json(), &self.model.view())
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    /// A new start brings back everything but the command that was running. Undo gives an empty
    /// model, which is not one of ours.
    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        if let Ok(model) = Model::deserialize(&state.model) {
            self.model = Model { running: None, ..model };
        }
        self.hooks.restore(&state.patches)
    }

    /// `FsRead` is for `cd`. `Desktop` is for stopping a command, and for removing the error of an
    /// earlier one.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Shell, Capability::FsRead, Capability::Desktop]
    }
}

impl Model {
    fn update(&mut self, msg: &Message) -> Vec<Command> {
        let is_person = msg.actor == Actor::Human;
        match msg.msg_type.as_str() {
            // Only the OS brings results. Anybody else could put the person in another folder.
            "shell_done" | "dir_listed" | "effect_failed" if msg.actor != Actor::System => {}
            "line" => {
                if let Some(key) = msg.text("key") {
                    return self.press(key, is_person);
                }
                self.line.write(msg.text("value").unwrap_or_default(), is_person);
                // While a command runs, the next one waits on the line.
                if msg.payload.get("submit").is_some() && self.running.is_none() {
                    let (command, is_own) = self.line.take();
                    return self.run(&command, is_own);
                }
            }
            // For agents: it leaves alone what the person is typing.
            "run" if self.running.is_none() => {
                return self.run(msg.text("value").unwrap_or_default(), is_person);
            }
            "shell_done" => return self.finish(msg),
            // `cd` asked for this listing, to find out whether the folder exists.
            "dir_listed" => {
                self.running = None;
                self.code = Some(0);
                self.folder = msg.text("path").unwrap_or(ROOT).into();
            }
            "effect_failed" if matches!(msg.text("cmd"), Some("run_shell" | "list_dir")) => {
                let command = self.running.take().unwrap_or_default();
                let error = msg.text("error").unwrap_or("this did not work");
                self.print(error, LineStyle::Error);
                // It came at once, so `clear_error` has removed the one from the OS.
                if msg.text("cmd") == Some("list_dir") {
                    let error = format!("`{command}`: {error}");
                    return vec![Command::ReportError { error }];
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// The keys that do more than change the text.
    fn press(&mut self, key: &str, is_person: bool) -> Vec<Command> {
        match key {
            "up" | "down" => self.line.recall(key == "up", is_person),
            "clear" => return self.clear(),
            "stop" if self.running.is_some() => return vec![send("os.stop", json!({}))],
            "stop" => drop(self.line.take()),
            _ => {}
        }
        Vec::new()
    }

    /// `is_own` tells whether the person at this computer wrote the command. The OS asks them
    /// before it runs the words of anybody else.
    fn run(&mut self, command: &str, is_own: bool) -> Vec<Command> {
        let command = command.trim();
        let entered = format!("{} {command}", prompt(&self.folder));
        self.add([TerminalLine { text: entered, style: LineStyle::Command }]);
        if command.is_empty() {
            return vec![clear_error()];
        }
        // Commands of others stay out, because bringing one back makes it the person's.
        if is_own {
            self.line.remember(command);
        }
        if command == "clear" {
            return self.clear();
        }
        self.running = Some(command.into());
        self.code = None;
        let effect = match after_cd(command, &self.folder) {
            Some(path) => Command::ListDir { path },
            None => {
                Command::RunShell { command: in_folder(command, &self.folder), ask_first: !is_own }
            }
        };
        vec![clear_error(), effect]
    }

    fn finish(&mut self, msg: &Message) -> Vec<Command> {
        let command = self.running.take().unwrap_or_else(|| "The command".into());
        let (stdout, stderr) = (msg.text("stdout"), msg.text("stderr"));
        let (stdout, stderr) = (stdout.unwrap_or_default(), stderr.unwrap_or_default());
        let code = msg.payload.get("code").and_then(Value::as_i64).unwrap_or(1);
        let was_stopped = msg.payload["stopped"] == true;
        self.code = Some(code);
        self.print(stdout, LineStyle::Output);
        // Many programs also write their progress to stderr.
        let is_failure = code != 0 && !was_stopped;
        self.print(stderr, if is_failure { LineStyle::Error } else { LineStyle::Output });
        if was_stopped {
            self.print("stopped", LineStyle::Dim);
        }
        if !is_failure {
            return Vec::new();
        }
        // The OS puts the Fix button behind this line, because the error below contains it.
        let failure = format!("failed with code {code}");
        self.print(&failure, LineStyle::Dim);
        let output = plain_lines(if stderr.trim().is_empty() { stdout } else { stderr });
        let last = output.len().saturating_sub(ERROR_LINES);
        let mut error = format!("`{command}` {failure}");
        for line in &output[last..] {
            error = format!("{error}\n{line}");
        }
        vec![Command::ReportError { error }]
    }

    fn print(&mut self, output: &str, style: LineStyle) {
        self.add(plain_lines(output).into_iter().map(|text| TerminalLine { text, style }));
    }

    fn add(&mut self, lines: impl IntoIterator<Item = TerminalLine>) {
        self.lines.extend(lines);
        let too_many = self.lines.len().saturating_sub(MAX_LINES);
        self.lines.drain(..too_many);
    }

    fn clear(&mut self) -> Vec<Command> {
        self.lines.clear();
        vec![clear_error()]
    }

    fn view(&self) -> UiNode {
        let terminal = UiNode::Terminal {
            id: "line".into(),
            lines: self.lines.clone(),
            prompt: prompt(&self.folder),
            value: self.line.draft.clone(),
            busy: self.running.is_some(),
            fix: false,
        };
        let mut window = window("Terminal", 640, 360, vec![terminal]);
        if let UiNode::Window { flush, .. } = &mut window {
            *flush = true;
        }
        window
    }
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
        let mut model = Model::default();
        let numbers: Vec<String> = (1..=300).map(|number| number.to_string()).collect();
        model.print(&numbers.join("\n"), LineStyle::Output);
        assert_eq!(model.lines.len(), MAX_LINES);
        assert_eq!(model.lines[0].text, "101");
    }

    #[test]
    fn a_session_of_an_earlier_version_still_opens() {
        let old = json!({
            "folder": "docs", "draft": "ls", "draft_is_own": true, "running": null,
            "lines": [{ "text": "docs $ pwd", "is_error": false }], "recent": ["pwd"]
        });
        let mut terminal = Terminal::default();
        terminal.restore(&AppState { model: old, patches: Vec::new() }).unwrap();
        let model = terminal.state_json();
        assert_eq!((&model["folder"], &model["draft"]), (&json!("docs"), &json!("ls")));
        assert_eq!(model["lines"][0]["text"], "docs $ pwd");
    }
}

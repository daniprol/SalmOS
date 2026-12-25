//! Terminal: runs shell commands in the workspace and keeps their last lines of output.
//!
//! Every command gets a shell of its own, so `cd` can't be a shell command. The app remembers
//! the folder and starts the next command there.

use os_core::{Actor, App, AppState, Capability, Command, Message, OsError, TextStyle, UiNode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::plain_text::plain_lines;
use super::widgets::{button, dim, input, log, main_button, row, send, shorten, text, window};
use super::{TERMINAL_ID, patches_only};
use crate::lua::LuaHooks;

const ROOT: &str = ".";
const MAX_LINES: usize = 200;
const MAX_RECENT: usize = 10;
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
    draft: String,
    /// The person at this computer wrote the draft. Anybody else can write there too, and a
    /// press on Run is no consent to their words, so then the OS asks.
    #[serde(default)]
    draft_is_own: bool,
    lines: Vec<Line>,
    /// The command that has not finished, or waits for a person's permission.
    running: Option<String>,
    /// The person's last commands, newest first.
    recent: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Line {
    text: String,
    is_error: bool,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            folder: ROOT.into(),
            draft: String::new(),
            draft_is_own: false,
            lines: Vec::new(),
            running: None,
            recent: Vec::new(),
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
        self.hooks.messages(&["line", "run", "recent", "clear"], &self.view())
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

    /// `FsRead` is for `cd`, and `Desktop` for removing the error of an earlier command.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Shell, Capability::FsRead, Capability::Desktop]
    }
}

impl Model {
    fn update(&mut self, msg: &Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "line" => {
                self.write_draft(msg.text("value").unwrap_or_default().into(), msg);
                if msg.payload.get("submit").is_some() {
                    return self.run(self.draft.clone(), self.draft_is_own);
                }
            }
            // The button sends no value. An agent can send `run` with `{"value": "ls"}`.
            "run" => match msg.text("value") {
                Some(value) => return self.run(value.into(), msg.actor == Actor::Human),
                None => return self.run(self.draft.clone(), self.draft_is_own),
            },
            "recent" => {
                let command = msg.index("index").and_then(|index| self.recent.get(index));
                if let Some(command) = command.cloned() {
                    self.write_draft(command, msg);
                }
            }
            "clear" => self.lines.clear(),
            "shell_done" => return self.finish(msg),
            // `cd` asked for this listing, to find out whether the folder exists.
            "dir_listed" => {
                self.running = None;
                self.folder = msg.text("path").unwrap_or(ROOT).into();
                return vec![clear_error()];
            }
            "effect_failed" => {
                self.running = None;
                self.print(msg.text("error").unwrap_or("this did not work"), true);
            }
            _ => {}
        }
        Vec::new()
    }

    fn write_draft(&mut self, text: String, msg: &Message) {
        self.draft = text;
        self.draft_is_own = msg.actor == Actor::Human;
    }

    /// `is_own` tells whether the person at this computer wrote the command.
    fn run(&mut self, command: String, is_own: bool) -> Vec<Command> {
        let command = command.trim().to_string();
        if command.is_empty() || self.running.is_some() {
            return Vec::new();
        }
        self.print(&format!("{}$ {command}", self.folder_prefix()), false);
        // Commands of others stay out of the menu, because choosing one makes it the person's.
        if is_own {
            self.recent.retain(|earlier| *earlier != command);
            self.recent.insert(0, command.clone());
            self.recent.truncate(MAX_RECENT);
        }
        self.draft.clear();
        self.running = Some(command.clone());

        vec![match folder_after_cd(&command, &self.folder) {
            Some(path) => Command::ListDir { path },
            None => {
                Command::RunShell { command: in_folder(&command, &self.folder), ask_first: !is_own }
            }
        }]
    }

    fn finish(&mut self, msg: &Message) -> Vec<Command> {
        let command = self.running.take().unwrap_or_else(|| "The command".into());
        let (stdout, stderr) = (msg.text("stdout"), msg.text("stderr"));
        let (stdout, stderr) = (stdout.unwrap_or_default(), stderr.unwrap_or_default());
        let code = msg.payload.get("code").and_then(Value::as_i64).unwrap_or(1);
        self.print(stdout, false);
        // Many programs also write their progress to stderr.
        self.print(stderr, code != 0);
        if code == 0 {
            return vec![clear_error()];
        }
        let output = plain_lines(if stderr.trim().is_empty() { stdout } else { stderr });
        let last = output.len().saturating_sub(ERROR_LINES);
        let mut error = format!("`{command}` failed with code {code}");
        for line in &output[last..] {
            error = format!("{error}\n{line}");
        }
        vec![Command::ReportError { error }]
    }

    fn print(&mut self, output: &str, is_error: bool) {
        self.lines.extend(plain_lines(output).into_iter().map(|text| Line { text, is_error }));
        let too_many = self.lines.len().saturating_sub(MAX_LINES);
        self.lines.drain(..too_many);
    }

    /// `docs ` in the folder `docs`, and nothing in the workspace itself.
    fn folder_prefix(&self) -> String {
        if self.folder == ROOT { String::new() } else { format!("{} ", self.folder) }
    }

    fn view(&self) -> UiNode {
        let status = match &self.running {
            Some(command) => format!("Running {}", shorten(command, 24)),
            None if self.folder == ROOT => "workspace".into(),
            None => format!("workspace/{}", self.folder),
        };
        let recent = if self.recent.is_empty() {
            vec!["No commands yet".into()]
        } else {
            self.recent.iter().map(|command| shorten(command, 40)).collect()
        };
        let menu = UiNode::Menu { id: "recent".into(), label: "Recent".into(), items: recent };
        let is_idle = self.running.is_none();
        let children = vec![
            row(vec![menu, dim(status)]),
            log("output", self.output()),
            row(vec![
                input("line", &self.draft, "Type a command"),
                main_button("run", "Run", is_idle),
                button("clear", "Clear", !self.lines.is_empty()),
            ]),
        ];
        window("Terminal", 380, 280, children)
    }

    /// One widget for each run of lines that look the same.
    fn output(&self) -> Vec<UiNode> {
        let runs = self.lines.chunk_by(|a, b| a.is_error == b.is_error);
        let widgets = runs.map(|run| {
            let lines: Vec<&str> = run.iter().map(|line| line.text.as_str()).collect();
            let style = if run[0].is_error { TextStyle::Error } else { TextStyle::Mono };
            text(lines.join("\n"), style)
        });
        widgets.collect()
    }
}

/// A command that worked removes the error of an earlier one from the window.
fn clear_error() -> Command {
    send("os.dismiss_error", json!({}))
}

/// Runs a command in a folder. When the folder is gone, nothing runs at all.
fn in_folder(command: &str, folder: &str) -> String {
    if folder == ROOT {
        return command.into();
    }
    let quoted = folder.replace('\'', r"'\''");
    format!("cd './{quoted}' || exit 1\n{command}")
}

/// Where a plain `cd` leads. `None` for everything else, also for `cd` as a part of a longer
/// command: the shell runs that, and it counts only until the command ends.
fn folder_after_cd(command: &str, folder: &str) -> Option<String> {
    let rest = command.strip_prefix("cd")?;
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    let rest = rest.trim();
    let quoted = ['\'', '"'].into_iter().find_map(|quote| {
        rest.strip_prefix(quote)?.strip_suffix(quote).filter(|name| !name.contains(quote))
    });
    let special = |c: char| c.is_whitespace() || "&;|<>()$`\\\"'*?[#".contains(c);
    let target = match quoted {
        Some(name) if !name.contains(['$', '`', '\\']) => name,
        None if !rest.contains(special) => rest,
        _ => return None,
    };
    if matches!(target, "" | "~") {
        return Some(ROOT.into());
    }
    // The OS explains why it refuses these.
    if target.starts_with('/') {
        return Some(target.into());
    }
    let mut parts: Vec<&str> = folder.split('/').filter(|part| *part != ROOT).collect();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.pop().is_none() => return Some("..".into()),
            ".." => {}
            name => parts.push(name),
        }
    }
    Some(if parts.is_empty() { ROOT.into() } else { parts.join("/") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_cd_moves_and_anything_else_is_for_the_shell() {
        for (command, folder, expected) in [
            ("cd docs", ".", Some("docs")),
            ("cd ./docs/", ".", Some("docs")),
            ("cd ..", "docs/old", Some("docs")),
            ("cd ../new", "docs/old", Some("docs/new")),
            ("cd ..", "docs", Some(".")),
            ("cd", "docs", Some(".")),
            ("cd ~", "docs", Some(".")),
            ("cd 'my docs'", ".", Some("my docs")),
            ("cd ..", ".", Some("..")),
            ("cd /etc", ".", Some("/etc")),
            ("cd docs && ls", ".", None),
            ("cd $HOME", ".", None),
            ("cd \"$HOME\"", ".", None),
            ("cdrecord", ".", None),
        ] {
            assert_eq!(folder_after_cd(command, folder).as_deref(), expected, "{command}");
        }
    }

    #[test]
    fn only_the_last_lines_are_kept() {
        let mut model = Model::default();
        let numbers: Vec<String> = (1..=300).map(|number| number.to_string()).collect();
        model.print(&numbers.join("\n"), false);
        assert_eq!(model.lines.len(), MAX_LINES);
        assert_eq!(model.lines[0].text, "101");
    }
}

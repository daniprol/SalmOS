//! The commands of the headless mode. They use the widgets that are on the screen, like a person
//! does: a button that is not there or is disabled can't be clicked.

use std::time::{Duration, Instant};

use os_adapters::ui::events::Mods;
use os_core::Outcome;
use os_core::{Desktop, DiffKind, DiffLine, Interaction, Message, Renderer, UiNode, WindowInfo};
use os_engine::desktop::DESKTOP_ID;
use os_engine::harness::prompt;
use serde_json::{Value, json};

use super::Headless;
use super::widgets::{day, entry, find_widget, menu_item, pick};

const HELP: &str = include_str!("help.txt");

pub(super) type Answer = Result<String, String>;

impl Headless {
    /// Runs one command and waits for everything it causes. Returns what to print.
    pub fn execute(&mut self, line: &str) -> Answer {
        let (command, rest) = first_word(line);
        match command {
            "help" => Ok(HELP.into()),
            "tree" => Ok(self.look()?.tree()),
            "ascii" => Ok(self.look()?.ascii()),
            "hear" => Ok(self.look()?.spoken()),
            "json" => self.look()?.json().map_err(text),
            "windows" => Ok(self.windows()),
            "state" => {
                let app = self.runtime.app(rest).ok_or(format!("no window called `{rest}`"))?;
                serde_json::to_string_pretty(&app.state_json()).map_err(text)
            }
            "events" => Ok(self.events()),
            "screenshot" => self.screenshot(rest),
            "assert" if rest.is_empty() => Err("assert needs a text".into()),
            "assert" => {
                if self.look()?.tree().contains(rest) {
                    Ok("ok".into())
                } else {
                    Err(format!("`{rest}` is not on the desktop"))
                }
            }

            "open" => {
                self.send(DESKTOP_ID, "os.open", json!({ "app": rest }))?;
                Ok(format!("opened {}", self.desktop().focused.unwrap_or_default()))
            }
            "click" => self.click(rest),
            "type" => self.interact(rest, |node, text| match node {
                UiNode::Input { secret: true, .. } => Err("use `submit` for a key".into()),
                UiNode::Input { .. } => Ok(Interaction::Type(text.replace("\\n", "\n"))),
                UiNode::DateInput { min, max, .. } => day(text, min.as_deref(), max.as_deref()),
                // In a command, `\n` belongs to the command.
                UiNode::Terminal { .. } => Ok(Interaction::Type(text.into())),
                _ => Err("this is not an input, a date field or a terminal".into()),
            }),
            "submit" => self.interact(rest, |node, text| match node {
                UiNode::Input { .. } | UiNode::Terminal { .. } => {
                    Ok(Interaction::Submit(text.into()))
                }
                _ => Err("this is not an input or a terminal".into()),
            }),
            "toggle" => self.interact(rest, |node, _| match node {
                UiNode::Checkbox { checked, .. } => Ok(Interaction::Toggle(!checked)),
                _ => Err("this is not a checkbox".into()),
            }),
            "slide" => self.interact(rest, |node, n| match node {
                UiNode::Slider { .. } | UiNode::SplitPane { .. } => {
                    n.parse().map(Interaction::Slide).map_err(|_| format!("`{n}` is not a number"))
                }
                _ => Err("this is not a slider or a line that can be dragged".into()),
            }),
            "pick" => self.interact(rest, pick),
            "close" => self.interact(rest, |node, n| match node {
                UiNode::Tabs { closable: true, .. } => entry(node, n).map(Interaction::Close),
                _ => Err("these are not tabs that can be closed".into()),
            }),
            "double-click" => self.interact(rest, |node, n| match node {
                UiNode::List { .. }
                | UiNode::Table { .. }
                | UiNode::Steps { .. }
                | UiNode::Feed { .. } => entry(node, n).map(Interaction::Open),
                _ => Err("this is not a list, table or feed".into()),
            }),
            "send" => {
                let (window_id, rest) = first_word(rest);
                let (msg_type, payload) = first_word(rest);
                let payload = match payload {
                    "" => json!({}),
                    json => serde_json::from_str(json).map_err(|e| format!("payload: {e}"))?,
                };
                self.send(window_id, msg_type, payload)
            }

            "key" => self.key(rest),
            "hold" => self.hold(rest),
            "release" => self.release(),
            "write" => self.write(rest),
            "mouse" => self.mouse(rest),
            "mouse-click" => self.mouse_click(rest, Mods::default()),
            "ctrl-click" => self.mouse_click(rest, Mods { ctrl: true, ..Mods::default() }),
            "shift-click" => self.mouse_click(rest, Mods { shift: true, ..Mods::default() }),
            "mouse-double-click" => self.mouse_double_click(rest),
            "right-click" => self.right_click(rest),
            "drag" => self.drag(rest, true),
            "hold-drag" => self.drag(rest, false),

            "hold-files" => self.hold_files(rest),
            "drop" => self.drop_files(rest),
            "paste-files" => self.paste_files(rest),

            "ask" | "start" => {
                self.beside_agent = command == "start";
                let (window_id, prompt) = first_word(rest);
                self.send(window_id, "os.ask", json!({ "prompt": prompt }))
            }
            "instructions" => Ok(prompt::program_prompt()),
            "patch" => self.patch(rest),
            "permit" | "deny" => self.answer(command, rest),
            "undo" | "redo" => self.send(DESKTOP_ID, &format!("os.{command}"), json!({})),
            "theme" => self.send(DESKTOP_ID, "os.theme", json!({ "id": rest })),
            "copy" => {
                let known = news(&self.desktop());
                self.runtime.copied(&rest.replace("\\n", "\n")).map_err(text)?;
                self.outcome(&known)
            }
            "wait" => self.wait(rest),
            _ => Err(format!("unknown command `{command}`. Try `help`")),
        }
    }

    /// The renderer with the desktop as it is now.
    pub(super) fn look(&mut self) -> Result<&mut super::HeadlessRenderer, String> {
        let desktop = self.desktop();
        self.renderer.render(&desktop).map_err(text)?;
        Ok(&mut self.renderer)
    }

    /// Finds the widget that `rest` names, and does to it what `interaction` returns.
    fn interact(
        &mut self,
        rest: &str,
        interaction: fn(&UiNode, &str) -> Result<Interaction, String>,
    ) -> Answer {
        let (window_id, rest) = first_word(rest);
        let desktop = self.desktop();
        // The id of an icon can have spaces, when it is for a file.
        let (widget_id, value) = match find_widget(&desktop, window_id, rest) {
            Ok(_) => (rest, ""),
            Err(_) => first_word(rest),
        };
        let widget = find_widget(&desktop, window_id, widget_id)?;
        let interaction = interaction(widget, value)?;
        self.deliver(interaction.into_message(self.actor.clone(), window_id, widget_id))
    }

    /// Presses a button and the like, or an item of a menu that a right click would open.
    fn click(&mut self, rest: &str) -> Answer {
        let (window_id, widget_id) = first_word(rest);
        let desktop = self.desktop();
        if let Some(item) = menu_item(&desktop, window_id, widget_id) {
            if item.disabled {
                return Err("this item is disabled".into());
            }
            let click = Interaction::Click;
            return self.deliver(click.into_message(self.actor.clone(), window_id, widget_id));
        }
        self.interact(rest, |node, _| match node {
            UiNode::Button { disabled: true, .. } => Err("the button is disabled".into()),
            UiNode::Button { .. }
            | UiNode::Link { .. }
            | UiNode::Icon { .. }
            | UiNode::Preview { .. } => Ok(Interaction::Click),
            _ => {
                Err("only buttons, links, icons, previews and items of menus can be clicked".into())
            }
        })
    }

    fn send(&mut self, window_id: &str, msg_type: &str, payload: Value) -> Answer {
        self.deliver(Message::new(self.actor.clone(), window_id, msg_type, payload))
    }

    fn deliver(&mut self, message: Message) -> Answer {
        let known = news(&self.desktop());
        self.dispatch(message).map_err(text)?;
        self.outcome(&known)
    }

    /// Waits, and then says what a person would notice at once: new errors, and a question.
    pub(super) fn outcome(&mut self, known: &[String]) -> Answer {
        self.settle().map_err(text)?;
        let desktop = self.desktop();
        let mut lines = vec!["ok".to_string()];
        lines.extend(news(&desktop).into_iter().filter(|line| !known.contains(line)));
        lines.extend(self.runtime.text_to_copy().map(|text| format!("copied: {text}")));
        if self.runtime.runs_only_terminals() {
            lines.push("a program is still running. `write` and `key` go to it".into());
        }
        if let Some(UiNode::Permission { action, because, detail, diff, .. }) =
            desktop.questions.first()
        {
            lines.push(format!("question: {action}"));
            lines.extend((!because.is_empty()).then(|| because.clone()));
            lines.extend((!detail.is_empty()).then(|| detail.clone()));
            lines.extend(diff.iter().map(diff_line));
        }
        Ok(lines.join("\n"))
    }

    fn answer(&mut self, answer: &str, how: &str) -> Answer {
        let questions = self.desktop().questions;
        let id = questions.first().and_then(UiNode::id).ok_or("there is no question")?;
        let payload = match (answer, how) {
            (_, "") => json!({ "arg": id }),
            ("permit", "always") => json!({ "arg": id, "always": true }),
            ("permit", "trust") => json!({ "arg": id, "trust": true }),
            _ => {
                let answers = "`permit`, `permit always`, `permit trust` and `deny`";
                return Err(format!("the answers are {answers}"));
            }
        };
        self.send(DESKTOP_ID, &format!("os.{answer}"), payload).map_err(|error| {
            let is_guest = self.actor != os_core::Actor::Human;
            let hint = if is_guest { ". Only the person can. See --allow-permit" } else { "" };
            format!("{error}{hint}")
        })
    }

    fn patch(&mut self, rest: &str) -> Answer {
        let (window_id, path) = first_word(rest);
        let lua = match &self.guest_files {
            Some(workspace) => workspace.read(path).map_err(text)?,
            None => std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?,
        };
        self.runtime.patch_app(self.actor.clone(), window_id, &lua).map_err(text)?;
        self.outcome(&[])
    }

    fn screenshot(&mut self, rest: &str) -> Answer {
        let (path, scale) = first_word(rest);
        if path.is_empty() {
            return Err("screenshot needs a file name".into());
        }
        let scale = match scale {
            "" => self.screenshot_scale,
            scale => scale
                .parse()
                .ok()
                .filter(|scale| (1.0..=8.0).contains(scale))
                .ok_or("the scale is a number from 1 to 8")?,
        };
        let file = match &self.guest_files {
            Some(workspace) => workspace.new_file(path).map_err(text)?,
            None => path.into(),
        };
        self.look()?.screenshot(&file, scale).map_err(text)?;
        Ok(format!("saved {path}"))
    }

    fn wait(&mut self, seconds: &str) -> Answer {
        if seconds.is_empty() {
            self.beside_agent = false;
        } else {
            let seconds = seconds.parse().ok().and_then(|s| Duration::try_from_secs_f64(s).ok());
            let deadline = Instant::now() + seconds.ok_or("wait needs a number of seconds")?;
            while Instant::now() < deadline {
                let pause = super::NEWS.min(deadline.saturating_duration_since(Instant::now()));
                std::thread::sleep(pause);
                self.renderer.pass(pause);
                self.settle().map_err(text)?;
            }
        }
        self.outcome(&[])
    }

    /// The ones that are not on the desktop are minimized.
    fn windows(&mut self) -> String {
        let desktop = self.desktop();
        let lines = self.runtime.system_info().windows.into_iter().map(|window| {
            let WindowInfo { id, title, focused, .. } = window;
            let place = match desktop.windows.iter().find(|shown| shown.id() == Some(&id)) {
                Some(UiNode::Window { title, x, y, w, h, .. }) => {
                    format!("\"{title}\" at {x},{y} size {w}x{h}")
                }
                _ => format!("\"{title}\" minimized"),
            };
            format!("{id} {place}{}\n", if focused { " focused" } else { "" })
        });
        lines.collect()
    }

    fn events(&self) -> String {
        let lines = self.runtime.events().map(|event| {
            let Message { actor, window_id, msg_type, payload } = &event.message;
            format!("{} {actor} -> {window_id}: {msg_type} {payload}\n", event.seq)
        });
        lines.collect()
    }
}

/// Splits at the first space: `"type notes body"` becomes `("type", "notes body")`.
pub(super) fn first_word(text: &str) -> (&str, &str) {
    text.split_once(' ').map_or((text, ""), |(word, rest)| (word, rest.trim_start()))
}

pub(super) fn text(error: impl ToString) -> String {
    error.to_string()
}

/// The errors on all windows that the OS put there: a row with a button to dismiss it. And what the
/// agent answered.
pub(super) fn news(desktop: &Desktop) -> Vec<String> {
    let mut lines = Vec::new();
    for window in &desktop.windows {
        for row in window.children() {
            // A terminal shows the problem in its output.
            if let UiNode::Terminal { lines: output, fix: true, .. } = row
                && let Some(last) = output.last()
            {
                lines.push(format!("{} shows: {}", window.id().unwrap_or_default(), last.text));
            }
            let parts = row.children();
            if let [UiNode::Text { content, .. }, .., last] = parts[..]
                && last.id() == Some("os.dismiss_error")
            {
                lines.push(format!("{} shows: {content}", window.id().unwrap_or_default()));
            }
        }
    }
    lines.extend(desktop.agent.runs.iter().filter_map(|run| match &run.outcome {
        Outcome::Done => Some(format!("agent: {}", run.said())),
        Outcome::Stopped => Some("agent: stopped".into()),
        Outcome::Failed(problem) => Some(format!("agent failed: {problem}")),
        Outcome::Waiting | Outcome::Working => None,
    }));
    lines
}

/// A line of a comparison, as `diff -u` prints it.
fn diff_line(line: &DiffLine) -> String {
    match line.kind {
        DiffKind::Same => format!("  {}", line.text),
        DiffKind::Added => format!("+ {}", line.text),
        DiffKind::Removed => format!("- {}", line.text),
        DiffKind::Skipped => format!("({})", line.text),
        DiffKind::File => format!("{}:", line.text),
    }
}

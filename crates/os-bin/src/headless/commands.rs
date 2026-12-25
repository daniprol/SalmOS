//! The commands of the headless mode. They use the widgets that are on the screen, like a person
//! does: a button that is not there or is disabled can't be clicked.

use std::time::{Duration, Instant};

use os_core::ui::Outcome;
use os_core::{Desktop, Interaction, Message, Renderer, UiNode, WindowInfo};
use os_engine::desktop::{BAR_ID, DESKTOP_ID};
use os_engine::harness::prompt;
use serde_json::{Value, json};

use super::Headless;

const HELP: &str = "\
Look
  tree                               all widgets as an outline, with their ids
  ascii                              the screen drawn with characters
  json                               the whole desktop as JSON
  windows                            the open windows, back to front
  state <window>                     the model of an app
  events                             the latest events
  screenshot <file.png> [scale]      a picture of the screen
Use. <window> is an id from `tree`, `os_bar` for the menu bar or `desktop` for the icons
  open <app>                         open an app
  click <window> <widget>            press a button, link or icon
  type <window> <widget> <text>      replace the text of an input. \\n starts a new line
  submit <window> <widget> <text>    type into an input and press Enter
  toggle <window> <widget>           switch a checkbox
  slide <window> <widget> <value>    move a slider
  pick <window> <widget> <n>         choose an entry of a list, table, menu, select, radio or
                                     tabs. The first one is 0
  double-click <window> <widget> <n> open an entry of a list or table
  send <window> <msg_type> [json]    send any message, such as `send notes os.close`
Agent
  ask <window> <request>             write into the magic bar. `desktop` is about all windows
  patch <window> <file.lua>          change a running app with Lua code
  instructions                       what a model has to know to answer as --brain stdio
  permit, deny                       answer the question on the screen
Time
  undo, redo                         one step in the history of the whole desktop
  wait [seconds]                     until all work is done, or that long for timers and
                                     suggestions
Other
  theme <id>                         change the theme
  assert <text>                      fail when `tree` doesn't contain this text
  help, quit
A script that had an error ends with exit code 1. Lines that start with # are comments.";

type Answer = Result<String, String>;

impl Headless {
    /// Runs one command and waits for everything it causes. Returns what to print.
    pub fn execute(&mut self, line: &str) -> Answer {
        let (command, rest) = first_word(line);
        match command {
            "help" => Ok(HELP.into()),
            "tree" => Ok(self.look()?.tree()),
            "ascii" => Ok(self.look()?.ascii()),
            "json" => self.look()?.json().map_err(text),
            "windows" => Ok(self.windows()),
            "state" => {
                let app = self.runtime.app(rest).ok_or(format!("no window called `{rest}`"))?;
                serde_json::to_string_pretty(&app.state_json()).map_err(text)
            }
            "events" => Ok(self.events()),
            "screenshot" => self.screenshot(rest),
            "assert" if rest.is_empty() => Err("assert needs a text".into()),
            "assert" => match self.look()?.tree().contains(rest) {
                true => Ok("ok".into()),
                false => Err(format!("`{rest}` is not on the desktop")),
            },

            "open" => {
                self.send(DESKTOP_ID, "os.open", json!({ "app": rest }))?;
                Ok(format!("opened {}", self.runtime.desktop().focused.unwrap_or_default()))
            }
            "click" => self.interact(rest, |node, _| match node {
                UiNode::Button { disabled: true, .. } => Err("the button is disabled".into()),
                UiNode::Button { .. }
                | UiNode::Link { .. }
                | UiNode::Icon { .. }
                | UiNode::Preview { .. } => Ok(Interaction::Click),
                _ => Err("only buttons, links, icons and previews can be clicked".into()),
            }),
            "type" => self.interact(rest, |node, text| match node {
                UiNode::Input { .. } => Ok(Interaction::Type(text.replace("\\n", "\n"))),
                // In a command, `\n` belongs to the command.
                UiNode::Terminal { .. } => Ok(Interaction::Type(text.into())),
                _ => Err("this is not an input or a terminal".into()),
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
                UiNode::Slider { .. } => {
                    n.parse().map(Interaction::Slide).map_err(|_| format!("`{n}` is not a number"))
                }
                _ => Err("this is not a slider".into()),
            }),
            "pick" => self.interact(rest, |node, n| entry(node, n).map(Interaction::Pick)),
            "double-click" => self.interact(rest, |node, n| match node {
                UiNode::List { .. } | UiNode::Table { .. } => entry(node, n).map(Interaction::Open),
                _ => Err("this is not a list or table".into()),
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

            "ask" => {
                let (window_id, prompt) = first_word(rest);
                self.send(window_id, "os.ask", json!({ "prompt": prompt }))
            }
            "instructions" => Ok(prompt::program_prompt()),
            "patch" => self.patch(rest),
            "permit" | "deny" => self.answer(command),
            "undo" | "redo" => self.send(DESKTOP_ID, &format!("os.{command}"), json!({})),
            "theme" => self.send(DESKTOP_ID, "os.theme", json!({ "id": rest })),
            "wait" => self.wait(rest),
            _ => Err(format!("unknown command `{command}`. Try `help`")),
        }
    }

    /// The renderer with the desktop as it is now.
    fn look(&mut self) -> Result<&super::HeadlessRenderer, String> {
        self.renderer.render(&self.runtime.desktop()).map_err(text)?;
        Ok(&self.renderer)
    }

    /// Finds the widget that `rest` names, and does to it what `interaction` returns.
    fn interact(
        &mut self,
        rest: &str,
        interaction: fn(&UiNode, &str) -> Result<Interaction, String>,
    ) -> Answer {
        let (window_id, rest) = first_word(rest);
        let (widget_id, value) = first_word(rest);
        let desktop = self.runtime.desktop();
        let widget = find_widget(&desktop, window_id, widget_id)?;
        let interaction = interaction(widget, value)?;
        self.deliver(interaction.into_message(self.actor.clone(), window_id, widget_id))
    }

    fn send(&mut self, window_id: &str, msg_type: &str, payload: Value) -> Answer {
        self.deliver(Message::new(self.actor.clone(), window_id, msg_type, payload))
    }

    fn deliver(&mut self, message: Message) -> Answer {
        let known = news(&self.runtime.desktop());
        self.runtime.dispatch(message).map_err(text)?;
        self.outcome(&known)
    }

    /// Waits, and then says what a person would notice at once: new errors, and a question.
    fn outcome(&mut self, known: &[String]) -> Answer {
        self.settle().map_err(text)?;
        let desktop = self.runtime.desktop();
        let mut lines = vec!["ok".to_string()];
        lines.extend(news(&desktop).into_iter().filter(|line| !known.contains(line)));
        if let Some(UiNode::Permission { action, detail, .. }) = &desktop.permission {
            lines.push(format!("question: {action}"));
            lines.extend((!detail.is_empty()).then(|| detail.clone()));
        }
        Ok(lines.join("\n"))
    }

    fn answer(&mut self, answer: &str) -> Answer {
        let question = self.runtime.desktop().permission;
        let id = question.as_ref().and_then(UiNode::id).ok_or("there is no question")?;
        self.send(DESKTOP_ID, &format!("os.{answer}"), json!({ "arg": id })).map_err(|error| {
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
                .filter(|scale| (1..=8).contains(scale))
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
        if !seconds.is_empty() {
            let seconds = seconds.parse().ok().and_then(|s| Duration::try_from_secs_f64(s).ok());
            let deadline = Instant::now() + seconds.ok_or("wait needs a number of seconds")?;
            while Instant::now() < deadline {
                std::thread::sleep(super::NEWS.min(deadline - Instant::now()));
                self.settle().map_err(text)?;
            }
        }
        self.outcome(&[])
    }

    /// The ones that are not on the desktop are minimized.
    fn windows(&mut self) -> String {
        let desktop = self.runtime.desktop();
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
fn first_word(text: &str) -> (&str, &str) {
    text.split_once(' ').map_or((text, ""), |(word, rest)| (word, rest.trim_start()))
}

fn text(error: impl ToString) -> String {
    error.to_string()
}

fn find_widget<'a>(
    desktop: &'a Desktop,
    window_id: &str,
    widget_id: &str,
) -> Result<&'a UiNode, String> {
    let places: Vec<&UiNode> = match window_id {
        DESKTOP_ID => desktop.icons.iter().collect(),
        BAR_ID => desktop.bar.iter().collect(),
        _ => desktop.windows.iter().filter(|window| window.id() == Some(window_id)).collect(),
    };
    if places.is_empty() {
        return Err(format!("no window called `{window_id}` on the screen"));
    }
    let widget = places.into_iter().find_map(|place| place.find(widget_id));
    widget.ok_or_else(|| format!("`{window_id}` has no widget `{widget_id}`. `tree` shows them"))
}

/// The number of an entry that exists.
fn entry(node: &UiNode, number: &str) -> Result<usize, String> {
    let length = match node {
        UiNode::List { items, .. } | UiNode::Menu { items, .. } => items.len(),
        UiNode::Table { rows, .. } => rows.len(),
        UiNode::Select { options, .. } | UiNode::Radio { options, .. } => options.len(),
        UiNode::Tabs { labels, .. } => labels.len(),
        _ => return Err("this widget has no entries".into()),
    };
    let index = number.parse().map_err(|_| format!("`{number}` is not the number of an entry"))?;
    if index < length { Ok(index) } else { Err(format!("there are only {length} entries")) }
}

/// The errors on all windows that the OS put there: a row with a button to dismiss it. And what the
/// agent answered.
fn news(desktop: &Desktop) -> Vec<String> {
    let mut lines = Vec::new();
    for window in &desktop.windows {
        for row in window.children() {
            let parts = row.children();
            if let [UiNode::Text { content, .. }, .., last] = parts[..]
                && last.id() == Some("os.dismiss_error")
            {
                lines.push(format!("{} shows: {content}", window.id().unwrap_or_default()));
            }
        }
    }
    lines.extend(desktop.agent.exchanges.iter().filter_map(|exchange| match &exchange.outcome {
        Outcome::Done => Some(format!("agent: {}", exchange.said())),
        Outcome::Stopped => Some("agent: stopped".into()),
        Outcome::Failed(problem) => Some(format!("agent failed: {problem}")),
        Outcome::Waiting | Outcome::Working => None,
    }));
    lines
}

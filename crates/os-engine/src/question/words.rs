//! A question in words for the person who answers it: who wants what, what they have read, and what
//! exactly would happen.

use os_core::page::FieldValue;
use os_core::{Actor, Command, PageAction, Shortcuts, Source, UiNode};

use super::{Question, capitalized};
use crate::desktop::Windows;
use crate::effects::{command_name, confine};
use crate::harness::agent;
use crate::permissions::HINT_NAME;
use crate::runtime::schedule::{Schedule, changes_schedule};
use crate::runtime::shortcuts::KeyChange;
use crate::services::{Links, arguments_in_words};

/// How many things that the agent has read are in a question by name.
const MAX_NAMED: usize = 12;
const PRIVATE: &str = "Its name looks private. The company of your model could see what is in it.";

impl Question {
    /// The question as it appears on the screen.
    /// `confines` tells whether this computer can confine commands.
    pub(super) fn view(
        &self,
        confines: bool,
        windows: &Windows,
        schedule: &Schedule,
        shortcuts: &Shortcuts,
        links: &Links,
        lasting: &str,
    ) -> UiNode {
        let (what, detail) = self.what_and_detail(windows, schedule, shortcuts, links);
        let actor = self.request.acting_as();
        let action = match self.who(&actor, windows) {
            Some(who) => format!("{who} wants to {what}"),
            None => format!("{}?", capitalized(&what)),
        };
        let (id, actor, diff) = (self.id.to_string(), actor.to_string(), self.diff.clone());
        let run = self.request.run().unwrap_or_default().into();
        let read = self.what_was_read();
        let trust = match self.foreign.as_slice() {
            _ if !self.can_be_trusted() => String::new(),
            [source] => format!("Allow, and trust {source} here"),
            _ => "Allow, and trust all of these here".into(),
        };
        let mut because = match self.foreign.is_empty() {
            true => String::new(),
            false if self.is_reason => format!("It has read {read}, so it asks first."),
            false => format!("It has read {read}."),
        };
        if let Command::RunShell { network, .. } = &self.request.command {
            because = format!("{because} {}", confine::in_words(confines, *network)).trim().into();
        }
        if self.is_for_good(links) {
            because = format!("{because} Undo can't take this back.").trim().into();
        }
        // A yes to everything from there is more than one to this file.
        let lasting = if trust.is_empty() { lasting.into() } else { String::new() };
        UiNode::Permission { id, actor, run, action, because, detail, lasting, trust, diff }
    }

    /// Whether it changes or sends something at an outside service.
    fn is_for_good(&self, links: &Links) -> bool {
        matches!(&self.request.command, Command::UseService { tool, .. }
            if links.words(tool).is_some_and(|(_, only_reads)| !only_reads))
    }

    /// Only an agent has a conversation to trust something in, and the person has to see all of it.
    pub(super) fn can_be_trusted(&self) -> bool {
        self.is_reason
            && self.request.run().is_some()
            && (1..=MAX_NAMED).contains(&self.foreign.len())
    }

    /// `a.example, b.example and notes.md`.
    fn what_was_read(&self) -> String {
        let mut names: Vec<String> = self.foreign.iter().map(Source::to_string).collect();
        names.dedup();
        if names.len() > MAX_NAMED {
            let more = names.len() - 1;
            names.truncate(1);
            names.push(format!("{more} other things that are not from you"));
        }
        let last = names.pop().unwrap_or_default();
        if names.is_empty() { last } else { format!("{} and {last}", names.join(", ")) }
    }

    /// Who asks, in words. `None` for the person who reads the question.
    fn who(&self, actor: &Actor, windows: &Windows) -> Option<String> {
        let window_id = &self.request.window_id;
        Some(match actor {
            Actor::Human => return None,
            // An app went on by itself when it got a result.
            Actor::System => format!("The app {}", title(windows, window_id)),
            Actor::Remote(name) => format!("{name} (remote)"),
            Actor::Agent(_) if *actor == agent() => "The agent".into(),
            Actor::Agent(name) if name == HINT_NAME => "The suggestion that you accepted".into(),
            // A window's own code, see `Request::acting_as`.
            Actor::Agent(name) => match windows.get(name) {
                Some(window) if window.source.is_some() => {
                    format!("The app {}", title(windows, name))
                }
                Some(_) => format!("Code changed by the agent in {}", title(windows, name)),
                None => format!("The agent {name}"),
            },
        })
    }

    /// The tool of an outside service that it is about, as `GitHub: merge pull request`.
    fn tool_in_words(&self, links: &Links) -> (String, String) {
        let Command::UseService { tool: id, arguments } = &self.request.command else {
            return Default::default();
        };
        let arguments = arguments_in_words(arguments);
        match links.words(id) {
            Some((what, true)) => (format!("read from {what}"), arguments),
            Some((what, false)) => (format!("use {what}"), arguments),
            None => (id.clone(), arguments),
        }
    }

    /// What would happen, to go after `wants to`, and more about it.
    fn what_and_detail(
        &self,
        windows: &Windows,
        schedule: &Schedule,
        shortcuts: &Shortcuts,
        links: &Links,
    ) -> (String, String) {
        match &self.request.command {
            Command::DeletePath { path } => {
                (format!("delete {path}"), "It goes to the trash. Undo brings it back.".into())
            }
            Command::WriteFile { .. } if !self.also.is_empty() => {
                let is_new = self.before.iter().any(Option::is_none);
                let verb = if is_new { "write" } else { "overwrite" };
                let what = format!("{verb} {} files", self.also.len() + 1);
                (what, "Undo brings the old versions back.".into())
            }
            Command::WriteFile { path, .. } if self.before == [None] => {
                (format!("make the file {path}"), "Undo takes it away again.".into())
            }
            Command::WriteFile { path, .. } => {
                (format!("overwrite {path}"), "Undo brings the old version back.".into())
            }
            Command::RenamePath { path, new_path } => {
                (format!("rename {path} to {new_path}"), "Undo brings the old name back.".into())
            }
            // Only for what looks private.
            Command::ReadFile { path } | Command::OpenPicture { path, .. } => {
                (format!("read {path}"), PRIVATE.into())
            }
            Command::ListDir { path } => (format!("look into the folder {path}"), PRIVATE.into()),
            Command::FindFiles { path, .. } => (format!("search in {path}"), PRIVATE.into()),
            Command::RunShell { command, .. } => ("run a shell command".into(), command.clone()),
            Command::Browse { action, .. } => web_question(action),
            Command::ReadLink { address } => ("read something on the web".into(), address.clone()),
            Command::UseService { .. } => self.tool_in_words(links),
            Command::Send { window_id, msg_type, payload } => match msg_type.as_str() {
                "os.close" => {
                    let id = window_id.as_ref().unwrap_or(&self.request.window_id);
                    let what = format!("close {}", title(windows, id));
                    (what, "Undo opens it again, with everything in it.".into())
                }
                name if changes_schedule(name) => schedule.in_words(name, payload),
                "os.undo" => ("undo the last change".into(), String::new()),
                "os.pause_agent" => ("pause the agent".into(), String::new()),
                "os.resume_agent" => ("let the agent go on".into(), String::new()),
                "os.stop" => ("stop the running command".into(), String::new()),
                "os.setting" => match KeyChange::read(msg_type, payload) {
                    Some(change) => change.in_words(shortcuts),
                    None => ("change a setting".into(), payload.to_string()),
                },
                "os.save_app" => ("save an app in the drawer".into(), String::new()),
                "os.import_app" => {
                    let source = payload["source"].as_str().unwrap_or_default();
                    ("put an app in the drawer".into(), source.into())
                }
                "os.tag_app" | "os.export_app" | "os.remove_app" => {
                    let what = msg_type.trim_start_matches("os.").trim_end_matches("_app");
                    let id = payload["app"].as_str().unwrap_or_default();
                    (format!("{what} the app {id} in the drawer"), String::new())
                }
                "os.import_theme" => {
                    let source = payload["source"].as_str().unwrap_or_default();
                    ("add a theme and use it".into(), source.into())
                }
                "os.remove_theme" => ("remove a theme".into(), String::new()),
                "os.redo" => ("redo what was undone".into(), String::new()),
                _ => ("go to another moment in the history".into(), String::new()),
            },
            other => (command_name(other), String::new()),
        }
    }
}

/// What would be sent to a website. The words of the page are in quotes, and only in the detail.
fn web_question(action: &PageAction) -> (String, String) {
    match action {
        PageAction::Open { url } => ("open a web page".into(), url.clone()),
        PageAction::Fill { site, fields, button, enter, .. } => {
            let filled = fields.iter().map(|field| {
                let value = match &field.value {
                    FieldValue::Text(text) | FieldValue::Chosen(text) => text.as_str(),
                    FieldValue::Checked(true) => "on",
                    FieldValue::Checked(false) => "off",
                };
                format!("{:?}: {value:?}", field.label)
            });
            let pressed = button.iter().map(|button| format!("Press {:?}", button.label));
            let entered = enter.iter().map(|_| "Press Enter".to_string());
            let detail: Vec<String> = filled.chain(pressed).chain(entered).collect();
            let what = if fields.is_empty() { "press a button" } else { "fill in a form" };
            (format!("{what} on {site}"), detail.join("\n"))
        }
        PageAction::UseTool { site, name, input, .. } => {
            (format!("use a function of {site}"), format!("{name:?} with {input}"))
        }
        _ => ("look at a web page".into(), String::new()),
    }
}

/// The title of a window, or its id when it is gone.
fn title(windows: &Windows, id: &str) -> String {
    windows.get(id).map_or(id, |window| window.app.title()).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Request;
    use crate::runtime::test_app::TestDesk;

    #[test]
    fn a_question_is_a_sentence_that_says_who_asks() {
        let mut desk = TestDesk::new();
        desk.open("one");
        let remote = Actor::Remote("ana".into());
        let mut from_agent = TestDesk::new();
        from_agent.open("one");
        from_agent.os.windows.get_mut("one").unwrap().source = Some("app = {}".into());
        for (desk, actor, code_was_patched, expected) in [
            (&desk, Actor::Human, false, "Delete a.txt?"),
            (&desk, Actor::Human, true, "Code changed by the agent in Test wants to delete a.txt"),
            (&desk, agent(), false, "The agent wants to delete a.txt"),
            (&desk, remote, false, "ana (remote) wants to delete a.txt"),
            (&desk, Actor::System, false, "The app Test wants to delete a.txt"),
            (&from_agent, Actor::Human, true, "The app Test wants to delete a.txt"),
        ] {
            let request = Request {
                actor,
                window_id: "one".into(),
                command: Command::DeletePath { path: "a.txt".into() },
                code_was_patched,
                step: None,
                ticket: None,
            };
            let (also, before, diff) = (Vec::new(), Vec::new(), Vec::new());
            let question = Question {
                id: 1,
                request,
                also,
                before,
                diff,
                foreign: Vec::new(),
                is_reason: true,
            };
            let view = question.view(
                true,
                &desk.os.windows,
                &desk.os.schedule,
                &desk.os.shortcuts(),
                &desk.os.links,
                "",
            );
            let UiNode::Permission { action, .. } = view else { panic!("not a question") };
            assert_eq!(action, expected);
        }
    }
}

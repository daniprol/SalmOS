//! The question that a person must answer before something destructive happens. It says who
//! wants what in one sentence, such as `The agent wants to run a shell command`.

mod grants;

use std::collections::VecDeque;

use os_core::page::FieldValue;
use os_core::{
    Actor, Command, DiffKind, DiffLine, Message, OsError, PageAction, Shortcuts, Source, UiNode,
};

use self::grants::Until;
use crate::compare;
use crate::desktop::{Windows, text};
use crate::effects::{Request, command_name, confine};
use crate::harness::agent;
use crate::permissions::HINT_NAME;
use crate::runtime::Runtime;
use crate::runtime::schedule::{Schedule, changes_schedule};
use crate::runtime::shortcuts::KeyChange;
use crate::services::{Links, arguments_in_words};

pub use self::grants::Grant;

/// A command that waits for a person's answer.
pub struct Question {
    pub id: u64,
    pub request: Request,
    /// More files that the same answer of the agent overwrites. A yes counts for them too.
    also: Vec<Request>,
    /// What was in the files when the person was asked.
    before: Vec<Option<String>>,
    /// What the person sees of the files.
    diff: Vec<DiffLine>,
    /// What the agent has read that is not from the person.
    foreign: Vec<Source>,
    /// It asks only because of that.
    is_reason: bool,
}

impl Question {
    /// Everything that a yes counts for.
    fn requests(&self) -> impl Iterator<Item = &Request> {
        std::iter::once(&self.request).chain(&self.also)
    }
}

/// How many things that the agent has read are in a question by name.
const MAX_NAMED: usize = 12;
const PRIVATE: &str = "Its name looks private. The company of your model could see what is in it.";

/// What whoever asked gets to hear when the person says no.
pub fn refusal() -> OsError {
    OsError::Denied("the person said no".into())
}

impl Runtime {
    /// A person answered a question. The id proves that they saw this one, and not another that
    /// took its place just before the click.
    pub(crate) fn answer(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "arg")?;
        let index = self.questions.iter().position(|question| question.id.to_string() == id);
        let Some(mut question) = index.and_then(|index| self.questions.remove(index)) else {
            return Err(OsError::Invalid(format!("there is no question `{id}`")));
        };
        if message.msg_type == "os.permit" {
            // The person may have edited a file while the question was open.
            if question.requests().map(|it| self.old_text(it)).ne(question.before.iter().cloned()) {
                let Question { request, also, foreign, is_reason, .. } = question;
                let question = self.question(request, also, foreign, is_reason);
                self.questions.push_front(question);
                return Ok(());
            }
            let grants: Vec<Grant> = if message.payload["always"] == true {
                question.requests().filter_map(|it| self.lasting_grant(it)).collect()
            } else {
                question.also.iter().filter_map(|it| self.single_grant(it)).collect()
            };
            self.grants.extend(grants);
            if message.payload["trust"] == true
                && question.can_be_trusted()
                && let Some(run) = question.request.run()
            {
                self.trust(run, &question.foreign)?;
            }
            // Now the person knows what would happen, so it is their own decision.
            question.request.actor = Actor::Human;
            question.request.code_was_patched = false;
            // But the command is still not theirs, so it has a time limit and undo.
            if let Command::RunShell { ask_first, .. } = &mut question.request.command {
                *ask_first = true;
            }
            self.execute(question.request);
        } else {
            self.refuse(question.request);
        }
        Ok(())
    }

    /// Puts a request before the person. An answer of the agent can overwrite several files. The
    /// person sees them all at once, and is asked once.
    ///
    /// `foreign` is what the agent has read, and whether that is the only reason to ask.
    pub(crate) fn ask_person(&mut self, request: Request, foreign: Vec<Source>, is_reason: bool) {
        let also = self.next_writes(&request, is_reason);
        let question = self.question(request, also, foreign, is_reason);
        self.questions.push_back(question);
    }

    fn question(
        &mut self,
        request: Request,
        also: Vec<Request>,
        foreign: Vec<Source>,
        is_reason: bool,
    ) -> Question {
        let id = self.next_id();
        let (before, diff) = (Vec::new(), Vec::new());
        let mut question = Question { id, request, also, before, diff, foreign, is_reason };
        let mut diff = Vec::new();
        question.before = question.requests().map(|it| self.old_text(it)).collect();
        for (request, before) in question.requests().zip(&question.before) {
            let Command::WriteFile { path, content } = &request.command else { continue };
            if !question.also.is_empty() {
                diff.push(compare::line(DiffKind::File, path.clone()));
            }
            diff.extend(compare::compare(before.as_deref().unwrap_or_default(), content));
        }
        question.diff = compare::shorten(diff);
        question
    }

    /// The files that the agent's answer overwrites right after `request`, as requests. Usually a new
    /// file needs no question, so it is not one of them.
    fn next_writes(&self, request: &Request, with_new: bool) -> Vec<Request> {
        let Command::WriteFile { path, .. } = &request.command else { return Vec::new() };
        if request.ticket.is_none() || request.actor != agent() {
            return Vec::new();
        }
        let mut paths = vec![path.clone()];
        let mut writes = Vec::new();
        for command in self.next_file_writes(request.run()) {
            let Command::WriteFile { path, content } = &command else { break };
            // A second text for the same file is a new question.
            if paths.contains(path) {
                break;
            }
            paths.push(path.clone());
            let before = self.workspace.read(path);
            if before.as_ref().map_or(with_new, |before| before != content) {
                writes.push(Request { command, ..request.clone() });
            }
        }
        writes
    }

    /// The text that a request would replace.
    fn old_text(&self, request: &Request) -> Option<String> {
        let Command::WriteFile { path, .. } = &request.command else { return None };
        self.workspace.read(path).ok()
    }

    /// What the person has to decide, oldest first.
    pub(crate) fn question_views(&self) -> Vec<UiNode> {
        let shortcuts = self.shortcuts();
        let is_tool = |it: &Request| matches!(it.command, Command::UseService { .. });
        let view = |question: &Question| {
            let lasting = match self.lasting_grant(&question.request).map(|grant| grant.until) {
                Some(Until::OtherCode(_)) if is_tool(&question.request) => "Always in this window",
                Some(Until::OtherCode(_)) => "Always for this file",
                Some(Until::EndOfTask(_)) => "Allow for this request",
                None => "",
            };
            question.view(
                self.confines,
                &self.windows,
                &self.schedule,
                &shortcuts,
                &self.links,
                lasting,
            )
        };
        self.questions.iter().map(view).collect()
    }

    /// The person said no. An app could just ask again, and as its question covers the desktop,
    /// nothing but a yes would end that. So its window, and the window whose code is behind it,
    /// can't ask until the person uses them again. An agent's tool hears the no and goes on.
    fn refuse(&mut self, request: Request) {
        if request.ticket.is_none() {
            self.refused.extend(self.askers(&request));
            let (refused, others): (VecDeque<Question>, _) = std::mem::take(&mut self.questions)
                .into_iter()
                .partition(|question| self.is_refused(&question.request));
            self.questions = others;
            refused.iter().for_each(|other| self.report_failure(&other.request, &refusal()));
        }
        self.report_failure(&request, &refusal());
    }

    /// The windows that are responsible for a request.
    fn askers(&self, request: &Request) -> Vec<String> {
        let mut askers = vec![request.window_id.clone()];
        if let Actor::Agent(name) = request.acting_as()
            && self.app(&name).is_some()
        {
            askers.push(name);
        }
        askers
    }

    pub(crate) fn is_refused(&self, request: &Request) -> bool {
        let is_known = |asker: &String| self.refused.contains(asker);
        request.ticket.is_none() && self.askers(request).iter().any(is_known)
    }
}

impl Question {
    /// The question as it appears on the screen.
    /// `confines` tells whether this computer can confine commands.
    fn view(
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
        // A yes to everything from there is more than one to this file.
        let lasting = if trust.is_empty() { lasting.into() } else { String::new() };
        UiNode::Permission { id, actor, run, action, because, detail, lasting, trust, diff }
    }

    /// Only an agent has a conversation to trust something in, and the person has to see all of it.
    fn can_be_trusted(&self) -> bool {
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
            Some((what, false)) => {
                (format!("use {what}"), format!("Undo can't take this back.\n\n{arguments}"))
            }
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

/// The text with a mark for each character that nobody could see, so that nothing can hide in it. These
/// are the ones that Unicode calls "default ignorable", and some more that look like nothing.
pub(crate) fn visible(text: &str) -> String {
    let is_hidden = |it: char| {
        matches!(
            it,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
        ) || matches!(it, '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
            || matches!(it, '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}')
            || matches!(it, '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}')
            || matches!(it, '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}')
            || matches!(it, '\u{e0000}'..='\u{e0fff}')
            || it.is_control() && !matches!(it, '\n' | '\t')
    };
    let text = text.replace("\r\n", "\n");
    text.chars().map(|it| if is_hidden(it) { char::REPLACEMENT_CHARACTER } else { it }).collect()
}

/// The title of a window, or its id when it is gone.
fn title(windows: &Windows, id: &str) -> String {
    windows.get(id).map_or(id, |window| window.app.title()).into()
}

pub(crate) fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|letter| letter.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;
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

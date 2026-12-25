//! The question that a person must answer before something destructive happens. It says who
//! wants what in one sentence, such as `The agent wants to run a shell command`.

use std::collections::VecDeque;

use os_core::page::FieldValue;
use os_core::{Actor, Command, Message, OsError, PageAction, UiNode};

use crate::desktop::{Windows, text};
use crate::effects::{Request, command_name};
use crate::harness::agent;
use crate::permissions::HINT_NAME;
use crate::runtime::Runtime;

/// A command that waits for a person's answer.
pub struct Question {
    pub id: u64,
    pub request: Request,
}

/// The person said that a window may go on overwriting one file, so that nobody asks them again
/// and again about what they agreed to.
#[derive(Debug, PartialEq)]
pub struct Grant {
    window_id: String,
    path: String,
    until: Until,
}

/// When a [`Grant`] ends.
#[derive(Debug, PartialEq)]
enum Until {
    /// For what the person does in an app that an agent changed: when its code is not this
    /// anymore. The person has not seen what other code does.
    OtherCode(Vec<String>),
    /// For what the agent does: when it is done with this task.
    EndOfTask(String),
}

/// What whoever asked gets to hear when the person says no.
pub fn refusal() -> OsError {
    OsError::Denied("the person said no".into())
}

impl Runtime {
    /// A person answered the question on the screen. The id proves that they saw this one, and
    /// not another that took its place just before the click.
    pub(crate) fn answer(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "arg")?;
        let is_front = self.questions.front().is_some_and(|front| front.id.to_string() == id);
        let Some(mut question) = self.questions.pop_front_if(|_| is_front) else {
            return Err(OsError::Invalid(format!("question `{id}` is not on the screen")));
        };
        if message.msg_type == "os.permit" {
            if message.payload["always"] == true {
                self.grants.extend(self.lasting_grant(&question.request));
            }
            // Now the person knows what would happen, so it is their own decision.
            question.request.actor = Actor::Human;
            question.request.code_was_patched = false;
            self.execute(question.request);
        } else {
            self.refuse(question.request);
        }
        Ok(())
    }

    /// What "always" would mean for this request. Most requests are too dangerous for it.
    fn lasting_grant(&self, request: &Request) -> Option<Grant> {
        let Command::WriteFile { path, .. } = &request.command else { return None };
        let until = match &request.actor {
            // The person is asked by the window's own code, whether a click or a timer runs it.
            actor if *actor == Actor::Human || is_own_code(actor, &request.window_id) => {
                let window = self.windows.get(&request.window_id)?;
                let mut code = window.app.snapshot().patches;
                code.extend(window.source.clone());
                Until::OtherCode(code)
            }
            actor if *actor == agent() => Until::EndOfTask(self.current_task()?),
            _ => return None,
        };
        Some(Grant { window_id: request.window_id.clone(), path: path.clone(), until })
    }

    pub(crate) fn is_granted(&self, request: &Request) -> bool {
        self.lasting_grant(request).is_some_and(|grant| self.grants.contains(&grant))
    }

    /// The question on the screen.
    pub(crate) fn question_view(&self) -> Option<UiNode> {
        let question = self.questions.front()?;
        let lasting = match self.lasting_grant(&question.request).map(|grant| grant.until) {
            Some(Until::OtherCode(_)) => "Always for this file",
            Some(Until::EndOfTask(_)) => "Allow for this request",
            None => "",
        };
        Some(question.view(&self.windows, lasting))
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
    fn view(&self, windows: &Windows, lasting: &str) -> UiNode {
        let (what, detail) = self.what_and_detail(windows);
        let actor = self.request.acting_as();
        let action = match self.who(&actor, windows) {
            Some(who) => format!("{who} wants to {what}"),
            None => format!("{}?", capitalized(&what)),
        };
        let (id, actor) = (self.id.to_string(), actor.to_string());
        UiNode::Permission { id, actor, action, detail, lasting: lasting.into(), diff: Vec::new() }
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
            Actor::Agent(name) if windows.get(name).is_some() => {
                format!("Code changed by the agent in {}", title(windows, name))
            }
            Actor::Agent(name) => format!("The agent {name}"),
        })
    }

    /// What would happen, to go after `wants to`, and more about it.
    fn what_and_detail(&self, windows: &Windows) -> (String, String) {
        match &self.request.command {
            Command::DeletePath { path } => {
                (format!("delete {path}"), "It goes to the trash. Undo brings it back.".into())
            }
            Command::WriteFile { path, .. } => {
                (format!("overwrite {path}"), "Undo brings the old version back.".into())
            }
            Command::RenamePath { path, new_path } => {
                (format!("rename {path} to {new_path}"), "Undo brings the old name back.".into())
            }
            Command::RunShell { command, .. } => ("run a shell command".into(), command.clone()),
            Command::Browse { action, .. } => web_question(action),
            Command::Send { window_id, msg_type, payload } => match msg_type.as_str() {
                "os.close" => {
                    let id = window_id.as_ref().unwrap_or(&self.request.window_id);
                    let what = format!("close {}", title(windows, id));
                    (what, "Undo opens it again, with everything in it.".into())
                }
                "os.undo" => ("undo the last change".into(), String::new()),
                "os.stop" => ("stop the running command".into(), String::new()),
                "os.setting" => ("change a setting".into(), payload.to_string()),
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

/// True for what a window that an agent changed does when one of its timers goes off.
fn is_own_code(actor: &Actor, window_id: &str) -> bool {
    matches!(actor, Actor::Agent(name) if name == window_id)
}

/// The title of a window, or its id when it is gone.
fn title(windows: &Windows, id: &str) -> String {
    windows.get(id).map_or(id, |window| window.app.title()).into()
}

fn capitalized(text: &str) -> String {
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
        for (actor, code_was_patched, expected) in [
            (Actor::Human, false, "Delete a.txt?"),
            (Actor::Human, true, "Code changed by the agent in Test wants to delete a.txt"),
            (agent(), false, "The agent wants to delete a.txt"),
            (remote, false, "ana (remote) wants to delete a.txt"),
            (Actor::System, false, "The app Test wants to delete a.txt"),
        ] {
            let request = Request {
                actor,
                window_id: "one".into(),
                command: Command::DeletePath { path: "a.txt".into() },
                code_was_patched,
                step: None,
                ticket: None,
            };
            let view = Question { id: 1, request }.view(&desk.os.windows, "");
            let UiNode::Permission { action, .. } = view else { panic!("not a question") };
            assert_eq!(action, expected);
        }
    }
}

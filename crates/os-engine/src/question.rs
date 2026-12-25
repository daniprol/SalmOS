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
            // Now the person knows what would happen, so it is their own decision.
            question.request.actor = Actor::Human;
            question.request.code_was_patched = false;
            self.execute(question.request);
        } else {
            self.refuse(question.request);
        }
        Ok(())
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
    pub fn view(&self, windows: &Windows) -> UiNode {
        let (what, detail) = self.what_and_detail(windows);
        let actor = self.request.acting_as();
        let action = match self.who(&actor, windows) {
            Some(who) => format!("{who} wants to {what}"),
            None => format!("{}?", capitalized(&what)),
        };
        UiNode::Permission { id: self.id.to_string(), actor: actor.to_string(), action, detail }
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
            Command::RunShell { command, .. } => ("run a shell command".into(), command.clone()),
            Command::Browse { action, .. } => web_question(action),
            Command::Send { window_id, msg_type, .. } => match msg_type.as_str() {
                "os.close" => {
                    let id = window_id.as_ref().unwrap_or(&self.request.window_id);
                    let what = format!("close {}", title(windows, id));
                    (what, "Undo opens it again, with everything in it.".into())
                }
                "os.undo" => ("undo the last change".into(), String::new()),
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
            let view = Question { id: 1, request }.view(&desk.os.windows);
            let UiNode::Permission { action, .. } = view else { panic!("not a question") };
            assert_eq!(action, expected);
        }
    }
}

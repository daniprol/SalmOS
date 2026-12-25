//! Who may do what. [`check`] decides about every command of every app and agent, and is a pure
//! function, so the rules can be read and tested in one place.

use os_core::{Actor, Capability, Command, UiNode};
use serde_json::Value;

use crate::effects::{Request, command_name};
use crate::harness::agent;

/// Everything the gate needs to know about one command.
#[derive(Clone, Copy)]
pub struct Attempt<'a> {
    pub actor: &'a Actor,
    /// The window that the command comes from.
    pub window_id: &'a str,
    pub command: &'a Command,
    pub capabilities: &'a [Capability],
    /// An agent wrote some of the code that returned this command.
    pub code_was_patched: bool,
    /// The command is a `WriteFile` to a file that already exists.
    pub overwrites: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Allow,
    /// A person has to agree first.
    Ask,
    Deny(String),
}

/// A person's click only counts as consent when the code behind the button is the original:
/// an agent could have patched `Save` to delete files. Everybody else, including the OS when
/// it delivers a result, has to ask before anything destructive.
pub fn check(attempt: &Attempt) -> Verdict {
    if let Some(needed) = needed_capability(attempt)
        && !attempt.capabilities.contains(&needed)
    {
        return Verdict::Deny(format!(
            "`{}` needs the `{}` capability for this",
            attempt.window_id,
            capability_name(needed)
        ));
    }
    let trusted = *attempt.actor == Actor::Human && !attempt.code_was_patched;
    match attempt.command {
        Command::Send { msg_type, .. } | Command::Schedule { msg_type, .. }
            if is_personal(msg_type) =>
        {
            Verdict::Deny(format!("only a person can send `{msg_type}`"))
        }
        // The agent used an app that asks the agent. It could go on like that forever.
        Command::AskAgent { .. } if *attempt.actor == agent() => {
            Verdict::Deny("the agent can't ask itself".into())
        }
        Command::DeletePath { .. } => Verdict::Ask,
        Command::RunShell { .. } if !trusted => Verdict::Ask,
        Command::WriteFile { .. } if attempt.overwrites && !trusted => Verdict::Ask,
        // An agent has no right to do this, but wrote the code that a person clicked on.
        Command::Send { window_id, msg_type, .. } if *attempt.actor == Actor::Human && !trusted => {
            let elsewhere = window_id.as_deref().is_some_and(|id| id != attempt.window_id);
            match msg_type.as_str() {
                "os.undo" | "os.redo" | "os.travel" => Verdict::Ask,
                "os.close" if elsewhere => Verdict::Ask,
                _ => Verdict::Allow,
            }
        }
        _ => Verdict::Allow,
    }
}

/// Who may send an `os.` message. Only the person at this computer answers permission
/// questions. Agents can't move through the history: undoing a person's work and then changing
/// something would make it impossible to redo. The OS's own agent can't give itself work.
pub fn may_send(actor: &Actor, msg_type: &str) -> bool {
    match msg_type {
        "os.permit" | "os.deny" => *actor == Actor::Human,
        "os.accept_ghost" => matches!(actor, Actor::Human | Actor::Remote(_)),
        "os.undo" | "os.redo" | "os.travel" => !matches!(actor, Actor::Agent(_)),
        "os.ask" | "os.fix" | "os.cancel" => *actor != agent(),
        _ => true,
    }
}

/// The messages that stand for a person's own decision. No app may send them or offer a widget
/// that does.
pub fn is_personal(msg_type: &str) -> bool {
    matches!(msg_type, "os.permit" | "os.deny" | "os.accept_ghost")
}

fn needed_capability(attempt: &Attempt) -> Option<Capability> {
    match attempt.command {
        Command::ListDir { .. } | Command::ReadFile { .. } => Some(Capability::FsRead),
        Command::WriteFile { .. } => Some(Capability::FsWrite),
        Command::DeletePath { .. } => Some(Capability::FsDelete),
        Command::RunShell { .. } => Some(Capability::Shell),
        Command::AskAgent { .. } => Some(Capability::AskAgent),
        Command::Send { window_id, msg_type, .. } => {
            let elsewhere = window_id.as_deref().is_some_and(|id| id != attempt.window_id);
            (elsewhere || msg_type.starts_with("os.")).then_some(Capability::Desktop)
        }
        Command::Schedule { msg_type, .. } => {
            msg_type.starts_with("os.").then_some(Capability::Desktop)
        }
        Command::ReportError { .. } => None,
    }
}

/// The name used in Lua and JSON, such as `fs_read`.
fn capability_name(capability: Capability) -> String {
    match serde_json::to_value(capability) {
        Ok(Value::String(name)) => name,
        _ => format!("{capability:?}"),
    }
}

/// A command that waits for a person's answer.
pub struct Question {
    pub id: u64,
    pub request: Request,
}

impl Question {
    /// The question as it appears on the screen.
    pub fn view(&self) -> UiNode {
        let (action, detail) = match &self.request.command {
            Command::DeletePath { path } => {
                (format!("Delete {path}"), "It goes to the trash. Undo brings it back.".into())
            }
            Command::WriteFile { path, .. } => {
                (format!("Overwrite {path}"), "Undo brings the old version back.".into())
            }
            Command::RunShell { command } => ("Run a shell command".into(), command.clone()),
            Command::Send { window_id, msg_type, .. } => match msg_type.as_str() {
                "os.close" => {
                    let id = window_id.as_ref().unwrap_or(&self.request.window_id);
                    (format!("Close {id}"), "Unsaved work in it is lost.".into())
                }
                "os.undo" => ("Undo the last change".into(), String::new()),
                "os.redo" => ("Redo what was undone".into(), String::new()),
                _ => ("Go to another moment in the history".into(), String::new()),
            },
            other => (command_name(other), String::new()),
        };
        UiNode::Permission {
            id: self.id.to_string(),
            actor: self.request.acting_as().to_string(),
            action,
            detail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERYTHING: [Capability; 6] = [
        Capability::FsRead,
        Capability::FsWrite,
        Capability::FsDelete,
        Capability::Shell,
        Capability::AskAgent,
        Capability::Desktop,
    ];

    fn attempt<'a>(actor: &'a Actor, command: &'a Command) -> Attempt<'a> {
        Attempt {
            actor,
            window_id: "notes",
            command,
            capabilities: &EVERYTHING,
            code_was_patched: false,
            overwrites: false,
        }
    }

    fn send(window_id: Option<&str>, msg_type: &str) -> Command {
        Command::Send {
            window_id: window_id.map(String::from),
            msg_type: msg_type.into(),
            payload: Value::Null,
        }
    }

    #[test]
    fn deleting_always_asks() {
        let delete = Command::DeletePath { path: "a.txt".into() };
        for actor in [Actor::Human, Actor::System, Actor::Agent("claude".into())] {
            assert_eq!(check(&attempt(&actor, &delete)), Verdict::Ask);
        }
    }

    #[test]
    fn the_shell_is_free_only_for_a_person_in_original_code() {
        let shell = Command::RunShell { command: "ls".into() };
        let human = attempt(&Actor::Human, &shell);
        assert_eq!(check(&human), Verdict::Allow);
        assert_eq!(check(&Attempt { code_was_patched: true, ..human }), Verdict::Ask);
        for actor in [Actor::System, Actor::Agent("claude".into()), Actor::Remote("dani".into())] {
            assert_eq!(check(&attempt(&actor, &shell)), Verdict::Ask);
        }
    }

    #[test]
    fn an_agent_may_create_a_file_but_asks_to_overwrite_one() {
        let write = Command::WriteFile { path: "a.txt".into(), content: String::new() };
        let agent = Actor::Agent("claude".into());
        let creates = attempt(&agent, &write);
        assert_eq!(check(&creates), Verdict::Allow);
        assert_eq!(check(&Attempt { overwrites: true, ..creates }), Verdict::Ask);
        let human = Attempt { overwrites: true, ..attempt(&Actor::Human, &write) };
        assert_eq!(check(&human), Verdict::Allow);
        assert_eq!(check(&Attempt { code_was_patched: true, ..human }), Verdict::Ask);
    }

    #[test]
    fn a_missing_capability_is_named() {
        let read = Command::ReadFile { path: "a.txt".into() };
        let verdict = check(&Attempt { capabilities: &[], ..attempt(&Actor::Human, &read) });
        assert!(matches!(verdict, Verdict::Deny(reason) if reason.contains("fs_read")));
    }

    #[test]
    fn only_the_desktop_capability_reaches_other_windows() {
        let allowed = |command: &Command| {
            let bare = Attempt { capabilities: &[], ..attempt(&Actor::Human, command) };
            check(&bare) == Verdict::Allow
        };
        assert!(allowed(&send(None, "save")));
        assert!(allowed(&send(Some("notes"), "save")));
        assert!(!allowed(&send(Some("terminal"), "line")));
        assert!(!allowed(&send(None, "os.close")));
    }

    #[test]
    fn no_app_can_answer_a_question_now_or_later() {
        for msg_type in ["os.permit", "os.deny", "os.accept_ghost"] {
            let later =
                Command::Schedule { delay_ms: 1, msg_type: msg_type.into(), payload: Value::Null };
            for command in [send(None, msg_type), later] {
                let verdict = check(&attempt(&Actor::Human, &command));
                assert!(matches!(verdict, Verdict::Deny(_)));
            }
        }
        assert!(may_send(&Actor::Human, "os.permit"));
        assert!(!may_send(&Actor::Remote("dani".into()), "os.permit"));
        assert!(!may_send(&Actor::System, "os.permit"));
    }

    #[test]
    fn agents_leave_the_history_of_a_person_alone() {
        for msg_type in ["os.undo", "os.redo", "os.travel"] {
            assert!(may_send(&Actor::Human, msg_type));
            assert!(may_send(&Actor::Remote("dani".into()), msg_type));
            assert!(!may_send(&Actor::Agent("hint".into()), msg_type));
        }
    }

    #[test]
    fn a_click_on_patched_code_asks_before_it_disturbs_other_work() {
        for (command, verdict) in [
            (send(Some("desktop"), "os.undo"), Verdict::Ask),
            (send(None, "os.travel"), Verdict::Ask),
            (send(Some("todo"), "os.close"), Verdict::Ask),
            (send(Some("notes"), "os.close"), Verdict::Allow),
            (send(Some("desktop"), "os.theme"), Verdict::Allow),
        ] {
            let original = attempt(&Actor::Human, &command);
            assert_eq!(check(&original), Verdict::Allow);
            assert_eq!(check(&Attempt { code_was_patched: true, ..original }), verdict);
        }
    }

    #[test]
    fn the_agent_cannot_ask_itself() {
        let ask = Command::AskAgent { prompt: "again".into() };
        assert!(matches!(check(&attempt(&agent(), &ask)), Verdict::Deny(_)));
        assert!(!may_send(&agent(), "os.ask"));
        let hint = Actor::Agent("hint".into());
        assert!(may_send(&hint, "os.ask"), "a person accepted a hint");
        assert_eq!(check(&attempt(&Actor::Human, &ask)), Verdict::Allow);
    }
}

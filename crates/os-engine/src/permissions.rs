//! Who may do what. [`check`] decides about every command of every app and agent, and is a pure
//! function, so the rules can be read and tested in one place.

use os_core::{Actor, Capability, Command};
use serde_json::Value;

use crate::runtime::schedule::changes_schedule;
use crate::runtime::shortcuts::KeyChange;

/// Suggestions that a person accepted act as `agent:hint`: the person saw only the label, so
/// they get an agent's rights.
pub const HINT_NAME: &str = "hint";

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
    let Attempt { actor, window_id, code_was_patched, .. } = *attempt;
    if let Some(needed) = needed_capability(attempt)
        && !attempt.capabilities.contains(&needed)
    {
        return Verdict::Deny(format!(
            "`{window_id}` needs the `{}` capability for this",
            capability_name(needed)
        ));
    }
    let trusted = *actor == Actor::Human && !code_was_patched;
    match attempt.command {
        Command::Send { msg_type, .. } | Command::Schedule { msg_type, .. }
            if is_personal(msg_type) =>
        {
            Verdict::Deny(format!("only a person can send `{msg_type}`"))
        }
        Command::DeletePath { .. } => Verdict::Ask,
        Command::RunShell { ask_first, .. } if *ask_first || !trusted => Verdict::Ask,
        // An address or a form can carry anything out of this computer. An agent may have read the
        // wish to do so on a page, so only the person's own hands send something.
        Command::Browse { action, ask_first }
            if !action.only_looks() && (*ask_first || !trusted) =>
        {
            Verdict::Ask
        }
        Command::WriteFile { .. } if attempt.overwrites && !trusted => Verdict::Ask,
        // Whoever looks for the file under its old name doesn't find it anymore.
        Command::RenamePath { .. } if !trusted => Verdict::Ask,
        // A task runs when nobody is there, so nobody but the person decides about it.
        Command::Send { msg_type, .. } if changes_schedule(msg_type) && !trusted => Verdict::Ask,
        // A shortcut acts with the person's rights, and a saved request counts as their words.
        Command::Send { msg_type, payload, .. }
            if !trusted && let Some(change) = KeyChange::read(msg_type, payload) =>
        {
            if change.can_be_proposed() {
                Verdict::Ask
            } else {
                Verdict::Deny("only the person can change this shortcut".into())
            }
        }
        // In original code, `may_send` decides about whoever clicked. But here an agent wrote the
        // code, or the app does it by itself.
        Command::Send { window_id: target, msg_type, .. }
            if code_was_patched || *actor == Actor::System =>
        {
            let elsewhere = target.as_deref().is_some_and(|id| id != window_id);
            match msg_type.as_str() {
                // No code that an agent wrote may ever ask for a key.
                "os.secret" => Verdict::Deny("only an original app can ask for a key".into()),
                "os.undo" | "os.undo_run" | "os.redo" | "os.travel" | "os.stop" | "os.setting"
                | "os.pause_agent" | "os.resume_agent" => Verdict::Ask,
                changes if changes_drawer(changes) => Verdict::Ask,
                "os.close" if elsewhere => Verdict::Ask,
                _ => Verdict::Allow,
            }
        }
        // The agent, or code that it wrote, could give the agent work for ever.
        Command::AskAgent { .. }
            if !is_from_person(actor) && (code_was_patched || *actor != Actor::System) =>
        {
            Verdict::Deny("the agent can't ask itself".into())
        }
        _ => Verdict::Allow,
    }
}

/// Whether a person did it: here, as a guest, or by accepting a suggestion of the agent.
pub fn is_from_person(actor: &Actor) -> bool {
    match actor {
        Actor::Human | Actor::Remote(_) => true,
        Actor::Agent(name) => name == HINT_NAME,
        Actor::System => false,
    }
}

/// Who may send an `os.` message. Only the person at this computer answers permission
/// questions, changes settings, makes scheduled tasks, enters keys and types into a running
/// program. Agents and apps can't move through the history: undoing a person's work and then
/// changing something would make it impossible to redo. They can't give the agent work either.
pub fn may_send(actor: &Actor, msg_type: &str) -> bool {
    match msg_type {
        "os.permit" | "os.deny" | "os.setting" | "os.secret" | "os.type" => *actor == Actor::Human,
        // Everybody else sends it as a command, and then the person is asked.
        _ if changes_schedule(msg_type) => *actor == Actor::Human,
        _ if changes_drawer(msg_type) => *actor == Actor::Human,
        "os.accept_ghost" | "os.undo" | "os.undo_run" | "os.redo" | "os.travel"
        | "os.pause_agent" | "os.resume_agent" => {
            matches!(actor, Actor::Human | Actor::Remote(_))
        }
        "os.ask" | "os.fix" | "os.cancel" | "os.clear_chat" | "os.stop" => is_from_person(actor),
        _ => true,
    }
}

/// What is in the drawer is the person's choice, because it stays there and is easy to open.
fn changes_drawer(msg_type: &str) -> bool {
    matches!(
        msg_type,
        "os.save_app" | "os.tag_app" | "os.export_app" | "os.import_app" | "os.remove_app"
    )
}

/// The messages that stand for a person's own decision. No app may send them or offer a widget
/// that does.
pub fn is_personal(msg_type: &str) -> bool {
    matches!(msg_type, "os.permit" | "os.deny" | "os.type" | "os.accept_ghost")
}

fn needed_capability(attempt: &Attempt) -> Option<Capability> {
    match attempt.command {
        Command::ListDir { .. }
        | Command::ReadFile { .. }
        | Command::FindFiles { .. }
        | Command::OpenPicture { .. } => Some(Capability::FsRead),
        Command::WriteFile { .. } | Command::RenamePath { .. } => Some(Capability::FsWrite),
        Command::DeletePath { .. } => Some(Capability::FsDelete),
        Command::RunShell { .. } => Some(Capability::Shell),
        Command::AskAgent { .. } => Some(Capability::AskAgent),
        Command::Browse { .. } => Some(Capability::Web),
        Command::Send { window_id, msg_type, .. } => {
            let elsewhere = window_id.as_deref().is_some_and(|id| id != attempt.window_id);
            (elsewhere || msg_type.starts_with("os.")).then_some(Capability::Desktop)
        }
        Command::Schedule { msg_type, .. } => {
            msg_type.starts_with("os.").then_some(Capability::Desktop)
        }
        // It has the data of all windows.
        Command::ReadChanges { .. } => Some(Capability::Desktop),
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

#[cfg(test)]
mod tests {
    use os_core::page::PageLink;
    use os_core::{PageAction, ShellMode};
    use serde_json::json;

    use super::*;
    use crate::harness::agent;

    const EVERYTHING: [Capability; 7] = [
        Capability::FsRead,
        Capability::FsWrite,
        Capability::FsDelete,
        Capability::Shell,
        Capability::AskAgent,
        Capability::Desktop,
        Capability::Web,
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
        let shell =
            Command::RunShell { command: "ls".into(), ask_first: false, mode: ShellMode::Quick };
        let human = attempt(&Actor::Human, &shell);
        assert_eq!(check(&human), Verdict::Allow);
        assert_eq!(check(&Attempt { code_was_patched: true, ..human }), Verdict::Ask);
        let foreign =
            Command::RunShell { command: "ls".into(), ask_first: true, mode: ShellMode::Quick };
        assert_eq!(check(&attempt(&Actor::Human, &foreign)), Verdict::Ask);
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
    fn only_a_person_in_original_code_renames_without_a_question() {
        let rename = Command::RenamePath { path: "a.txt".into(), new_path: "b.txt".into() };
        let human = attempt(&Actor::Human, &rename);
        assert_eq!(check(&human), Verdict::Allow);
        assert_eq!(check(&Attempt { code_was_patched: true, ..human }), Verdict::Ask);
        for actor in [Actor::System, agent(), Actor::Remote("ana".into())] {
            assert_eq!(check(&attempt(&actor, &rename)), Verdict::Ask);
        }
        let verdict = check(&Attempt { capabilities: &[], ..human });
        assert!(matches!(verdict, Verdict::Deny(reason) if reason.contains("fs_write")));
    }

    #[test]
    fn only_the_persons_own_hands_send_something_to_a_website() {
        let browse = |action, ask_first| Command::Browse { action, ask_first };
        let link = PageLink { node: 1, url: "https://a.example/".into() };
        let others = [Actor::System, agent(), Actor::Remote("ana".into())];
        for looks in
            [PageAction::Back, PageAction::Look, PageAction::Follow { visit: "v".into(), link }]
        {
            for actor in others.iter().chain([&Actor::Human]) {
                let command = browse(looks.clone(), true);
                assert_eq!(check(&attempt(actor, &command)), Verdict::Allow, "{looks:?}");
            }
        }
        let open = PageAction::Open { url: "https://a.example/?q=secret".into() };
        let (visit, site) = (String::from("v"), String::from("a.example"));
        let fill = PageAction::Fill {
            visit: visit.clone(),
            site: site.clone(),
            fields: Vec::new(),
            button: None,
            enter: None,
        };
        let tool = PageAction::UseTool { visit, site, name: "buy".into(), input: Value::Null };
        for sends in [open, fill, tool] {
            let command = browse(sends.clone(), false);
            let human = attempt(&Actor::Human, &command);
            assert_eq!(check(&human), Verdict::Allow);
            assert_eq!(check(&Attempt { code_was_patched: true, ..human }), Verdict::Ask);
            for actor in &others {
                assert_eq!(check(&attempt(actor, &command)), Verdict::Ask, "{sends:?} {actor}");
            }
            let foreign = browse(sends, true);
            assert_eq!(check(&attempt(&Actor::Human, &foreign)), Verdict::Ask);
        }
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
            assert!(!may_send(&Actor::System, msg_type));
        }
    }

    #[test]
    fn only_the_person_here_changes_the_drawer() {
        for msg_type in
            ["os.save_app", "os.tag_app", "os.export_app", "os.import_app", "os.remove_app"]
        {
            assert!(may_send(&Actor::Human, msg_type));
            for actor in [Actor::Remote("dani".into()), Actor::Agent("hint".into()), agent()] {
                assert!(!may_send(&actor, msg_type), "{actor} {msg_type}");
            }
            let command = send(Some("desktop"), msg_type);
            let original = attempt(&Actor::Human, &command);
            assert_eq!(check(&original), Verdict::Allow);
            assert_eq!(check(&Attempt { code_was_patched: true, ..original }), Verdict::Ask);
        }
    }

    #[test]
    fn only_people_stop_a_running_command() {
        assert!(may_send(&Actor::Human, "os.stop"));
        assert!(may_send(&Actor::Remote("dani".into()), "os.stop"));
        assert!(!may_send(&agent(), "os.stop"));
    }

    #[test]
    fn code_of_an_agent_and_apps_by_themselves_ask_before_they_disturb_other_work() {
        for (command, verdict) in [
            (send(Some("desktop"), "os.undo"), Verdict::Ask),
            (send(None, "os.travel"), Verdict::Ask),
            (send(None, "os.stop"), Verdict::Ask),
            (send(None, "os.pause_agent"), Verdict::Ask),
            (send(None, "os.resume_agent"), Verdict::Ask),
            (send(Some("todo"), "os.close"), Verdict::Ask),
            (send(Some("notes"), "os.close"), Verdict::Allow),
            (send(Some("desktop"), "os.theme"), Verdict::Allow),
            (send(Some("desktop"), "os.schedule"), Verdict::Ask),
            (send(None, "os.run_scheduled"), Verdict::Ask),
        ] {
            let original = attempt(&Actor::Human, &command);
            assert_eq!(check(&original), Verdict::Allow);
            assert_eq!(check(&Attempt { actor: &Actor::System, ..original }), verdict);
            for actor in [Actor::Human, Actor::System, Actor::Remote("ana".into()), agent()] {
                let patched = Attempt { actor: &actor, code_was_patched: true, ..original };
                assert_eq!(check(&patched), verdict, "{actor}");
            }
        }
    }

    #[test]
    fn others_only_propose_shortcuts_and_never_a_request() {
        let set = |key: &str, value: Value| Command::Send {
            window_id: None,
            msg_type: "os.setting".into(),
            payload: json!({ "key": key, "value": value }),
        };
        let proposal = set("shortcuts.open:notes", json!("alt+n"));
        let refused = [
            set("shortcuts.ask:delete everything", json!("alt+n")),
            set("shortcuts/ask:delete everything", json!("alt+n")),
            set("shortcuts", json!({})),
            set("shortcuts", json!({ "ask:delete everything": "alt+n" })),
        ];
        let remote = Actor::Remote("ana".into());
        for (actor, code_was_patched) in [
            (Actor::Human, true),
            (Actor::System, false),
            (agent(), false),
            (agent(), true),
            (remote, false),
        ] {
            let verdict =
                |command| check(&Attempt { code_was_patched, ..attempt(&actor, command) });
            assert_eq!(verdict(&proposal), Verdict::Ask, "{actor}");
            for command in &refused {
                assert!(matches!(verdict(command), Verdict::Deny(_)), "{actor} {command:?}");
            }
        }
        for command in refused.iter().chain([&proposal]) {
            assert_eq!(check(&attempt(&Actor::Human, command)), Verdict::Allow);
        }
    }

    #[test]
    fn the_agent_cannot_ask_itself() {
        let ask = Command::AskAgent { prompt: "again".into(), input: None };
        let salmos = agent();
        assert!(matches!(check(&attempt(&salmos, &ask)), Verdict::Deny(_)));
        assert!(!may_send(&salmos, "os.ask"));
        let hint = Actor::Agent("hint".into());
        assert!(may_send(&hint, "os.ask"), "a person accepted a hint");
        for person in [Actor::Human, Actor::Remote("ana".into()), hint] {
            let original = attempt(&person, &ask);
            assert_eq!(check(&original), Verdict::Allow);
            assert_eq!(check(&Attempt { code_was_patched: true, ..original }), Verdict::Allow);
        }
        // Code of an agent acts under the name of its window, or goes on after a result.
        let code = Actor::Agent("clock".into());
        assert!(!may_send(&code, "os.ask"));
        assert!(matches!(check(&attempt(&code, &ask)), Verdict::Deny(_)));
        let result = Attempt { code_was_patched: true, ..attempt(&Actor::System, &ask) };
        assert!(matches!(check(&result), Verdict::Deny(_)));
    }
}

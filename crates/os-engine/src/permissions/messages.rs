//! The rules about `os.` messages: who may send which one with their own hands, see [`may_send`], and the
//! groups of messages that only the person decides about. [`super::check`] uses the same groups for an
//! app or an agent that sends one as a command.

use os_core::Actor;
use serde_json::Value;

use super::HINT_NAME;
use crate::runtime::devices::changes_devices;
use crate::runtime::matters::decides_about_matters;
use crate::runtime::schedule::changes_schedule;
use crate::runtime::screens::moves_windows;

/// Whether a person did it: here, as a guest, or by accepting a suggestion of the agent.
pub fn is_from_person(actor: &Actor) -> bool {
    match actor {
        Actor::Human | Actor::Device(_) | Actor::Remote(_) => true,
        Actor::Agent(name) => name == HINT_NAME,
        Actor::System => false,
    }
}

/// Who may send an `os.` message. Only the person, here or at another computer of their own, answers permission
/// questions, makes scheduled tasks, types into a running program and uses the picture of a page. Only at this
/// computer they share it, add devices, enter keys, and change settings and modes. Agents and apps can't move through the history: undoing a person's work and then
/// changing something would make it impossible to redo. They can't give the agent work either.
pub fn may_send(actor: &Actor, msg_type: &str) -> bool {
    match msg_type {
        "os.permit" | "os.deny" | "os.type" | "os.touch" | "os.dismiss_notice" => actor.is_owner(),
        // Others would take it for the person's own words.
        _ if changes_people(msg_type) => actor.is_owner(),
        _ if shares_desktop(msg_type) => *actor == Actor::Human,
        "os.setting" | "os.scale" | "os.mode" | "os.secret" | "os.sign_in" => {
            *actor == Actor::Human
        }
        _ if changes_devices(msg_type) || changes_servers(msg_type) => *actor == Actor::Human,
        _ if moves_windows(msg_type) => actor.is_owner(),
        // Everybody else sends it as a command, and then the person is asked.
        _ if changes_schedule(msg_type) => actor.is_owner(),
        // The agent would give itself work, or say yes to itself.
        "os.wait_for" => actor.is_owner(),
        _ if decides_about_matters(msg_type) => actor.is_owner(),
        _ if changes_drawer(msg_type) || changes_builds(msg_type) || changes_desktop(msg_type) => {
            actor.is_owner()
        }
        // Their model reads the code, and that costs something.
        "os.review_app" => actor.is_owner(),
        // From then on, somebody else's words count like the person's.
        "os.trust_skill" => actor.is_owner(),
        _ if decides_about_copies(msg_type) => actor.is_owner(),
        // What the person pastes is what they copied, and nobody else says what that is.
        "os.copy_files" | "os.copy_lines" | "os.hand_over" => actor.is_owner(),
        // They see what is in the box, and it costs something.
        "os.suggest" | "os.accept_idea" => actor.is_owner(),
        "os.end_caller" => actor.is_owner(),
        // Nobody else says that the work of an agent is right.
        "os.put_back" | "os.is_right" => actor.is_owner(),
        // Nobody else says which words are right.
        "os.learn_word" => actor.is_owner(),
        "os.edit" | "os.fill" | "os.look" | "os.show_changes" | "os.open_path" | "os.undo"
        | "os.undo_run" | "os.redo" | "os.travel" | "os.pause_agent" | "os.resume_agent" => {
            matches!(actor, Actor::Human | Actor::Device(_) | Actor::Remote(_))
        }
        "os.ask" | "os.build" | "os.fix" | "os.cancel" | "os.clear_chat" | "os.stop" => {
            is_from_person(actor)
        }
        _ => true,
    }
}

/// Sharing is only for the person at this computer: whoever comes in sees and does what they do.
pub(super) fn shares_desktop(msg_type: &str) -> bool {
    matches!(
        msg_type,
        "os.share" | "os.unshare" | "os.offer" | "os.copy_link" | "os.send_link" | "os.join"
    )
}

/// What is in the drawer is the person's choice, because it stays there and is easy to open. So is whether an
/// installed app opens with the changes of an agent. So are the skills, which every later request follows. The same goes for the themes, which change how a question looks.
pub(super) fn changes_drawer(msg_type: &str) -> bool {
    matches!(
        msg_type,
        "os.save_app"
            | "os.keep_changes"
            | "os.remove_changes"
            | "os.tag_app"
            | "os.limit_app"
            | "os.update_app"
            | "os.skip_update"
            | "os.look_for_updates"
            | "os.export_app"
            | "os.import_app"
            | "os.try_app"
            | "os.remove_app"
            | "os.import_theme"
            | "os.remove_theme"
            | "os.add_skill"
            | "os.remove_skill"
            | "os.switch_skill"
            | "os.write_skill"
            | "os.export_skill"
    )
}

/// What is on the desktop, and in which order, is up to the person, and so are their workspaces.
pub(super) fn changes_desktop(msg_type: &str) -> bool {
    matches!(
        msg_type,
        "os.pin"
            | "os.unpin"
            | "os.reset_icons"
            | "os.new_space"
            | "os.save_space"
            | "os.open_space"
            | "os.go_space"
            | "os.remove_space"
    )
}

/// Whether an `os.setting` is about the tools of outside services, or the skills.
pub(super) fn switches_tools(payload: &Value) -> bool {
    let key = payload["key"].as_str().or_else(|| payload["arg"].as_str());
    key.is_some_and(|key| key.starts_with("tools") || key.starts_with("skills"))
}

/// Whether an `os.setting` is about the door for agents outside of SalmOS, see [`os_core::Door`].
pub(super) fn opens_door(payload: &Value) -> bool {
    let key = payload["key"].as_str().or_else(|| payload["arg"].as_str());
    key.is_some_and(|key| key.starts_with("outside"))
}

/// Whether an `os.setting` is about the page that the agent reads with each request. Whatever stands there counts as the
/// person's own words from then on, so only they write it.
pub(super) fn writes_about_person(payload: &Value) -> bool {
    let key = payload["key"].as_str().or_else(|| payload["arg"].as_str());
    key.is_some_and(|key| key.starts_with("about_you"))
}

/// An agent changes a copy, but whether that gets into the person's files is up to them.
pub(super) fn decides_about_copies(msg_type: &str) -> bool {
    matches!(msg_type, "os.keep_branch" | "os.discard_branch" | "os.reopen_branch")
}

/// An agent makes an app, but whether to try, change, install or remove it is up to the person.
pub(super) fn changes_builds(msg_type: &str) -> bool {
    matches!(msg_type, "os.try_build" | "os.change_build" | "os.install_build" | "os.remove_build")
}

/// A new server is a new way out of SalmOS, or a program with all rights of the person. The words that somebody
/// looks for go to a list on the web. And the address of a sign-in is only for the person.
pub fn changes_servers(msg_type: &str) -> bool {
    matches!(msg_type, "os.add_server" | "os.remove_server" | "os.find_servers" | "os.copy_sign_in")
}

/// Whom the person knows, what others may ask their agent, and what they say to each other.
pub fn changes_people(msg_type: &str) -> bool {
    matches!(
        msg_type,
        "os.introduce"
            | "os.delete_card"
            | "os.find_person"
            | "os.github"
            | "os.add_person"
            | "os.refuse_person"
            | "os.change_person"
            | "os.remove_person"
            | "os.read_person"
            | "os.say"
            | "os.send_app"
            | "os.look_at_gift"
            | "os.ask_person"
            | "os.answer_person"
            | "os.refuse_answer"
            | "os.group"
            | "os.change_group"
            | "os.remove_group"
    )
}

/// The messages that stand for a person's own decision. No app may send them or offer a widget
/// that does.
pub fn is_personal(msg_type: &str) -> bool {
    matches!(
        msg_type,
        "os.permit"
            | "os.deny"
            | "os.type"
            | "os.touch"
            | "os.edit"
            | "os.fill"
            | "os.look"
            | "os.copy_lines"
            | "os.learn_word"
            | "os.suggest"
            | "os.accept_idea"
    )
}

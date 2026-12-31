//! The words of a question about an `os.` message that an app or the agent wants to send, such as
//! `close Notes` or `change the icons on the desktop`. Which of them ask at all is up to
//! [`crate::permissions`].

use os_core::{fill, tr, tr_with};
use serde_json::Value;

use super::Question;
use super::words::{Chosen, title};
use crate::desktop::Windows;
use crate::runtime::schedule::{Schedule, changes_schedule};
use crate::runtime::shortcuts::KeyChange;
use crate::runtime::sizes::SizeChange;

impl Question {
    /// What the message would do, to go after `wants to`, and more about it. `window_id` is the
    /// window that it is for, when that is not the window that sends it.
    pub(super) fn desktop_question(
        &self,
        window_id: Option<&str>,
        msg_type: &str,
        payload: &Value,
        windows: &Windows,
        schedule: &Schedule,
        chosen: &Chosen,
    ) -> (String, String) {
        match msg_type {
            "os.close" => {
                let id = window_id.unwrap_or(&self.request.window_id);
                let what = tr_with("close {title}", &[("title", &title(windows, id))]);
                (what, tr("Undo opens it again, with everything in it.").into())
            }
            name if changes_schedule(name) => schedule.in_words(name, payload),
            "os.wait_for" => {
                let when = payload["when"].as_array().into_iter().flatten();
                let when: Vec<String> =
                    when.filter_map(|it| it.as_str()).map(|it| format!("• {it}")).collect();
                let details = tr_with(
                    "It goes on when one of these happens, also when you are not there:\n{when}\nIt can't send \
                     letters, and it still asks before it changes your files.",
                    &[("when", &when.join("\n"))],
                );
                (tr("go on with this by itself").into(), details)
            }
            "os.undo" => (tr("undo the last change").into(), String::new()),
            "os.redo" => (tr("redo what was undone").into(), String::new()),
            "os.travel" => (tr("go to another moment in the history").into(), String::new()),
            "os.undo_run" => (tr("undo what an agent did").into(), String::new()),
            "os.pause_agent" => (tr("pause the agent").into(), String::new()),
            "os.resume_agent" => (tr("let the agent go on").into(), String::new()),
            "os.stop" => (tr("stop the running command").into(), String::new()),
            "os.setting" => match KeyChange::read(msg_type, payload) {
                Some(change) => change.in_words(chosen.shortcuts),
                None => match SizeChange::read(msg_type, payload) {
                    Some(change) => change.in_words(chosen.settings, chosen.display),
                    None => (tr("change a setting").into(), payload.to_string()),
                },
            },
            "os.scale" => (tr("change how large things are").into(), String::new()),
            "os.pin" | "os.unpin" | "os.reset_icons" => {
                (tr("change the icons on the desktop").into(), String::new())
            }
            "os.new_space" | "os.save_space" | "os.open_space" | "os.go_space"
            | "os.remove_space" => (tr("change your workspaces").into(), String::new()),
            "os.save_app" => (tr("save an app in the drawer").into(), String::new()),
            "os.keep_changes" => (tr("keep the changes to an app").into(), String::new()),
            "os.remove_changes" => (tr("remove the changes to an app").into(), String::new()),
            "os.import_app" | "os.try_app" => {
                let name = payload["package"]["name"].as_str().unwrap_or_default();
                (tr("put an app in the drawer").into(), name.into())
            }
            "os.review_app" => (tr("review the code of an app").into(), String::new()),
            "os.look_for_updates" => (tr("look for a new version of an app").into(), String::new()),
            "os.tag_app" | "os.limit_app" | "os.update_app" | "os.skip_update"
            | "os.export_app" | "os.remove_app" => {
                let what = match msg_type {
                    "os.tag_app" => tr("tag the app {id} in the drawer"),
                    "os.limit_app" => tr("change what the app {id} may do"),
                    "os.update_app" => tr("update the app {id} in the drawer"),
                    "os.skip_update" => tr("skip a version of the app {id}"),
                    "os.export_app" => tr("export the app {id} in the drawer"),
                    _ => tr("remove the app {id} in the drawer"),
                };
                let id = payload["app"].as_str().unwrap_or_default();
                (fill(what, &[("id", &id)]), String::new())
            }
            "os.import_theme" => {
                let source = payload["source"].as_str().unwrap_or_default();
                (tr("add a theme and use it").into(), source.into())
            }
            "os.remove_theme" => (tr("remove a theme").into(), String::new()),
            // No other message asks. Should one start to, its name is better than wrong words.
            other => (other.to_string(), String::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use os_core::{Actor, Command, UiNode};
    use serde_json::json;

    use super::*;
    use crate::effects::Request;
    use crate::runtime::test_app::TestDesk;
    use crate::spelling::Spelling;

    /// The question when the app in the window `one` sends `msg_type` by itself.
    fn asked(desk: &TestDesk, msg_type: &str) -> String {
        let command =
            Command::Send { window_id: None, msg_type: msg_type.into(), payload: json!({}) };
        let request = Request {
            actor: Actor::System,
            window_id: "one".into(),
            command,
            code_was_patched: false,
            step: None,
            ticket: None,
        };
        let question = Question {
            id: 1,
            request,
            also: Vec::new(),
            is_joined: false,
            before: Vec::new(),
            diff: Vec::new(),
            foreign: Vec::new(),
            asks_only_for_foreign: false,
            is_private: false,
            outside: String::new(),
        };
        let chosen = Chosen {
            spelling: &Spelling::default(),
            shortcuts: &desk.os.shortcuts(),
            settings: &desk.os.settings,
            display: &desk.os.display,
            circle: &desk.os.circle,
            skills: &desk.os.skill_shelf,
            spaces: &[],
        };
        let os = &desk.os;
        let view = question.view(true, &os.windows, &os.schedule, &chosen, &os.links, "");
        let UiNode::Permission { action, .. } = view else { panic!("not a question") };
        action
    }

    #[test]
    fn each_message_that_asks_says_what_it_does() {
        let mut desk = TestDesk::new();
        desk.open("one");
        for (msg_type, expected) in [
            ("os.pin", "The app Test wants to change the icons on the desktop"),
            ("os.reset_icons", "The app Test wants to change the icons on the desktop"),
            ("os.new_space", "The app Test wants to change your workspaces"),
            ("os.go_space", "The app Test wants to change your workspaces"),
            ("os.keep_changes", "The app Test wants to keep the changes to an app"),
            ("os.remove_changes", "The app Test wants to remove the changes to an app"),
            ("os.undo_run", "The app Test wants to undo what an agent did"),
            ("os.travel", "The app Test wants to go to another moment in the history"),
            ("os.look_for_updates", "The app Test wants to look for a new version of an app"),
        ] {
            assert_eq!(asked(&desk, msg_type), expected, "{msg_type}");
        }
    }
}

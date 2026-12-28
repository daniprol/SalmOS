//! A question in words for the person who answers it: who wants what, what they have read, and what
//! exactly would happen.

use os_core::page::FieldValue;
use os_core::{
    Actor, ChatAction, Circle, Command, Display, MarketAction, PageAction, Settings, Shortcuts,
    Source, UiNode, fill, to_translate, tr, tr_with,
};

use super::mail::mail_question;
use super::{Question, capitalized};
use crate::desktop::Windows;
use crate::effects::{command_name, confine, few_of, names_of, site_in};
use crate::harness::agent;
use crate::permissions::HINT_NAME;
use crate::runtime::schedule::{Schedule, changes_schedule};
use crate::runtime::shortcuts::KeyChange;
use crate::runtime::sizes::SizeChange;
use crate::services::{Links, arguments_in_words};
use crate::spelling::{Spelling, dictionary_question};

/// How many things that the agent has read are in a question by name.
const MAX_NAMED: usize = 12;
const PRIVATE: &str =
    to_translate("Its name looks private. The company of your model could see what is in it.");

/// What the person has chosen until now. Some questions are about changing it.
pub(super) struct Chosen<'a> {
    pub shortcuts: &'a Shortcuts,
    pub settings: &'a Settings,
    pub display: &'a Display,
    pub circle: &'a Circle,
    pub spelling: &'a Spelling,
}

impl Question {
    /// The question as it appears on the screen.
    /// `confines` tells whether this computer can confine commands.
    pub(super) fn view(
        &self,
        confines: bool,
        windows: &Windows,
        schedule: &Schedule,
        chosen: &Chosen,
        links: &Links,
        lasting: &str,
    ) -> UiNode {
        if let Command::AnswerPerson { talk, text, sources } = &self.request.command {
            return self.answer_view(chosen.circle, talk, text, sources);
        }
        let (what, detail) = self.what_and_detail(windows, schedule, chosen, links);
        let actor = self.request.acting_as();
        let action = self.sentence(&what, windows);
        let (id, actor, diff) = (self.id.to_string(), actor.to_string(), self.diff.clone());
        let run = self.request.run().unwrap_or_default().into();
        let read = self.what_was_read();
        let trust = match self.foreign.as_slice() {
            _ if !self.can_be_trusted() => String::new(),
            [source] => tr_with("Allow, and trust {source} here", &[("source", &source)]),
            _ => tr("Allow, and trust all of these here").into(),
        };
        let mut because = match self.foreign.is_empty() {
            true => String::new(),
            false if self.asks_only_for_foreign => {
                tr_with("It has read {read}, so it asks first.", &[("read", &read)])
            }
            false => tr_with("It has read {read}.", &[("read", &read)]),
        };
        if let Command::RunShell { network, .. } = &self.request.command {
            because = format!("{because} {}", confine::in_words(confines, *network)).trim().into();
        }
        if self.is_for_good(links) {
            because = format!("{because} {}", tr("Undo can't take this back.")).trim().into();
        }
        // A yes to everything from there is more than one to this file.
        let lasting = if trust.is_empty() { lasting.into() } else { String::new() };
        UiNode::Permission {
            id,
            actor,
            run,
            action,
            because,
            detail,
            words: None,
            lasting,
            trust,
            diff,
        }
    }

    /// The whole question. `what` goes after `wants to`.
    pub(super) fn sentence(&self, what: &str, windows: &Windows) -> String {
        match self.who(&self.request.acting_as(), windows) {
            Some(who) => tr_with("{who} wants to {what}", &[("who", &who), ("what", &what)]),
            None => tr_with("{what}?", &[("what", &capitalized(what))]),
        }
    }

    /// Whether it changes or sends something at an outside service, or says something to others.
    fn is_for_good(&self, links: &Links) -> bool {
        match &self.request.command {
            Command::UseService { tool, .. } => {
                links.words(tool).is_some_and(|(_, only_reads)| !only_reads)
            }
            Command::Chat { action } => matches!(action, ChatAction::Say { .. }),
            Command::AskPeople { .. } => true,
            Command::EmptyBin { .. } => true,
            _ => false,
        }
    }

    /// Only an agent has a conversation to trust something in, and the person has to see all of it.
    pub(super) fn can_be_trusted(&self) -> bool {
        self.asks_only_for_foreign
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
            names.push(tr_with("{more} other things that are not from you", &[("more", &more)]));
        }
        let last = names.pop().unwrap_or_default();
        if names.is_empty() {
            last
        } else {
            tr_with("{names} and {last}", &[("names", &names.join(", ")), ("last", &last)])
        }
    }

    /// Who asks, in words. `None` for the person who reads the question.
    fn who(&self, actor: &Actor, windows: &Windows) -> Option<String> {
        let window_id = &self.request.window_id;
        Some(match actor {
            Actor::Human => return None,
            // An app went on by itself when it got a result.
            Actor::System => tr_with("The app {title}", &[("title", &title(windows, window_id))]),
            Actor::Device(name) => tr_with("You at {computer}", &[("computer", name)]),
            Actor::Remote(name) => tr_with("{name} (remote)", &[("name", name)]),
            Actor::Agent(_) if *actor == agent() => tr("The agent").into(),
            Actor::Agent(name) if name == HINT_NAME => {
                tr("The suggestion that you accepted").into()
            }
            // A window's own code, see `Request::acting_as`.
            Actor::Agent(name) => match windows.get(name) {
                Some(window) if window.source.is_some() => {
                    tr_with("The app {title}", &[("title", &title(windows, name))])
                }
                Some(_) => tr_with(
                    "Code changed by the agent in {title}",
                    &[("title", &title(windows, name))],
                ),
                None => tr_with("The agent {name}", &[("name", &name)]),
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
            Some((what, true)) => (tr_with("read from {what}", &[("what", &what)]), arguments),
            Some((what, false)) => (tr_with("use {what}", &[("what", &what)]), arguments),
            None => (id.clone(), arguments),
        }
    }

    /// What would happen, to go after `wants to`, and more about it.
    fn what_and_detail(
        &self,
        windows: &Windows,
        schedule: &Schedule,
        chosen: &Chosen,
        links: &Links,
    ) -> (String, String) {
        match &self.request.command {
            Command::DeletePath { .. } if !self.also.is_empty() => {
                let names: Vec<&str> = self
                    .requests()
                    .filter_map(|request| match &request.command {
                        Command::DeletePath { path } => Some(path.as_str()),
                        _ => None,
                    })
                    .collect();
                let what = tr_with("delete {count} items", &[("count", &names.len())]);
                let where_to = tr("They go to the bin. Undo brings them back.");
                // Whoever else asks could hide something behind `and 3 more`.
                let is_own = self.request.acting_as().is_owner();
                let names = if is_own { few_of(&names) } else { names.join("\n") };
                (what, format!("{names}\n{where_to}"))
            }
            Command::MakeFolder { path } => (
                tr_with("make the folder {path}", &[("path", path)]),
                tr("Undo takes it away again.").into(),
            ),
            Command::CopyPath { path, new_path } => (
                tr_with("copy {path} to {new_path}", &[("path", path), ("new_path", new_path)]),
                tr("Undo takes it away again.").into(),
            ),
            Command::ExportDocument { path, new_path } => (
                tr_with("save {path} as {new_path}", &[("path", path), ("new_path", new_path)]),
                tr("Undo takes it away again.").into(),
            ),
            Command::InsertPicture { path, picture } => (
                tr_with("put {picture} into {path}", &[("picture", picture), ("path", path)]),
                tr("Undo brings the old version back.").into(),
            ),
            Command::RestorePath { item } => {
                let what = names_of(std::slice::from_ref(item)).concat();
                (tr_with("put {path} back from the bin", &[("path", &what)]), String::new())
            }
            Command::EmptyBin { items } => {
                let what = match &names_of(items)[..] {
                    [name] => tr_with("delete {path} for good", &[("path", name)]),
                    _ => tr_with("delete {count} items for good", &[("count", &items.len())]),
                };
                (what, if items.len() > 1 { few_of(&names_of(items)) } else { String::new() })
            }
            Command::DeletePath { path } => (
                tr_with("delete {path}", &[("path", path)]),
                tr("It goes to the bin. Undo brings it back.").into(),
            ),
            Command::WriteFile { .. } if !self.also.is_empty() => {
                let is_new = self.before.iter().any(Option::is_none);
                let count = self.also.len() + 1;
                let what = match is_new {
                    true => tr_with("write {count} files", &[("count", &count)]),
                    false => tr_with("overwrite {count} files", &[("count", &count)]),
                };
                (what, tr("Undo brings the old versions back.").into())
            }
            Command::WriteFile { path, .. } if self.before == [None] => (
                tr_with("make the file {path}", &[("path", &path)]),
                tr("Undo takes it away again.").into(),
            ),
            Command::WriteFile { path, .. } => (
                tr_with("overwrite {path}", &[("path", path)]),
                tr("Undo brings the old version back.").into(),
            ),
            Command::EditDocument { path, .. } => (
                tr_with("change {path}", &[("path", path)]),
                tr("Undo brings the old version back.").into(),
            ),
            Command::RenamePath { path, new_path } => (
                tr_with("rename {path} to {new_path}", &[("path", &path), ("new_path", &new_path)]),
                tr("Undo brings the old name back.").into(),
            ),
            // Only for what looks private.
            Command::ReadFile { path, .. }
            | Command::OpenDocument { path }
            | Command::CloseDocument { path }
            | Command::OpenPath { path, .. }
            | Command::FindInDocument { path, .. }
            | Command::ReadCells { path, .. }
            | Command::OutlineDocument { path }
            | Command::OpenPicture { path, .. } => {
                (tr_with("read {path}", &[("path", path)]), tr(PRIVATE).into())
            }
            Command::Compute { files, .. } => {
                (tr_with("read {path}", &[("path", &files.join(", "))]), tr(PRIVATE).into())
            }
            Command::ListDir { path } => {
                (tr_with("look into the folder {path}", &[("path", &path)]), tr(PRIVATE).into())
            }
            Command::FindFiles { path, .. } => {
                (tr_with("search in {path}", &[("path", &path)]), tr(PRIVATE).into())
            }
            Command::RunShell { command, .. } => {
                (tr("run a shell command").into(), command.clone())
            }
            Command::Browse { action, .. } => web_question(action),
            Command::Mail { action } => mail_question(action, self.is_private),
            // Nobody can ask for the other two.
            Command::Market { action } => match action {
                MarketAction::Find { search } => {
                    (tr("look for apps in Agora").into(), search.words.clone())
                }
                MarketAction::Publish { repo } | MarketAction::Got { repo } => {
                    (tr("publish an app").into(), repo.clone())
                }
            },
            Command::Fetch { address } => {
                let site = site_in(&self.request.command).unwrap_or_default();
                (tr_with("get data from {site}", &[("site", &site)]), address.clone())
            }
            command @ Command::Dictionary { .. } => dictionary_question(command, chosen.spelling),
            Command::ReadUpdate { app } => {
                (tr("look for a new version of an app").into(), app.clone())
            }
            Command::ReadPackage { address } => {
                (tr("read something on the web").into(), address.clone())
            }
            Command::UseService { .. } => self.tool_in_words(links),
            Command::Chat { action } => chat_question(action),
            Command::AskPeople { people, question } => {
                (tr_with("ask {names}", &[("names", &people.join(", "))]), question.clone())
            }
            Command::Send { window_id, msg_type, payload } => match msg_type.as_str() {
                "os.close" => {
                    let id = window_id.as_ref().unwrap_or(&self.request.window_id);
                    let what = tr_with("close {title}", &[("title", &title(windows, id))]);
                    (what, tr("Undo opens it again, with everything in it.").into())
                }
                name if changes_schedule(name) => schedule.in_words(name, payload),
                "os.undo" => (tr("undo the last change").into(), String::new()),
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
                "os.save_app" => (tr("save an app in the drawer").into(), String::new()),
                "os.import_app" | "os.try_app" => {
                    let name = payload["package"]["name"].as_str().unwrap_or_default();
                    (tr("put an app in the drawer").into(), name.into())
                }
                "os.tag_app" | "os.limit_app" | "os.update_app" | "os.skip_update"
                | "os.export_app" | "os.remove_app" => {
                    let what = match msg_type.as_str() {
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
                "os.redo" => (tr("redo what was undone").into(), String::new()),
                _ => (tr("go to another moment in the history").into(), String::new()),
            },
            other => (command_name(other), String::new()),
        }
    }
}

/// The whole text that others would read, as they would read it.
fn chat_question(action: &ChatAction) -> (String, String) {
    match action {
        ChatAction::Say { network, to, words, .. } => (
            tr_with("write to {to} on {network}", &[("to", &to), ("network", &network)]),
            words.clone(),
        ),
        ChatAction::Connect { network } => (
            tr_with("connect to {network}", &[("network", &network.name)]),
            format!("{}:{}", network.host, network.port),
        ),
        ChatAction::Leave { network, .. } => {
            (tr_with("disconnect from {network}", &[("network", &network)]), String::new())
        }
        ChatAction::Do { network, line } => {
            (tr_with("send a command to {network}", &[("network", &network)]), line.clone())
        }
    }
}

/// What would be sent to a website. The words of the page are in quotes, and only in the detail.
fn web_question(action: &PageAction) -> (String, String) {
    match action {
        PageAction::Open { url } => (tr("open a web page").into(), url.clone()),
        PageAction::Fill { site, fields, button, enter, .. } => {
            let filled = fields.iter().map(|field| {
                let value = match &field.value {
                    FieldValue::Text(text) | FieldValue::Chosen(text) => text.as_str(),
                    FieldValue::Checked(true) => tr("on"),
                    FieldValue::Checked(false) => tr("off"),
                };
                format!("{:?}: {value:?}", field.label)
            });
            let pressed = button.iter().map(|button| {
                tr_with("Press {button}", &[("button", &format!("{:?}", button.label))])
            });
            let entered = enter.iter().map(|_| tr("Press Enter").to_string());
            let detail: Vec<String> = filled.chain(pressed).chain(entered).collect();
            let what = match fields.is_empty() {
                true => tr_with("press a button on {site}", &[("site", site)]),
                false => tr_with("fill in a form on {site}", &[("site", site)]),
            };
            (what, detail.join("\n"))
        }
        PageAction::UseTool { site, name, input, .. } => (
            tr_with("use a function of {site}", &[("site", &site)]),
            tr_with("{name} with {input}", &[("name", &format!("{name:?}")), ("input", &input)]),
        ),
        _ => (tr("look at a web page").into(), String::new()),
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
                asks_only_for_foreign: true,
                is_private: false,
            };
            let view = question.view(
                true,
                &desk.os.windows,
                &desk.os.schedule,
                &Chosen {
                    spelling: &Spelling::default(),
                    shortcuts: &desk.os.shortcuts(),
                    settings: &desk.os.settings,
                    display: &desk.os.display,
                    circle: &desk.os.circle,
                },
                &desk.os.links,
                "",
            );
            let UiNode::Permission { action, .. } = view else { panic!("not a question") };
            assert_eq!(action, expected);
        }
    }
}

//! A question in words for the person who answers it: who wants what, what they have read, and what
//! exactly would happen.

use os_core::page::FieldValue;
use os_core::{
    Actor, ChatAction, Circle, Command, Display, MarketAction, PageAction, Said, Settings,
    Shortcuts, Space, UiNode, to_translate, tr, tr_with,
};

use super::mail::mail_question;
use super::{Question, capitalized};
use crate::desktop::Windows;
use crate::effects::{command_name, confine, few_of, names_of, site_in};
use crate::harness::agent;
use crate::permissions::HINT_NAME;
use crate::runtime::schedule::Schedule;
use crate::services::{Links, arguments_in_words};
use crate::skills::SkillShelf;
use crate::spelling::{Spelling, dictionary_question};

const PRIVATE: &str =
    to_translate("Its name looks private. The company of your model could see what is in it.");

/// What the person has chosen until now. Some questions are about changing it.
pub(super) struct Chosen<'a> {
    pub shortcuts: &'a Shortcuts,
    pub settings: &'a Settings,
    pub display: &'a Display,
    pub circle: &'a Circle,
    pub spelling: &'a Spelling,
    /// The skills that they added.
    pub skills: &'a SkillShelf,
    pub spaces: &'a [Space],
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
        if let Command::LetIn { name, window, space, .. } = &self.request.command {
            let space = chosen.spaces.iter().find(|it| Some(&it.id) == space.as_ref());
            let space = space.map(|it| it.name.as_str());
            return self.caller_view(name, window.as_deref(), space, windows);
        }
        let (what, detail) = self.what_and_detail(windows, schedule, chosen, links);
        let actor = self.request.acting_as();
        let action = self.sentence(&what, windows);
        let (id, actor, diff) = (self.id.to_string(), actor.to_string(), self.diff.clone());
        let run = self.request.run().unwrap_or_default().into();
        let trust = self.trust_words(chosen.skills);
        let mut because = self.because_of_foreign(chosen.skills);
        if let Command::RunShell { network, .. } = &self.request.command {
            because = format!("{because} {}", confine::in_words(confines, *network)).trim().into();
        }
        if let Command::LetProgram { .. } = &self.request.command {
            let words = tr("It is confined to a copy of your files, but it can use the network.");
            because = format!("{because} {words}").trim().into();
        }
        if let Command::UseService { tool, .. } = &self.request.command
            && let Some((service, tool)) = links.find(tool)
            && let Some(said) = tool.said.as_ref().filter(|_| !tool.only_reads)
        {
            because = format!("{because} {}", what_is_said(&service.name, said)).trim().into();
        } else if self.is_for_good(links) {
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
        let who = match &self.request.command {
            Command::LetProgram { name, .. } => Some(name.clone()),
            _ if !self.outside.is_empty() && self.request.acting_as() == agent() => {
                Some(self.outside.clone())
            }
            _ => self.who(&self.request.acting_as(), windows),
        };
        match who {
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
            Command::InsertPicture { path, picture, more } => (
                tr_with(
                    "put {picture} into {path}",
                    &[
                        (
                            "picture",
                            &[std::slice::from_ref(picture), &more[..]].concat().join(", "),
                        ),
                        ("path", path),
                    ],
                ),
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
            Command::WriteFile { .. } if self.files_to_write() > 1 => {
                let is_new = self.before.iter().any(Option::is_none);
                let count = self.files_to_write();
                let what = if is_new {
                    tr_with("write {count} files", &[("count", &count)])
                } else {
                    tr_with("overwrite {count} files", &[("count", &count)])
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
            Command::LetProgram { what, is_command: true, .. } => {
                (tr("run a shell command").into(), what.clone())
            }
            Command::LetProgram { what, .. } => (tr("take this step").into(), what.clone()),
            Command::Browse { action, .. } => web_question(action),
            Command::Mail { action } => mail_question(action, self.is_private),
            // Nobody can ask for the others.
            Command::Market { action } => match action {
                MarketAction::Find { search } => {
                    (tr("look for apps in Agora").into(), search.words.clone())
                }
                MarketAction::Publish { repo, .. } | MarketAction::Got { repo } => {
                    (tr("publish an app").into(), repo.clone())
                }
                MarketAction::Check { wish } => {
                    (tr("mark an app as checked").into(), wish.repo.clone())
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
            Command::Send { window_id, msg_type, payload } => self.desktop_question(
                window_id.as_deref(),
                msg_type,
                payload,
                windows,
                schedule,
                chosen,
            ),
            other => (command_name(other), String::new()),
        }
    }
}

/// SalmOS knows nothing itself about a tool of an added server, so it says whose word counts.
fn what_is_said(service: &str, said: &Said) -> String {
    let service = [("service", &service as &dyn std::fmt::Display)];
    if said.only_reads {
        tr_with("{service} says that this only reads. SalmOS can't check that.", &service)
    } else {
        tr_with("This can change something at {service}, and Undo can't take it back.", &service)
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
            let what = if fields.is_empty() {
                tr_with("press a button on {site}", &[("site", site)])
            } else {
                tr_with("fill in a form on {site}", &[("site", site)])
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
pub(super) fn title(windows: &Windows, id: &str) -> String {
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
                is_joined: false,
                before,
                diff,
                foreign: Vec::new(),
                asks_only_for_foreign: true,
                is_private: false,
                outside: String::new(),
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
                    skills: &desk.os.skill_shelf,
                    spaces: &[],
                },
                &desk.os.links,
                "",
            );
            let UiNode::Permission { action, .. } = view else { panic!("not a question") };
            assert_eq!(action, expected);
        }
    }
}

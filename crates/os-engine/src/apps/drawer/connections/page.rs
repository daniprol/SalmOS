//! The page of one connection: what it is, how it is now, and the one thing that the person can do next.

use os_core::{ButtonKind, IconName, ServiceInfo, SignIn, TextStyle, UiNode, tr, tr_with};

use super::COPY_ADDRESS;
use super::adding::back;
use super::shelf::link;
use super::stage::{Stage, about, host, icon, is_new_program, name, stage, whereabouts};
use super::values::{client_of, fields, has_values};
use crate::apps::drawer::Drawer;
use crate::apps::drawer::mine::{head, titled};
use crate::apps::widgets::{button, count, dim, noted_list, row, scroll, text};
use crate::question::visible;
use crate::services::is_on;

/// What the head of a page says.
pub struct Known<'a> {
    pub icon: IconName,
    pub name: &'a str,
    pub about: &'a str,
    /// Who published it, for one from the public list.
    pub by: Option<&'a str>,
}

impl Drawer {
    pub fn connection_page(&self, info: &ServiceInfo) -> UiNode {
        let stage = stage(info, &self.system);
        let mut buttons = self.buttons(info, stage);
        let state = fields(info, &self.system, self.model.connections.changes_values);
        let (name, place) = (name(info), self.place(info, stage));
        let added = info.service.added();
        let is_program = added.is_some_and(|added| added.is_program);
        // Whoever decides about a program sees its command first, and nothing else.
        let is_new = added.is_some_and(is_new_program);
        if !info.service.tools.is_empty() && !is_new {
            // The buttons are below, because the tools take half of the window.
            let mut lines = vec![dim(place)];
            if !about(info).is_empty() {
                lines.insert(0, text(about(info), TextStyle::Normal));
            }
            let first = vec![back(), head(icon(info), &name, lines)];
            let mut parts = if buttons.len() < 2 {
                vec![row([first, buttons].concat())]
            } else {
                vec![row(first), row(buttons)]
            };
            parts.extend(trouble(info, stage));
            parts.extend(state);
            return self.with_tools(info, parts);
        }
        let known = Known { icon: icon(info), name: &name, about: about(info), by: None };
        if stage == Stage::Works {
            buttons.insert(
                0,
                button(&format!("os.sign_in:{}", info.service.id), tr("Look again"), true),
            );
        }
        let mut parts = vec![known.head(&place, buttons)];
        parts.extend(trouble(info, stage));
        if let Some(added) = added.filter(|_| is_program) {
            let is_first = matches!(stage, Stage::NotStarted | Stage::NeedsValue);
            parts.push(program(&added.place, is_first));
        }
        parts.extend(state);
        match stage {
            Stage::Untried | Stage::SignIn if !is_program => {
                let host = added.map(|added| host(&added.place)).unwrap_or_default();
                parts.push(what_happens(&name, &host, stage == Stage::SignIn));
            }
            Stage::Works => parts.push(dim(tr("It works, but it has no tools."))),
            _ if is_program => {
                parts.push(dim(tr("SalmOS starts it again when your agent or an app needs it.")));
            }
            _ => {}
        }
        scroll("one", parts)
    }

    /// Below the name: where it is, or that it works.
    fn place(&self, info: &ServiceInfo, stage: Stage) -> String {
        let works = stage == Stage::Works;
        match info.service.added() {
            Some(added) if works && added.is_program => {
                tr("Works · a program on this computer").into()
            }
            Some(added) if works => tr_with("Works · {place}", &[("place", &host(&added.place))]),
            Some(added) => whereabouts(&added.place, added.is_program),
            None if works => tr("Works · SalmOS knows its tools").into(),
            None => tr("Not connected yet").into(),
        }
    }

    fn buttons(&self, info: &ServiceInfo, stage: Stage) -> Vec<UiNode> {
        let id = format!("os.sign_in:{}", info.service.id);
        let main = |label: &str| vec![UiNode::button(&id, label, ButtonKind::Primary)];
        if info.service.added().is_some_and(is_new_program)
            && matches!(stage, Stage::NotStarted | Stage::NeedsValue)
        {
            // Never the button that Enter presses: it is a program with all rights of the person.
            return vec![
                button("remove_connection", tr("Don't add it"), true),
                button(&id, tr("Start it"), stage == Stage::NotStarted),
            ];
        }
        let is_signed_in = match &info.service.sign_in {
            SignIn::Added(added) => added.is_signed_in,
            SignIn::Browser(_) => info.is_connected,
            SignIn::Key { .. } => false,
        };
        let mut buttons = match stage {
            Stage::SignIn => main(tr("Sign in")),
            Stage::Untried => main(tr("Connect")),
            Stage::Failed(_) if info.service.added().is_some_and(|added| added.is_program) => {
                main(tr("Start it again"))
            }
            Stage::Failed(_) => main(tr("Try again")),
            Stage::Works if is_signed_in => vec![button(&id, tr("Sign in again"), true)],
            _ => Vec::new(),
        };
        if has_values(info) && !matches!(stage, Stage::NeedsValue | Stage::Trying) {
            buttons.push(button("change_values", tr("Change the key"), true));
        }
        if client_of(info).is_some_and(|client| self.system.secrets.iter().any(|it| it == client)) {
            buttons.push(button("remove_client", tr("Remove your client"), true));
        }
        if info.service.added().is_some() || info.is_connected {
            buttons.push(UiNode::icon_button(
                "remove_connection",
                IconName::Trash,
                tr("Remove"),
                true,
            ));
        }
        buttons
    }

    pub fn connection_status(&self, info: &ServiceInfo) -> String {
        let is_on = |tool: &&os_core::ServiceTool| is_on(&self.system.settings, tool);
        match stage(info, &self.system) {
            Stage::NeedsValue | Stage::NeedsClient => {
                tr("It needs something from you before it can work").into()
            }
            Stage::SignIn | Stage::Untried => tr("It is not connected yet").into(),
            Stage::NotStarted => tr("Nothing is started before you say so").into(),
            Stage::Trying => tr("This page goes on by itself").into(),
            Stage::Failed(_) => tr("It doesn't work now").into(),
            Stage::Works => {
                let on = info.service.tools.iter().filter(is_on);
                let runs = on.clone().filter(|tool| tool.only_reads).count();
                let all = count(on.count(), tr("1 tool on"), tr("{count} tools on"));
                let runs = match runs {
                    0 => tr("all ask you first").to_string(),
                    runs => tr_with("{count} without asking", &[("count", &runs)]),
                };
                format!("{all}, {runs}")
            }
        }
    }
}

/// What went wrong, or what the person is waiting for.
fn trouble(info: &ServiceInfo, stage: Stage) -> Option<UiNode> {
    let group = |label: &str, children| Some(UiNode::Group { label: label.into(), children });
    match stage {
        Stage::Failed(why) => {
            group(tr("It doesn't work now"), vec![text(visible(why), TextStyle::Normal)])
        }
        Stage::Trying if info.service.added().is_some_and(|added| added.is_program) => {
            let words = tr("The first start can take a minute, when it has to be downloaded.");
            group(tr("It is starting…"), vec![text(words, TextStyle::Normal)])
        }
        Stage::Trying if matches!(info.service.sign_in, SignIn::Key { .. }) => {
            Some(dim(tr("Trying your key…")))
        }
        Stage::Trying => Some(match info.has_open_page {
            None => dim(tr("Connecting…")),
            Some(is_open) => waiting(&info.service.id, is_open),
        }),
        _ => None,
    }
}

/// The person signs in on a page in their web browser now, or no web browser could be opened for it.
fn waiting(id: &str, is_open: bool) -> UiNode {
    let normal = |words: &str| text(words, TextStyle::Normal);
    if !is_open {
        return UiNode::Group {
            label: tr("Open the page to sign in").into(),
            children: vec![
                normal(tr(
                    "SalmOS found no web browser to open. Copy the address, and open it in one on this computer.",
                )),
                row(vec![UiNode::button(
                    COPY_ADDRESS,
                    tr("Copy the address"),
                    ButtonKind::Primary,
                )]),
            ],
        };
    }
    let again = link(&format!("os.sign_in:{id}"), tr("Open it again").into(), TextStyle::Normal);
    let copy = link(COPY_ADDRESS, tr("Copy the address").into(), TextStyle::Normal);
    let gap = |words: &str| dim(format!(" {words} "));
    UiNode::Group {
        label: tr("Go on in your web browser").into(),
        children: vec![
            normal(tr("Sign in on the page that opened there. Come back when you are done.")),
            UiNode::Flow {
                children: vec![dim(tr("Nothing opened?").to_string() + " "), again, gap("·"), copy],
            },
        ],
    }
}

/// The whole command, and what it means to start it. `is_first` before the person has said yes to it.
pub fn program(command: &str, is_first: bool) -> UiNode {
    let words = tr(
        "It runs with all of your rights: it can read your files and use the internet. Start it only if you know \
         who made it.",
    );
    let label = if is_first { tr("This is what would run") } else { tr("This is what runs") };
    UiNode::Group {
        label: label.into(),
        children: vec![text(visible(command), TextStyle::Mono), text(words, TextStyle::Normal)],
    }
}

/// Two short lists for somebody who has never connected anything. `must_sign_in` when the server said so.
pub fn what_happens(name: &str, host: &str, must_sign_in: bool) -> UiNode {
    let when = if must_sign_in { host } else { tr("if it wants that") };
    let row = |icon, what: &str, note: &str| (icon, what.to_string(), note.to_string());
    let happens = noted_list([
        row(IconName::Globe, tr("Your web browser opens"), when),
        row(IconName::Person, tr("You sign in there"), tr("once")),
        row(IconName::Check, tr("SalmOS lists its tools"), tr("nothing runs yet")),
    ]);
    let stays = tr_with("stays at {name}", &[("name", &name)]);
    let to_know = noted_list([
        row(IconName::Lock, tr("Your password"), &stays),
        row(IconName::Agent, tr("Your agent"), tr("asks you first")),
        row(IconName::Chat, tr("What the agent reads"), tr("goes to your model")),
    ]);
    let children = vec![
        titled(
            tr("What happens"),
            vec![happens, dim(tr("This page goes on by itself when you are back."))],
        ),
        titled(
            tr("Good to know"),
            vec![to_know, dim(tr("You choose later what runs without asking."))],
        ),
    ];
    UiNode::Grid { cols: 2, least: None, gap: Some(24), children }
}

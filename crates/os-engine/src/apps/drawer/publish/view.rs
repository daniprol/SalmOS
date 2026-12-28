//! What the page Publish shows: the form, how others will see the app, and what is done.

use os_core::ui::{Stage, StepItem};
use os_core::{
    ButtonKind, Circle, IconName, Listing, Package, PackageKind, TextStyle, UiNode, tr, tr_with,
};

use super::super::agora::{TAGS, card};
use super::{Doing, Publish};
use crate::apps::app_words::abilities;
use crate::apps::people::github;
use crate::apps::widgets::{button, column, dim, input, row, scroll, spaced, split, text};

impl Publish {
    /// The button for the next step.
    fn next(&self, circle: &Circle) -> UiNode {
        let has_repo = self.address().is_some();
        let publish = tr_with("Publish {version}", &[("version", &self.version.trim())]);
        let (id, label, is_ready) = match (self.is_written, self.is_there) {
            (false, _) => ("publish_write", tr("Write its files"), self.is_complete()),
            (true, false) => ("publish_check", tr("Check the repository"), has_repo),
            (true, true) => ("publish_go", publish.as_str(), self.is_theirs(circle)),
        };
        action(id, label, is_ready && self.doing == Doing::Nothing, true)
    }

    /// Whether the repository belongs to the account on GitHub that the person showed. The server looks too.
    fn is_theirs(&self, circle: &Circle) -> bool {
        let address = self.address();
        let login = circle.github.as_ref();
        address.zip(login).is_some_and(|(it, login)| login.eq_ignore_ascii_case(it.owner()))
    }

    pub fn view(&self, circle: &Circle) -> UiNode {
        let back = UiNode::icon_button("back", IconName::Back, tr("Back"), true);
        let names = spaced(
            2,
            vec![
                text(tr_with("Publish {title}", &[("title", &self.title)]), TextStyle::Heading),
                dim(tr("In Agora, for everybody")),
            ],
        );
        scroll(
            "publish",
            vec![
                row(vec![back, names]),
                split(0.56, column(self.form(circle)), column(self.preview())),
            ],
        )
    }

    fn form(&self, circle: &Circle) -> Vec<UiNode> {
        let mut fields = if self.is_skill {
            vec![text(
                tr(
                    "Everybody can read all of it then, so there should be nothing private in it. What others see on its card is the description in its SKILL.md.",
                ),
                TextStyle::Normal,
            )]
        } else {
            self.about_it()
        };
        let can_ask = self.is_written && !self.is_there && self.folder().is_some();
        fields.extend([
            field(
                tr("Where the code is on GitHub"),
                input("publish_repo", &self.repo, tr("your-name/repository/folder")),
            ),
            row(vec![
                self.next(circle),
                action("publish_ask", tr("Let the agent put them there"), can_ask, false),
            ]),
        ]);
        fields.extend(self.problem.as_ref().map(|problem| text(problem, TextStyle::Error)));
        if self.is_gone {
            let is_theirs = self.is_theirs(circle);
            fields.push(row(vec![button("publish_go", tr("Take it out of Agora"), is_theirs)]));
        }
        match &circle.github {
            None => {
                let why = tr("Publishing needs it, so that everybody knows whose app it is.");
                fields.push(github::view(circle, why));
            }
            Some(login) if self.address().is_some() && !self.is_theirs(circle) => {
                let whose = tr("You are {login} on GitHub, so the repository has to be {login}/…");
                fields.push(text(whose.replace("{login}", login), TextStyle::Error));
            }
            Some(_) => {}
        }
        fields
    }

    /// What an app says in its manifest.
    fn about_it(&self) -> Vec<UiNode> {
        let mut news = input("publish_news", &self.news, tr("The first version."));
        if let UiNode::Input { rows, .. } = &mut news {
            *rows = 2;
        }
        let tags = TAGS.iter().map(|(name, _)| tr(name).to_string());
        vec![
            field(
                tr("One line about it"),
                input("publish_about", &self.about, tr("What it is good for")),
            ),
            row(vec![
                field(tr("Version"), input("publish_version", &self.version, "1.0")),
                field(
                    tr("Kind"),
                    UiNode::Select {
                        id: "publish_tag".into(),
                        options: tags.collect(),
                        selected_index: self.tag,
                    },
                ),
            ]),
            field(tr("What is new in this version"), news),
        ]
    }

    fn preview(&self) -> Vec<UiNode> {
        let package = Package {
            name: self.title.clone(),
            about: self.about.clone(),
            icon: self.icon,
            tags: if self.is_skill { Vec::new() } else { vec![TAGS[self.tag].1.into()] },
            kind: if self.is_skill { PackageKind::Skill } else { PackageKind::App },
            ..Package::default()
        };
        let repo = self.address().map(|it| it.to_string());
        let repo = repo.unwrap_or_else(|| tr("your-name/repository/folder").into());
        let listing = Listing { repo, package, ..Listing::default() };
        vec![
            dim(tr("How others will see it")),
            card(&listing),
            UiNode::Steps {
                id: "publish_steps".into(),
                items: self.steps(),
                selected_index: None,
                follow: false,
            },
        ]
    }

    fn steps(&self) -> Vec<StepItem> {
        let stage = |is_done: bool, works: bool| match (is_done, works) {
            (true, _) => Stage::Done,
            (_, true) => Stage::Working,
            _ => Stage::Waiting,
        };
        let is_done = self.doing == Doing::Done;
        let abilities = abilities(&self.may);
        let folder = self.place();
        let own = [
            (Stage::Done, tr_with("It can {abilities}", &[("abilities", &abilities)])),
            (Stage::Done, tr("None of your data is in it").into()),
        ];
        let own = own.into_iter().filter(|_| !self.is_skill);
        let steps = [
            (
                stage(self.is_written, false),
                tr_with("Its files are in {folder}", &[("folder", &folder)]),
            ),
            (
                stage(self.is_there, self.doing == Doing::Comparing),
                tr("The same files are in the repository").into(),
            ),
            (stage(is_done, self.doing == Doing::Publishing), tr("Everybody can find it").into()),
        ];
        own.chain(steps)
            .map(|(stage, label)| StepItem { stage, label, ..StepItem::default() })
            .collect()
    }

    pub fn status(&self) -> String {
        match self.doing {
            Doing::Done => tr("It is in Agora now").into(),
            _ if self.is_skill => {
                tr("To take it out again, remove its SKILL.md from the repository and check it")
                    .into()
            }
            _ => {
                tr("To take it out again, remove its salmos.json from the repository and check it")
                    .into()
            }
        }
    }
}

fn field(name: &str, field: UiNode) -> UiNode {
    spaced(4, vec![dim(name), field])
}

fn action(id: &str, label: &str, is_enabled: bool, is_primary: bool) -> UiNode {
    let kind = if is_primary { ButtonKind::Primary } else { ButtonKind::Normal };
    let mut button = UiNode::button(id, label, kind);
    if let UiNode::Button { disabled, .. } = &mut button {
        *disabled = !is_enabled;
    }
    button
}

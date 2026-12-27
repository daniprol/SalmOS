//! The page Publish: puts an app of the person into Discover. The code stays in their own repository on GitHub,
//! so the way there is: write its files, put them into the repository, compare, publish. One button
//! leads through it.
//!
//! Without the comparison, somebody would publish an older version and not notice it.

mod view;

use os_core::package::{MANIFEST, repo_of};
use os_core::{
    Actor, Command, IconName, MarketAction, May, Message, Package, PackedFile, SavedApp, tr_with,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::discover::TAGS;
use crate::apps::widgets::send;
use crate::drawer::package_folder;

/// Where the code of an app in Lua is, beside the manifest.
const CODE: &str = "app.lua";

#[derive(Default, Serialize)]
pub struct Publish {
    /// Its id in the drawer.
    pub app: String,
    title: String,
    #[serde(skip)]
    may: May,
    #[serde(skip)]
    icon: Option<IconName>,
    version: String,
    about: String,
    /// Which of [`TAGS`].
    tag: usize,
    repo: String,
    news: String,
    /// The code in the files that SalmOS wrote last.
    #[serde(skip)]
    code: Option<PackedFile>,
    is_written: bool,
    /// The repository has the same files.
    is_there: bool,
    /// The repository has no package. That is also how an author takes an app out.
    is_gone: bool,
    doing: Doing,
    problem: Option<String>,
}

#[derive(Default, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Doing {
    #[default]
    Nothing,
    Comparing,
    Publishing,
    Done,
}

impl Publish {
    pub fn new(app: &SavedApp) -> Self {
        let known = app.installed.as_ref();
        let tag = TAGS.iter().position(|(_, tag)| app.tags.iter().any(|it| it == tag));
        Publish {
            app: app.info.id.clone(),
            title: app.info.title.clone(),
            may: app.may.clone(),
            icon: Some(app.info.icon),
            version: known.map_or_else(|| "1.0".into(), |it| it.version.clone()),
            about: known.map(|it| it.about.clone()).unwrap_or_default(),
            tag: tag.unwrap_or_default(),
            ..Publish::default()
        }
    }

    /// Only the person publishes, and only the OS says what came of it.
    pub fn change(&mut self, msg: &Message) -> Vec<Command> {
        let is_wish = msg.msg_type.starts_with("publish_");
        let is_right = if is_wish { msg.actor.is_owner() } else { msg.actor == Actor::System };
        if !is_right {
            return Vec::new();
        }
        let value = || msg.text("value").unwrap_or_default().to_string();
        match msg.msg_type.as_str() {
            "publish_version" => self.version = value(),
            "publish_about" => self.about = value(),
            "publish_news" => self.news = value(),
            "publish_tag" => self.tag = msg.index("index").unwrap_or_default().min(TAGS.len() - 1),
            "publish_repo" => {
                (self.repo, self.is_there, self.is_gone) = (value(), false, false);
                self.doing = Doing::Nothing;
                return Vec::new();
            }
            "publish_write" if self.is_complete() => {
                (self.problem, self.code) = (None, None);
                return vec![send("os.export_app", self.package())];
            }
            "publish_ask" if self.is_written && self.repo().is_some() => {
                return vec![self.ask_agent()];
            }
            "publish_check" if self.code.is_some() => {
                let Some(address) = self.repo() else { return Vec::new() };
                (self.doing, self.problem, self.is_gone) = (Doing::Comparing, None, false);
                return vec![Command::ReadPackage { address }];
            }
            // Without a package in the repository, the same request takes the app out.
            "publish_go" if self.is_there || self.is_gone => {
                let Some(repo) = self.repo() else { return Vec::new() };
                (self.doing, self.problem, self.is_gone) = (Doing::Publishing, None, false);
                return vec![Command::Market { action: MarketAction::Publish { repo } }];
            }
            // The last one that is written.
            "file_written" if msg.text("path") == Some(&self.file(MANIFEST)) => {
                (self.is_written, self.doing) = (true, Doing::Nothing);
                return vec![Command::ReadFile { path: self.file(MANIFEST), lines: None }];
            }
            "file_read" if msg.text("path") == Some(&self.file(MANIFEST)) => {
                // A program is in the manifest itself, because only text can be a file of its own.
                let package = msg.text("content").and_then(|text| Package::read(text).ok());
                self.code = package.and_then(|package| package.files.get(&package.entry).cloned());
                if self.code.is_none() {
                    return vec![Command::ReadFile { path: self.file(CODE), lines: None }];
                }
            }
            "file_read" if msg.text("path") == Some(&self.file(CODE)) => {
                self.code = msg.text("content").map(|text| PackedFile::Text(text.into()));
            }
            "package_read" if self.doing == Doing::Comparing => self.compare(&msg.payload),
            "app_published" if self.doing == Doing::Publishing => {
                self.problem = msg.text("problem").map(String::from);
                self.doing = if self.problem.is_some() { Doing::Nothing } else { Doing::Done };
            }
            "effect_failed" => {
                self.is_gone = self.doing == Doing::Comparing;
                (self.doing, self.problem) = (Doing::Nothing, msg.text("error").map(String::from));
                // The page says it itself.
                return vec![send("os.dismiss_error", json!({}))];
            }
            _ => {}
        }
        if msg.msg_type.starts_with("publish_") {
            // The files say something else now.
            (self.is_written, self.is_there, self.doing) = (false, false, Doing::Nothing);
        }
        Vec::new()
    }

    fn compare(&mut self, answer: &Value) {
        let package: Package =
            serde_json::from_value(answer["package"].clone()).unwrap_or_default();
        let text = |file: &PackedFile| match file {
            // Git may change the end of a line on Windows.
            PackedFile::Text(text) => PackedFile::Text(text.trim().replace("\r\n", "\n")),
            program => program.clone(),
        };
        let is_same = package.files.get(&package.entry).map(text) == self.code.as_ref().map(text);
        (self.doing, self.is_there) =
            (Doing::Nothing, is_same && package.version == self.version.trim());
        if !self.is_there {
            let known: [(&str, &dyn std::fmt::Display); 2] =
                [("repo", &self.repo), ("folder", &package_folder(&self.app))];
            self.problem = Some(tr_with(
                "{repo} has something else than {folder}. Put the new files there first",
                &known,
            ));
        }
    }

    fn package(&self) -> Value {
        json!({
            "app": self.app, "as_folder": true, "version": self.version.trim(), "about": self.about.trim(),
            "news": self.news.trim(), "tag": TAGS[self.tag].1,
        })
    }

    fn ask_agent(&self) -> Command {
        let known: [(&str, &dyn std::fmt::Display); 2] =
            [("repo", &self.repo), ("folder", &package_folder(&self.app))];
        Command::AskAgent {
            prompt: tr_with(
                "Put the files of the folder {folder} into my public GitHub repository {repo}, at its top. Use git, \
                 and make the repository if it isn't there. Say what I have to do when you can't sign in",
                &known,
            ),
            input: None,
        }
    }

    fn file(&self, name: &str) -> String {
        format!("{}/{name}", package_folder(&self.app))
    }

    fn repo(&self) -> Option<String> {
        repo_of(&self.repo)
    }

    fn is_complete(&self) -> bool {
        !self.about.trim().is_empty() && !self.version.trim().is_empty()
    }
}

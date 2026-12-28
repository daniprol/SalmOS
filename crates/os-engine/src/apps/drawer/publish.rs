//! The page Publish: puts an app of the person into Agora. The code stays in their own repository on GitHub,
//! at its top or in a folder. So the way there is: write its files, put them into the repository,
//! compare, publish. One button leads through it. A skill goes the same way, but says everything about itself in
//! its `SKILL.md`, so the page asks for less.
//!
//! Without the comparison, somebody would publish an older version and not notice it.

mod view;

use std::collections::BTreeMap;

use os_core::package::{Address, MANIFEST};
use os_core::skill::SKILL_FILE;
use os_core::{
    Actor, Command, IconName, MarketAction, May, Message, Package, PackageSource, PackedFile,
    SavedApp, SavedSkill, tr_with,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::agora::TAGS;
use crate::apps::widgets::{dismiss_error, send};
use crate::drawer::package_folder;
use crate::skills::EXPORTS;

/// Where the code of an app in Lua is, beside the manifest.
const CODE: &str = "app.lua";

#[derive(Default, Serialize)]
pub struct Publish {
    /// Its id in the drawer.
    pub app: String,
    is_skill: bool,
    title: String,
    #[serde(skip)]
    may: May,
    #[serde(skip)]
    icon: Option<IconName>,
    version: String,
    about: String,
    /// Which of [`TAGS`].
    tag: usize,
    /// Its [`Address`], as the person writes it.
    repo: String,
    news: String,
    /// The code in the files that SalmOS wrote last.
    #[serde(skip)]
    code: Option<PackedFile>,
    /// All files of a skill, as they are here and in the repository.
    #[serde(skip)]
    files: [Option<Files>; 2],
    is_written: bool,
    /// The repository has the same files.
    is_there: bool,
    /// The repository has no package. That is also how an author takes an app out.
    is_gone: bool,
    doing: Doing,
    problem: Option<String>,
}

type Files = BTreeMap<String, PackedFile>;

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
            repo: match known.map(|it| &it.source) {
                Some(PackageSource::Repo { repo, .. }) => repo.clone(),
                _ => String::new(),
            },
            ..Publish::default()
        }
    }

    pub fn of_skill(skill: &SavedSkill) -> Self {
        Publish {
            app: skill.id.clone(),
            is_skill: true,
            title: skill.title.clone(),
            icon: Some(IconName::Skill),
            version: skill.head.version.clone(),
            about: skill.head.about.clone(),
            repo: match &skill.source {
                Some(PackageSource::Repo { repo, .. }) => repo.clone(),
                _ => String::new(),
            },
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
                if self.is_skill {
                    return vec![send("os.export_skill", json!({ "skill": self.app }))];
                }
                return vec![send("os.export_app", self.package())];
            }
            "publish_ask" if self.is_written => {
                return self.folder().map(|it| self.ask_agent(&it)).into_iter().collect();
            }
            "publish_check" if self.is_skill || self.code.is_some() => {
                let Some(address) = self.address() else { return Vec::new() };
                let address = address.to_string();
                (self.doing, self.problem, self.is_gone) = (Doing::Comparing, None, false);
                self.files = [None, None];
                let own = self.is_skill.then(|| Command::ReadFolder { path: self.place() });
                return own.into_iter().chain([Command::ReadPackage { address }]).collect();
            }
            // Without a package in the repository, the same request takes the app out.
            "publish_go" if self.is_there || self.is_gone => {
                let Some(address) = self.address() else { return Vec::new() };
                let repo = address.to_string();
                (self.doing, self.problem, self.is_gone) = (Doing::Publishing, None, false);
                let files = self.files[1].iter().flat_map(|files| files.keys().cloned()).collect();
                return vec![Command::Market { action: MarketAction::Publish { repo, files } }];
            }
            // The last one that is written.
            "file_written" if msg.text("path") == Some(&self.file(SKILL_FILE)) => {
                (self.is_written, self.doing) = (true, Doing::Nothing);
            }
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
            "package_read" if self.doing == Doing::Comparing && self.is_skill => {
                self.compare_skill(&msg.payload);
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
                return vec![dismiss_error()];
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
        let code = package.files.get(&package.entry).map(plain);
        let is_same = code == self.code.as_ref().map(plain);
        self.compared(is_same && package.version == self.version.trim(), answer);
    }

    /// All files of the skill count. The answers come one after the other: its folder here, and the repository.
    fn compare_skill(&mut self, answer: &Value) {
        let package: Package =
            serde_json::from_value(answer["package"].clone()).unwrap_or_default();
        let is_there = answer["address"] != json!(self.place());
        if is_there {
            // Without a number of its author, it is the beginning of a hash.
            self.version = package.version.clone();
            self.repo = answer["source"]["repo"].as_str().unwrap_or(&self.repo).into();
        }
        self.files[usize::from(is_there)] = Some(package.files);
        if let [Some(here), Some(there)] = &self.files {
            let all = |files: &Files| -> Files {
                files.iter().map(|(path, file)| (path.clone(), plain(file))).collect()
            };
            self.compared(all(here) == all(there), answer);
        }
    }

    fn compared(&mut self, is_same: bool, answer: &Value) {
        (self.doing, self.is_there) = (Doing::Nothing, is_same);
        if self.is_there {
            // The beginning of a commit is the whole one from here on, because the server only knows that.
            if let Some(repo) = answer["source"]["repo"].as_str() {
                self.repo = repo.into();
            }
        } else {
            let known: [(&str, &dyn std::fmt::Display); 2] =
                [("repo", &self.repo), ("folder", &self.place())];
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

    fn ask_agent(&self, address: &Address) -> Command {
        let folder = self.place();
        let known: [(&str, &dyn std::fmt::Display); 3] =
            [("repo", &address.repo), ("folder", &folder), ("place", &address.path)];
        let mut prompt = if address.path.is_empty() {
            tr_with(
                "Put the files of the folder {folder} into my public GitHub repository {repo}, at its top. Use git, \
                 and make the repository if it isn't there. Say what I have to do when you can't sign in",
                &known,
            )
        } else {
            tr_with(
                "Put the files of the folder {folder} into my public GitHub repository {repo}, in its folder {place}. \
                 Use git, make the repository if it isn't there, and leave everything else in it as it is. Say what I \
                 have to do when you can't sign in",
                &known,
            )
        };
        if !address.version.is_empty() {
            prompt += ". ";
            prompt += &tr_with(
                "They belong to the branch or tag {version}",
                &[("version", &address.version)],
            );
        }
        Command::AskAgent { prompt, input: None }
    }

    fn file(&self, name: &str) -> String {
        format!("{}/{name}", self.place())
    }

    /// The folder with its files in the workspace.
    fn place(&self) -> String {
        if self.is_skill { format!("{EXPORTS}/{}", self.app) } else { package_folder(&self.app) }
    }

    fn address(&self) -> Option<Address> {
        Address::read(&self.repo)
    }

    /// Where the agent can put the files: not into one file, and not into a commit that is there already.
    fn folder(&self) -> Option<Address> {
        self.address().filter(|it| !it.is_file() && !it.has_whole_commit())
    }

    fn is_complete(&self) -> bool {
        self.is_skill || !self.about.trim().is_empty() && !self.version.trim().is_empty()
    }
}

/// Git may change the end of a line on Windows.
fn plain(file: &PackedFile) -> PackedFile {
    match file {
        PackedFile::Text(text) => PackedFile::Text(text.trim().replace("\r\n", "\n")),
        program => program.clone(),
    }
}

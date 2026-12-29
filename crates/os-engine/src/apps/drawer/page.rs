//! The page of an app or a theme from somebody else. It is the question before the person gets it, so it
//! says all of what it may do, and where.

use os_core::{ButtonKind, IconName, PackageSource, SavedApp, TextStyle, UiNode, tr, tr_with};

use super::Drawer;
use super::importing::{About, Candidate, Chosen, Importing};
use super::looked::what_it_may_do;
use super::mine::{head, names_of, titled};
use crate::apps::app_words::{permissions, version_in};
use crate::apps::widgets::{
    button, dim, icon_list, row, scroll, shorten, spaced, split, table, text,
};
use crate::question::visible;

/// How long the title and the version of a stranger's app can be here.
const MAX_TITLE: usize = 60;
pub const MAX_VERSION: usize = 20;

impl Importing {
    pub fn view(&self, drawer: &Drawer) -> UiNode {
        if let Some(app) = &self.app {
            return app.view(self, drawer);
        }
        match &self.chosen {
            Some(Chosen::Link(address)) => {
                dim(tr_with("Looking at {address}…", &[("address", &visible(address))]))
            }
            _ => {
                let files = self.files.iter().flatten();
                let files = files.map(|path| (IconName::File, path.clone()));
                let list = icon_list("file", files, None);
                split(0.46, list, dim(tr("Choose a file, and see what it is")))
            }
        }
    }

    pub fn status(&self, drawer: &Drawer) -> &'static str {
        match self.about() {
            Some(About::App(..)) => {
                let is_same = |old| self.app.as_ref().is_some_and(|app| app.is_same_as(old));
                if drawer.replaced().is_some_and(is_same) {
                    return tr("You have this app");
                }
                return tr(
                    "Try it first opens it with practice files. Nothing is kept until you get it",
                );
            }
            Some(About::Skill(_)) => {
                return tr("You read a skill before you get it. It gives the agent no new rights");
            }
            Some(About::Theme(..)) => {
                return tr("You can remove it in Settings, on the page Appearance");
            }
            Some(About::Space { .. }) => return tr("Nothing of yours changes when you open it"),
            None => {}
        }
        match self.files.as_ref().map(Vec::len) {
            None if self.from_files => tr("Looking for apps, skills and themes…"),
            Some(0) => {
                tr("There is no app, skill or theme in your SalmOS folder. You can copy one there")
            }
            _ => tr("Nothing is kept before you get it"),
        }
    }
}

impl Candidate {
    fn view(&self, page: &Importing, drawer: &Drawer) -> UiNode {
        if let Ok(About::Skill(head)) = &self.about {
            return self.skill_view(head, page, drawer);
        }
        // The app that this one takes the place of.
        let old = drawer.replaced();
        let is_here = old.is_some_and(|old| self.is_same_as(old));
        let mut parts = vec![self.head(&names_of(&page.foreign), is_here, drawer)];
        match &self.about {
            Ok(About::App(_, may)) => {
                let old = old.filter(|_| !is_here).and_then(|it| it.installed.as_ref());
                parts.extend(old.map(|old| {
                    let number = shorten(&visible(&old.version), MAX_VERSION);
                    dim(tr_with(
                        "It takes the place of version {number}, which you have. Your data stay.",
                        &[("number", &number)],
                    ))
                }));
                parts.extend(self.about_version().map(dim));
                if self.package.data.is_some() {
                    parts.push(dim(tr("It comes with data that somebody put into it.")));
                }
                let (subject, version) = (self.into(), &self.package.version);
                parts.extend(drawer.findings(&subject));
                let check = drawer.check_link(self);
                let looked = drawer.who_looked(version, Some(&self.source), &subject, check);
                let children = vec![what_it_may_do(may, &drawer.system.services), looked];
                parts.push(UiNode::Grid { cols: 2, least: None, gap: Some(24), children });
                parts.extend(drawer.agent_says(&subject));
            }
            Ok(About::Theme(id, _)) => parts.extend([
                UiNode::Preview {
                    id: "preview".into(),
                    theme: id.clone(),
                    label: String::new(),
                    selected: false,
                },
                dim(tr("A theme is only colors and sizes. It can do nothing else.")),
            ]),
            Ok(About::Space { windows, files, may }) => {
                let titles = windows.iter().map(|title| (IconName::Apps, visible(title)));
                parts.push(titled(tr("What is in it"), vec![icon_list("", titles, None)]));
                parts.push(dim(tr_with("files: {count}", &[("count", files)])));
                if let Some(may) = may {
                    let lines = permissions(may, &drawer.system.services);
                    let icons = lines.iter().map(|line| line.icon).collect();
                    let rows = lines.into_iter().map(|line| vec![line.what, line.limit]).collect();
                    let names = [tr("What its apps may do"), tr("Where")];
                    parts.push(table("may", &names, rows, icons, None));
                }
                parts.push(dim(tr(
                    "You get a workspace of your own, with a folder for its files. Its apps can only use that folder.",
                )));
            }
            // It has a page of its own.
            Ok(About::Skill(_)) => {}
            Err(problem) => parts.push(text(visible(problem), TextStyle::Error)),
        }
        if !self.code.is_empty() || self.is_compiled {
            parts.push(UiNode::Separator);
            parts.push(self.about_code());
        }
        if page.shows_code {
            parts.push(text(visible(&self.code), TextStyle::Mono));
        }
        scroll("app", parts)
    }

    /// What the person can do with it. The most important one comes last, at the end of the row. An app
    /// in which the agent found something has none: nobody should get it without reading that.
    fn buttons(&self, is_here: bool, drawer: &Drawer) -> Vec<UiNode> {
        let primary = |id: &str, label: &str| UiNode::button(id, label, ButtonKind::Primary);
        match &self.about {
            Ok(About::App(..)) if is_here => {
                vec![button("get", tr("Get it again"), true), primary("open", tr("Open"))]
            }
            Ok(About::App(..)) => {
                let is_odd = drawer.findings(&self.into()).is_some();
                let kind = if is_odd { ButtonKind::Normal } else { ButtonKind::Primary };
                let get = UiNode::button("get", tr("Get it"), kind);
                vec![button("try", tr("Try it first"), true), get]
            }
            Ok(About::Theme(..)) => vec![primary("get", tr("Add and use"))],
            Ok(About::Space { .. }) => vec![primary("get", tr("Open"))],
            Ok(About::Skill(_)) | Err(_) => Vec::new(),
        }
    }

    /// Whether the person has exactly this, from the same place.
    pub fn is_same_as(&self, old: &SavedApp) -> bool {
        let Some(installed) = &old.installed else { return false };
        let (is_same_place, has_same_files) = match (&installed.source, &self.source) {
            (
                PackageSource::Repo { repo, fingerprint, .. },
                PackageSource::Repo { repo: new, fingerprint: files, .. },
            ) => (repo == new, !files.is_empty() && fingerprint == files),
            (old, new) => (old == new, false),
        };
        let has_same_code = !self.code_id.is_empty() && old.code == self.code_id;
        is_same_place
            && installed.version == self.package.version
            && (has_same_files || has_same_code)
    }

    /// What somebody has to know who gets a branch, a tag or a commit.
    fn about_version(&self) -> Option<String> {
        // A plain file never has updates.
        let version = version_in(&self.source).filter(|_| self.package.has_manifest())?;
        Some(match self.source.address() {
            None => tr_with(
                "It stays at {version} and gets no updates. For those, write its address without the @",
                &[("version", &version)],
            ),
            Some(_) => {
                tr_with("Its updates come from the branch {branch}", &[("branch", &version)])
            }
        })
    }

    /// What it is and where it is from, with the buttons at the right end.
    fn head(&self, from: &str, is_here: bool, drawer: &Drawer) -> UiNode {
        let (icon, title) = match &self.about {
            Ok(About::App(title, _)) => (self.icon, title.as_str()),
            Ok(About::Theme(_, name)) => (IconName::Palette, name.as_str()),
            Ok(About::Space { .. } | About::Skill(_)) => (self.icon, self.package.name.as_str()),
            Err(_) if self.needs_newer && self.package.has_manifest() => {
                (self.package.icon.unwrap_or(IconName::Apps), self.package.name.as_str())
            }
            Err(_) if self.needs_newer => (IconName::Apps, tr("This is for a newer SalmOS")),
            Err(_) => (IconName::Warning, tr("This is no app, no skill and no theme")),
        };
        let title = shorten(&visible(title).replace('\n', " "), MAX_TITLE);
        let mut line = tr_with("from {source}", &[("source", &from)]);
        if self.package.has_manifest() {
            let number = shorten(&visible(&self.package.version), MAX_VERSION);
            let number = [("number", &number as &dyn std::fmt::Display)];
            let version = if is_here {
                tr_with("Version {number}, which you have", &number)
            } else {
                tr_with("Version {number}", &number)
            };
            line = format!("{version} · {line}");
        }
        let mut lines = vec![dim(line)];
        if !self.package.about.is_empty() {
            lines.insert(0, text(visible(&self.package.about), TextStyle::Normal));
        }
        let back = UiNode::icon_button("back", IconName::Back, tr("Back"), true);
        let mut parts = vec![back, head(icon, &title, lines)];
        parts.extend(self.buttons(is_here, drawer));
        row(parts)
    }

    /// Its size as a link to all of it, and where it is.
    fn about_code(&self) -> UiNode {
        let link = |id: &str, label: String| UiNode::Link {
            id: id.into(),
            label,
            style: TextStyle::Normal,
        };
        let normal = |words: String| text(words, TextStyle::Normal);
        let content = if self.is_compiled {
            normal(tr("a compiled program, which nobody can read").into())
        } else {
            let lines = self.code.lines().count();
            link("code", tr_with("{count} lines", &[("count", &lines)]))
        };
        let mut words = vec![normal(tr("Its code:").to_string() + " "), content];
        if let Some(page) = self.source.page() {
            words.push(normal(" · ".into()));
            // The whole link has the name of the commit in it, which nobody reads.
            let place = match &self.source {
                PackageSource::Repo { .. } => self.source.to_string(),
                _ => page.trim_start_matches("https://").into(),
            };
            words.push(link("source", place));
        }
        spaced(6, vec![UiNode::Flow { children: words }])
    }
}

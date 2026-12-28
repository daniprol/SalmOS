//! The page of an app or a theme from somebody else. It is the question before the person gets it, so it
//! says all of what it may do, and where.

use os_core::{ButtonKind, IconName, PackageSource, TextStyle, UiNode, tr, tr_with};

use super::Drawer;
use super::importing::{About, Candidate, Chosen, Importing};
use super::mine::{head, names_of, titled};
use crate::apps::app_words::{permissions, version_in};
use crate::apps::widgets::{
    button, dim, icon_list, row, scroll, shorten, spaced, split, table, text,
};
use crate::question::visible;

/// How long the title and the version of a stranger's app can be here.
const MAX_TITLE: usize = 60;
const MAX_VERSION: usize = 20;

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

    pub fn status(&self) -> &'static str {
        match self.about() {
            Some(About::App(..)) => return tr("Get it only if you want all of the list"),
            Some(About::Theme(..)) => {
                return tr("You can remove it in Settings, on the page Appearance");
            }
            Some(About::Space { .. }) => return tr("Nothing of yours changes when you open it"),
            None => {}
        }
        match self.files.as_ref().map(Vec::len) {
            None if self.from_files => tr("Looking for apps and themes…"),
            Some(0) => tr("There is no app or theme in your SalmOS folder. You can copy one there"),
            _ => tr("Nothing is kept before you get it"),
        }
    }
}

impl Candidate {
    fn view(&self, page: &Importing, drawer: &Drawer) -> UiNode {
        let services = &drawer.system.services;
        let mut parts = vec![self.head(&names_of(&page.foreign))];
        if !self.package.about.is_empty() {
            parts.push(text(visible(&self.package.about), TextStyle::Normal));
        }
        parts.extend(drawer.about_mark(&self.source));
        parts.extend(drawer.check_button(self).map(|button| row(vec![button])));
        match &self.about {
            Ok(About::App(_, may)) => {
                let lines = permissions(may, services);
                let icons = lines.iter().map(|line| line.icon).collect();
                let rows = lines.into_iter().map(|line| vec![line.what, line.limit]).collect();
                // The app that this one takes the place of.
                let old = drawer.replaced().and_then(|it| it.installed.as_ref());
                parts.extend(old.map(|old| {
                    let number = shorten(&visible(&old.version), MAX_VERSION);
                    dim(tr_with(
                        "It takes the place of version {number}, which you have. Your data stay.",
                        &[("number", &number)],
                    ))
                }));
                parts.extend(self.about_version().map(dim));
                parts.extend([
                    row(vec![
                        UiNode::button("get", tr("Get it"), ButtonKind::Primary),
                        button("try", tr("Try it first"), true),
                    ]),
                    table("may", &[tr("What it may do"), tr("Where")], rows, icons, None),
                    dim(tr("SalmOS keeps it to this list, also after an update.")),
                ]);
                if self.package.data.is_some() {
                    parts.push(dim(tr("It comes with data that somebody put into it.")));
                }
                parts.extend(drawer.about_review(&self.into()));
            }
            Ok(About::Theme(id, _)) => parts.extend([
                row(vec![UiNode::button("get", tr("Add and use"), ButtonKind::Primary)]),
                UiNode::Preview {
                    id: "preview".into(),
                    theme: id.clone(),
                    label: String::new(),
                    selected: false,
                },
                dim(tr("A theme is only colors and sizes. It can do nothing else.")),
            ]),
            Ok(About::Space { windows, files, may }) => {
                parts.push(row(vec![UiNode::button("get", tr("Open"), ButtonKind::Primary)]));
                let titles = windows.iter().map(|title| (IconName::Apps, visible(title)));
                parts.push(titled(tr("What is in it"), vec![icon_list("", titles, None)]));
                parts.push(dim(tr_with("files: {count}", &[("count", files)])));
                if let Some(may) = may {
                    let lines = permissions(may, services);
                    let icons = lines.iter().map(|line| line.icon).collect();
                    let rows = lines.into_iter().map(|line| vec![line.what, line.limit]).collect();
                    let names = [tr("What its apps may do"), tr("Where")];
                    parts.push(table("may", &names, rows, icons, None));
                }
                parts.push(dim(tr(
                    "You get a workspace of your own, with a folder for its files. Its apps can only use that folder.",
                )));
            }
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

    fn head(&self, from: &str) -> UiNode {
        let (icon, title) = match &self.about {
            Ok(About::App(title, _)) => (self.icon, title.as_str()),
            Ok(About::Theme(_, name)) => (IconName::Palette, name.as_str()),
            Ok(About::Space { .. }) => (self.icon, self.package.name.as_str()),
            Err(_) => (IconName::Warning, tr("This is no app and no theme")),
        };
        let title = shorten(&visible(title).replace('\n', " "), MAX_TITLE);
        let mut line = tr_with("from {source}", &[("source", &from)]);
        if self.package.has_manifest() {
            let version = shorten(&visible(&self.package.version), MAX_VERSION);
            line = format!("{line} · {}", tr_with("version {number}", &[("number", &version)]));
        }
        let back = UiNode::icon_button("back", IconName::Back, tr("Back"), true);
        row(vec![back, head(icon, &title, vec![dim(line)])])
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
        let mut words = vec![normal(tr("What is in the file:").to_string() + " "), content];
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

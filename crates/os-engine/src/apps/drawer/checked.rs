//! The mark "Checked by SalmOS" beside an app from a repository. Most apps don't have it, and nothing is wrong with
//! them, so their page says that in quiet words. Also the dates that go with it.

use std::collections::BTreeSet;

use os_core::checks::{Mark, mark_of};
use os_core::{
    CheckWish, Command, IconName, Installed, MarketAction, Message, PackageSource, TextStyle,
    UiNode, to_translate, tr, tr_with,
};

use super::Drawer;
use super::importing::Candidate;
use crate::apps::widgets::{button, dim, row, spaced, text};
use crate::lua::local_times;
use crate::question::visible;

pub const CHECKED: &str = to_translate("Checked by SalmOS");

impl Drawer {
    /// `None` when nobody can know it: the app is from elsewhere, or the server never said what is checked.
    fn mark<'a>(&'a self, source: &PackageSource) -> Option<Mark<'a>> {
        mark_of(self.system.checks.as_deref()?, source)
    }

    /// Whether the mark is for this app as it is here. What somebody changed in it was not checked.
    pub fn is_checked(&self, app: &Installed) -> bool {
        !app.is_changed && matches!(self.mark(&app.source), Some(Mark::Checked(_)))
    }

    /// The lines about the mark of this version.
    pub fn about_mark(&self, source: &PackageSource) -> Option<UiNode> {
        Some(match self.mark(source)? {
            Mark::Checked(check) => {
                let words = tr_with(
                    "Exactly this code, on {date}. What it may do is still up to you.",
                    &[("date", &self.date(check.at_ms))],
                );
                let mark =
                    UiNode::Icon { id: "mark".into(), name: IconName::Check, label: String::new() };
                row(vec![mark, spaced(2, vec![text(tr(CHECKED), TextStyle::Strong), dim(words)])])
            }
            Mark::Other(check) => dim(tr_with(
                "This version is not checked yet. Version {number} was, on {date}.",
                &[("number", &visible(&check.version)), ("date", &self.date(check.at_ms))],
            )),
            Mark::None => dim(tr("Not checked by SalmOS, like most apps.")),
        })
    }

    /// Only for the account that may give the mark, which the server decides.
    pub fn check_button(&self, app: &Candidate) -> Option<UiNode> {
        let is_checked = self.wish_for(app)?.is_checked;
        let label = if is_checked { tr("Mark as checked") } else { tr("Take the mark back") };
        Some(button("check", label, true))
    }

    /// The person gives this version the mark, or takes it back.
    pub fn check(&self, msg: &Message) -> Vec<Command> {
        let app = self.model.importing.as_ref().and_then(|it| it.app.as_ref());
        let wish = app.filter(|_| msg.actor.is_owner()).and_then(|app| self.wish_for(app));
        let action = wish.map(|wish| Command::Market { action: MarketAction::Check { wish } });
        action.into_iter().collect()
    }

    fn wish_for(&self, app: &Candidate) -> Option<CheckWish> {
        let PackageSource::Repo { repo, fingerprint, .. } = &app.source else { return None };
        if !self.system.circle.can_check || fingerprint.is_empty() || app.about.is_err() {
            return None;
        }
        Some(CheckWish {
            repo: repo.clone(),
            fingerprint: fingerprint.clone(),
            version: app.package.version.clone(),
            is_checked: !matches!(self.mark(&app.source)?, Mark::Checked(_)),
            at_ms: 0,
        })
    }

    /// Works out the local time of whatever is new, because that takes a moment and this happens after each key.
    pub fn learn_times(&mut self) {
        let checked = self.system.checks.iter().flatten().map(|check| check.at_ms);
        let needed: BTreeSet<u64> =
            checked.chain(self.system.reviews.iter().map(|review| review.at_ms)).collect();
        self.times.retain(|at_ms, _| needed.contains(at_ms));
        let is_new = |at_ms: &u64| !self.times.contains_key(at_ms);
        let new: Vec<u64> = needed.into_iter().filter(is_new).collect();
        if !new.is_empty() {
            self.times.extend(new.iter().copied().zip(local_times(&new).unwrap_or_default()));
        }
    }

    /// Such as `2026-12-24`.
    pub fn date(&self, at_ms: u64) -> &str {
        let time = self.times.get(&at_ms).map_or("", String::as_str);
        time.split(' ').next().unwrap_or_default()
    }

    /// The server did it, or said why not.
    pub fn was_checked(&mut self, msg: &Message) -> Vec<Command> {
        match msg.text("problem") {
            Some(problem) => self.model.news = visible(problem),
            // The list has the mark too.
            None => return self.model.agora.reload(),
        }
        Vec::new()
    }
}

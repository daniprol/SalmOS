//! The mark "Checked by SalmOS" beside an app from a repository. Most apps don't have it, and nothing is wrong with
//! them, so their page says that in quiet words. Also the dates that go with it. Its row is in `looked`.

use std::collections::BTreeSet;

use os_core::checks::{Mark, mark_of};
use os_core::{
    CheckWish, Command, Installed, MarketAction, Message, PackageSource, TextStyle, UiNode,
    to_translate, tr, tr_with,
};

use super::Drawer;
use super::importing::Candidate;
use super::page::MAX_VERSION;
use crate::apps::file_manager::day_text;
use crate::apps::widgets::shorten;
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

    /// What SalmOS did with this version, in a few words. Nobody can mark a file, so it is like most apps.
    /// `None` when there is no server, or it never said what is checked.
    pub fn about_mark(&self, source: &PackageSource) -> Option<String> {
        let mark = match source {
            PackageSource::Repo { .. } => self.mark(source)?,
            _ => self.has_market().then_some(Mark::None)?,
        };
        Some(match mark {
            Mark::Checked(check) => tr_with("checked {date}", &[("date", &self.date(check.at_ms))]),
            Mark::Other(check) => {
                let number = shorten(&visible(&check.version), MAX_VERSION);
                tr_with("only version {number}", &[("number", &number)])
            }
            Mark::None => tr("not checked, like most").into(),
        })
    }

    /// Only for the account that may give the mark, which the server decides.
    pub fn check_link(&self, app: &Candidate) -> Option<UiNode> {
        let is_checked = self.wish_for(app)?.is_checked;
        let label = if is_checked { tr("Mark as checked") } else { tr("Take the mark back") };
        let (id, label) = ("check".into(), label.into());
        let link = UiNode::Link { id, label, style: TextStyle::Normal };
        Some(UiNode::Flow { children: vec![link] })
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

    /// Such as `24 Dec 2026`.
    pub fn date(&self, at_ms: u64) -> String {
        let day = day_text(self.times.get(&at_ms).map_or("", String::as_str));
        day.split(',').next().unwrap_or_default().into()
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

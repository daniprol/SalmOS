//! New versions of the apps that came from a repository or a link, but not of those that stay at a tag
//! or a commit. SalmOS looks for them once a day, and nothing installs itself: the person sees what changed, and then
//! takes a version or skips it.

use std::collections::BTreeMap;

use os_core::{
    Installed, May, Message, OsError, Package, PackageSource, SavedApp, SavedSkill, tr, tr_with,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::sharing::part;
use super::{Head, limited, read};
use crate::apps::DRAWER_ID;
use crate::compare::{compare, shorten};
use crate::desktop::text;
use crate::effects::{Outcome, Request};
use crate::jobs::JobResult;
use crate::lua::pin::{pin, unpin};
use crate::runtime::Runtime;
use crate::skills::{KEY, id_in_key};

/// The answer to [`os_core::Command::ReadUpdate`].
pub(crate) const UPDATE_READ: &str = "update_read";
/// Where the store keeps [`Updates`].
const UPDATES: &str = "updates";
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// What the last look has found.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Updates {
    looked_ms: u64,
    /// The newest version of each app, by its id in the drawer, and of each skill, by its key.
    newest: BTreeMap<String, String>,
}

impl Updates {
    /// The version that the person could take now. Empty when there is none.
    pub fn of(&self, app: &SavedApp) -> String {
        let newest = self.newest.get(&app.info.id).zip(app.installed.as_ref());
        let newest = newest.filter(|(it, now)| {
            now.source.address().is_some() && **it != now.version && **it != now.skipped
        });
        newest.map(|(it, _)| it.clone()).unwrap_or_default()
    }

    /// The same for a skill.
    pub fn of_skill(&self, skill: &SavedSkill) -> String {
        let newest = self.newest.get(&format!("{KEY}{}", skill.id));
        let newest = newest.filter(|it| {
            let has_address = skill.source.as_ref().is_some_and(|it| it.address().is_some());
            has_address && **it != skill.version && **it != skill.skipped
        });
        newest.cloned().unwrap_or_default()
    }
}

/// What the author changed about what the app may do, on top of what the person decided.
pub(crate) fn allowed_after(new: &May, old: &May, asked: &May) -> May {
    let taken: Vec<String> = asked.words().into_iter().filter(|it| !old.has(it)).collect();
    let words = new.words();
    let mut may =
        May::from_words(words.iter().filter(|it| !taken.contains(it)).map(String::as_str));
    if new.takes_sites() {
        may.sites.extend(old.sites_beyond(asked).into_iter().filter(|it| !new.sites.contains(it)));
    }
    may
}

impl Runtime {
    pub(crate) fn load_updates(&mut self) -> Result<(), OsError> {
        let known = self.store.value(UPDATES)?;
        self.updates = known.and_then(|it| serde_json::from_value(it).ok()).unwrap_or_default();
        Ok(())
    }

    pub(crate) fn look_for_updates_daily(&mut self) {
        if (self.clock)() >= self.updates.looked_ms.saturating_add(DAY_MS) {
            self.look_for_updates();
        }
    }

    /// `os.look_for_updates`: only finds out which versions there are. An app that can't be reached now can
    /// be there tomorrow, so that is no problem to talk about.
    pub(crate) fn look_for_updates(&mut self) {
        let Some(read) = self.package_reader.clone() else { return };
        let address = |app: &SavedApp| {
            let address = app.installed.as_ref()?.source.address()?;
            Some((app.info.id.clone(), address.to_string()))
        };
        let mut apps: Vec<(String, String)> = self.drawer.apps().filter_map(address).collect();
        apps.extend(self.skill_addresses());
        if apps.is_empty() {
            return;
        }
        self.updates.looked_ms = (self.clock)();
        self.look_for_checks();
        let look = move || {
            let version =
                |(id, address): (String, String)| Some((id, read(&address).ok()?.0.version));
            apps.into_iter().filter_map(version).collect::<Vec<_>>()
        };
        self.jobs.spawn(look, |found| JobResult::Versions(found.unwrap_or_default()));
    }

    pub(crate) fn keep_versions(&mut self, found: Vec<(String, String)>) -> Result<(), OsError> {
        self.updates.newest.extend(found);
        self.version += 1;
        self.store.set_value(UPDATES, &json!(self.updates))?;
        let new = self.drawer.apps().filter(|app| !self.updates.of(app).is_empty());
        let mut apps: Vec<String> = new.map(|app| app.info.id.clone()).collect();
        let skills = self.skills().into_iter().filter(|skill| !skill.update.is_empty());
        apps.extend(skills.map(|skill| format!("{KEY}{}", skill.id)));
        let payload = json!({ "apps": apps });
        self.finish_job(JobResult::News { app: DRAWER_ID, payload });
        Ok(())
    }

    /// Carries out [`os_core::Command::ReadUpdate`]: the newest version of an app, and what is different in
    /// its code.
    pub(crate) fn read_update(&mut self, request: Request, app: &str) {
        if let Some(skill) = id_in_key(app) {
            return self.read_skill_update(request, skill);
        }
        let saved = self.drawer.apps().find(|it| it.info.id == app);
        let address = saved.and_then(|it| it.installed.as_ref()?.source.address());
        let (Some(address), Some(reader)) = (address, self.package_reader.clone()) else {
            let error = OsError::Invalid(tr("this app can't be updated").into());
            return self.finish(request, Err(error));
        };
        let (address, app) = (address.to_string(), app.to_string());
        self.look_for_checks();
        let old = self.drawer.code(&app).map(unpin).unwrap_or_default().to_string();
        self.run_in_background(request, move || {
            let (package, source) = reader(&address)?;
            // A compiled app has no code that anybody could compare.
            let new = package.code().map(|code| unpin(read(code).1));
            let lines = new.map(|new| shorten(compare(&old, new))).unwrap_or_default();
            let payload =
                json!({ "app": app, "package": package, "source": source, "lines": lines });
            Ok(Outcome { msg_type: UPDATE_READ, payload, ..Outcome::default() })
        });
    }

    /// Whatever the last look found was about the version before.
    pub(crate) fn forget_update(&mut self, skill: &str) -> Result<(), OsError> {
        if self.updates.newest.remove(&format!("{KEY}{skill}")).is_some() {
            self.store.set_value(UPDATES, &json!(self.updates))?;
        }
        Ok(())
    }

    /// `os.update_app`: puts another version of a saved app in its place, the one that the person looked at.
    pub(crate) fn update_app(&mut self, message: &Message) -> Result<(), OsError> {
        let (id, _) = self.saved_app(message)?;
        let source: PackageSource = part(message, "source")?;
        let known = self.drawer.source(&id).filter(|known| known.address().is_some());
        if !known.is_some_and(|known| known.is_same_app(&source)) {
            return Err(OsError::Invalid(tr("that is another app").into()));
        }
        self.take_version(message, &id)
    }

    /// Puts the package of a message in the place of a saved app that was a package before. Its data and tags
    /// stay. It may do what its author asks for now, but for what the person took away.
    pub(super) fn take_version(&mut self, message: &Message, id: &str) -> Result<(), OsError> {
        let package: Package = part(message, "package")?;
        let source: PackageSource = part(message, "source")?;
        let (head, old) = self.drawer.text(id).map(read).unwrap_or_default();
        let old = old.to_string();
        let known = self.drawer.apps().find(|app| app.info.id == id);
        let known = known.and_then(|app| Some((app.installed.clone()?, app)));
        let Some((installed, app)) = known else {
            return Err(OsError::Invalid(tr("this app can't be updated").into()));
        };
        let title = app.info.title.clone();
        let (may, asks) = (app.may.clone(), app.asks.clone());
        let code = self.code_in(&package)?;
        let (_, code) = read(&code);
        let wants = limited(&package, self.check_app(id, code)?.1);
        let new = pin(code, &allowed_after(&wants, &may, &asks));
        // It has to start with what the person took away before too.
        let services = self.check_app(id, &new)?.1.services;
        let installed = Installed {
            version: package.version.clone(),
            about: package.about.clone(),
            source: source.clone(),
            needs: package.needs.clone(),
            asks: package.may.clone(),
            is_changed: false,
            skipped: String::new(),
            ..installed
        };
        let mut head = Head { installed: Some(installed), ..head };
        // What it wants to read now and didn't before needs a new yes.
        head.agreed.retain(|tool| services.contains(tool));
        let names: [(&str, &dyn std::fmt::Display); 2] =
            [("title", &title), ("number", &package.version)];
        let label = tr_with("Updated {title} to version {number}", &names);
        self.put_in_drawer(message, id, Some(head.above(&new)), label)?;
        // What the last look found was about the old place, which can have been another branch.
        self.updates.newest.insert(id.into(), package.version);
        self.store.set_value(UPDATES, &json!(self.updates))?;
        self.mark_shared_app(id, &source);
        self.renew_windows(&old, &new);
        Ok(())
    }

    /// `os.skip_update`: this version is not offered again, but the next one is.
    pub(crate) fn skip_update(&mut self, message: &Message) -> Result<(), OsError> {
        if let Some(skill) = message.text("app").and_then(id_in_key) {
            return self.skip_skill_update(message, skill);
        }
        let (id, title) = self.saved_app(message)?;
        let version = text(message, "version")?;
        let (mut head, code) = self.drawer.text(&id).map(read).unwrap_or_default();
        let Some(installed) = &mut head.installed else {
            return Err(OsError::Invalid(tr("this app can't be updated").into()));
        };
        installed.skipped = version.into();
        let new = head.above(code);
        let names: [(&str, &dyn std::fmt::Display); 2] = [("title", &title), ("number", &version)];
        let label = tr_with("Skipped version {number} of {title}", &names);
        self.put_in_drawer(message, &id, Some(new), label)
    }
}

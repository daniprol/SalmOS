//! Which letters of a conversation go to which folder.

use os_core::mail::FolderRole;
use os_core::{OsError, tr};
use rusqlite::{Connection, params};

use super::{Item, Scope, Work};
use crate::mail::store::accounts::{self, Folder, MADE_HERE};
use crate::mail::store::marks::Spot;
use crate::mail::store::shelves::bit;
use crate::mail::store::tasks::{self, Kind, Task};
use crate::mail::store::{rows, run, word};

/// The folder of the account for something. Makes one when there is none yet.
pub fn folder_for(db: &Connection, account: &str, role: FolderRole) -> Result<Folder, OsError> {
    if let Some(folder) = accounts::with_role(db, account, role)? {
        return Ok(folder);
    }
    let name = match role {
        FolderRole::Archive => "Archive",
        FolderRole::Sent => "Sent",
        FolderRole::Spam => "Spam",
        FolderRole::Trash => "Trash",
        _ => return Err(OsError::Invalid(tr("this account has no such folder").into())),
    };
    let path = format!("{}{name}", prefix(db, account)?);
    run(
        db,
        "INSERT INTO folders (account, path, name, role, status) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (account, path) DO UPDATE SET role = excluded.role",
        params![account, path, name, word(role), MADE_HERE],
    )?;
    let made = accounts::with_role(db, account, role)?;
    made.ok_or_else(|| OsError::Invalid(tr("this account has no such folder").into()))
}

impl Work<'_> {
    pub(super) fn folder(&self, role: FolderRole) -> Result<Folder, OsError> {
        folder_for(self.db, &self.account, role)
    }

    /// Back from wherever the conversation is. Letters that the person wrote stay in their folder.
    pub(super) fn put_in_inbox(&mut self, items: &[Item], scope: &Scope) -> Result<(), OsError> {
        let inbox = self.folder(FolderRole::Inbox)?;
        let is_in = |bits: i64| {
            let has = |spot: &Spot| spot.bit & bits != 0;
            items.iter().any(|item| item.spots.iter().any(has))
        };
        // What the person looks at in another folder comes back, also when the rest is there already.
        if !scope.is_narrow() && is_in(bit::INBOX) {
            return Ok(());
        }
        let hidden = bit::TRASH | bit::SPAM;
        let from = [hidden, bit::ARCHIVE, bit::OTHER].into_iter().find(|bits| is_in(*bits));
        let sent = accounts::with_role(self.db, &self.account, FolderRole::Sent)?;
        let from = from.unwrap_or(bit::ALL | bit::SENT);
        for item in items {
            let spot = item.spots.iter().find(|spot| scope.has(spot, from));
            let Some(spot) = spot else { continue };
            // A letter of the person goes back to the ones that they sent, unless it is all there is.
            let target = match &sent {
                Some(sent) if item.is_own && !scope.is_only_own && !self.has_labels => sent,
                _ => &inbox,
            };
            if spot.bit == bit::SPAM {
                self.say(item, spot, Kind::Unmark, "$Junk")?;
                self.say(item, spot, Kind::Mark, "$NotJunk")?;
            }
            // In `All Mail` a letter stays, and only gets the label.
            if spot.bit & (bit::ALL | bit::SENT) != 0 && self.has_labels {
                if !item.is_own || scope.is_only_own {
                    self.copy_letter(item, target)?;
                }
            } else {
                self.move_letter(item, spot, target)?;
            }
        }
        Ok(())
    }

    pub(super) fn put_in_spam(&mut self, items: &[Item], scope: &Scope) -> Result<(), OsError> {
        let spam = self.folder(FolderRole::Spam)?;
        // Spam likes to pretend that the person wrote it. What they really wrote is not in the inbox.
        let is_real = |item: &&Item| {
            item.is_own && !item.spots.iter().any(|spot| spot.bit & (bit::INBOX | bit::OTHER) != 0)
        };
        for item in items.iter().filter(|item| !is_real(item)) {
            if let Some(spot) = item.spots.iter().find(|spot| scope.shows(spot, !bit::SPAM)) {
                self.say(item, spot, Kind::Unmark, "$NotJunk")?;
                self.say(item, spot, Kind::Mark, "$Junk")?;
            }
            let is_from = |spot: &Spot| scope.shows(spot, !bit::SPAM);
            self.move_all(std::slice::from_ref(item), &is_from, &spam)?;
        }
        Ok(())
    }

    /// A word for the filter of the server. It does no harm where nobody knows it.
    fn say(&self, item: &Item, spot: &Spot, kind: Kind, flags: &str) -> Result<(), OsError> {
        let task =
            Task { flags: flags.into(), ..Task::new(item.letter, kind, spot.folder, spot.uid) };
        tasks::add(self.db, &self.account, Some(self.change), &task).map(|_| ())
    }

    pub(super) fn put_in_folder(
        &mut self,
        items: &[Item],
        scope: &Scope,
        folder: i64,
    ) -> Result<(), OsError> {
        let own = accounts::folders(self.db, &self.account)?;
        let folder = own.into_iter().find(|known| known.id == folder).ok_or_else(|| {
            OsError::Invalid(tr("this folder is not in the account of the letter").into())
        })?;
        if folder.role == Some(FolderRole::Spam) {
            return self.put_in_spam(items, scope);
        }
        if folder.role == Some(FolderRole::Inbox) {
            return self.put_in_inbox(items, scope);
        }
        let kinds = [
            bit::INBOX,
            bit::OTHER | bit::ARCHIVE,
            bit::TRASH | bit::SPAM,
            bit::SENT | bit::ALL | bit::DRAFTS,
        ];
        let has =
            |bits: i64| items.iter().any(|item| item.spots.iter().any(|spot| spot.bit & bits != 0));
        let Some(from) = kinds.into_iter().find(|bits| has(*bits)) else { return Ok(()) };
        if self.has_labels && from & bit::ALL != 0 && !scope.is_narrow() {
            return items.iter().try_for_each(|item| self.copy_letter(item, &folder));
        }
        self.move_all(items, &|spot| scope.has(spot, from), &folder)
    }
}

/// Some servers want every folder to be in the inbox: `INBOX.Archive`.
fn prefix(db: &Connection, account: &str) -> Result<String, OsError> {
    let others = accounts::folders(db, account)?;
    let others = others.iter().filter(|folder| folder.role != Some(FolderRole::Inbox));
    let prefixes: Vec<&str> = others
        .map(|folder| match folder.path.get(..6) {
            Some(start) if start.to_uppercase().starts_with("INBOX") => start,
            _ => "",
        })
        .collect();
    let first = prefixes.first().copied().unwrap_or_default();
    Ok(if prefixes.iter().all(|prefix| *prefix == first) { first.into() } else { String::new() })
}

/// The folders that the server has to make first, with their ids.
pub fn made_here(db: &Connection, account: &str) -> Result<Vec<(i64, String)>, OsError> {
    let sql = "SELECT id, path FROM folders WHERE account = ?1 AND status = ?2";
    rows(db, sql, [account, MADE_HERE], |row| Ok((row.get(0)?, row.get(1)?)))
}

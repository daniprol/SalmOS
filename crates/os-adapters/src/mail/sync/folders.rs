//! Which folders the server has, and what each of them is for.

use os_core::OsError;
use os_core::mail::{FolderRole, MailNews, MailState};
use rusqlite::Connection;

use super::Visit;
use crate::mail::imap::Listed;
use crate::mail::imap::names::{read_name, role_of_flags, role_of_name};
use crate::mail::store::accounts::{self, NewFolder};
use crate::mail::store::{changes, row, run};
use crate::mail::trouble::Trouble;

/// Folders of Gmail that only repeat letters of others.
const REPEATS: [&str; 2] = ["\\Important", "\\Flagged"];

impl Visit {
    pub(super) fn read_folders(&mut self) -> Result<(), Trouble> {
        let id = self.account.id.clone();
        loop {
            let folders = known_folders(&self.imap.folders()?);
            if folders.is_empty() {
                return Ok(());
            }
            if self.write(|db| accounts::set_folders(db, &id, &folders))? {
                self.engine.tell(MailNews::Accounts);
            }
            // Only now it is clear which ones the server has already.
            if !self.make_folders()? {
                return Ok(());
            }
        }
    }

    /// Makes folders that the person needed, such as the first archive. Returns whether there were any.
    pub(super) fn make_folders(&mut self) -> Result<bool, Trouble> {
        let made = self.engine.store.read(|db| changes::made_here(db, &self.account.id))?;
        for (id, path) in &made {
            match self.imap.create(path) {
                // It may be there already.
                Ok(()) | Err(Trouble::No(_)) => {}
                Err(trouble) => return Err(trouble),
            }
            let sql = "UPDATE folders SET status = '' WHERE id = ?1";
            self.write(|db| run(db, sql, [id]))?;
        }
        Ok(!made.is_empty())
    }

    /// Counts what there is to load.
    pub(super) fn count_letters(&mut self) -> Result<(), Trouble> {
        let folders = self.engine.store.read(|db| accounts::folders(db, &self.account.id))?;
        for folder in folders.iter().filter(|it| it.role != Some(FolderRole::Drafts)) {
            match self.imap.status(&folder.path) {
                Ok((_, count)) => self.total += count,
                Err(Trouble::No(_)) => {}
                Err(trouble) => return Err(trouble),
            }
        }
        self.show_progress()
    }

    pub(super) fn show_progress(&self) -> Result<(), Trouble> {
        if self.total > 0 {
            let done = self.engine.store.read(|db| count_places(db, &self.account.id))?;
            let done = done.min(self.total);
            self.set_state(MailState::Loading { done, total: self.total });
        }
        Ok(())
    }
}

fn count_places(db: &Connection, account: &str) -> Result<usize, OsError> {
    let sql = "SELECT COUNT(*) FROM places WHERE folder IN
         (SELECT id FROM folders WHERE account = ?1)";
    Ok(row(db, sql, [account], |row| row.get::<_, i64>(0))?.unwrap_or(0) as usize)
}

/// The folders that can have letters, each with its role. What the server says about them counts before
/// their names, and no role is there twice.
fn known_folders(listed: &[Listed]) -> Vec<NewFolder> {
    let has = |folder: &Listed, flag: &str| {
        folder.flags.iter().any(|known| known.eq_ignore_ascii_case(flag))
    };
    let listed: Vec<&Listed> = listed
        .iter()
        .filter(|folder| !has(folder, "\\Noselect") && !has(folder, "\\NonExistent"))
        .filter(|folder| !REPEATS.iter().any(|flag| has(folder, flag)))
        .collect();
    let is_inbox = |folder: &Listed| folder.path.eq_ignore_ascii_case("inbox");
    let mut roles: Vec<Option<FolderRole>> = listed
        .iter()
        .map(|it| if is_inbox(it) { Some(FolderRole::Inbox) } else { role_of_flags(&it.flags) })
        .collect();
    for at in 0..roles.len() {
        if roles[at].is_some() && roles[..at].contains(&roles[at]) {
            roles[at] = None;
        }
    }
    for (at, folder) in listed.iter().enumerate() {
        if roles[at].is_none() {
            let role = role_of_name(&read_name(&folder.path), &folder.delimiter);
            // With `All Mail` there is an archive already.
            let has_all = roles.contains(&Some(FolderRole::All));
            let is_free = !roles.contains(&role) && !(has_all && role == Some(FolderRole::Archive));
            roles[at] = role.filter(|_| is_free);
        }
    }
    let named = listed.iter().zip(roles);
    named
        .map(|(folder, role)| {
            let name = read_name(&folder.path);
            let name = if folder.delimiter.is_empty() {
                name
            } else {
                let parts: Vec<&str> = name.split(folder.delimiter.as_str()).collect();
                let is_prefix = parts.len() > 1
                    && (parts[0].eq_ignore_ascii_case("inbox") || parts[0] == "[Gmail]");
                parts[usize::from(is_prefix)..].join(" / ")
            };
            NewFolder { path: folder.path.clone(), name, role }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(path: &str, flags: &[&str]) -> Listed {
        let flags = flags.iter().map(|flag| flag.to_string()).collect();
        Listed { path: path.into(), delimiter: "/".into(), flags }
    }

    #[test]
    fn what_the_server_says_counts_before_names() {
        let folders = known_folders(&[
            listed("INBOX", &[]),
            listed("Sent", &[]),
            listed("Enviados", &["\\Sent"]),
            listed("Trash", &[]),
            listed("Papelera", &[]),
            listed("Work/Entw&APw-rfe", &[]),
            listed("[Gmail]", &["\\Noselect"]),
            listed("[Gmail]/Important", &["\\Important"]),
            listed("[Gmail]/All Mail", &["\\All"]),
        ]);
        let found: Vec<_> = folders.iter().map(|it| (it.name.as_str(), it.role)).collect();
        assert_eq!(
            found,
            [
                ("INBOX", Some(FolderRole::Inbox)),
                ("Sent", None),
                ("Enviados", Some(FolderRole::Sent)),
                ("Trash", Some(FolderRole::Trash)),
                ("Papelera", None),
                ("Work / Entwürfe", None),
                ("All Mail", Some(FolderRole::All)),
            ]
        );
    }
}

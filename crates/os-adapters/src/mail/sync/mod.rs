//! Brings the mail here and on the server together. Each account has one thread for everything that speaks
//! to its server, and [`watch`] has one that only hears when something changes in the inbox.
//!
//! - [`tasks`]: does on the server what the person did here. Always before looking for news, so that
//!   nothing comes back that they just moved.
//! - [`folders`]: which folders there are and what they are for.
//! - [`folder`]: what is new, gone or changed in one of them, and [`keep`] stores it.

mod folder;
mod folders;
mod keep;
mod tasks;
mod watch;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use os_core::OsError;
use os_core::mail::{FolderRole, MailAccount, MailNews, MailState};

use super::advice;
use super::engine::Engine;
use super::imap::Imap;
use super::office::{Office, Wishes};
use super::store::accounts::{self, Folder};
use super::store::{letters, parcels, shelves};
use super::trouble::Trouble;

/// How often all folders are looked at.
const ALL_FOLDERS: Duration = Duration::from_secs(5 * 60);
/// How often the inbox is, when the server can't tell that something came.
const INBOX: Duration = Duration::from_secs(60);
/// The waits between tries to get a connection.
const WAITS: [u64; 6] = [5, 15, 30, 60, 120, 300];

/// After a connection that was shorter than this, a new one has to wait.
const SHORT: Duration = Duration::from_secs(60);

/// A connection at work, and what it has to know.
struct Visit {
    engine: Arc<Engine>,
    office: Arc<Office>,
    account: MailAccount,
    /// All addresses of the person.
    own: Vec<String>,
    imap: Imap,
    /// How many letters the server has, while they come here for the first time.
    total: usize,
    /// It is looking at the inbox right now.
    is_in_inbox: bool,
}

/// Connects an account in the background. An older connection of it ends.
pub fn start(engine: &Arc<Engine>, account: &str) {
    let office = engine.open_office(account);
    let engine = engine.clone();
    thread::spawn(move || work(&engine, &office));
}

fn work(engine: &Arc<Engine>, office: &Arc<Office>) {
    let mut tries = 0;
    let mut has_reconnected_at_once = false;
    while !office.is_stopped() {
        engine.speak();
        let began = Instant::now();
        let mut was_connected = false;
        let trouble = match visit(engine, office, &mut was_connected) {
            Ok(()) | Err(Trouble::Stopped) => return,
            Err(trouble) => trouble,
        };
        if office.is_stopped() {
            return;
        }
        // Connections break all the time, such as after the computer slept. That is no news: it tries again
        // at once, but not twice in a row for connections that break soon.
        has_reconnected_at_once &= began.elapsed() < SHORT;
        if was_connected && !has_reconnected_at_once && matches!(trouble, Trouble::Offline(_)) {
            has_reconnected_at_once = true;
            tries = 0;
            continue;
        }
        let is_refused = matches!(trouble, Trouble::Refused(_));
        let problem = trouble.in_words();
        for fetch in office.take_fetches() {
            // Whoever asked may not wait anymore.
            let _ = fetch.answer.send(Err(OsError::Web(problem.clone())));
        }
        let state = if is_refused {
            MailState::Refused { problem: problem.clone() }
        } else {
            MailState::Offline { problem: problem.clone() }
        };
        set_state(engine, office, state);
        // Too many tries with a wrong password lock an account.
        let wait = if is_refused { ALL_FOLDERS.as_secs() * 12 } else { WAITS[tries] };
        tries = (tries + 1).min(WAITS.len() - 1);
        let until = Instant::now() + Duration::from_secs(wait);
        wait_before_retry(office, until, is_refused, &problem);
    }
}

/// Waits until `until`, or until somebody wants something that is worth another try now.
fn wait_before_retry(office: &Office, until: Instant, is_refused: bool, problem: &str) {
    loop {
        let wishes = office.wait(until.saturating_duration_since(Instant::now()));
        // Changes wait for the connection, but somebody who looks at the screen does not. A
        // refused password is not tried again only because of a letter.
        let is_wanted = wishes.all || !is_refused && !wishes.fetch.is_empty();
        for fetch in wishes.fetch {
            if is_refused {
                let _ = fetch.answer.send(Err(OsError::Web(problem.to_string())));
            } else {
                office.wish(|wishes| wishes.fetch.push(fetch));
            }
        }
        if is_wanted || office.is_stopped() || Instant::now() >= until {
            break;
        }
    }
}

fn set_state(engine: &Engine, office: &Office, state: MailState) {
    if office.set_state(state) {
        engine.tell(MailNews::Accounts);
    }
}

/// Everything from the connection to its end.
fn visit(
    engine: &Arc<Engine>,
    office: &Arc<Office>,
    was_connected: &mut bool,
) -> Result<(), Trouble> {
    let about = |db: &rusqlite::Connection| {
        let id = office.account.as_str();
        Ok((accounts::get(db, id)?, accounts::own_addresses(db)?, accounts::is_loaded(db, id)?))
    };
    let (account, own, is_loaded) = engine.store.read(about)?;
    let secret = engine.secret(&account)?;
    let imap = Imap::connect(&account, &secret, &office.stopper).map_err(|trouble| {
        engine.tokens.forget(&account.id);
        advice::for_person(&account, trouble)
    })?;
    *was_connected = true;
    let (engine, office) = (engine.clone(), office.clone());
    let mut visit = Visit { engine, office, account, own, imap, total: 0, is_in_inbox: false };
    if visit.engine.store.write(|db| parcels::hurry(db, &visit.account.id))? {
        visit.engine.ring_outbox();
    }
    visit.read_folders()?;
    if is_loaded {
        visit.set_state(MailState::Ready);
    } else {
        visit.count_letters()?;
    }
    if visit.imap.can("IDLE") && !visit.office.set_watched(true) {
        watch::start(&visit.engine, &visit.office);
    }
    visit.stay()
}

impl Visit {
    fn stay(&mut self) -> Result<(), Trouble> {
        let mut wishes = Wishes { all: true, ..Wishes::default() };
        let mut next_all = Instant::now();
        loop {
            self.engine.speak();
            self.do_urgent()?;
            let looks_ms = self.engine.now_ms();
            if wishes.all || Instant::now() >= next_all {
                self.sync_all(wishes.all)?;
                next_all = Instant::now() + ALL_FOLDERS;
            } else {
                self.sync_inbox()?;
            }
            self.set_state(MailState::Ready);
            // Somebody may wait to know whether there was an answer.
            self.office.set_looked(looks_ms);
            self.engine.ring_outbox();
            let is_watched = self.office.is_watched.load(Ordering::SeqCst);
            let next = if is_watched { ALL_FOLDERS } else { INBOX };
            let left = next_all.saturating_duration_since(Instant::now());
            wishes = self.office.wait(next.min(left));
            if self.office.is_stopped() {
                return Err(Trouble::Stopped);
            }
            for fetch in std::mem::take(&mut wishes.fetch) {
                self.fetch(fetch)?;
            }
        }
    }

    /// What can't wait for the rest of the work: changes of the person, letters that they opened, and new
    /// ones.
    fn do_urgent(&mut self) -> Result<(), Trouble> {
        if self.office.is_stopped() {
            return Err(Trouble::Stopped);
        }
        for fetch in self.office.take_fetches() {
            self.fetch(fetch)?;
        }
        self.do_tasks()?;
        // The first look at all folders can take an hour, and new letters don't wait for that.
        if !self.is_in_inbox && self.office.take_inbox() {
            self.sync_inbox()?;
        }
        Ok(())
    }

    fn sync_all(&mut self, is_wanted: bool) -> Result<(), Trouble> {
        if is_wanted {
            self.read_folders()?;
        }
        self.sync_inbox()?;
        for folder in self.folders_in_order()? {
            self.do_urgent()?;
            match self.sync_if_changed(&folder) {
                // Such as a folder that somebody deleted in this moment. The others go on.
                Ok(()) | Err(Trouble::No(_)) => {}
                Err(trouble) => return Err(trouble),
            }
        }
        let id = self.account.id.clone();
        self.write(|db| {
            shelves::refresh_all(db, &letters::drop_lost(db, &id)?)?;
            accounts::set_loaded(db, &id)
        })
    }

    fn sync_inbox(&mut self) -> Result<(), Trouble> {
        let find = |db: &rusqlite::Connection| {
            accounts::with_role(db, &self.account.id, FolderRole::Inbox)
        };
        match self.engine.store.read(find)? {
            Some(inbox) => {
                self.is_in_inbox = true;
                let result = self.sync(&inbox);
                self.is_in_inbox = false;
                result
            }
            None => Ok(()),
        }
    }

    /// All but the inbox. Those that people look at come first.
    fn folders_in_order(&self) -> Result<Vec<Folder>, Trouble> {
        let mut folders = self.engine.store.read(|db| accounts::folders(db, &self.account.id))?;
        folders.retain(|it| !matches!(it.role, Some(FolderRole::Inbox | FolderRole::Drafts)));
        folders.sort_by_key(|folder| match folder.role {
            Some(FolderRole::Sent) => 0,
            Some(FolderRole::Archive) => 1,
            None => 2,
            Some(FolderRole::Trash) => 4,
            Some(FolderRole::Spam) => 5,
            _ => 3,
        });
        Ok(folders)
    }

    fn set_state(&self, state: MailState) {
        set_state(&self.engine, &self.office, state);
    }

    /// Changes the database, but not for an account that was removed in the meantime.
    fn write<T>(
        &self,
        write: impl FnOnce(&rusqlite::Connection) -> Result<T, OsError>,
    ) -> Result<T, Trouble> {
        self.engine
            .store
            .write(|db| {
                // `RemoveAccount` stops the office before it waits for this.
                if self.office.is_stopped() {
                    return Ok(None);
                }
                write(db).map(Some)
            })?
            .ok_or(Trouble::Stopped)
    }
}

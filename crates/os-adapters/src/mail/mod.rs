//! The mail engine, see [`os_core::Mail`]. The mail of all accounts is in one database on this computer.
//! Threads bring it and the servers together, and the screens only ever see the database.
//!
//! - `store`: the database.
//! - `imap`, `smtp`, `line`, `secret` and `trouble`: speaking to servers.
//! - `sync`: the threads of an account, and `office` what they share.
//! - `outbox`: sends letters when their time has come.
//! - `find`: the servers for an address. `sign_in`: Microsoft. `advice`: when a password is refused.
//! - `compose`, `open`, `unsubscribe`: what the person does with letters. `pictures`: those on websites.
//! - [`letters`]: what is in a letter, and how a new one is made. Knows no network and no database.

mod advice;
mod compose;
mod dates;
mod engine;
mod find;
mod imap;
pub mod letters;
mod line;
mod office;
mod open;
mod outbox;
mod pictures;
mod secret;
mod sign_in;
mod smtp;
mod store;
mod sync;
#[cfg(test)]
mod tests;
mod tools;
mod trouble;
mod unsubscribe;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use os_core::mail::{
    AccountStatus, HintAction, MailAccount, MailAnswer, MailChange, MailNews, MailPlace, MailQuery,
    MailSignIn,
};
use os_core::{Mail, MailAction, OsError, tr};
use rusqlite::params;

pub use engine::Clock;
use engine::{Engine, OpenPage};
use sign_in::{MICROSOFT, Tokens, forget_key};
use store::{Store, accounts, changes, drafts, lists, people, row, run, threads, undo, word};

use crate::secrets::Keys;
use crate::services::sign_in::open_browser;

/// Opens the mail in the file `database`. Nothing is connected before [`Mail::start`]. `browser` is the
/// program that draws letters as their senders designed them.
pub fn connect(
    database: &Path,
    keys: Arc<Keys>,
    browser: Option<PathBuf>,
    clock: Clock,
) -> Result<Mail, OsError> {
    let tokens = Tokens::new(keys.clone(), MICROSOFT.into());
    connect_with(database, keys, tokens, browser, clock, Arc::new(open_browser))
}

fn connect_with(
    database: &Path,
    keys: Arc<Keys>,
    tokens: Tokens,
    browser: Option<PathBuf>,
    clock: Clock,
    open_page: OpenPage,
) -> Result<Mail, OsError> {
    let store = Store::open(database)?;
    let engine = Engine::new(store, keys, tokens, browser, clock, open_page);
    let handle = Arc::new(Handle(Arc::new(engine)));
    let [acts, attaches, files, asked] = [0; 4].map(|_| handle.clone());
    Ok(Mail {
        act: Arc::new(move |action| {
            acts.0.learn_language();
            acts.0.act(action)
        }),
        attach: Arc::new(move |draft, file| attaches.0.attach(draft, &file)),
        file: Arc::new(move |letter, file| files.0.file(letter, file)),
        start: Arc::new(move |tell| handle.0.start(tell)),
        is_connected: Arc::new(move || !asked.0.offices().is_empty()),
    })
}

/// How long the end of SalmOS waits for letters that leave right then.
const LAST_PATIENCE: Duration = Duration::from_secs(8);

/// Ends the threads when nobody has the mail anymore. They have only the engine, not this.
struct Handle(Arc<Engine>);

impl Drop for Handle {
    fn drop(&mut self) {
        self.0.stop(LAST_PATIENCE);
    }
}

/// Whether the server puts letters that it sends into the folder for them on its own.
fn saves_sent(account: &MailAccount) -> bool {
    let host = account.outgoing.host.to_lowercase();
    for known in ["gmail.com", "googlemail.com", "outlook.com", "office365.com"] {
        // `smtp.gmail.com` is one of them, but `mail.notgmail.com` is not.
        if host == known || host.ends_with(&format!(".{known}")) {
            return true;
        }
    }
    false
}

impl Engine {
    fn start(self: &Arc<Self>, tell: os_core::mail::TellNews) {
        self.learn_language();
        self.set_news(tell);
        outbox::start(self);
        match self.store.read(accounts::all) {
            Ok(accounts) => accounts.iter().for_each(|account| sync::start(self, &account.id)),
            Err(error) => eprintln!("mail: {error}"),
        }
    }

    fn act(self: &Arc<Self>, action: MailAction) -> Result<MailAnswer, OsError> {
        match action {
            MailAction::Accounts => self.accounts(),
            MailAction::FindServers { address } => {
                find::servers(&address, &self.store.read(accounts::all)?)
            }
            MailAction::AddAccount { account } => self.add_account(account),
            MailAction::ChangeAccount { account } => self.change_account(&account),
            MailAction::RemoveAccount { account } => self.remove_account(&account),
            MailAction::SignIn { account } => self.sign_in(&account),
            MailAction::Refresh => {
                self.offices().iter().for_each(|it| it.wish(|wishes| wishes.all = true));
                self.ring_outbox();
                Ok(MailAnswer::Done)
            }
            MailAction::List { query, first, count } => self.list(query, first, count),
            MailAction::Open { thread } => self.open(thread),
            MailAction::Original { letter, width, pictures } => {
                self.original(letter, width, pictures)
            }
            MailAction::FindPeople { words } => {
                let people = self.store.read(|db| people::find(db, &words))?;
                Ok(MailAnswer::People { words, people })
            }
            MailAction::Change { threads, change, place, .. } => {
                self.change(&threads, &change, place)
            }
            MailAction::Undo { change } => {
                let now_ms = self.now_ms();
                let threads = self.store.write(|db| undo::undo(db, change, now_ms))?;
                self.tell_change();
                Ok(MailAnswer::Changed { undo: None, threads })
            }
            MailAction::KeepHint { thread, action } => self.keep_hint(thread, action),
            MailAction::Answer { letter, all } => self.answer(letter, all),
            MailAction::Forward { letter } => self.forward(letter),
            MailAction::OpenDraft { draft } => self.open_draft(draft),
            MailAction::KeepDraft { draft } => self.keep_draft(&draft),
            MailAction::DropDraft { draft } => {
                self.write_drafts(|db| drafts::drop(db, draft))?;
                Ok(MailAnswer::Done)
            }
            MailAction::DetachFile { draft, file } => self.detach(draft, file),
            MailAction::Send { draft, at_ms } => self.send(&draft, at_ms),
            MailAction::Unsend { draft } => self.unsend(draft),
            MailAction::AnswerInvite { letter, reply } => self.answer_invite(letter, reply),
            MailAction::Unsubscribe { letter } => self.leave_list(letter),
            // The OS does these, because only it has the workspace and the small model.
            MailAction::AttachFile { .. }
            | MailAction::KeepFile { .. }
            | MailAction::AskHint { .. } => {
                Err(OsError::Invalid("this is not for the mail engine".into()))
            }
        }
    }

    fn accounts(&self) -> Result<MailAnswer, OsError> {
        let (accounts, not_sent) = self.store.read(|db| {
            let accounts = accounts::all(db)?.into_iter().map(|account| {
                let folders = accounts::folders_to_show(db, &account.id)?;
                Ok(AccountStatus { state: self.state(&account.id), account, folders })
            });
            Ok((accounts.collect::<Result<Vec<_>, OsError>>()?, drafts::count_not_sent(db)?))
        })?;
        Ok(MailAnswer::Accounts { accounts, not_sent })
    }

    fn add_account(self: &Arc<Self>, account: MailAccount) -> Result<MailAnswer, OsError> {
        let is_id = |it: char| it.is_ascii_lowercase() || it.is_ascii_digit() || it == '-';
        if account.id.is_empty() || !account.id.chars().all(is_id) {
            return Err(OsError::Invalid(format!("`{}` is no id for an account", account.id)));
        }
        let stopper = Arc::default();
        let refused = |trouble| {
            self.tokens.forget(&account.id);
            advice::for_person(&account, trouble).into_error()
        };
        let secret = self.secret(&account).map_err(trouble::Trouble::into_error)?;
        imap::Imap::connect(&account, &secret, &stopper).map_err(refused)?;
        smtp::check(&account, &secret, &stopper).map_err(refused)?;
        self.store.write(|db| {
            let before = accounts::find(db, &account.id)?;
            let is_same = |it: MailAccount| (it.incoming, it.login);
            if before.is_some_and(|it| is_same(it) != is_same(account.clone())) {
                accounts::forget_uids(db, &account.id)?;
            }
            accounts::put(db, &account)
        })?;
        sync::start(self, &account.id);
        self.tell(MailNews::Accounts);
        self.accounts()
    }

    fn change_account(&self, new: &MailAccount) -> Result<MailAnswer, OsError> {
        self.store.write(|db| {
            let known = accounts::get(db, &new.id)?;
            let (name, signature) = (new.name.clone(), new.signature.clone());
            accounts::put(db, &MailAccount { name, signature, days: new.days, ..known })
        })?;
        // It reads its account again.
        if let Some(office) = self.office(&new.id) {
            office.stopper.hang_up();
            office.wish(|wishes| wishes.all = true);
        }
        self.accounts()
    }

    fn remove_account(&self, account: &str) -> Result<MailAnswer, OsError> {
        self.close_office(account);
        self.store.write(|db| accounts::remove(db, account))?;
        self.tokens.forget(account);
        forget_key(&self.keys, account)?;
        self.store.shrink()?;
        self.tell(MailNews::Accounts);
        self.tell(MailNews::Changed);
        self.accounts()
    }

    fn sign_in(&self, account: &MailAccount) -> Result<MailAnswer, OsError> {
        if account.sign_in != MailSignIn::Microsoft {
            return Err(OsError::Invalid(tr("this account has a password").into()));
        }
        self.tokens.sign_in(account, &*self.open_page)?;
        // An account that waits for this goes on.
        if let Some(office) = self.office(&account.id) {
            office.wish(|wishes| wishes.all = true);
        }
        Ok(MailAnswer::Done)
    }

    fn list(&self, query: MailQuery, first: usize, count: usize) -> Result<MailAnswer, OsError> {
        let now_ms = self.now_ms();
        let (total, rows) = self.store.read(|db| lists::list(db, &query, first, count, now_ms))?;
        Ok(MailAnswer::Rows { query, first, total, rows })
    }

    fn change(
        &self,
        threads: &[i64],
        change: &MailChange,
        place: Option<MailPlace>,
    ) -> Result<MailAnswer, OsError> {
        let now_ms = self.now_ms();
        let undo = self.store.write(|db| changes::change(db, threads, change, place, now_ms))?;
        self.tell_change();
        Ok(MailAnswer::Changed { undo, threads: threads.to_vec() })
    }

    /// The person changed something, so other windows and the servers should know.
    fn tell_change(&self) {
        self.send_tasks();
        self.ring_outbox();
        self.tell(MailNews::Changed);
        self.tell(MailNews::Accounts);
    }

    /// It belongs to the latest letter, so that the next one can have another hint.
    fn keep_hint(&self, thread: i64, action: Option<HintAction>) -> Result<MailAnswer, OsError> {
        let suggested = action.map(word).unwrap_or_default();
        self.store.write(|db| {
            let thread = threads::current(db, thread)?;
            let sql = "SELECT id FROM letters WHERE thread = ?1 AND seen_in != 0
                 ORDER BY at_ms DESC, id DESC LIMIT 1";
            let latest = row(db, sql, [thread], |row| row.get::<_, i64>(0))?;
            let sql = "UPDATE threads SET suggested = ?2, suggested_for = ?3 WHERE id = ?1";
            run(db, sql, params![thread, suggested, latest])
        })?;
        self.tell(MailNews::Changed);
        Ok(MailAnswer::Done)
    }
}

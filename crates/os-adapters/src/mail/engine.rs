//! What all parts of the mail engine share: the database, the keys, the clock and the accounts at work.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use os_core::language::{self, Language};
use os_core::mail::{MailAccount, MailNews, MailSignIn, MailState, TellNews};
use os_core::{OsError, mail_key, tr};

use super::line::Stopper;
use super::office::Office;
use super::secret::Secret;
use super::sign_in::Tokens;
use super::store::{Store, drafts, parcels, raws};
use super::trouble::Trouble;
use crate::secrets::Keys;

/// The time in milliseconds since 1970.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;
/// Opens a page in the web browser of the person.
pub type OpenPage = Arc<dyn Fn(&str) -> Result<(), OsError> + Send + Sync>;

/// How long somebody waits for the text of a letter that is only on the server.
const FETCH_PATIENCE: Duration = Duration::from_secs(120);
/// A letter that leaves this soon waits only so that the person can take it back.
pub const SECOND_THOUGHTS_MS: u64 = 15 * 1000;

pub struct Engine {
    pub store: Store,
    pub keys: Arc<Keys>,
    pub tokens: Tokens,
    pub clock: Clock,
    /// Draws letters as their senders designed them.
    pub browser: Option<PathBuf>,
    pub open_page: OpenPage,
    /// Ends the connections that send letters.
    pub stopper: Arc<Stopper>,
    offices: Mutex<BTreeMap<String, Arc<Office>>>,
    news: Mutex<Option<TellNews>>,
    language: Mutex<Language>,
    outbox: Mutex<Bell>,
    outbox_bell: Condvar,
}

/// What the thread of the outbox has to know.
#[derive(Default)]
struct Bell {
    /// There is something to look at.
    is_rung: bool,
    is_at_work: bool,
    /// SalmOS ends. What waits only for a few seconds leaves now.
    is_leaving: bool,
}

impl Engine {
    pub fn new(
        store: Store,
        keys: Arc<Keys>,
        tokens: Tokens,
        browser: Option<PathBuf>,
        clock: Clock,
        open_page: OpenPage,
    ) -> Self {
        Engine {
            store,
            keys,
            tokens,
            clock,
            browser,
            open_page,
            stopper: Arc::default(),
            offices: Mutex::default(),
            news: Mutex::default(),
            language: Mutex::default(),
            outbox: Mutex::default(),
            outbox_bell: Condvar::new(),
        }
    }

    pub fn now_ms(&self) -> u64 {
        (self.clock)()
    }

    pub fn tell(&self, news: MailNews) {
        let tell = lock(&self.news).clone();
        if let Some(tell) = tell {
            tell(news);
        }
    }

    pub fn set_news(&self, tell: TellNews) {
        *lock(&self.news) = Some(tell);
    }

    /// The threads of the engine speak the language of the last one who asked for something.
    pub fn learn_language(&self) {
        *lock(&self.language) = language::spoken();
    }

    pub fn speak(&self) {
        language::speak(*lock(&self.language));
    }

    pub fn office(&self, account: &str) -> Option<Arc<Office>> {
        lock(&self.offices).get(account).cloned()
    }

    pub fn offices(&self) -> Vec<Arc<Office>> {
        lock(&self.offices).values().cloned().collect()
    }

    /// Takes the place of an older office of the account, which ends.
    pub fn open_office(&self, account: &str) -> Arc<Office> {
        let office = Arc::new(Office::new(account));
        let before = lock(&self.offices).insert(account.into(), office.clone());
        if let Some(before) = before {
            before.stop();
        }
        office
    }

    pub fn close_office(&self, account: &str) {
        let office = lock(&self.offices).remove(account);
        if let Some(office) = office {
            office.stop();
        }
    }

    /// Ends all threads. Letters that wait only for the second thoughts of the person leave before that,
    /// if the server takes them in this time.
    pub fn stop(&self, patience: Duration) {
        self.empty_outbox(patience);
        self.stopper.stop();
        let offices = std::mem::take(&mut *lock(&self.offices));
        offices.values().for_each(|office| office.stop());
        self.ring_outbox();
    }

    pub fn state(&self, account: &str) -> MailState {
        self.office(account).map_or(MailState::Connecting, |office| office.state())
    }

    /// Wakes the thread that sends letters and brings back what was snoozed.
    pub fn ring_outbox(&self) {
        lock(&self.outbox).is_rung = true;
        self.outbox_bell.notify_all();
    }

    pub fn wait_for_outbox(&self, time: Duration) {
        let is_idle = |bell: &mut Bell| !bell.is_rung && !self.stopper.is_stopped();
        let waited = self.outbox_bell.wait_timeout_while(lock(&self.outbox), time, is_idle);
        waited.unwrap_or_else(PoisonError::into_inner).0.is_rung = false;
    }

    /// The thread of the outbox begins or ends.
    pub fn set_outbox_at_work(&self, is_at_work: bool) {
        lock(&self.outbox).is_at_work = is_at_work;
        self.outbox_bell.notify_all();
    }

    pub fn is_leaving(&self) -> bool {
        lock(&self.outbox).is_leaving
    }

    /// Waits until the thread of the outbox has sent what leaves soon, also the letter that it is sending
    /// right now.
    fn empty_outbox(&self, patience: Duration) {
        let until = self.now_ms() + SECOND_THOUGHTS_MS;
        let mut bell = lock(&self.outbox);
        if !bell.is_at_work || !self.store.read(|db| parcels::has_due(db, until)).unwrap_or(false) {
            return;
        }
        (bell.is_rung, bell.is_leaving) = (true, true);
        self.outbox_bell.notify_all();
        let is_busy = |bell: &mut Bell| bell.is_at_work;
        let _ended = self.outbox_bell.wait_timeout_while(bell, patience, is_busy);
    }

    /// The person did something that the server should know.
    pub fn send_tasks(&self) {
        for office in self.offices() {
            office.wish(|wishes| wishes.tasks = true);
        }
    }

    /// What proves to the servers who the person is.
    pub fn secret(&self, account: &MailAccount) -> Result<Secret, Trouble> {
        if account.sign_in == MailSignIn::Microsoft {
            return self.tokens.token(account, self.now_ms()).map(Secret::Token);
        }
        match self.keys.read(&mail_key(&account.id))? {
            Some(password) if !password.is_empty() => Ok(Secret::Password(password)),
            _ => Err(Trouble::Refused(tr("there is no password for this account yet").into())),
        }
    }

    /// Changes something about drafts, and tells when the number of those that came back is another one.
    pub fn write_drafts<T>(
        &self,
        write: impl FnOnce(&rusqlite::Connection) -> Result<T, OsError>,
    ) -> Result<T, OsError> {
        let (result, is_other) = self.store.write(|db| {
            let before = drafts::count_not_sent(db)?;
            let result = write(db)?;
            Ok((result, drafts::count_not_sent(db)? != before))
        })?;
        if is_other {
            self.tell(MailNews::Accounts);
        }
        Ok(result)
    }

    /// The whole letter, from the server when it is not here yet.
    pub fn raw(&self, letter: i64) -> Result<Vec<u8>, OsError> {
        let known = || {
            self.store.read(|db| {
                let raw = raws::get(db, letter)?;
                Ok((raw, super::store::letters::account_of(db, letter)?))
            })
        };
        let missing = || OsError::Invalid(tr("this letter is not here anymore").into());
        let account = match known()? {
            (Some(raw), _) => return Ok(raw),
            (None, account) => account.ok_or_else(missing)?,
        };
        let far = || {
            OsError::Web(
                tr("the text of this letter is still on the server, and there is no connection")
                    .into(),
            )
        };
        let office = self.office(&account).ok_or_else(far)?;
        office.fetch(letter).recv_timeout(FETCH_PATIENCE).map_err(|_| far())??;
        known()?.0.ok_or_else(missing)
    }
}

fn lock<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

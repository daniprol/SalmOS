//! What the threads of one account share: what somebody wants from them, how the account is, and how they
//! end.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use os_core::OsError;
use os_core::mail::MailState;

use super::line::Stopper;
use crate::lock::lock;

/// A letter whose text somebody waits for.
pub struct Fetch {
    pub letter: i64,
    pub answer: Sender<Result<(), OsError>>,
}

/// What the thread that speaks to the server should do next.
#[derive(Default)]
pub struct Wishes {
    /// There are tasks from the person.
    pub tasks: bool,
    /// Something changed in the inbox.
    pub inbox: bool,
    /// Look at all folders.
    pub all: bool,
    pub fetch: Vec<Fetch>,
}

impl Wishes {
    fn is_empty(&self) -> bool {
        !self.tasks && !self.inbox && !self.all && self.fetch.is_empty()
    }
}

/// The shared state of one account's worker threads: what they should do next (`Wishes`), its connection state,
/// and how to stop them.
pub struct Office {
    pub account: String,
    pub stopper: Arc<Stopper>,
    wishes: Mutex<Wishes>,
    bell: Condvar,
    state: Mutex<MailState>,
    /// Another connection hears of changes in the inbox.
    pub is_watched: AtomicBool,
    /// The clock when it began to look for new letters the last time that it could.
    looked_ms: AtomicU64,
}

impl Office {
    pub fn new(account: &str) -> Self {
        Office {
            account: account.into(),
            stopper: Arc::default(),
            wishes: Mutex::default(),
            bell: Condvar::new(),
            state: Mutex::new(MailState::Connecting),
            is_watched: AtomicBool::new(false),
            looked_ms: AtomicU64::new(0),
        }
    }

    pub fn wish(&self, wish: impl FnOnce(&mut Wishes)) {
        wish(&mut self.lock());
        self.bell.notify_all();
    }

    /// Asks for the text of a letter. The answer says when it is in the database.
    pub fn fetch(&self, letter: i64) -> Receiver<Result<(), OsError>> {
        let (answer, receiver) = channel();
        self.wish(|wishes| wishes.fetch.push(Fetch { letter, answer }));
        receiver
    }

    /// Waits until somebody wants something, at most for this long. Returns what they want.
    pub fn wait(&self, time: Duration) -> Wishes {
        let wishes = self.lock();
        let is_idle = |wishes: &mut Wishes| wishes.is_empty() && !self.is_stopped();
        let waited = self.bell.wait_timeout_while(wishes, time, is_idle);
        let (mut wishes, _) = waited.unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut wishes)
    }

    /// Waits for this long, whatever anybody wants. Only the end of the account is sooner.
    pub fn pause(&self, time: Duration) {
        let _ended =
            self.bell.wait_timeout_while(self.lock(), time, |_: &mut Wishes| !self.is_stopped());
    }

    pub fn take_fetches(&self) -> Vec<Fetch> {
        std::mem::take(&mut self.lock().fetch)
    }

    /// Whether something changed in the inbox. The next one who asks hears no.
    pub fn take_inbox(&self) -> bool {
        std::mem::take(&mut self.lock().inbox)
    }

    pub fn is_stopped(&self) -> bool {
        self.stopper.is_stopped()
    }

    /// Ends the threads of the account. They notice at once, also when they wait for the server.
    pub fn stop(&self) {
        self.stopper.stop();
        // Whoever is about to wait has the lock until then, and so hears the bell.
        drop(self.lock());
        self.bell.notify_all();
    }

    pub fn state(&self) -> MailState {
        lock(&self.state).clone()
    }

    /// Returns whether it was another one before.
    pub fn set_state(&self, state: MailState) -> bool {
        let mut known = lock(&self.state);
        let has_changed = *known != state;
        *known = state;
        has_changed
    }

    /// All letters that came until then are here.
    pub fn set_looked(&self, at_ms: u64) {
        self.looked_ms.store(at_ms, Ordering::SeqCst);
    }

    pub fn has_looked_since(&self, at_ms: u64) -> bool {
        self.looked_ms.load(Ordering::SeqCst) >= at_ms
    }

    pub fn set_watched(&self, is_watched: bool) -> bool {
        self.is_watched.swap(is_watched, Ordering::SeqCst)
    }

    fn lock(&self) -> MutexGuard<'_, Wishes> {
        lock(&self.wishes)
    }
}

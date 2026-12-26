//! The thread that sends letters when their time has come, and brings back what the person snoozed. What
//! was due while the computer was off leaves when it is on again.
//!
//! A letter is never sent twice. When SalmOS ends in the moment in which the server got it, nobody knows
//! whether it left, so it goes back to the person with these words.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use os_core::mail::{FolderRole, MailNews, MailPlace};
use os_core::{OsError, tr};

use super::engine::Engine;
use super::smtp::{Failure, send};
use super::store::drafts::{self, Parcel};
use super::store::letters::{Arrived, add, note_people, set_reply};
use super::store::tasks::{self, Kind, Task};
use super::store::{accounts, changes, lists, row, shelves, undo};
use super::tools::read_letter;
use super::trouble::Trouble;
use super::{advice, imap, saves_sent};

/// It looks at the clock at least this often, because the computer can sleep in between.
const LONGEST: Duration = Duration::from_secs(30);
/// The waits between tries to send a letter, in seconds.
const WAITS: [u64; 6] = [30, 60, 120, 300, 600, 1800];
/// A server that has no time for this many tries, about two days, never will.
const MOST_TRIES: u32 = 100;

pub fn start(engine: &Arc<Engine>) {
    let engine = engine.clone();
    thread::spawn(move || {
        engine.speak();
        let started = engine
            .give_back_interrupted()
            .and_then(|()| engine.store.write(|db| undo::forget_old(db, engine.now_ms())));
        if let Err(error) = started {
            eprintln!("mail: {error}");
        }
        while !engine.stopper.is_stopped() {
            engine.speak();
            let wait = engine.do_due().unwrap_or_else(|error| {
                eprintln!("mail: {error}");
                LONGEST
            });
            engine.wait_for_outbox(wait);
        }
    });
}

impl Engine {
    /// Does all that is due, and returns how long there is nothing to do.
    fn do_due(&self) -> Result<Duration, OsError> {
        self.wake_snoozed()?;
        while !self.stopper.is_stopped()
            && let Some(parcel) = self.store.read(|db| drafts::next_parcel(db, self.now_ms()))?
        {
            self.send_parcel(&parcel)?;
        }
        let next = self.store.read(|db| {
            let sql = "SELECT MIN(snoozed_ms) FROM threads WHERE snoozed_ms IS NOT NULL";
            let snoozed = row(db, sql, [], |row| row.get::<_, Option<i64>>(0))?.flatten();
            let snoozed = snoozed.and_then(|at| u64::try_from(at).ok());
            Ok(drafts::next_time(db)?.into_iter().chain(snoozed).min())
        })?;
        let left = next.map(|at| Duration::from_millis(at.saturating_sub(self.now_ms())));
        Ok(left.unwrap_or(LONGEST).min(LONGEST))
    }

    fn wake_snoozed(&self) -> Result<(), OsError> {
        let now_ms = self.now_ms();
        let is_due = |db: &rusqlite::Connection| {
            let sql = "SELECT 1 FROM threads WHERE snoozed_ms <= ?1 LIMIT 1";
            Ok(row(db, sql, [super::store::integer(now_ms)], |_| Ok(()))?.is_some())
        };
        if !self.store.read(is_due)? {
            return Ok(());
        }
        let back = self.store.write(|db| changes::wake(db, now_ms))?;
        let rows = self.store.read(|db| {
            let rows =
                back.iter().map(|thread| lists::row_of(db, *thread, MailPlace::Inbox, now_ms));
            Ok(rows.collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect::<Vec<_>>())
        })?;
        self.send_tasks();
        self.tell(MailNews::Changed);
        self.tell(MailNews::Accounts);
        if !rows.is_empty() {
            self.tell(MailNews::New { count: rows.len(), rows });
        }
        Ok(())
    }

    fn send_parcel(&self, parcel: &Parcel) -> Result<(), OsError> {
        let account = self.store.read(|db| accounts::get(db, &parcel.draft.account))?;
        let secret = match self.secret(&account) {
            Ok(secret) => secret,
            Err(Trouble::Refused(why)) => return self.give_back(parcel, &why),
            Err(trouble) => return self.postpone(parcel, &trouble.in_words()),
        };
        let mut before_last = || self.store.write(|db| drafts::set_sending(db, parcel.id));
        let sent = send(&account, &secret, &parcel.letter, &self.stopper, &mut before_last);
        match sent {
            Ok(()) => self.finish(parcel),
            // The person took it back, and has it already.
            Err(Failure::TakenBack) => Ok(()),
            Err(Failure::Refused(why)) => {
                self.tokens.forget(&account.id);
                let why = advice::for_person(&account, Trouble::Refused(why)).in_words();
                self.give_back(parcel, &why)
            }
            Err(Failure::Never(why)) => self.give_back(parcel, &why),
            Err(Failure::Unknown) => self.give_back(parcel, maybe_sent()),
            Err(Failure::Later(why)) if parcel.tries >= MOST_TRIES => self.give_back(parcel, &why),
            Err(Failure::Later(why)) => self.postpone(parcel, &why),
        }
    }

    fn postpone(&self, parcel: &Parcel, why: &str) -> Result<(), OsError> {
        let wait = WAITS[(parcel.tries as usize).min(WAITS.len() - 1)];
        let until = self.now_ms() + wait * 1000;
        self.store.write(|db| drafts::postpone(db, parcel.id, until, why))?;
        self.tell(MailNews::Changed);
        Ok(())
    }

    /// It is among the drafts again, and the person hears why.
    fn give_back(&self, parcel: &Parcel, why: &str) -> Result<(), OsError> {
        self.store.write(|db| {
            if parcel.kind == drafts::INVITE
                && let Some(letter) = parcel.draft.answers
            {
                set_reply(db, letter, None)?;
            }
            drafts::give_back(db, parcel.id, &parcel.kind, why)
        })?;
        self.tell(MailNews::NotSent { draft: parcel.id, problem: why.into() });
        self.tell(MailNews::Changed);
        Ok(())
    }

    /// The letters that were on their way when SalmOS ended.
    fn give_back_interrupted(&self) -> Result<(), OsError> {
        for (id, kind) in self.store.read(drafts::interrupted)? {
            self.store.write(|db| drafts::give_back(db, id, &kind, maybe_sent()))?;
            self.tell(MailNews::NotSent { draft: id, problem: maybe_sent().into() });
        }
        Ok(())
    }

    /// The letter is with the others that the person sent, at once.
    fn finish(&self, parcel: &Parcel) -> Result<(), OsError> {
        self.mark_original(&parcel.draft)?;
        let raw = parcel.letter.raw.as_slice();
        let (read, now_ms) = (read_letter(raw), self.now_ms());
        self.store.write(|db| {
            let account = accounts::get(db, &parcel.draft.account)?;
            let own = accounts::own_addresses(db)?;
            drafts::finish(db, parcel.id)?;
            let Some(sent) = accounts::with_role(db, &account.id, FolderRole::Sent)? else {
                return Ok(());
            };
            let arrived = Arrived {
                account: &account.id,
                folder: sent.id,
                uid: None,
                flags: imap::flag::READ,
                at_ms: now_ms,
                size: raw.len() as u64,
                bytes: raw,
                is_whole: true,
            };
            let added = add(db, &own, &arrived, &read, now_ms)?;
            note_people(db, &account.id, &own, &read, now_ms)?;
            if !saves_sent(&account) {
                let task = Task::new(added.letter, Kind::Append, sent.id, None);
                tasks::add(db, &account.id, None, &task)?;
            }
            shelves::refresh_all(db, &BTreeSet::from([added.thread]))
        })?;
        self.send_tasks();
        self.tell(MailNews::Sent { draft: parcel.id });
        self.tell(MailNews::Changed);
        Ok(())
    }
}

fn maybe_sent() -> &'static str {
    tr(
        "the connection ended in the last moment, so nobody knows whether this letter was sent. Look into \
        the folder of sent letters, or ask, before you send it again",
    )
}

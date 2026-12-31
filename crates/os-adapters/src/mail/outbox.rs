//! The thread that sends letters when their time has come, and brings back what the person snoozed. What
//! was due while the computer was off leaves when it is on again.
//!
//! A letter is never sent twice. When SalmOS ends in the moment in which the server got it, nobody knows
//! whether it left, so it goes back to the person with these words.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use os_core::mail::{FolderRole, MailAccount, MailNews, MailPlace, MailState};
use os_core::{OsError, tr};

use super::engine::{Engine, SECOND_THOUGHTS_MS};
use super::smtp::{Failure, send};
use super::store::accounts::{self, Folder};
use super::store::letters::{Arrived, add, note_people};
use super::store::parcels::{self, Parcel};
use super::store::tasks::{self, Kind, Task};
use super::store::{changes, lists, marks, reminders, row, shelves, undo};
use super::tools::read_letter;
use super::trouble::Trouble;
use super::{advice, imap, saves_sent};

/// It looks at the clock at least this often, because the computer can sleep in between.
const LONGEST: Duration = Duration::from_secs(30);
/// The waits between tries to send a letter, in seconds.
const WAITS: [u64; 6] = [30, 60, 120, 300, 600, 1800];
/// The least time that people have for an answer.
const LEAST_WAIT_MS: u64 = 24 * 60 * 60 * 1000;
/// A server that has no time for this many tries, about two days, never will.
const MOST_TRIES: u32 = 100;

pub fn start(engine: &Arc<Engine>) {
    let engine = engine.clone();
    engine.set_outbox_at_work(true);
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
            let is_leaving = engine.is_leaving();
            let wait = engine.do_due(is_leaving).unwrap_or_else(|error| {
                eprintln!("mail: {error}");
                LONGEST
            });
            if is_leaving {
                break;
            }
            engine.wait_for_outbox(wait);
        }
        engine.set_outbox_at_work(false);
    });
}

impl Engine {
    /// Does all that is due, and returns how long there is nothing to do. When SalmOS ends, a letter that
    /// waits only for a few seconds is due too.
    fn do_due(&self, is_leaving: bool) -> Result<Duration, OsError> {
        if !is_leaving {
            self.wake_snoozed()?;
            self.bring_back_unanswered()?;
        }
        let ahead_ms = if is_leaving { SECOND_THOUGHTS_MS } else { 0 };
        while !self.stopper.is_stopped()
            && let Some(parcel) =
                self.store.read(|db| parcels::next_parcel(db, self.now_ms() + ahead_ms))?
        {
            self.send_parcel(&parcel)?;
        }
        let next = self.store.read(|db| {
            let sql = "SELECT MIN(snoozed_ms) FROM threads WHERE snoozed_ms IS NOT NULL";
            let snoozed = row(db, sql, [], |row| row.get::<_, Option<i64>>(0))?.flatten();
            let snoozed = snoozed.and_then(|at| u64::try_from(at).ok());
            let unanswered = reminders::next_time(db, self.now_ms())?;
            Ok(parcels::next_time(db)?.into_iter().chain(snoozed).chain(unanswered).min())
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
        let back = self.store.write(|db| marks::wake(db, now_ms))?;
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

    /// Letters that should have an answer by now. Before one comes back, SalmOS looks if the answer is on the server.
    fn bring_back_unanswered(&self) -> Result<(), OsError> {
        let now_ms = self.now_ms();
        let mut has_changed = false;
        for due in self.store.read(|db| reminders::due(db, now_ms))? {
            let Some(office) = self.office(&due.account) else { continue };
            if office.has_looked_since(u64::try_from(due.reminder.due_ms).unwrap_or(0)) {
                self.store.write(|db| reminders::bring_back(db, &due, now_ms))?;
                has_changed = true;
            } else if office.state() == MailState::Ready {
                office.wish(|wishes| wishes.all = true);
            }
        }
        if has_changed {
            self.send_tasks();
            self.tell(MailNews::Changed);
            self.tell(MailNews::Accounts);
        }
        Ok(())
    }

    fn send_parcel(&self, parcel: &Parcel) -> Result<(), OsError> {
        let (id, turn) = (parcel.id, parcel.turn);
        let account = self.store.read(|db| accounts::get(db, &parcel.draft.account))?;
        let secret = match self.secret(&account) {
            Ok(secret) => secret,
            Err(Trouble::Refused(why)) => return self.give_back(id, turn, &why),
            Err(trouble) => return self.postpone(parcel, &trouble.in_words()),
        };
        let mut before_last = || self.store.write(|db| parcels::set_sending(db, id, turn));
        let sent = send(&account, &secret, &parcel.letter, &self.stopper, &mut before_last);
        match sent {
            Ok(()) => self.finish(parcel),
            // The person took it back, and has it already.
            Err(Failure::TakenBack) => Ok(()),
            Err(Failure::Refused(why)) => {
                self.tokens.forget(&account.id);
                let why = advice::for_person(&account, Trouble::Refused(why)).in_words();
                self.give_back(id, turn, &why)
            }
            Err(Failure::Never(why)) => self.give_back(id, turn, &why),
            Err(Failure::Unknown) => self.give_back(id, turn, maybe_sent()),
            // SalmOS ended the connection itself, before the last word.
            Err(Failure::Later(_)) if self.stopper.is_stopped() => {
                self.store.write(|db| parcels::leave_waiting(db, id, turn))
            }
            Err(Failure::Later(why)) if parcel.tries >= MOST_TRIES => {
                self.give_back(id, turn, &why)
            }
            Err(Failure::Later(why)) => self.postpone(parcel, &why),
        }
    }

    fn postpone(&self, parcel: &Parcel, why: &str) -> Result<(), OsError> {
        let wait = WAITS[(parcel.tries as usize).min(WAITS.len() - 1)];
        let until = self.now_ms() + wait * 1000;
        self.store.write(|db| parcels::postpone(db, parcel.id, parcel.turn, until, why))?;
        self.tell(MailNews::Changed);
        Ok(())
    }

    /// It is among the drafts again, and the person hears why.
    fn give_back(&self, id: i64, turn: u32, why: &str) -> Result<(), OsError> {
        if self.write_drafts(|db| parcels::give_back(db, id, turn, why))? {
            self.tell(MailNews::NotSent { draft: id, problem: why.into() });
            self.tell(MailNews::Changed);
        }
        Ok(())
    }

    /// The letters that were on their way when SalmOS ended.
    fn give_back_interrupted(&self) -> Result<(), OsError> {
        let interrupted = self.store.read(parcels::interrupted)?;
        interrupted.iter().try_for_each(|(id, turn)| self.give_back(*id, *turn, maybe_sent()))
    }

    /// The letter is with the others that the person sent, at once.
    fn finish(&self, parcel: &Parcel) -> Result<(), OsError> {
        self.mark_original(&parcel.draft)?;
        let raw = parcel.letter.raw.as_slice();
        let (read, now_ms) = (read_letter(raw), self.now_ms());
        self.store.write(|db| {
            let account = accounts::get(db, &parcel.draft.account)?;
            let own = accounts::own_addresses(db)?;
            parcels::finish(db, parcel.id, parcel.turn)?;
            let Some(sent) = folder_for_sent(db, &account)? else { return Ok(()) };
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
            // A letter that left late still has a day to be answered.
            let remind_ms = parcel.draft.remind_ms.map(|at| at.max(now_ms + LEAST_WAIT_MS));
            reminders::follow_sent(db, added.thread, added.letter, remind_ms)?;
            shelves::refresh_all(db, &BTreeSet::from([added.thread]))
        })?;
        self.send_tasks();
        self.tell(MailNews::Sent { draft: parcel.id });
        self.tell(MailNews::Changed);
        Ok(())
    }
}

/// Where a sent letter is kept. A server that keeps it itself has its own place for it.
fn folder_for_sent(
    db: &rusqlite::Connection,
    account: &MailAccount,
) -> Result<Option<Folder>, OsError> {
    if !saves_sent(account) {
        return changes::folder_for(db, &account.id, FolderRole::Sent).map(Some);
    }
    let sent = accounts::with_role(db, &account.id, FolderRole::Sent)?;
    sent.map_or_else(|| accounts::with_role(db, &account.id, FolderRole::All), |it| Ok(Some(it)))
}

fn maybe_sent() -> &'static str {
    tr(
        "the connection ended in the last moment, so nobody knows whether this letter was sent. Look into \
        the folder of sent letters, or ask, before you send it again",
    )
}

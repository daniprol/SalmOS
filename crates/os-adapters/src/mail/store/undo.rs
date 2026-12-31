//! Takes back what the person did with conversations. What the server hasn't heard of yet, it never hears
//! of. For the rest there are tasks that do the opposite.

use std::collections::BTreeSet;

use os_core::mail::FolderRole;
use os_core::{OsError, tr};
use rusqlite::{Connection, params};

use super::changes::Step;
use super::marks::{Spot, add_place, flag_name, remove_place, set_flag, set_snooze, spots};
use super::reminders::{self, Reminder};
use super::shelves::bit;
use super::tasks::{self, Kind, Task};
use super::{accounts, integer, letters, row, run, shelves};

/// What nobody took back for this long stays as it is.
const LASTS_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// Returns the conversations that are as before again.
pub fn undo(db: &Connection, change: i64, now_ms: u64) -> Result<Vec<i64>, OsError> {
    let steps = row(db, "SELECT steps FROM changes WHERE id = ?1", [change], |row| {
        row.get::<_, String>(0)
    })?;
    let steps =
        steps.ok_or_else(|| OsError::Invalid(tr("this can't be taken back anymore").into()))?;
    let steps: Vec<Step> = serde_json::from_str(&steps)?;
    run(db, "DELETE FROM changes WHERE id = ?1", [change])?;
    let mut threads = BTreeSet::new();
    for step in steps.iter().rev() {
        let letter = match step {
            Step::Snooze { thread, before, back } => {
                let thread = super::threads::current(db, *thread)?;
                set_snooze(db, thread, *before, *back)?;
                threads.insert(thread);
                continue;
            }
            Step::Mark { letter, .. }
            | Step::Move { letter, .. }
            | Step::Copy { letter, .. }
            | Step::Remind { letter, .. } => *letter,
        };
        // The letter can be gone in the meantime.
        let (Some(account), Some(thread)) =
            (letters::account_of(db, letter)?, letters::thread_of(db, letter)?)
        else {
            continue;
        };
        take_back(db, &account, step, now_ms)?;
        threads.insert(thread);
    }
    // Words for the filter of the server, which are in no step.
    let waiting = "DELETE FROM tasks WHERE change = ?1 AND is_running = 0
         AND kind IN ('mark', 'unmark') AND flags IN ('$Junk', '$NotJunk')";
    run(db, waiting, [change])?;
    shelves::refresh_all(db, &threads)?;
    Ok(threads.into_iter().collect())
}

fn take_back(db: &Connection, account: &str, step: &Step, now_ms: u64) -> Result<(), OsError> {
    match step {
        Step::Mark { letter, flag, set, tasks } => {
            set_flag(db, *letter, *flag, !set)?;
            for task in tasks {
                let sql = "SELECT folder, uid FROM tasks WHERE id = ?1";
                let known = row(db, sql, [task], |row| Ok((row.get(0)?, row.get(1)?)))?;
                if tasks::take_back(db, *task)? {
                    continue;
                }
                let place = spots(db, *letter)?.first().map(|it| (it.folder, it.uid));
                if let Some((folder, uid)) = known.or(place) {
                    let kind = if *set { Kind::Unmark } else { Kind::Mark };
                    let flags = flag_name(*flag).into();
                    let task = Task { flags, ..Task::new(*letter, kind, folder, uid) };
                    tasks::add(db, account, None, &task)?;
                }
            }
        }
        Step::Move { letter, from, to, is_new_there, dropped, task } => {
            let uid = place_uid(db, *letter, *to)?;
            if *is_new_there {
                remove_place(db, *letter, *to)?;
            }
            if tasks::take_back(db, *task)? {
                for spot in std::iter::once(from).chain(dropped) {
                    add_place(db, *letter, spot.folder, spot.uid, spot.flags, now_ms)?;
                }
                return Ok(());
            }
            add_place(db, *letter, from.folder, None, from.flags, now_ms)?;
            let kind = if *is_new_there { Kind::Move } else { Kind::Copy };
            let back = Task { target: Some(from.folder), ..Task::new(*letter, kind, *to, uid) };
            tasks::add(db, account, None, &back)?;
            dropped.iter().try_for_each(|spot| label(db, account, *letter, from, spot, now_ms))?;
        }
        Step::Copy { letter, to, task } => {
            let uid = place_uid(db, *letter, *to)?;
            remove_place(db, *letter, *to)?;
            if !tasks::take_back(db, *task)?
                && let Some(all) = accounts::with_role(db, account, FolderRole::All)?
            {
                // With labels, this takes only the label away.
                let target = Some(all.id);
                let task = Task { target, ..Task::new(*letter, Kind::Move, *to, uid) };
                tasks::add(db, account, None, &task)?;
            }
        }
        Step::Remind { letter, before: (due_ms, is_back) } => {
            reminders::put(db, Reminder { letter: *letter, due_ms: *due_ms, is_back: *is_back })?;
        }
        Step::Snooze { .. } => {}
    }
    Ok(())
}

/// Gives a letter a label again that it lost in the trash. `All Mail` it gets on its own.
fn label(
    db: &Connection,
    account: &str,
    letter: i64,
    from: &Spot,
    lost: &Spot,
    now_ms: u64,
) -> Result<(), OsError> {
    add_place(db, letter, lost.folder, None, lost.flags, now_ms)?;
    if lost.bit == bit::ALL {
        return Ok(());
    }
    let copy =
        Task { target: Some(lost.folder), ..Task::new(letter, Kind::Copy, from.folder, None) };
    tasks::add(db, account, None, &copy).map(|_| ())
}

fn place_uid(db: &Connection, letter: i64, folder: i64) -> Result<Option<u32>, OsError> {
    let sql = "SELECT uid FROM places WHERE letter = ?1 AND folder = ?2 LIMIT 1";
    Ok(row(db, sql, params![letter, folder], |row| row.get(0))?.flatten())
}

/// Forgets changes that are too old to be taken back.
pub fn forget_old(db: &Connection, now_ms: u64) -> Result<(), OsError> {
    let sql = "DELETE FROM changes WHERE at_ms < ?1";
    run(db, sql, [integer(now_ms.saturating_sub(LASTS_MS))]).map(|_| ())
}

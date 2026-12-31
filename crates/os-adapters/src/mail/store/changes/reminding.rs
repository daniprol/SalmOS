//! What a change does with letters that come back when nobody answers.

use os_core::OsError;
use os_core::mail::MailChange;

use super::{Item, Step, Work};
use crate::mail::store::integer;
use crate::mail::store::reminders::{self, Reminder};
use crate::mail::store::shelves::bit;

impl Work<'_> {
    /// Whether nothing else has to be done. A conversation that is only in the inbox because nobody answered has no
    /// letter there on the server, so nothing moves.
    pub(super) fn change_reminders(
        &mut self,
        thread: i64,
        change: &MailChange,
        items: &[Item],
    ) -> Result<bool, OsError> {
        let mut spots = items.iter().flat_map(|item| &item.spots);
        let is_in_inbox = spots.any(|spot| spot.bit == bit::INBOX);
        let is_only_own = items.iter().all(|item| item.is_own);
        let known = reminders::of_thread(self.db, thread)?;
        for Reminder { letter, due_ms, is_back } in &known {
            let new = match change {
                MailChange::StopWaiting | MailChange::Trash | MailChange::Spam => None,
                MailChange::Archive | MailChange::Move(_) if *is_back => None,
                MailChange::Snooze(until) if *is_back || !is_in_inbox => {
                    Some((integer(*until), false))
                }
                MailChange::Inbox if !is_back && is_only_own => Some((integer(self.now_ms), true)),
                _ => continue,
            };
            match new {
                Some((due_ms, is_back)) => {
                    reminders::put(self.db, Reminder { letter: *letter, due_ms, is_back })?;
                }
                None => reminders::remove(self.db, *letter)?,
            }
            self.steps.push(Step::Remind { letter: *letter, before: (*due_ms, *is_back) });
        }
        Ok(match change {
            MailChange::StopWaiting => true,
            MailChange::Snooze(_) => !known.is_empty() && !is_in_inbox,
            MailChange::Inbox => !known.is_empty() && !is_in_inbox && is_only_own,
            _ => false,
        })
    }
}

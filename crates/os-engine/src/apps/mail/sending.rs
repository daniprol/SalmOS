//! The moment before a letter leaves: what could be forgotten, and the way to the outbox.
//!
//! Only the click of the person gets here, and the whole letter goes with it. So what leaves is what was
//! on the screen at that moment, also when an agent wrote it.

use os_core::mail::Draft;
use os_core::{Command, MailAction, tr};

use super::model::{Model, TimeFor, mail};
use super::writing::Doubt;

/// Words for a file that comes with a letter, in the languages of SalmOS. All in small letters.
const FILE_WORDS: [&str; 14] = [
    "attach",
    "adjunt",
    "anexo",
    "anexa",
    "anexad",
    "pièce jointe",
    "ci-joint",
    "en pièce",
    "allegat",
    "in allegato",
    "anhang",
    "angehängt",
    "im anhang",
    "anbei",
];

impl Model {
    /// 0 for the usual few seconds, in which the person can take it back.
    pub fn send(&mut self, at_ms: u64) -> Vec<Command> {
        let leaves_ms = at_ms.max(self.times.now_ms);
        let Some(writing) = self.writing() else { return Vec::new() };
        let had_doubt = writing.doubt.take().is_some();
        let doubt =
            doubt_about(&writing.draft, leaves_ms).filter(|(_, is_wrong)| *is_wrong || !had_doubt);
        if let Some((doubt, _)) = doubt {
            writing.doubt = Some(Doubt { text: doubt.into(), at_ms });
            return Vec::new();
        }
        let draft = writing.draft.clone();
        // The gate lets no guest send it, so the letter stays where it is.
        if !self.is_guest {
            self.after_send();
        }
        vec![mail(MailAction::Send { draft, at_ms })]
    }

    /// The menu with the moments for later.
    pub fn send_later(&mut self, index: usize) -> Vec<Command> {
        match self.times.choices().get(index).copied() {
            Some(later) => {
                let at_ms = self.times.moment(later);
                self.send(at_ms)
            }
            None => {
                self.asks_time = Some(TimeFor::Send);
                Vec::new()
            }
        }
    }
}

/// What the person may have forgotten in a letter that leaves then, and whether it can't leave like this at all.
fn doubt_about(draft: &Draft, leaves_ms: u64) -> Option<(&'static str, bool)> {
    let Draft { to, cc, bcc, subject, body, files, .. } = draft;
    if [to, cc, bcc].iter().all(|line| line.trim().is_empty()) {
        return Some((tr("Who should get it? Write an address in To."), true));
    }
    let words = body.to_lowercase();
    if files.is_empty() && FILE_WORDS.iter().any(|word| words.contains(word)) {
        return Some((tr("You write about a file, but there is none."), false));
    }
    if subject.trim().is_empty() {
        return Some((tr("It has no subject."), false));
    }
    if draft.remind_ms.is_some_and(|at_ms| at_ms <= leaves_ms) {
        return Some((
            tr("It would come back before anybody can answer. Choose a later day."),
            true,
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_that_is_not_finished_is_noticed() {
        let fine = Draft {
            to: "ana@example.org".into(),
            subject: "Lunch".into(),
            body: "Are you free?".into(),
            ..Draft::default()
        };
        assert_eq!(doubt_about(&fine, 5), None);
        let is_wrong = |draft: Draft| doubt_about(&draft, 5).map(|(_, is_wrong)| is_wrong);
        assert_eq!(is_wrong(Draft { to: " ".into(), ..fine.clone() }), Some(true));
        assert_eq!(is_wrong(Draft { subject: String::new(), ..fine.clone() }), Some(false));
        let remind_ms = Some(5);
        assert_eq!(is_wrong(Draft { remind_ms, ..fine.clone() }), Some(true));
        for body in ["See the attached plan", "Te envío el plan adjunto", "Der Plan ist im Anhang"]
        {
            assert_eq!(
                is_wrong(Draft { body: body.into(), ..fine.clone() }),
                Some(false),
                "{body}"
            );
        }
    }
}

//! The button in the line at the bottom: undo, take a letter back, or agree to something first.

use os_core::mail::{MailChange, MailPlace, MailQuery};
use os_core::{Command, MailAction, tr};

use super::model::{Model, Offer, Page, mail};
use crate::apps::file_kinds::opens_path;
use crate::apps::widgets::browse;
use crate::apps::widgets::send;

impl Model {
    /// The button of the line at the bottom.
    pub fn take_offer(&mut self) -> Vec<Command> {
        let Some(offer) = self.notice.take().and_then(|notice| notice.offer) else {
            return Vec::new();
        };
        match offer {
            Offer::Undo(change) => vec![mail(MailAction::Undo { change })],
            Offer::Unsend(draft) => vec![mail(MailAction::Unsend { draft })],
            Offer::Go(url) => vec![browse(&url)],
            Offer::ShowFile(path) => vec![send("os.open", opens_path(&path, false))],
            Offer::OldDraft { draft, number } => self.bring_back(*draft, number),
            Offer::Drop(drafts) => {
                self.marked.clear();
                self.chosen = None;
                drafts.into_iter().map(|draft| mail(MailAction::DropDraft { draft })).collect()
            }
            Offer::Delete(threads) => {
                self.marked = threads.into_iter().collect();
                self.change(MailChange::Delete)
            }
            Offer::Drafts => {
                let commands = self.leave_for(Page::Letters);
                let query = MailQuery { place: MailPlace::Drafts, ..MailQuery::default() };
                [commands, self.go(query)].concat()
            }
        }
    }
}

impl Offer {
    /// Whether it only brings back what was there before, so that a key can do it.
    pub fn goes_back(&self) -> bool {
        matches!(self, Offer::Undo(_) | Offer::Unsend(_) | Offer::OldDraft { .. })
    }

    pub fn in_words(&self) -> &'static str {
        match self {
            Offer::Undo(_) | Offer::OldDraft { .. } => tr("Undo"),
            Offer::Unsend(_) => tr("Take it back"),
            Offer::Go(_) => tr("Open it anyway"),
            Offer::ShowFile(_) => tr("Open"),
            Offer::Drop(_) => tr("Throw away"),
            Offer::Delete(_) => tr("Delete for ever"),
            Offer::Drafts => tr("Go to Drafts"),
        }
    }
}

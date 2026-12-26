//! Letters on their way to the disk. Every change saves, so nothing is lost when the window closes.

use os_core::mail::{Draft, MailPlace};
use os_core::{Command, MailAction};

use super::model::{Model, Offer, Page, mail};
use super::writing::Writing;

impl Writing {
    /// Whether everything is on the disk. The files get there in their own way.
    pub fn is_kept(&self) -> bool {
        self.kept.as_ref().is_some_and(|kept| {
            let (id, files) = (kept.id, kept.files.clone());
            Draft { id, files, ..self.draft.clone() } == *kept
        })
    }

    /// Saves what is there now, or as soon as the last save is done.
    pub fn save(&mut self) -> Vec<Command> {
        self.is_untouched = false;
        // Without an account it waits for one, see `give_account`.
        if self.on_way.is_some() || self.is_kept() || self.draft.account.is_empty() {
            return Vec::new();
        }
        self.on_way = Some(self.draft.clone());
        vec![mail(MailAction::KeepDraft { draft: self.draft.clone() })]
    }
}

impl Model {
    /// Tries again what could not be saved when it left the screen.
    pub fn save_left(&mut self) -> Vec<Command> {
        self.leaving.iter_mut().flat_map(Writing::save).collect()
    }

    /// Whether some words would be lost without the window.
    pub fn is_saving(&self) -> bool {
        let is_open = |it: &Writing| !it.is_empty() && !it.is_kept();
        !self.leaving.is_empty() || matches!(&self.page, Page::Write(writing) if is_open(writing))
    }

    /// The accounts are here. A letter that an agent began before has none yet.
    pub fn give_account(&mut self) -> Vec<Command> {
        let account = self.usual_account();
        let page = match &mut self.page {
            Page::Write(writing) => Some(&mut **writing),
            _ => None,
        };
        let letters = page.into_iter().chain(&mut self.leaving);
        let without = letters.filter(|it| it.draft.account.is_empty() && !it.is_empty());
        without
            .flat_map(|writing| {
                writing.draft.account.clone_from(&account);
                writing.save()
            })
            .collect()
    }

    /// Takes out the letter that this save is from. Its words say which one that is, because new letters
    /// have no id yet. Also returns whether it had left the screen.
    fn take_saving(&mut self, sent: &Draft) -> Option<(Writing, bool)> {
        let is_it = |it: &Writing| it.on_way.as_ref() == Some(sent);
        if let Some(at) = self.leaving.iter().position(is_it) {
            return Some((self.leaving.remove(at), true));
        }
        match std::mem::take(&mut self.page) {
            Page::Write(writing) if is_it(&writing) => Some((*writing, false)),
            page => {
                self.page = page;
                None
            }
        }
    }

    pub fn take_saved(&mut self, sent: Draft, kept: Draft) -> Vec<Command> {
        // It was sent or thrown away in the meantime.
        let Some((mut writing, has_left)) = self.take_saving(&sent) else { return Vec::new() };
        let id = kept.id;
        if writing.is_dropped {
            return vec![mail(MailAction::DropDraft { draft: id })];
        }
        if let Some(Offer::OldDraft { draft, number }) =
            self.notice.as_mut().and_then(|notice| notice.offer.as_mut())
            && *number == writing.number
        {
            draft.id = id;
        }
        (writing.on_way, writing.draft.id) = (None, id);
        writing.kept = Some(Draft { id, ..sent });
        let mut commands = writing.save();
        let path = writing.waits.take();
        commands.extend(path.map(|path| mail(MailAction::AttachFile { draft: id, path })));
        if !has_left {
            self.page = Page::Write(Box::new(writing));
        } else if writing.on_way.is_some() {
            self.leaving.push(writing);
        }
        if self.query.place == MailPlace::Drafts {
            commands.extend(self.load_list());
        }
        commands
    }

    /// A save failed. Whether that is a problem for the person.
    pub fn take_unsaved(&mut self, sent: &Draft) -> bool {
        let Some((mut writing, has_left)) = self.take_saving(sent) else { return false };
        if writing.is_dropped {
            return false;
        }
        // The file goes only with the save of whoever chose it, see `attach`.
        (writing.on_way, writing.waits) = (None, None);
        match has_left && !matches!(self.page, Page::Letters) {
            true => self.leaving.push(writing),
            // They see the words that are not on the disk.
            false => self.page = Page::Write(Box::new(writing)),
        }
        true
    }
}

//! One letter for each thing that the person does all day.

use os_core::mail::MailChange;
use os_core::{Command, to_translate, tr};

use super::model::{Model, Next, Notice, Offer, Page};
use super::times::TOMORROW;

/// For the page that explains them.
pub const KEYS: [(&str, &str); 18] = [
    ("J  K", to_translate("The next or the previous conversation")),
    ("Enter  O", to_translate("Open it")),
    ("Space  X", to_translate("Choose several")),
    ("E", to_translate("act|Archive")),
    ("#  Delete", to_translate("Move to the trash")),
    ("Z", to_translate("Undo the last change here")),
    ("S", to_translate("Add a star, or take it away")),
    ("U", to_translate("Mark as unread, or as read")),
    ("H", to_translate("Snooze until tomorrow morning")),
    ("!", to_translate("This is spam")),
    ("Tab", to_translate("Do what the dotted button in the row says")),
    ("R  A", to_translate("Reply, to one or to all")),
    ("F", to_translate("letter|Forward")),
    ("C", to_translate("Write a new letter")),
    ("Ctrl+Enter", to_translate("Send the letter that you write")),
    ("/", to_translate("Search")),
    ("Q", to_translate("Close the letter")),
    ("?", to_translate("Show these keys")),
];

impl Model {
    pub fn press(&mut self, key: &str) -> Vec<Command> {
        match key.to_lowercase().as_str() {
            "j" => return self.step(1),
            "k" => return self.step(-1),
            "o" => return self.chosen.map_or(Vec::new(), |thread| self.show(thread)),
            "x" => {
                if let Some(thread) = self.chosen
                    && !self.marked.remove(&thread)
                {
                    self.marked.insert(thread);
                }
            }
            // Nobody can bring a draft back.
            "#" | "delete" if self.has_drafts() => {
                let drafts = self.targets();
                if !drafts.is_empty() {
                    let ask = Notice::of(tr("Throw away what you wrote?"));
                    self.notice = Some(ask.with(Offer::Drop(drafts)));
                }
            }
            "e" => return self.change(MailChange::Archive),
            "#" | "delete" => return self.change(MailChange::Trash),
            "!" => return self.change(MailChange::Spam),
            "s" => {
                let targets = self.targets();
                let is_starred = |it: &i64| self.row(*it).is_some_and(|row| row.starred);
                let any = targets.iter().any(is_starred);
                return self.change(MailChange::Star(!any));
            }
            "u" => {
                let targets = self.targets();
                let is_unread = |it: &i64| self.row(*it).is_some_and(|row| row.unread);
                let any = targets.iter().any(is_unread);
                return self.change(MailChange::Read(any));
            }
            "h" => return self.snooze(TOMORROW),
            "z" => {
                let offer = self.notice.as_ref().and_then(|notice| notice.offer.as_ref());
                if offer.is_some_and(Offer::goes_back) {
                    return self.take_offer();
                }
            }
            "r" => return self.begin(Next::Reply),
            "a" => return self.begin(Next::ReplyAll),
            "f" => return self.begin(Next::Forward),
            "c" => return self.write_new(""),
            "/" => self.search_number += 1,
            "q" => {
                self.open = None;
                return self.leave_for(Page::Letters);
            }
            "?" => return self.leave_for(Page::Keys),
            _ => {}
        }
        Vec::new()
    }

    /// Goes to a row beside the chosen one, and opens it when a letter is open.
    fn step(&mut self, step: isize) -> Vec<Command> {
        // The rows are still those of the place before, and their numbers mean something else here.
        if !self.list.is_known {
            return Vec::new();
        }
        let rows = &self.list.rows;
        let at = rows.iter().position(|row| Some(row.thread) == self.chosen);
        let next = match at {
            Some(at) => at.saturating_add_signed(step),
            None => 0,
        };
        let Some(thread) = rows.get(next).map(|row| row.thread) else { return Vec::new() };
        self.choose(thread)
    }

    /// Chooses a row. Beside an open letter it opens too, so that the buttons are about what shows.
    pub fn choose(&mut self, thread: i64) -> Vec<Command> {
        self.chosen = Some(thread);
        if self.open.is_some() && !self.has_drafts() {
            return self.open_thread(thread, false);
        }
        Vec::new()
    }
}

//! What did not work, said where it belongs, and the letters that could not be sent.

use os_core::mail::Draft;
use os_core::{Command, MailAction, tr, tr_with};

use super::model::{Model, Notice, Offer, Page};
use super::writing::Writing;
use crate::apps::widgets::shorten;

impl Model {
    /// What the window says about it when it opens.
    pub fn not_sent_in_words(&self) -> Option<Notice> {
        let text = match self.not_sent {
            0 => return None,
            1 => tr("A letter was not sent. It is in Drafts").into(),
            count => {
                tr_with("{count} letters were not sent. They are in Drafts", &[("count", &count)])
            }
        };
        Some(Notice::error(text).with(Offer::Drafts))
    }

    pub fn take_problem(&mut self, action: MailAction, problem: String) -> Vec<Command> {
        match action {
            MailAction::Accounts => {
                self.is_ready = true;
                self.accounts_asked.end();
            }
            MailAction::List { .. } => {
                // The rows are those of the place before.
                let is_old = self.list.asked.end();
                (self.list.rows, self.list.total) = (Vec::new(), 0);
                if is_old {
                    return self.load_list();
                }
            }
            MailAction::Open { thread } => {
                if let Some(open) = self.open.as_mut().filter(|open| open.thread == thread) {
                    open.asked.end();
                    if open.letters.is_empty() {
                        (self.open, self.begins) = (None, None);
                    }
                }
            }
            MailAction::FindServers { .. }
            | MailAction::AddAccount { .. }
            | MailAction::SignIn { .. } => {
                if let Page::Setup(form) = &mut self.page {
                    form.busy.clear();
                    form.problem = problem;
                    return Vec::new();
                }
            }
            MailAction::Original { letter, .. } => {
                if let Some(open) = &mut self.open {
                    open.original.take_if(|original| original.letter == letter);
                }
            }
            MailAction::FindPeople { words } => return self.take_people(&words, Vec::new()),
            MailAction::KeepDraft { draft } if !self.take_unsaved(&draft) => return Vec::new(),
            // Nothing is lost: the person sees the letter again, with the reason.
            MailAction::Send { draft, .. } => {
                return self.write(Writing::new(Draft { problem, ..draft }));
            }
            // The person didn't ask for it, and nothing is missing without it.
            MailAction::AskHint { .. } | MailAction::KeepHint { .. } => return Vec::new(),
            MailAction::Answer { .. } | MailAction::Forward { .. } => {
                self.words_for(&action);
            }
            _ => {}
        }
        self.notice = Some(Notice::error(shorten(&problem, 300)));
        Vec::new()
    }
}

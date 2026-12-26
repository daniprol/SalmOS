//! Asking the engine for what the window shows: one question at a time, and again when the answer is too
//! old already.

use os_core::mail::{MailQuery, MailRow};
use os_core::{Command, MailAction};

use super::model::{Model, Notice, Offer, mail};

/// How many conversations it gets at once.
const PAGE: usize = 100;

/// Something that the engine was asked for and can be needed again before it answers.
#[derive(Default, Clone, Copy)]
pub struct Asked {
    is_busy: bool,
    again: bool,
}

/// A part of a long list.
#[derive(Default)]
pub struct List {
    pub first: usize,
    pub total: usize,
    pub rows: Vec<MailRow>,
    /// These are the rows of the place that is chosen now, and not still those of the one before.
    pub is_known: bool,
    pub asked: Asked,
    /// The rows that are wanted, when they are not those that are here.
    pub wanted: Option<(usize, usize)>,
}

impl Asked {
    /// Whether to ask now. Otherwise somebody else asks when the answer is here.
    pub fn begin(&mut self) -> bool {
        self.again |= self.is_busy;
        !std::mem::replace(&mut self.is_busy, true)
    }

    /// The answer is here. Whether it is too old already.
    pub fn end(&mut self) -> bool {
        self.is_busy = false;
        std::mem::take(&mut self.again)
    }
}

impl Model {
    /// Asks for the accounts again.
    pub fn load_accounts(&mut self) -> Vec<Command> {
        self.accounts_asked.begin().then(|| mail(MailAction::Accounts)).into_iter().collect()
    }

    /// Asks for the list again, around what it shows now.
    pub fn load_list(&mut self) -> Vec<Command> {
        if !self.list.asked.begin() {
            return Vec::new();
        }
        let (first, count) =
            self.list.wanted.unwrap_or((self.list.first, self.list.rows.len().max(PAGE)));
        vec![mail(MailAction::List { query: self.query.clone(), first, count })]
    }

    /// Asks for the open conversation again.
    pub fn load_open(&mut self) -> Vec<Command> {
        let Some(open) = &mut self.open else { return Vec::new() };
        let thread = open.thread;
        open.asked.begin().then(|| mail(MailAction::Open { thread })).into_iter().collect()
    }

    /// Shows other conversations.
    pub fn go(&mut self, query: MailQuery) -> Vec<Command> {
        // The old rows stay on the screen for the moment until the new ones are here.
        (self.list.is_known, self.list.wanted) = (false, Some((0, PAGE)));
        self.query = query;
        (self.chosen, self.open, self.asks_time, self.begins) = (None, None, None, None);
        self.marked.clear();
        // The question is about something that is not on the screen anymore.
        let asks = |it: &mut Notice| matches!(it.offer, Some(Offer::Drop(_) | Offer::Delete(_)));
        self.notice.take_if(asks);
        self.load_list()
    }
}

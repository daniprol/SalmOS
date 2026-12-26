//! What the window knows.

use std::collections::BTreeSet;

use os_core::mail::{
    AccountStatus, Draft, FolderRole, Letter, MailPlace, MailQuery, MailRow, OriginalLink,
};
use os_core::{Command, MailAction, Picture};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::setup::Form;
use super::times::Times;
use super::writing::Writing;

/// How many conversations it gets at once.
pub const PAGE: usize = 100;

#[derive(Default)]
pub struct Model {
    pub accounts: Vec<AccountStatus>,
    /// The engine has said which accounts there are.
    pub is_ready: bool,
    pub accounts_asked: Asked,
    pub kept: Kept,
    pub query: MailQuery,
    pub list: List,
    /// The conversation or draft that is chosen in the list.
    pub chosen: Option<i64>,
    /// Those that are chosen together, by their ids.
    pub marked: BTreeSet<i64>,
    pub open: Option<Open>,
    pub page: Page,
    /// Letters that were put away while their last words were still on the way to the disk.
    pub leaving: Vec<Writing>,
    pub notice: Option<Notice>,
    pub asks_time: Option<TimeFor>,
    /// What the person typed as a time.
    pub typed_time: String,
    /// The conversation that the person wants to answer as soon as its letters are here.
    pub answers_next: Option<i64>,
    /// The file of a letter that the person wants to see as soon as it is saved.
    pub opens_file: Option<(i64, usize)>,
    /// What an agent wants to write, until the engine has made the draft for it.
    pub agent_writes: Option<super::agent::Words>,
    /// A new number gives the line for searching the keyboard, like every line that is new.
    pub search_number: usize,
    pub times: Times,
    /// The names of the passwords that are kept.
    pub secrets: Vec<String>,
    pub keys_go_to: String,
    pub has_brain: bool,
    /// The person allowed the small model to read new letters.
    pub has_hints: bool,
}

/// What stays for the next start.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The searches that the person keeps at the left.
    pub searches: Vec<String>,
    pub shows_folders: bool,
}

/// What the part of the window beside the folders shows.
#[derive(Default)]
pub enum Page {
    #[default]
    Letters,
    Write(Box<Writing>),
    Setup(Box<Form>),
    Accounts(super::accounts::Accounts),
    Keys,
}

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

/// The conversation that the person reads.
#[derive(Default)]
pub struct Open {
    pub thread: i64,
    pub subject: String,
    pub letters: Vec<Letter>,
    pub asked: Asked,
    /// Those that are open although they are neither new nor the last one, or the other way round.
    pub turned: BTreeSet<i64>,
    /// Those whose quotes show.
    pub quotes: BTreeSet<i64>,
    /// Those that show with all of their text, although it is very long.
    pub whole: BTreeSet<i64>,
    pub original: Option<Original>,
    /// An agent opened it, so nobody has read it yet.
    pub by_agent: bool,
    /// It was marked as read once. When the person marks it as unread, it stays like that.
    pub is_seen: bool,
}

/// A letter as its sender designed it.
pub struct Original {
    pub letter: i64,
    pub picture: Option<Picture>,
    pub links: Vec<OriginalLink>,
    pub has_pictures: bool,
}

/// A line at the bottom about what just happened.
#[derive(Default)]
pub struct Notice {
    pub text: String,
    pub is_error: bool,
    pub offer: Option<Offer>,
}

/// What the button of a notice does.
pub enum Offer {
    /// Takes back a change of the mailbox.
    Undo(i64),
    /// Takes a letter out of the outbox.
    Unsend(i64),
    /// Goes to an address that is not what the link said.
    Go(String),
    ShowFile(String),
    /// Brings back what the person wrote before an agent changed it.
    OldDraft(Box<Draft>),
    /// Throws these drafts away.
    Drop(Vec<i64>),
    /// Deletes these for ever.
    Delete(Vec<i64>),
}

/// What a typed time is for.
#[derive(Clone, Copy, PartialEq)]
pub enum TimeFor {
    Snooze,
    Send,
}

impl Asked {
    /// Whether to ask now. Otherwise somebody else asks when the answer is here.
    pub fn begin(&mut self) -> bool {
        self.again |= self.is_busy;
        !std::mem::replace(&mut self.is_busy, true)
    }

    pub fn is_busy(self) -> bool {
        self.is_busy
    }

    /// The answer is here. Whether it is too old already.
    pub fn end(&mut self) -> bool {
        self.is_busy = false;
        std::mem::take(&mut self.again)
    }
}

impl Notice {
    pub fn of(text: impl Into<String>) -> Self {
        Notice { text: text.into(), ..Notice::default() }
    }

    pub fn error(text: impl Into<String>) -> Self {
        Notice { text: text.into(), is_error: true, offer: None }
    }

    pub fn with(self, offer: Offer) -> Self {
        Notice { offer: Some(offer), ..self }
    }
}

pub fn mail(action: MailAction) -> Command {
    Command::Mail { action }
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
        (self.chosen, self.open, self.asks_time) = (None, None, None);
        self.marked.clear();
        self.load_list()
    }

    /// Whether the rows are letters that the person writes, and not conversations.
    pub fn has_drafts(&self) -> bool {
        matches!(self.query.place, MailPlace::Drafts | MailPlace::Outbox)
    }

    /// The conversations that a button or a key is about.
    pub fn targets(&self) -> Vec<i64> {
        match self.marked.is_empty() {
            true => self.chosen.into_iter().collect(),
            false => self.marked.iter().copied().collect(),
        }
    }

    pub fn row(&self, thread: i64) -> Option<&MailRow> {
        self.list.rows.iter().find(|row| row.thread == thread)
    }

    /// The latest letter that the person reads.
    pub fn last_letter(&self) -> Option<&Letter> {
        self.open.as_ref()?.letters.last()
    }

    /// How many conversations in the inbox have something new.
    pub fn unread(&self) -> usize {
        let folders = self.accounts.iter().flat_map(|it| &it.folders);
        folders.filter(|it| it.role == Some(FolderRole::Inbox)).map(|it| it.unread).sum()
    }

    pub fn account(&self, id: &str) -> Option<&AccountStatus> {
        self.accounts.iter().find(|it| it.account.id == id)
    }

    /// The account that a new letter is from: the one that the list is about, or the first one.
    pub fn usual_account(&self) -> String {
        let chosen = self.query.account.clone();
        let first = || self.accounts.first().map(|it| it.account.id.clone());
        chosen.or_else(first).unwrap_or_default()
    }

    pub fn keeps(&self) -> Value {
        json!(self.kept)
    }

    /// The letters themselves come from the engine.
    pub fn restore(&mut self, model: &Value) {
        if let Ok(kept) = Kept::deserialize(model) {
            self.kept = kept;
        }
    }
}

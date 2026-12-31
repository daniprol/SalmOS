//! What the window knows.

use std::collections::BTreeSet;

use os_core::mail::{
    AccountStatus, Draft, FolderRole, Letter, MailChange, MailPlace, MailQuery, MailRow,
    OriginalLink,
};
use os_core::{Command, MailAction, Picture};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::loads::{Asked, List};
use super::setup::Form;
use super::times::Times;
use super::writing::Writing;
use crate::apps::private_app::FromOs;

#[derive(Default)]
pub struct Model {
    pub accounts: Vec<AccountStatus>,
    /// The engine has said which accounts there are.
    pub is_ready: bool,
    pub accounts_asked: Asked,
    /// How many letters are in Drafts because they could not be sent.
    pub not_sent: usize,
    pub kept: Kept,
    pub query: MailQuery,
    pub list: List,
    /// The conversation or draft that is chosen in the list.
    pub chosen: Option<i64>,
    /// Those that are chosen together, by their ids.
    pub marked: BTreeSet<i64>,
    pub open: Option<Open>,
    pub page: Page,
    /// Letters that left the screen before their last words were on the disk.
    pub leaving: Vec<Writing>,
    pub letters_begun: usize,
    pub notice: Option<Notice>,
    pub asks_time: Option<TimeFor>,
    /// What the person typed as a time.
    pub typed_time: String,
    /// What the person begins as soon as the letters of this conversation are here.
    pub begins: Option<(i64, Next)>,
    /// The letter that nobody answered, while the engine makes the draft for a reminder.
    pub reminds: Option<i64>,
    /// The file of a letter that the person wants to see as soon as it is saved.
    pub opens_file: Option<(i64, usize)>,
    /// What an agent wants to write, until the engine has made the drafts for it.
    pub agent_writes: Vec<(MailAction, super::agent::Words)>,
    /// A new number gives the line for searching the keyboard, like every line that is new.
    pub search_number: usize,
    pub times: Times,
    /// What the window knows of the OS, such as the passwords that are kept.
    pub from_os: FromOs,
    /// The person allowed the small model to read new letters.
    pub has_hints: bool,
    /// Set when it only shows in the window of another app.
    pub part: Option<super::part::Part>,
    /// What the agent says about the conversation with this number, in a few words.
    pub summary: Option<(i64, String)>,
    /// A guest does what happens just now, and not the person at this computer.
    pub is_guest: bool,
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
    Accounts(Box<super::accounts::Accounts>),
    Keys,
}

/// What can begin with a letter that somebody got.
#[derive(Clone, Copy, PartialEq)]
pub enum Next {
    Reply,
    ReplyAll,
    Forward,
    /// To everybody who got a letter and did not answer.
    Remind,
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
    /// In a part, the older letters show only after a click.
    pub shows_earlier: bool,
    pub original: Option<Original>,
    /// An agent or a guest opened it, so the person has not read it yet.
    pub by_other: bool,
    /// The letters that were new and count as read now.
    pub seen: BTreeSet<i64>,
    /// The person marked it as unread, and it stays like that until they open it again.
    pub stays_new: bool,
}

/// A letter as its sender designed it.
pub struct Original {
    pub letter: i64,
    pub picture: Option<Picture>,
    pub links: Vec<OriginalLink>,
    pub has_pictures: bool,
}

/// A line at the bottom about what just happened.
#[derive(Default, Clone)]
pub struct Notice {
    pub text: String,
    pub is_error: bool,
    pub offer: Option<Offer>,
}

/// What the button of a notice does.
#[derive(Clone)]
pub enum Offer {
    /// Takes back a change of the mailbox.
    Undo(i64),
    /// Takes a letter out of the outbox.
    Unsend(i64),
    /// Goes to an address that is not what the link said.
    Go(String),
    ShowFile(String),
    /// Brings back what the person wrote before an agent changed it, in the letter with this number.
    OldDraft {
        draft: Box<Draft>,
        number: usize,
    },
    /// Throws these drafts away.
    Drop(Vec<i64>),
    /// Deletes these for ever.
    Delete(Vec<i64>),
    /// Goes to the letters that were not sent.
    Drafts,
}

/// What a typed time is for.
#[derive(Clone, Copy, PartialEq)]
pub enum TimeFor {
    Snooze,
    Send,
    /// When a letter comes back without an answer. Only a day.
    Answer,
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
    /// Whether the rows are letters that the person writes, and not conversations.
    pub fn has_drafts(&self) -> bool {
        matches!(self.query.place, MailPlace::Drafts | MailPlace::Outbox)
    }

    /// A change of conversations. Letters in the place that the person looks at are meant, or all of them
    /// after a search everywhere.
    pub fn change_of(&self, threads: Vec<i64>, change: MailChange, names: Vec<String>) -> Command {
        let is_apart = matches!(self.query.place, MailPlace::Spam | MailPlace::Trash);
        let is_here = self.query.words.trim().is_empty() || is_apart;
        let place = is_here.then_some(self.query.place);
        mail(MailAction::Change { threads, change, place, names })
    }

    /// The conversations that a button or a key is about.
    pub fn targets(&self) -> Vec<i64> {
        if self.marked.is_empty() {
            self.chosen.into_iter().collect()
        } else {
            self.marked.iter().copied().collect()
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

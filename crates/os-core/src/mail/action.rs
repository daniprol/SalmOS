//! What can be done with mail, and what comes back.

use serde::{Deserialize, Serialize};

use super::{AccountStatus, Draft, HintAction, Letter, MailAccount, MailRow, OriginalLink, Person};
use crate::picture::Picture;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum MailAction {
    /// `=>` [`MailAnswer::Accounts`]
    Accounts,
    /// Finds the servers for an address. Asks the network only about its domain.
    ///
    /// `=>` [`MailAnswer::Found`]
    FindServers { address: String },
    /// Tries both servers with the password that is kept already, and adds the account when both take
    /// it. The same for an account that is there and gets other servers.
    ///
    /// `=>` [`MailAnswer::Accounts`]
    AddAccount { account: MailAccount },
    /// Changes the name, the signature or the days. The rest stays.
    ///
    /// `=>` [`MailAnswer::Accounts`]
    ChangeAccount { account: MailAccount },
    /// Forgets the account and everything of it on this computer. Nothing changes on the server.
    ///
    /// `=>` [`MailAnswer::Accounts`]
    RemoveAccount { account: String },
    /// Opens the web browser and waits until the person has signed in there.
    ///
    /// `=>` [`MailAnswer::Done`]
    SignIn { account: MailAccount },
    /// Looks for new letters now.
    ///
    /// `=>` [`MailAnswer::Done`]
    Refresh,

    /// A part of a list, the latest first.
    ///
    /// `=>` [`MailAnswer::Rows`]
    List { query: MailQuery, first: usize, count: usize },
    /// All letters of a conversation. Gets a text from the server when it is not here yet.
    ///
    /// `=>` [`MailAnswer::Thread`]
    Open { thread: i64 },
    /// One letter as its sender designed it, `width` pixels wide. Its code never runs. Only with
    /// `pictures` it loads something from the network.
    ///
    /// `=>` [`MailAnswer::Original`]
    Original { letter: i64, width: u32, pictures: bool },
    /// People for the start of a name or an address, those that the person writes to first.
    ///
    /// `=>` [`MailAnswer::People`]
    FindPeople { words: String },

    /// Changes conversations, here at once and on the server as soon as possible. When an agent wants
    /// it, `names` says which ones, for the question to the person. A conversation can have letters in
    /// several places: those in `place` are meant, if there are some.
    ///
    /// `=>` [`MailAnswer::Changed`]
    Change { threads: Vec<i64>, change: MailChange, place: Option<MailPlace>, names: Vec<String> },
    /// Takes back a [`MailAction::Change`].
    ///
    /// `=>` [`MailAnswer::Changed`]
    Undo { change: i64 },
    /// Keeps what the small model suggested for a conversation, or that it suggested nothing.
    ///
    /// `=>` [`MailAnswer::Done`]
    KeepHint { thread: i64, action: Option<HintAction> },

    /// A new draft that answers a letter, with everybody in it who should get it.
    ///
    /// `=>` [`MailAnswer::Draft`]
    Answer { letter: i64, all: bool },
    /// A new draft that passes a letter on, with its files.
    ///
    /// `=>` [`MailAnswer::Draft`]
    Forward { letter: i64 },
    /// `=>` [`MailAnswer::Draft`]
    OpenDraft { draft: i64 },
    /// Keeps all of a draft but its files. Gives it an id if it has none.
    ///
    /// `=>` [`MailAnswer::Draft`]
    KeepDraft { draft: Draft },
    /// `=>` [`MailAnswer::Done`]
    DropDraft { draft: i64 },
    /// Copies a file of the workspace into the draft. The OS reads it, not the engine.
    ///
    /// `=>` [`MailAnswer::Draft`]
    AttachFile { draft: i64, path: String },
    /// Takes a file out of the draft again.
    ///
    /// `=>` [`MailAnswer::Draft`]
    DetachFile { draft: i64, file: usize },

    /// Puts a letter into the outbox. It leaves at this time, and until then it can come back. 0 is in a
    /// few seconds, so that the person can still change their mind.
    ///
    /// `=>` [`MailAnswer::Sending`]
    Send { draft: Draft, at_ms: u64 },
    /// Takes a letter out of the outbox.
    ///
    /// `=>` [`MailAnswer::Draft`]
    Unsend { draft: i64 },
    /// Answers an invitation.
    ///
    /// `=>` [`MailAnswer::Done`]
    AnswerInvite { letter: i64, reply: Reply },
    /// Leaves a mailing list.
    ///
    /// `=>` [`MailAnswer::Done`], or [`MailAnswer::Page`] when only a web page can do it
    Unsubscribe { letter: i64 },

    /// Copies a file of a letter into the workspace. The OS writes it, not the engine.
    ///
    /// `=>` [`MailAnswer::Kept`]
    KeepFile { letter: i64, file: usize },
    /// Asks the small model for the next step, if the person allowed that.
    ///
    /// `=>` [`MailAnswer::Done`]
    AskHint { thread: i64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum MailAnswer {
    Done,
    Accounts {
        accounts: Vec<AccountStatus>,
        /// How many drafts are there because they could not be sent.
        not_sent: usize,
    },
    /// The servers for an address, as far as anybody knows them.
    Found {
        account: MailAccount,
        /// Such as `Gmail`. Empty for one that nobody knows.
        provider: String,
        /// Where the person makes a password for this app. Empty when the usual one works.
        key_page: String,
        /// Whether the servers are known. Otherwise they are a guess.
        is_sure: bool,
    },
    Rows {
        query: MailQuery,
        first: usize,
        total: usize,
        rows: Vec<MailRow>,
    },
    Thread {
        thread: i64,
        subject: String,
        /// The oldest first.
        letters: Vec<Letter>,
    },
    Original {
        letter: i64,
        picture: Picture,
        links: Vec<OriginalLink>,
    },
    People {
        words: String,
        people: Vec<Person>,
    },
    Changed {
        /// For [`MailAction::Undo`]. `None` when there is nothing to take back.
        undo: Option<i64>,
        threads: Vec<i64>,
    },
    Draft {
        draft: Draft,
    },
    Sending {
        draft: i64,
        at_ms: u64,
    },
    Page {
        url: String,
    },
    /// Where the file is in the workspace.
    Kept {
        path: String,
    },
}

/// Something that nobody asked for happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "news", rename_all = "snake_case")]
pub enum MailNews {
    /// The state, the folders or their numbers are not the same anymore.
    Accounts,
    /// Lists and open conversations may have changed.
    Changed,
    /// New letters came to the inbox. `rows` has the latest of them.
    New {
        count: usize,
        rows: Vec<MailRow>,
    },
    Sent {
        draft: i64,
    },
    /// It is among the drafts again.
    NotSent {
        draft: i64,
        problem: String,
    },
}

/// Which conversations a list shows.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MailQuery {
    pub place: MailPlace,
    /// Only of this account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// What to search for, such as `from:ana has:file "last week"`. With words, everything counts but
    /// spam and trash, unless `place` is one of these.
    pub words: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailPlace {
    #[default]
    Inbox,
    Starred,
    Snoozed,
    Drafts,
    /// What leaves later, or could not leave yet.
    Outbox,
    Sent,
    Archive,
    Spam,
    Trash,
    All,
    /// A folder of the server.
    Folder(i64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailChange {
    Read(bool),
    Star(bool),
    Archive,
    /// Back to the inbox, from anywhere. From spam it also says that it is none.
    Inbox,
    Spam,
    Trash,
    /// To a folder of the server.
    Move(i64),
    /// Away from the inbox until this time.
    Snooze(u64),
    /// Its letters don't come back anymore when nobody answers, see [`Draft::remind_ms`].
    StopWaiting,
    /// For ever. Only for what is in the trash or in spam.
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Yes,
    Maybe,
    No,
}

impl MailAction {
    /// Changes nothing that anybody else can see, and nothing that is lost. Reading a letter is not
    /// told to anybody.
    pub fn only_reads(&self) -> bool {
        use MailAction::*;
        matches!(
            self,
            Accounts
                | FindServers { .. }
                | Refresh
                | List { .. }
                | Open { .. }
                | FindPeople { .. }
                | OpenDraft { .. }
                | KeepHint { .. }
                | AskHint { .. }
        ) || matches!(self, Original { pictures: false, .. })
    }

    /// Makes or changes a draft, which nobody gets before the person sends it.
    pub fn only_drafts(&self) -> bool {
        use MailAction::*;
        matches!(self, Answer { .. } | Forward { .. } | KeepDraft { .. } | DetachFile { .. })
    }
}

//! Accounts, their servers and their folders.

use serde::{Deserialize, Serialize};

/// Everything about an account but its password.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MailAccount {
    /// Made from the address, only with `a-z`, `0-9` and `-`.
    pub id: String,
    pub address: String,
    /// How the person is called in the letters that they send.
    pub name: String,
    /// The name for the servers, usually the address.
    pub login: String,
    /// IMAP.
    pub incoming: MailServer,
    /// SMTP.
    pub outgoing: MailServer,
    pub sign_in: MailSignIn,
    /// The id of the OAuth client, when the person has their own.
    pub client: String,
    pub signature: String,
    /// Letters of the last days are here with their text. Of older ones only who, when and what about,
    /// until somebody opens them. 0 for the text of all.
    pub days: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MailServer {
    pub host: String,
    pub port: u16,
    pub security: MailSecurity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailSecurity {
    #[default]
    Tls,
    StartTls,
    /// Only for a server on this computer.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailSignIn {
    /// The password, or one that the person made for this app only.
    #[default]
    Password,
    /// On the page of Microsoft, in their own web browser.
    Microsoft,
}

/// An account as the screens show it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountStatus {
    pub account: MailAccount,
    pub state: MailState,
    /// The folders of the server, those with a role first.
    pub folders: Vec<MailFolder>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MailState {
    Connecting,
    /// Reads older letters. `total` is 0 while nobody knows it.
    Loading {
        done: usize,
        total: usize,
    },
    /// Everything is here, and new letters come at once.
    Ready,
    /// No connection now. It tries again on its own.
    Offline {
        problem: String,
    },
    /// The server doesn't take the password or the sign-in anymore. Only the person can help.
    Refused {
        problem: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MailFolder {
    pub id: i64,
    /// For people, such as `Work / Invoices`.
    pub name: String,
    pub role: Option<FolderRole>,
    /// Conversations with something unread.
    pub unread: usize,
}

/// What a folder is for. A server has at most one of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderRole {
    Inbox,
    Archive,
    Sent,
    Drafts,
    Spam,
    Trash,
    /// Everything but spam and trash, such as `All Mail` of Gmail.
    All,
}

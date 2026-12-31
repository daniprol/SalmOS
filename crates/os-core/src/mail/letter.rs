//! Letters: in a list, open, and being written.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    /// As the sender wrote it, so it proves nothing. Can be empty.
    pub name: String,
    pub address: String,
}

/// A conversation in a list.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MailRow {
    /// The conversation. For a draft or something in the outbox, the id of the draft.
    pub thread: i64,
    pub account: String,
    /// Who wrote in it, the latest last. In Sent and Drafts, who gets it.
    pub people: Vec<Person>,
    /// How many letters it has.
    pub letters: usize,
    pub subject: String,
    /// The start of the latest letter, in one line.
    pub start: String,
    pub at_ms: u64,
    pub unread: bool,
    pub starred: bool,
    pub answered: bool,
    pub has_files: bool,
    /// When it comes back to the inbox, or when it is sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_ms: Option<u64>,
    /// Why a letter in Drafts or in the outbox was not sent. Mostly empty.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub problem: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<MailHint>,
}

/// The next step for a conversation, that one key takes. The words for it are the app's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "hint", rename_all = "snake_case")]
pub enum MailHint {
    /// A code to sign in somewhere.
    Code { code: String },
    /// An invoice or a ticket: the file at this position of [`Letter::files`].
    File { letter: i64, file: usize, name: String },
    /// Somebody waits for an answer to an invitation.
    Invite { letter: i64 },
    /// Nobody answered this letter of the person, so they may want to remind them.
    Remind { letter: i64 },
    /// What the small model suggests, from a fixed list.
    Suggested { action: HintAction },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HintAction {
    Reply,
    Archive,
    Star,
    /// Tomorrow morning.
    Snooze,
    Unsubscribe,
}

/// A letter that somebody opened.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Letter {
    pub id: i64,
    pub thread: i64,
    pub account: String,
    pub from: Person,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub reply_to: Vec<Person>,
    pub subject: String,
    pub at_ms: u64,
    pub unread: bool,
    pub starred: bool,
    pub parts: Vec<LetterPart>,
    /// The attachments, without the pictures inside of the text.
    pub files: Vec<LetterFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invite: Option<Invite>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsubscribe: Option<Unsubscribe>,
    /// It came as a web page, so [`super::MailAction::Original`] can show how it really looks.
    pub has_original: bool,
    /// Pictures that would be loaded from the network, and so tell the sender that it was read.
    pub outside_pictures: usize,
    pub warnings: Vec<LetterWarning>,
    /// The person wrote it, and it comes back if nobody answers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reminder: Option<Reminder>,
}

/// When a letter comes back to the person who sent it, because nobody has answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub at_ms: u64,
    /// It is back in the inbox.
    pub is_back: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "part", rename_all = "snake_case")]
pub enum LetterPart {
    Heading {
        words: Vec<LetterWords>,
    },
    Paragraph {
        words: Vec<LetterWords>,
    },
    /// A line of a list. `mark` is `•` or a number.
    Item {
        depth: usize,
        mark: String,
        words: Vec<LetterWords>,
    },
    /// Text in which every space and line counts.
    Code {
        text: String,
    },
    /// What an older letter said.
    Quote {
        parts: Vec<LetterPart>,
    },
    Line,
}

/// A piece of text. A paragraph can have line breaks in it as `\n`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LetterWords {
    pub text: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub strong: bool,
    /// Where a click leads: an `http`, `https` or `mailto` address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LetterFile {
    /// Safe as the name of a file: no folders, nothing hidden, nothing that turns the text around.
    pub name: String,
    /// Such as `application/pdf`.
    pub kind: String,
    pub size: u64,
}

/// What looks like a trick. None of them proves one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "warning", rename_all = "snake_case")]
pub enum LetterWarning {
    /// The name of the sender is another address than the real one.
    OtherSender { shown: String, real: String },
    /// The receiving server says that the letter isn't from the domain that it names.
    NotFromDomain { domain: String },
    /// An answer would go to another domain.
    OtherReply { address: String },
}

/// An invitation to a meeting.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Invite {
    pub title: String,
    pub place: String,
    pub starts_ms: u64,
    pub ends_ms: u64,
    pub all_day: bool,
    /// How often it repeats, as the calendar wrote it, such as `FREQ=WEEKLY`. Empty for once.
    pub repeats: String,
    pub organizer: Person,
    pub guests: Vec<Person>,
    pub cancelled: bool,
    /// What the person answered already.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answered: Option<super::Reply>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "how", rename_all = "snake_case")]
pub enum Unsubscribe {
    /// SalmOS can do it with one request to this site.
    Now { site: String },
    /// With a letter to this address.
    Letter { address: String },
    /// Only on this web page.
    Page { url: String },
}

/// A letter that the person writes. Always plain text.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    /// 0 for one that was never saved.
    pub id: i64,
    pub account: String,
    /// Addresses with commas between them, as they were typed.
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub body: String,
    pub files: Vec<DraftFile>,
    /// The letter that it answers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answers: Option<i64>,
    /// The letter that it passes on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forwards: Option<i64>,
    /// The text of that letter goes below the body.
    pub with_original: bool,
    /// If nobody answers until then, it comes back to the person.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remind_ms: Option<u64>,
    /// An agent wrote some of it, and no person has changed it since.
    pub by_agent: bool,
    /// Why the last try to send it failed.
    pub problem: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DraftFile {
    pub name: String,
    pub size: u64,
}

/// A link in the picture of [`super::MailAnswer::Original`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OriginalLink {
    pub text: String,
    pub url: String,
}

/// The text of a letter for a model or the clipboard, without what older letters said, and at most this many characters.
pub fn plain_text(parts: &[LetterPart], max: usize) -> String {
    let mut text = String::new();
    let line = |words: &[LetterWords]| words.iter().map(|it| it.text.as_str()).collect::<String>();
    for part in parts {
        let next = match part {
            LetterPart::Heading { words } | LetterPart::Paragraph { words } => line(words),
            LetterPart::Item { mark, words, .. } => format!("{mark} {}", line(words)),
            LetterPart::Code { text } => text.clone(),
            LetterPart::Quote { .. } | LetterPart::Line => continue,
        };
        text.push_str(&next);
        text.push('\n');
        if text.chars().count() > max {
            return text.chars().take(max).chain(['…']).collect();
        }
    }
    text.trim_end().into()
}

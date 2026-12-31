//! The mail engine of the tests of Mail. It answers from memory, writes down what it was asked, and can keep
//! an answer back until the test wants it.

use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::sync::{Condvar, Mutex};

use os_core::MailAction;
use os_core::mail::{
    AccountStatus, Draft, Letter, LetterPart, MailAnswer, MailChange, MailPlace, MailQuery,
    MailRow, OriginalLink, Person, TellNews, Unsubscribe,
};

pub use super::mail_letters::*;
use super::*;

/// The day of these tests, in December 2026.
pub const START: u64 = 1_798_000_000_000;

#[derive(Default)]
pub struct Office {
    pub accounts: Vec<AccountStatus>,
    pub rows: Vec<(MailPlace, MailRow)>,
    pub letters: Vec<Letter>,
    pub drafts: Vec<Draft>,
    pub outbox: Vec<Draft>,
    /// Why these letters could not be sent.
    pub problems: BTreeMap<i64, String>,
    /// Keys and their names, as the keyring got them.
    pub keys: Vec<(String, String)>,
    /// These actions fail, once for each time that they are here.
    pub fails: Vec<&'static str>,
    /// The answers to these wait for the test.
    pub held: Vec<&'static str>,
    pub waiting: Vec<(String, Sender<()>)>,
    pub asked: Vec<MailAction>,
    before: Vec<Vec<(MailPlace, MailRow)>>,
    pub tell: Option<TellNews>,
    last_draft: i64,
    /// Changes whenever a job is done or begins to wait.
    pub rings: usize,
}

pub type Shared = Arc<(Mutex<Office>, Condvar)>;

impl Office {
    /// A conversation with one letter, which both have the same number.
    pub fn add(&mut self, id: i64, subject: &str, parts: Vec<LetterPart>) {
        let account = "me-home-example".to_string();
        let start = os_core::mail::plain_text(&parts, 60);
        self.rows.push((
            MailPlace::Inbox,
            MailRow {
                thread: id,
                account: account.clone(),
                people: vec![ana()],
                letters: 1,
                subject: subject.into(),
                start,
                at_ms: START - 60_000 * id as u64,
                unread: id == 1,
                ..MailRow::default()
            },
        ));
        self.letters.push(Letter {
            id,
            thread: id,
            account,
            from: ana(),
            to: vec![person("", "me@home.example")],
            subject: subject.into(),
            parts,
            unread: id == 1,
            ..Letter::default()
        });
    }

    pub fn row(&mut self, thread: i64) -> &mut MailRow {
        &mut self.rows.iter_mut().find(|(_, row)| row.thread == thread).unwrap().1
    }

    pub fn letter(&mut self, id: i64) -> &mut Letter {
        self.letters.iter_mut().find(|it| it.id == id).unwrap()
    }

    fn accounts(&self) -> MailAnswer {
        let not_sent = self.drafts.iter().filter(|it| self.problems.contains_key(&it.id)).count();
        MailAnswer::Accounts { accounts: self.accounts.clone(), not_sent }
    }

    fn list(&self, query: MailQuery, first: usize, count: usize) -> MailAnswer {
        let as_row = |draft: &Draft| MailRow {
            thread: draft.id,
            subject: draft.subject.clone(),
            people: vec![person("", &draft.to)],
            problem: self.problems.get(&draft.id).cloned().unwrap_or_default(),
            ..MailRow::default()
        };
        let words = query.words.to_lowercase();
        let all: Vec<MailRow> = match query.place {
            MailPlace::Drafts => self.drafts.iter().map(as_row).collect(),
            MailPlace::Outbox => self.outbox.iter().map(as_row).collect(),
            place => {
                let fits = |(at, row): &&(MailPlace, MailRow)| {
                    if words.is_empty() {
                        *at == place
                    } else {
                        format!("{row:?}").to_lowercase().contains(&words)
                    }
                };
                self.rows.iter().filter(fits).map(|(_, row)| row.clone()).collect()
            }
        };
        let rows = all.iter().skip(first).take(count).cloned().collect();
        MailAnswer::Rows { query, first, total: all.len(), rows }
    }

    fn change(&mut self, threads: Vec<i64>, change: MailChange) -> MailAnswer {
        self.before.push(self.rows.clone());
        for (place, row) in self.rows.iter_mut().filter(|(_, it)| threads.contains(&it.thread)) {
            match change {
                MailChange::Read(is_read) => row.unread = !is_read,
                MailChange::Star(is_starred) => row.starred = is_starred,
                MailChange::Archive => *place = MailPlace::Archive,
                MailChange::Inbox => *place = MailPlace::Inbox,
                MailChange::Spam => *place = MailPlace::Spam,
                MailChange::Trash => *place = MailPlace::Trash,
                MailChange::Move(folder) => *place = MailPlace::Folder(folder),
                MailChange::Snooze(_) => *place = MailPlace::Snoozed,
                MailChange::Delete => *place = MailPlace::All,
                MailChange::StopWaiting => {}
            }
        }
        if change == MailChange::StopWaiting {
            let letters = self.letters.iter_mut().filter(|it| threads.contains(&it.thread));
            letters.for_each(|letter| letter.reminder = None);
        }
        if let MailChange::Read(is_read) = change {
            let letters = self.letters.iter_mut().filter(|it| threads.contains(&it.thread));
            letters.for_each(|letter| letter.unread = !is_read);
        }
        MailAnswer::Changed { undo: Some(self.before.len() as i64), threads }
    }

    fn keep(&mut self, mut draft: Draft) -> MailAnswer {
        if draft.id == 0 {
            self.last_draft += 1;
            draft.id = 900 + self.last_draft;
        }
        self.drafts.retain(|it| it.id != draft.id);
        self.drafts.push(draft.clone());
        MailAnswer::Draft { draft }
    }

    fn take(drafts: &mut Vec<Draft>, id: i64) -> Result<Draft, OsError> {
        let at = drafts.iter().position(|it| it.id == id);
        at.map(|at| drafts.remove(at)).ok_or_else(|| OsError::Invalid("no such draft".into()))
    }

    pub fn answer(&mut self, action: MailAction) -> Result<MailAnswer, OsError> {
        Ok(match action {
            MailAction::FindServers { address } => {
                let is_sure = address.ends_with("@home.example");
                let mut account = account(&address).account;
                if !is_sure {
                    account.incoming.host = "imap.guess.example".into();
                }
                let (provider, key_page) = (String::new(), String::new());
                MailAnswer::Found { account, provider, key_page, is_sure }
            }
            MailAction::AddAccount { account } => {
                let is_it = |it: &AccountStatus| it.account.id == account.id;
                self.accounts.retain(|it| !is_it(it));
                self.accounts.push(AccountStatus { account, ..self::account("x@y.example") });
                self.accounts()
            }
            MailAction::ChangeAccount { account } => {
                let mut accounts = self.accounts.iter_mut().map(|it| &mut it.account);
                *accounts.find(|it| it.id == account.id).unwrap() = account.clone();
                self.accounts()
            }
            MailAction::RemoveAccount { account } => {
                self.accounts.retain(|it| it.account.id != account);
                self.accounts()
            }
            MailAction::Accounts => self.accounts(),
            MailAction::List { query, first, count } => self.list(query, first, count),
            MailAction::Open { thread } => {
                let letters = self.letters.iter().filter(|it| it.thread == thread);
                let letters: Vec<Letter> = letters.cloned().collect();
                let subject = letters.first().map(|it| it.subject.clone()).unwrap_or_default();
                MailAnswer::Thread { thread, subject, letters }
            }
            MailAction::Original { letter, .. } => MailAnswer::Original {
                letter,
                picture: Picture { w: 1, h: 1, pixels: vec![7] },
                links: vec![OriginalLink {
                    text: "Shop".into(),
                    url: "https://shop.example".into(),
                }],
            },
            MailAction::FindPeople { words } => {
                let known = [ana(), person("Bea", "bea@example.org")];
                let fits = |it: &Person| format!("{it:?}").to_lowercase().contains(&words);
                let people = known.into_iter().filter(fits).collect();
                MailAnswer::People { words, people }
            }
            MailAction::Change { threads, change, .. } => self.change(threads, change),
            MailAction::Undo { change } => {
                self.rows = self.before[change as usize - 1].clone();
                MailAnswer::Changed { undo: None, threads: Vec::new() }
            }
            MailAction::KeepHint { thread, action } => {
                self.row(thread).hint =
                    action.map(|action| os_core::mail::MailHint::Suggested { action });
                MailAnswer::Done
            }
            MailAction::Answer { letter, all } => {
                let letter = self.letter(letter).clone();
                self.keep(Draft {
                    account: letter.account,
                    to: letter.from.address,
                    cc: if all { "bea@example.org".into() } else { String::new() },
                    subject: format!("Re: {}", letter.subject),
                    answers: Some(letter.id),
                    ..Draft::default()
                })
            }
            MailAction::Forward { letter } => {
                let subject = format!("Fwd: {}", self.letter(letter).subject);
                self.keep(Draft { subject, forwards: Some(letter), ..Draft::default() })
            }
            MailAction::OpenDraft { draft } => {
                let found = self.drafts.iter().find(|it| it.id == draft).cloned().unwrap();
                let problem = self.problems.get(&draft).cloned().unwrap_or_default();
                MailAnswer::Draft { draft: Draft { problem, ..found } }
            }
            MailAction::KeepDraft { draft } => self.keep(draft),
            MailAction::DetachFile { draft, file } => {
                let kept = self.drafts.iter_mut().find(|it| it.id == draft).unwrap();
                kept.files.remove(file);
                MailAnswer::Draft { draft: kept.clone() }
            }
            MailAction::DropDraft { draft } => {
                self.drafts.retain(|it| it.id != draft);
                MailAnswer::Done
            }
            MailAction::Send { draft, at_ms } => {
                self.keep(draft.clone());
                let id = if draft.id == 0 { 900 + self.last_draft } else { draft.id };
                let draft = Self::take(&mut self.drafts, id)?;
                self.outbox.push(draft);
                MailAnswer::Sending { draft: id, at_ms }
            }
            MailAction::Unsend { draft } => {
                let draft = Self::take(&mut self.outbox, draft)?;
                self.keep(draft)
            }
            MailAction::Unsubscribe { letter } => match &self.letter(letter).unsubscribe {
                Some(Unsubscribe::Page { url }) => MailAnswer::Page { url: url.clone() },
                _ => MailAnswer::Done,
            },
            MailAction::SignIn { .. } | MailAction::Refresh | MailAction::AnswerInvite { .. } => {
                MailAnswer::Done
            }
            other => panic!("the engine never gets {other:?}"),
        })
    }
}

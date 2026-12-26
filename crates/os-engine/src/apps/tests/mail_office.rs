//! The mail engine of the tests of Mail. It answers from memory, writes down what it was asked, and can keep
//! an answer back until the test wants it.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Condvar, Mutex, MutexGuard};

use os_core::mail::{
    AccountStatus, Draft, DraftFile, Letter, LetterPart, MailAnswer, MailChange, MailPlace,
    MailQuery, MailRow, OriginalLink, Person, TellNews, Unsubscribe,
};
use os_core::{Mail, MailAction, MailFile};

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

fn name_of(action: &MailAction) -> String {
    json!(action)["do"].as_str().unwrap().into()
}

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

    fn list(&self, query: MailQuery, first: usize, count: usize) -> MailAnswer {
        let as_row = |draft: &Draft| MailRow {
            thread: draft.id,
            subject: draft.subject.clone(),
            people: vec![person("", &draft.to)],
            ..MailRow::default()
        };
        let words = query.words.to_lowercase();
        let all: Vec<MailRow> = match query.place {
            MailPlace::Drafts => self.drafts.iter().map(as_row).collect(),
            MailPlace::Outbox => self.outbox.iter().map(as_row).collect(),
            place => {
                let fits = |(at, row): &&(MailPlace, MailRow)| match words.is_empty() {
                    true => *at == place,
                    false => format!("{row:?}").to_lowercase().contains(&words),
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
            }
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

    fn answer(&mut self, action: MailAction) -> Result<MailAnswer, OsError> {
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
                MailAnswer::Accounts { accounts: self.accounts.clone(), not_sent: 0 }
            }
            MailAction::ChangeAccount { account } => {
                let mut accounts = self.accounts.iter_mut().map(|it| &mut it.account);
                *accounts.find(|it| it.id == account.id).unwrap() = account.clone();
                MailAnswer::Accounts { accounts: self.accounts.clone(), not_sent: 0 }
            }
            MailAction::RemoveAccount { account } => {
                self.accounts.retain(|it| it.account.id != account);
                MailAnswer::Accounts { accounts: self.accounts.clone(), not_sent: 0 }
            }
            MailAction::Accounts => {
                MailAnswer::Accounts { accounts: self.accounts.clone(), not_sent: 0 }
            }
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
                let found = self.drafts.iter().find(|it| it.id == draft).cloned();
                MailAnswer::Draft { draft: found.unwrap() }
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

pub fn lock(office: &Shared) -> MutexGuard<'_, Office> {
    office.0.lock().unwrap()
}

pub fn ring(office: &Shared) {
    lock(office).rings += 1;
    office.1.notify_all();
}

/// Writes down what somebody wants, and does it. The answer may have to wait.
fn work<T>(
    office: &Shared,
    action: MailAction,
    work: impl FnOnce(&mut Office) -> Result<T, OsError>,
) -> Result<T, OsError> {
    let name = name_of(&action);
    let mut state = lock(office);
    state.asked.push(action);
    let result = match state.fails.iter().position(|it| *it == name) {
        Some(at) => {
            state.fails.remove(at);
            Err(OsError::Invalid("the disk is full".into()))
        }
        None => work(&mut state),
    };
    if state.held.contains(&name.as_str()) {
        let (go_on, waits) = channel();
        state.waiting.push((name, go_on));
        drop(state);
        ring(office);
        let _ = waits.recv();
    }
    result
}

pub fn port(office: &Shared) -> Mail {
    let [act, attach, file, start] = [0; 4].map(|_| office.clone());
    Mail {
        act: Arc::new(move |action| work(&act, action.clone(), |it| it.answer(action))),
        attach: Arc::new(move |draft, file| {
            let action = MailAction::AttachFile { draft, path: file.name.clone() };
            work(&attach, action, |office| {
                let kept = office.drafts.iter_mut().find(|it| it.id == draft).unwrap();
                kept.files.push(DraftFile { name: file.name, size: file.bytes.len() as u64 });
                Ok(MailAnswer::Draft { draft: kept.clone() })
            })
        }),
        file: Arc::new(move |letter, number| {
            work(&file, MailAction::KeepFile { letter, file: number }, |office| {
                let name = office.letter(letter).files[number].name.clone();
                Ok(MailFile { name, bytes: b"bytes".to_vec() })
            })
        }),
        start: Arc::new(move |tell| lock(&start).tell = Some(tell)),
    }
}

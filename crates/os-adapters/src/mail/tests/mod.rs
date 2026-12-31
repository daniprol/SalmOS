//! The whole engine against small servers in this program: no network, no account, and no waiting for a
//! clock. A test waits until the engine or a server tells that something happened.

mod changing;
mod imap_server;
mod imap_session;
mod imap_words;
mod lists;
mod numbers;
mod outbox;
mod places;
mod reminding;
mod sending;
mod signing_in;
mod smtp_server;
pub mod stand_in;
mod syncing;

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::mail::{
    MailAccount, MailAnswer, MailChange, MailNews, MailPlace, MailQuery, MailRow, MailSecurity,
    MailServer, MailState,
};
use os_core::{Mail, MailAction, mail_key};

use super::connect_with;
use super::sign_in::Tokens;
use crate::secrets::Keys;
use imap_server::{ABILITIES, Server};

/// 2026-07-20, some days after the letters came to the test server.
const NOW: u64 = 1_784_505_600_000;
/// Only so that a broken test ends.
const PATIENCE: Duration = Duration::from_secs(60);

struct Desk {
    mail: Mail,
    news: Mutex<Receiver<MailNews>>,
    /// All news so far.
    told: Mutex<Vec<MailNews>>,
    clock: Arc<AtomicU64>,
    keys: Arc<Keys>,
    imap: Server,
    smtp: smtp_server::Server,
}

fn account(imap: &Server, smtp: &smtp_server::Server) -> MailAccount {
    let server =
        |port: u16| MailServer { host: "127.0.0.1".into(), port, security: MailSecurity::None };
    MailAccount {
        id: "me".into(),
        address: "me@here.example".into(),
        login: "me@here.example".into(),
        incoming: server(imap.port),
        outgoing: server(smtp.port),
        ..MailAccount::default()
    }
}

const FOLDERS: [(&str, &str); 6] = [
    ("INBOX", ""),
    ("Archive", "\\Archive"),
    ("Sent", "\\Sent"),
    ("Junk", "\\Junk"),
    ("Trash", "\\Trash"),
    ("Work", ""),
];

/// A desk whose account is there already. `prepare` puts letters on the server before that.
fn desk(folder: &Path, prepare: impl FnOnce(&Server)) -> Desk {
    let imap = Server::start(ABILITIES, &FOLDERS);
    prepare(&imap);
    let desk = open(folder, imap, smtp_server::Server::start());
    let account = account(&desk.imap, &desk.smtp);
    desk.act(MailAction::AddAccount { account });
    desk.until_ready();
    desk
}

fn open(folder: &Path, imap: Server, smtp: smtp_server::Server) -> Desk {
    let keys = Arc::new(Keys::in_file(folder.join("keys.json")));
    keys.keep(&mail_key("me"), "secret").unwrap();
    let clock = Arc::new(AtomicU64::new(NOW));
    let now = clock.clone();
    let tokens = Tokens::new(keys.clone(), "http://127.0.0.1:1".into());
    let time = Arc::new(move || now.load(Ordering::SeqCst));
    let open_page = Arc::new(|_: &str| Ok(()));
    let database = folder.join("mail.db");
    let mail = connect_with(&database, keys.clone(), tokens, None, time, open_page).unwrap();
    let (sender, news) = channel();
    let sender = Mutex::new(sender);
    (mail.start)(Arc::new(move |news| {
        // The test may be over.
        let _ = sender.lock().unwrap().send(news);
    }));
    let (news, told) = (Mutex::new(news), Mutex::default());
    Desk { mail, news, told, clock, keys, imap, smtp }
}

impl Desk {
    fn act(&self, action: MailAction) -> MailAnswer {
        (self.mail.act)(action).unwrap()
    }

    fn problem(&self, action: MailAction) -> String {
        (self.mail.act)(action).unwrap_err().to_string()
    }

    /// Waits until it is so, and looks again after everything that the engine tells.
    fn until(&self, is_so: impl Fn(&Desk) -> bool) {
        while !is_so(self) {
            let news = self.news.lock().unwrap().recv_timeout(PATIENCE);
            self.told.lock().unwrap().push(news.expect("the engine told nothing anymore"));
        }
    }

    fn until_told(&self, is_it: impl Fn(&MailNews) -> bool) -> MailNews {
        let find = || self.told.lock().unwrap().iter().find(|news| is_it(news)).cloned();
        self.until(|_| find().is_some());
        find().unwrap()
    }

    fn state(&self) -> MailState {
        let MailAnswer::Accounts { accounts, .. } = self.act(MailAction::Accounts) else {
            panic!()
        };
        accounts[0].state.clone()
    }

    fn until_ready(&self) {
        self.until(|desk| desk.state() == MailState::Ready);
    }

    fn folder(&self, name: &str) -> i64 {
        let MailAnswer::Accounts { accounts, .. } = self.act(MailAction::Accounts) else {
            panic!()
        };
        accounts[0].folders.iter().find(|folder| folder.name == name).unwrap().id
    }

    fn unread(&self, name: &str) -> usize {
        let MailAnswer::Accounts { accounts, .. } = self.act(MailAction::Accounts) else {
            panic!()
        };
        accounts[0].folders.iter().find(|folder| folder.name == name).unwrap().unread
    }

    fn search(&self, place: MailPlace, words: &str) -> Vec<MailRow> {
        let query = MailQuery { place, account: None, words: words.into() };
        match self.act(MailAction::List { query, first: 0, count: 50 }) {
            MailAnswer::Rows { total, rows, .. } => {
                assert_eq!(total, rows.len());
                rows
            }
            other => panic!("{other:?}"),
        }
    }

    fn rows(&self, place: MailPlace) -> Vec<MailRow> {
        self.search(place, "")
    }

    fn subjects(&self, place: MailPlace) -> Vec<String> {
        self.rows(place).into_iter().map(|row| row.subject).collect()
    }

    fn thread(&self, place: MailPlace, subject: &str) -> i64 {
        let rows = self.rows(place);
        rows.iter().find(|row| row.subject == subject).unwrap_or_else(|| panic!("{rows:?}")).thread
    }

    /// Changes one conversation and returns the number to undo it.
    fn change(&self, thread: i64, change: MailChange) -> Option<i64> {
        self.change_in(None, thread, change)
    }

    /// The same for a conversation in the list of `place`.
    fn change_in(&self, place: Option<MailPlace>, thread: i64, change: MailChange) -> Option<i64> {
        let (threads, names) = (vec![thread], vec![]);
        match self.act(MailAction::Change { threads, change, place, names }) {
            MailAnswer::Changed { undo, .. } => undo,
            other => panic!("{other:?}"),
        }
    }

    fn letters(&self, thread: i64) -> Vec<os_core::mail::Letter> {
        match self.act(MailAction::Open { thread }) {
            MailAnswer::Thread { letters, .. } => letters,
            other => panic!("{other:?}"),
        }
    }

    /// Turns the clock and lets the engine look at it.
    fn turn_clock(&self, ms: u64) {
        self.clock.fetch_add(ms, Ordering::SeqCst);
        self.act(MailAction::Refresh);
    }
}

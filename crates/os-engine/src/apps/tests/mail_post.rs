//! A desk where Mail is open, and what a person, an agent or a guest does with it.

use std::sync::{Condvar, Mutex, MutexGuard};

use os_core::mail::{MailChange, MailNews};
use os_core::ui::FeedRow;
use os_core::{MailAction, Mode, Secrets};

use super::mail_office::{Office, START, Shared, account, text_part};
use super::mail_port::{lock, port, ring};
use super::*;
use crate::harness::agent;
use crate::runtime::test_app::SharedStore;

pub const MAIL: &str = "mail";
const PATIENCE: Duration = Duration::from_secs(20);

pub struct Post {
    pub desk: Desk,
    office: Shared,
}

/// Mail on a computer where nobody has connected an account.
pub fn first_start(store: &SharedStore, brain: Option<Box<dyn Brain>>) -> Post {
    start(store, brain, Office::default())
}

/// Mail of `me@home.example`: two conversations in the inbox, and the first one is new.
pub fn post() -> Post {
    post_with(&SharedStore::default(), None, |_| {})
}

pub fn post_with(
    store: &SharedStore,
    brain: Option<Box<dyn Brain>>,
    change: impl FnOnce(&mut Office),
) -> Post {
    let mut office = Office::default();
    office.accounts.push(account("me@home.example"));
    office.add(1, "Lunch", vec![text_part("Are you free at noon?")]);
    office.add(2, "Boat", vec![text_part("The boat is ready.")]);
    change(&mut office);
    let mut post = start(store, brain, office);
    post.asked();
    post
}

fn start(store: &SharedStore, brain: Option<Box<dyn Brain>>, office: Office) -> Post {
    let office: Shared = Arc::new((Mutex::new(office), Condvar::new()));
    let keyring = office.clone();
    let secrets = Secrets {
        names: Vec::new(),
        place: Box::new(|| "the keyring".into()),
        keep: Arc::new(move |name, key| {
            lock(&keyring).keys.push((name.into(), key.into()));
            Ok(())
        }),
    };
    let mut desk = desk_from(&[("plan.txt", "the plan"), (".env", "KEY=abc")], |config| {
        config.store = Box::new(store.clone());
        config.brain = brain;
        config.mail = Some(port(&office));
        config.secrets = Some(secrets);
    });
    desk.now.set(START);
    let bell = office.clone();
    desk.os.on_wake(Box::new(move || ring(&bell)));
    desk.open(MAIL);
    let mut post = Post { desk, office };
    post.wait();
    post
}

impl Post {
    /// Until nothing is left but the answers that the test keeps back.
    #[track_caller]
    pub fn wait(&mut self) {
        loop {
            let rings = self.office().rings;
            self.desk.os.tick();
            let pending = self.desk.os.jobs.pending();
            let office = self.office();
            if pending == office.waiting.len() {
                return;
            }
            let is_quiet = |it: &mut Office| it.rings == rings;
            let waited = self.office.1.wait_timeout_while(office, PATIENCE, is_quiet).unwrap();
            assert!(!waited.1.timed_out(), "it takes too long");
        }
    }

    pub fn office(&self) -> MutexGuard<'_, Office> {
        lock(&self.office)
    }

    /// From now on, the answers to this action wait.
    pub fn hold(&mut self, action: &'static str) {
        self.office().held.push(action);
    }

    /// Lets the answer of this number come, of those that wait for this action.
    #[track_caller]
    pub fn let_go(&mut self, action: &str, number: usize) {
        let mut office = self.office();
        let mut waiting = office.waiting.iter().enumerate().filter(|(_, it)| it.0 == action);
        let at = waiting.nth(number).map(|(at, _)| at);
        let (_, go_on) = office.waiting.remove(at.expect("no such answer waits"));
        drop(office);
        go_on.send(()).unwrap();
        self.wait();
    }

    /// The answers come at once again, also those that wait.
    pub fn let_all_go(&mut self) {
        let mut office = self.office();
        office.held.clear();
        office.waiting.clear();
        drop(office);
        self.wait();
    }

    #[track_caller]
    pub fn act(&mut self, widget: &str, interaction: Interaction) {
        self.desk.act(MAIL, widget, interaction);
        self.wait();
    }

    #[track_caller]
    pub fn click(&mut self, widget: &str) {
        self.act(widget, Interaction::Click);
    }

    #[track_caller]
    pub fn write(&mut self, widget: &str, text: &str) {
        self.act(widget, Interaction::Type(text.into()));
    }

    #[track_caller]
    pub fn choose(&mut self, widget: &str, label: &str) {
        self.desk.choose(MAIL, widget, label);
        self.wait();
    }

    /// Does something in the list of conversations.
    #[track_caller]
    pub fn in_list(&mut self, interaction: Interaction) {
        let (id, ..) = self.feed();
        self.act(&id, interaction);
    }

    #[track_caller]
    pub fn key(&mut self, key: &str) {
        self.in_list(Interaction::Letter(key.into()));
    }

    #[track_caller]
    pub fn open(&mut self, row: usize) {
        self.in_list(Interaction::Pick(row));
    }

    /// The id of the list, its rows and how many there are in all.
    #[track_caller]
    pub fn feed(&mut self) -> (String, Vec<FeedRow>, usize) {
        fn find(node: &UiNode) -> Option<(String, Vec<FeedRow>, usize)> {
            match node {
                UiNode::Feed { id, rows, total, .. } => Some((id.clone(), rows.clone(), *total)),
                node => node.children().into_iter().find_map(find),
            }
        }
        find(&self.desk.window(MAIL)).expect("no list is on the screen")
    }

    /// The subjects in the list. None when there is no list, because it is empty.
    #[track_caller]
    pub fn subjects(&mut self) -> Vec<String> {
        self.feed().1.into_iter().map(|row| row.line).collect()
    }

    pub fn text(&mut self) -> String {
        self.desk.text(MAIL)
    }

    #[track_caller]
    pub fn sees(&mut self, words: &str) {
        let text = self.text();
        assert!(text.contains(words), "no `{words}` in {text}");
    }

    pub fn has(&mut self, widget: &str) -> bool {
        self.desk.window(MAIL).find(widget).is_some()
    }

    /// What is in a line of the page.
    #[track_caller]
    pub fn value(&mut self, widget: &str) -> String {
        match self.desk.window(MAIL).find(widget) {
            Some(UiNode::Input { value, .. }) => value.clone(),
            other => panic!("`{widget}` is no line: {other:?}"),
        }
    }

    /// All that the engine was asked since the last time.
    pub fn asked(&mut self) -> Vec<MailAction> {
        std::mem::take(&mut self.office().asked)
    }

    /// The same without what only looks.
    pub fn did(&mut self) -> Vec<MailAction> {
        self.asked().into_iter().filter(|it| !it.only_reads()).collect()
    }

    pub fn news(&mut self, news: MailNews) {
        let tell = self.office().tell.clone().unwrap();
        tell(news);
        self.wait();
    }

    pub fn send_as(&mut self, actor: Actor, msg_type: &str, payload: Value) {
        self.desk.os.dispatch(Message::new(actor, MAIL, msg_type, payload)).unwrap();
        self.wait();
    }

    pub fn agent(&mut self, msg_type: &str, payload: Value) {
        self.send_as(agent(), msg_type, payload);
    }

    pub fn guest(&mut self, msg_type: &str, payload: Value) {
        self.send_as(Actor::Remote("eva".into()), msg_type, payload);
    }

    pub fn mode(&mut self, mode: Mode) {
        self.desk.os("os.mode", json!({ "mode": mode, "understood": true }));
    }

    /// The person asks the agent for something, and it works until it is done or has a question.
    pub fn ask(&mut self, prompt: &str) {
        self.desk.os("os.ask", json!({ "prompt": prompt }));
        self.wait();
    }

    /// The question on the screen, and what it says below.
    pub fn question(&mut self) -> Option<(String, String)> {
        match self.desk.os.desktop().questions.into_iter().next()? {
            UiNode::Permission { action, detail, .. } => Some((action, detail)),
            _ => None,
        }
    }

    #[track_caller]
    pub fn say(&mut self, answer: &str) {
        self.desk.answer(answer);
        self.wait();
    }

    /// The error at the edge of the window, which has to be there.
    #[track_caller]
    pub fn error(&mut self) -> String {
        assert!(self.has("os.dismiss_error"), "no error");
        self.text()
    }
}

/// The only change that was made.
#[track_caller]
pub fn only_change(did: Vec<MailAction>) -> (Vec<i64>, MailChange) {
    match did.as_slice() {
        [MailAction::Change { threads, change, .. }] => (threads.clone(), change.clone()),
        other => panic!("{other:?}"),
    }
}

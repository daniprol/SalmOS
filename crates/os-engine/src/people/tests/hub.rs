//! A server in memory, and people who use it, each with a desk of their own.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::{
    Arrived, Brain, Card, EventStore, GitHubState, GitHubStep, InMemoryEventStore, Online, OsError,
    Outgoing, Person, ToolCall, UiNode,
};
use serde_json::{Value, json};

use crate::harness::MockBrain;
use crate::harness::brains::Seen;
use crate::runtime::GoOnline;
use crate::runtime::test_app::TestDesk;

/// Longer than anybody waits between two looks for letters.
const LONG: u64 = 20 * 60_000;

#[derive(Clone, Default)]
pub struct Hub(Arc<Mutex<Server>>);

#[derive(Default)]
struct Server {
    cards: BTreeMap<String, Card>,
    /// By the key of the receiver.
    boxes: BTreeMap<String, Vec<Arrived>>,
    letters: usize,
    /// Accounts on GitHub, by key. Without one, somebody has not typed the code yet.
    accounts: BTreeMap<String, String>,
    /// Every search.
    searches: Vec<String>,
    is_gone: bool,
}

impl Hub {
    pub fn break_down(&self, is_gone: bool) {
        self.0.lock().unwrap().is_gone = is_gone;
    }

    /// Somebody typed the code at GitHub.
    pub fn typed(&self, name: &str, login: &str) {
        self.0.lock().unwrap().accounts.insert(format!("key-{name}"), login.into());
    }

    pub fn searches(&self) -> Vec<String> {
        self.0.lock().unwrap().searches.clone()
    }

    fn find(&self, words: &str) -> Vec<Person> {
        let mut server = self.0.lock().unwrap();
        server.searches.push(words.into());
        let words = words.to_lowercase();
        let person = |card: &Card| {
            let github = server.accounts.get(&card.key).cloned();
            let all =
                format!("{} {} {}", card.handle, card.name, github.clone().unwrap_or_default());
            all.to_lowercase().contains(&words).then(|| Person { card: card.clone(), github })
        };
        server.cards.values().filter_map(person).collect()
    }

    fn github(&self, key: &str, step: GitHubStep) -> GitHubState {
        let mut server = self.0.lock().unwrap();
        if step == GitHubStep::Forget {
            server.accounts.remove(key);
        }
        match (step, server.accounts.get(key)) {
            (GitHubStep::Forget, _) => GitHubState::Nobody,
            (_, Some(login)) => GitHubState::Known { login: login.clone(), can_check: false },
            (_, None) => GitHubState::Waits {
                code: "WDJB-MJHT".into(),
                address: "https://github.com/login/device".into(),
                pause_ms: 5_000,
            },
        }
    }

    /// What waits for somebody, as JSON.
    pub fn letters_for(&self, name: &str) -> Vec<Value> {
        let server = self.0.lock().unwrap();
        let letters = server.boxes.get(&format!("key-{name}")).into_iter().flatten();
        letters.map(|it| serde_json::from_str(&it.text).unwrap()).collect()
    }

    /// Sends anything in the name of somebody.
    pub fn put(&self, from: &str, to: &str, message: Value) {
        self.send(&format!("key-{from}"), &format!("key-{to}"), message.to_string()).unwrap();
    }

    fn send(&self, from: &str, to: &str, text: String) -> Result<(), OsError> {
        let mut server = self.0.lock().unwrap();
        if server.is_gone {
            return Err(OsError::Network("nobody is there".into()));
        }
        server.letters += 1;
        let letter =
            Arrived { id: format!("letter-{}", server.letters), from: from.into(), at_ms: 1, text };
        server.boxes.entry(to.into()).or_default().push(letter);
        Ok(())
    }

    fn way_of(&self, name: &str) -> GoOnline {
        let (hub, key) = (self.clone(), format!("key-{name}"));
        Box::new(move |_| Some(hub.online(&key)))
    }

    fn online(&self, key: &str) -> Online {
        let (finds, keeps, sends, gets) = (self.clone(), self.clone(), self.clone(), self.clone());
        let (signs_in, account) = (self.clone(), key.to_string());
        let leaves = self.clone();
        let (own, from, to) = (key.to_string(), key.to_string(), key.to_string());
        Online {
            find_apps: Arc::new(|_| Ok(Vec::new())),
            publish: Arc::new(|_| Err(OsError::Invalid("no apps here".into()))),
            got: Arc::new(|_| Ok(())),
            checks: Arc::new(|()| Ok(Vec::new())),
            check: Arc::new(|_| Ok(())),
            find_people: Arc::new(move |words| Ok(finds.find(&words))),
            github: Arc::new(move |step| Ok(signs_in.github(&account, step))),
            keep_card: Arc::new(move |card| {
                let card = Card { key: own.clone(), seal_key: "seal".into(), ..card };
                let mut server = keeps.0.lock().unwrap();
                server.cards.insert(card.handle.clone(), card.clone());
                Ok(card)
            }),
            delete_card: Arc::new(move |handle: String| {
                let mut server = leaves.0.lock().unwrap();
                if server.is_gone {
                    return Err(OsError::Network("nobody is there".into()));
                }
                server.cards.remove(&handle);
                Ok(())
            }),
            send: Arc::new(move |Outgoing { to, text }| sends.send(&from, &to.key, text)),
            receive: Arc::new(move || {
                let mut server = gets.0.lock().unwrap();
                if server.is_gone {
                    return Err(OsError::Network("nobody is there".into()));
                }
                Ok(server.boxes.remove(&to).unwrap_or_default())
            }),
        }
    }
}

/// Somebody with a desk, a card and a scripted agent.
pub struct Someone {
    pub desk: TestDesk,
    pub seen: Arc<Mutex<Seen>>,
    pub key: String,
}

impl Someone {
    pub fn new(hub: &Hub, name: &str, answers: Vec<Vec<ToolCall>>) -> Someone {
        Someone::with_store(hub, name, answers, Box::new(InMemoryEventStore::default()))
    }

    pub fn with_store(
        hub: &Hub,
        name: &str,
        answers: Vec<Vec<ToolCall>>,
        store: Box<dyn EventStore>,
    ) -> Someone {
        let brain = MockBrain::new(answers);
        let seen = brain.seen();
        let brain: Box<dyn Brain> = Box::new(brain);
        let desk = TestDesk::online(store, Some(brain), hub.way_of(name));
        let mut someone = Someone { desk, seen, key: format!("key-{name}") };
        let title = name[..1].to_uppercase() + &name[1..];
        let server = json!({ "key": "online.server", "value": "https://hub.example" });
        someone.does("os.setting", server);
        someone.does("os.introduce", json!({ "handle": name, "name": title }));
        someone.rest();
        someone
    }

    /// Does something about people that must work.
    pub fn does(&mut self, msg_type: &str, payload: Value) {
        self.desk.person("desktop", msg_type, payload);
    }

    /// Everything that can happen now is done.
    pub fn rest(&mut self) {
        assert!(self.desk.os.run_until_idle(Duration::from_secs(20)));
    }

    /// Time goes by, and new letters are read.
    pub fn later(&mut self) {
        self.desk.now.set(self.desk.now.get() + LONG);
        self.rest();
    }

    pub fn asks_agent(&mut self, prompt: &str) {
        self.does("os.ask", json!({ "prompt": prompt }));
        self.rest();
    }

    /// What the agent said last.
    pub fn reply(&mut self) -> String {
        let runs = self.desk.os.desktop().agent.runs;
        runs.last().map(|run| run.reply.clone()).unwrap_or_default()
    }

    /// The question on a card, with everything that is on it.
    pub fn card(&mut self) -> Option<Value> {
        let question = self.desk.os.desktop().questions.into_iter().next()?;
        assert!(matches!(question, UiNode::Permission { .. }));
        Some(json!(question))
    }

    pub fn answers_card(&mut self, msg_type: &str, always: bool) {
        let id = self.card().unwrap()["id"].clone();
        self.does(msg_type, json!({ "arg": id, "always": always }));
        self.rest();
    }
}

/// Two people who know each other.
pub fn befriend(one: &mut Someone, two: &mut Someone) {
    let handle = two.key.strip_prefix("key-").unwrap().to_string();
    one.does("os.find_person", json!({ "value": handle }));
    one.rest();
    one.does("os.add_person", json!({ "person": two.key }));
    one.rest();
    two.later();
    two.does("os.add_person", json!({ "person": one.key }));
    two.rest();
    one.later();
    assert!(one.desk.os.circle.contact(&two.key).unwrap().agreed);
    assert!(two.desk.os.circle.contact(&one.key).unwrap().agreed);
}

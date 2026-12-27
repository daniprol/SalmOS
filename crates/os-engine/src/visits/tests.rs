//! A window of another computer, with a host that is only a few packets.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::{Actor, Desktop, NetPacket, OsError, Role, Source, Transport, UiNode, Welcome};
use serde_json::{Value, json};

use crate::runtime::test_app::{SharedStore, TestDesk};

type Arrives = Result<NetPacket, OsError>;

/// The end of a line that the guest has.
struct Line {
    to_host: Sender<NetPacket>,
    from_host: Receiver<Arrives>,
}

impl Transport for Line {
    fn send(&mut self, packet: &NetPacket) -> Result<(), OsError> {
        self.to_host.send(packet.clone()).map_err(|_| OsError::Network("closed".into()))
    }

    fn try_recv(&mut self) -> Result<Option<NetPacket>, OsError> {
        self.from_host.try_recv().map_or(Ok(None), |arrived| arrived.map(Some))
    }
}

struct Host {
    to_guest: Sender<Arrives>,
    from_guest: Receiver<NetPacket>,
    version: u64,
}

impl Host {
    fn says(&self, packet: NetPacket) {
        self.to_guest.send(Ok(packet)).unwrap();
    }

    fn shows(&mut self, title: &str, children: Value) {
        let window = json!({ "type": "window", "id": "trip", "title": title, "w": 700, "h": 500,
            "children": children });
        let windows = vec![serde_json::from_value(window).unwrap()];
        self.version += 1;
        let desktop = Box::new(Desktop { windows, ..Desktop::default() });
        self.says(NetPacket::Snapshot { version: self.version, desktop });
    }

    fn heard(&self) -> Vec<NetPacket> {
        self.from_guest.try_iter().collect()
    }
}

/// A desk of Marta and the lines that wait at the other end of her links.
fn marta() -> (TestDesk, Arc<Mutex<Vec<Line>>>) {
    let lines: Arc<Mutex<Vec<Line>>> = Arc::default();
    let mut desk = TestDesk::with_store(Box::new(SharedStore::default()));
    let waiting = lines.clone();
    desk.os.join = Some(Arc::new(move |link, _, _| {
        assert_eq!(link, "quic://dani");
        let line = waiting.lock().unwrap().pop();
        let line = line.ok_or_else(|| OsError::Network("no answer".into()))?;
        Ok(Box::new(line) as Box<dyn Transport>)
    }));
    (desk, lines)
}

fn answers(lines: &Arc<Mutex<Vec<Line>>>) -> Host {
    let (to_host, from_guest) = channel();
    let (to_guest, from_host) = channel();
    lines.lock().unwrap().push(Line { to_host, from_host });
    let host = Host { to_guest, from_guest, version: 0 };
    let (host_name, title) = ("Dani".into(), "Trip plan".into());
    host.says(NetPacket::Welcome(Welcome { host: host_name, title, role: Role::Editor }));
    host
}

fn joins(desk: &mut TestDesk) {
    desk.person("desktop", "os.join", json!({ "link": "quic://dani" }));
    assert!(desk.os.run_until_idle(Duration::from_secs(10)));
}

fn sign(desk: &mut TestDesk) -> (String, Vec<String>) {
    let sign = desk.os.desktop().signs.remove("joined").unwrap();
    (sign.text, sign.links.iter().filter_map(|link| link.id().map(String::from)).collect())
}

fn title(desk: &mut TestDesk) -> String {
    let info = desk.os.system_info();
    info.windows.iter().find(|window| window.id == "joined").unwrap().title.clone()
}

fn plan(text: &str) -> Value {
    json!([
        { "type": "input", "id": "note", "value": text },
        { "type": "button", "id": "os.undo", "label": "Undo" },
    ])
}

#[test]
fn a_window_from_another_computer_is_used_like_any_other() {
    let (mut desk, lines) = marta();
    let mut host = answers(&lines);
    host.shows("Trip plan", plan("Train"));
    joins(&mut desk);
    let UiNode::Window { title: shown, w, children, .. } = desk.window("joined") else { panic!() };
    assert_eq!((shown.as_str(), w, children.len()), ("Trip plan", 700, 1), "no widget of the OS");
    assert_eq!(title(&mut desk), "Trip plan");
    assert_eq!(sign(&mut desk).0, "From Dani's computer. You can use it");
    assert_eq!(desk.os.foreign_in("joined"), [Source::Guest { name: "Dani".into() }]);
    host.heard();

    desk.person("joined", "note", json!({ "value": "Train at 9", "was": "Train" }));
    let [NetPacket::Dispatch { message }] = &host.heard()[..] else { panic!("one message") };
    assert_eq!((message.window_id.as_str(), message.msg_type.as_str()), ("trip", "note"));
    assert_eq!(message.payload, json!({ "value": "Train at 9", "was": "Train" }));
    let logged = desk.os.events().last().unwrap().message.payload.clone();
    assert_eq!(logged, json!({}), "the words are not kept here");

    host.shows("Trip plan 2", plan("Train at 9"));
    assert!(desk.os.tick());
    assert_eq!(title(&mut desk), "Trip plan 2");
    assert!(format!("{:?}", desk.window("joined")).contains("Train at 9"));
}

#[test]
fn only_the_person_here_joins_and_the_same_link_opens_one_window() {
    let (mut desk, lines) = marta();
    let link = json!({ "link": "quic://dani" });
    for actor in [Actor::Remote("ana".into()), Actor::Agent("agent".into()), Actor::System] {
        assert!(desk.send(actor, "desktop", "os.join", link.clone()).is_err());
    }
    let mut host = answers(&lines);
    host.shows("Trip plan", plan(""));
    joins(&mut desk);
    joins(&mut desk);
    assert_eq!(desk.os.desktop().windows.len(), 1);
    assert!(desk.send(Actor::Human, "joined", "os.share", json!({ "arg": "viewer" })).is_err());
}

#[test]
fn a_host_that_is_gone_can_come_back_and_one_that_says_no_is_over() {
    let (mut desk, lines) = marta();
    joins(&mut desk);
    let both = ["os.join".to_string(), "os.close".to_string()];
    assert_eq!(sign(&mut desk), ("Somebody's computer doesn't answer".into(), both.to_vec()));

    let mut host = answers(&lines);
    host.shows("Trip plan", plan("Train"));
    desk.person("joined", "os.join", json!({}));
    assert!(desk.os.run_until_idle(Duration::from_secs(10)));
    assert_eq!(sign(&mut desk).1, ["os.close"]);

    host.to_guest.send(Err(OsError::Network("closed".into()))).unwrap();
    desk.os.tick();
    assert_eq!(sign(&mut desk), ("Dani's computer doesn't answer".into(), both.to_vec()));
    assert!(format!("{:?}", desk.window("joined")).contains("Train"), "the content stays");
    host.heard();
    desk.person("joined", "note", json!({ "value": "lost" }));
    assert!(host.heard().is_empty());

    let host = answers(&lines);
    host.to_guest.send(Err(OsError::Denied("the invitation is over".into()))).unwrap();
    desk.person("joined", "os.join", json!({}));
    assert!(desk.os.run_until_idle(Duration::from_secs(10)));
    desk.os.tick();
    assert_eq!(sign(&mut desk).0, "Dani doesn't share this any more");
}

#[test]
fn a_joined_window_is_gone_when_it_closes() {
    let (mut desk, lines) = marta();
    let mut host = answers(&lines);
    host.shows("Trip plan", plan("Train"));
    joins(&mut desk);
    desk.person("joined", "os.close", json!({}));
    assert!(desk.os.run_until_idle(Duration::from_secs(10)));
    assert!(host.to_guest.send(Ok(NetPacket::Subscribe)).is_err(), "nobody listens");
    assert!(desk.os.visits.is_empty() && desk.os.system_info().changes.is_empty());
}

//! A window of another computer, with a host that is only a few packets.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::{
    Actor, Desktop, NetPacket, OsError, Role, Source, Transport, UiNode, Version, Welcome,
};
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
        self.shows_all(&[("trip", title, children)]);
    }

    fn shows_all(&mut self, windows: &[(&str, &str, Value)]) {
        let window = |(id, title, children): &(&str, &str, Value)| {
            json!({ "type": "window", "id": id, "title": title, "w": 700, "h": 500,
                "children": children })
        };
        self.version += 1;
        let mut desktop = json!(Desktop::default());
        desktop["windows"] = windows.iter().map(window).collect();
        self.says(NetPacket::Snapshot { version: self.version, desktop });
    }

    /// Dani has a much newer SalmOS.
    fn is_newer(&self) {
        self.says(NetPacket::Welcome(Welcome { salmos: "99.1".into(), ..welcome(false) }));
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
    answers_with(lines, false)
}

fn answers_with(lines: &Arc<Mutex<Vec<Line>>>, is_space: bool) -> Host {
    let (to_host, from_guest) = channel();
    let (to_guest, from_host) = channel();
    lines.lock().unwrap().push(Line { to_host, from_host });
    let host = Host { to_guest, from_guest, version: 0 };
    host.says(NetPacket::Welcome(welcome(is_space)));
    host
}

fn welcome(is_space: bool) -> Welcome {
    let (host, title) = ("Dani".into(), "Trip plan".into());
    let salmos = Version::own().to_string();
    Welcome { host, title, role: Role::Editor, is_space, salmos, wire: 0 }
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
fn a_document_of_the_host_shows_and_can_be_written_in() {
    let (mut desk, lines) = marta();
    let mut host = answers(&lines);
    let seen = json!({ "version": 3, "total": 1, "first": 0, "lines": [{ "text": "Dear Ana" }] });
    host.shows(
        "Letter",
        json!([{ "type": "document", "id": "text", "path": "a.md", "seen": seen }]),
    );
    joins(&mut desk);
    let shown = format!("{:?}", desk.window("joined"));
    assert!(shown.contains("Dear Ana") && !shown.contains("not open"), "{shown}");
    host.heard();

    let selection = json!({ "from": { "line": 0, "at": 0 }, "to": { "line": 0, "at": 0 } });
    let look = json!({ "id": "text", "first": 0, "count": 9, "selection": selection });
    let edit = json!({ "id": "text", "version": 3, "steps": [] });
    desk.person("joined", "os.look", look.clone());
    desk.person("joined", "os.edit", edit.clone());
    let heard = host.heard();
    let [NetPacket::Dispatch { message: first }, NetPacket::Dispatch { message: second }] =
        &heard[..]
    else {
        panic!("two messages: {heard:?}")
    };
    assert_eq!((first.window_id.as_str(), &first.payload), ("trip", &look));
    assert_eq!((second.msg_type.as_str(), &second.payload), ("os.edit", &edit));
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
    assert!(
        host.to_guest.send(Ok(NetPacket::Subscribe { pictures: true })).is_err(),
        "nobody listens"
    );
    assert!(desk.os.visits.is_empty() && desk.os.system_info().changes.is_empty());
}

/// The titles on the screen.
fn on_screen(desk: &mut TestDesk) -> Vec<String> {
    let windows = desk.os.desktop().windows.into_iter().filter_map(|window| match window {
        UiNode::Window { title, .. } => Some(title),
        _ => None,
    });
    let mut titles: Vec<_> = windows.collect();
    titles.sort();
    titles
}

#[test]
fn a_joined_workspace_has_the_windows_of_the_host() {
    let (mut desk, lines) = marta();
    desk.open("one");
    let mut host = answers_with(&lines, true);
    let write = json!([{ "type": "input", "id": "draft", "value": "", "own": true }]);
    host.shows_all(&[("trip", "Tasks", plan("Train")), ("talk", "Talk", write.clone())]);
    joins(&mut desk);
    assert_eq!(on_screen(&mut desk), ["Talk", "Tasks"]);
    let info = desk.os.system_info();
    let space = info.spaces[0].clone();
    assert_eq!((space.name.as_str(), space.host.as_deref()), ("Trip plan", Some("Dani")));
    assert_eq!(info.space, Some(space.id.clone()));
    assert!(desk.os.desktop().signs.is_empty(), "the taskbar says whose it is");

    let window = |desk: &mut TestDesk, title: &str| {
        let info = desk.os.system_info();
        info.windows.iter().find(|window| window.title == title).unwrap().id.clone()
    };
    let talk = window(&mut desk, "Talk");
    host.heard();
    desk.person(&talk, "draft", json!({ "value": "Hel" }));
    assert!(host.heard().is_empty(), "nobody sees a message before it is sent");
    assert!(format!("{:?}", desk.window(&talk)).contains("Hel"));
    desk.person(&talk, "draft", json!({ "value": "Hello", "submit": true }));
    let heard = host.heard();
    assert!(matches!(&heard[..], [NetPacket::Dispatch { message }] if message.window_id == "talk"));
    assert!(!format!("{:?}", desk.window(&talk)).contains("Hel"));

    // Only the host closes a window for everybody.
    desk.person(&talk, "os.close", json!({}));
    assert_eq!(on_screen(&mut desk), ["Tasks"]);
    desk.person(&talk, "os.focus", json!({}));
    host.shows_all(&[("talk", "Talk", write), ("map", "Map", json!([]))]);
    desk.os.tick();
    assert_eq!(on_screen(&mut desk), ["Map", "Talk"]);

    // The window of a card is in the talk already. The link below it opens it here.
    let link = json!([{ "type": "link", "id": "open_card:poll", "label": "Open" }]);
    host.shows_all(&[
        ("talk", "Talk", link),
        ("map", "Map", json!([])),
        ("poll", "Poll", json!([])),
    ]);
    desk.os.tick();
    assert_eq!(on_screen(&mut desk), ["Map", "Talk"]);
    host.heard();
    desk.person(&talk, "open_card", json!({ "arg": "poll" }));
    desk.os.tick();
    assert_eq!(on_screen(&mut desk), ["Map", "Poll", "Talk"]);
    assert!(host.heard().iter().all(|packet| !matches!(packet, NetPacket::Dispatch { .. })));
    host.shows_all(&[("talk", "Talk", json!([])), ("map", "Map", json!([]))]);
    desk.os.tick();

    // What the person opens is on their own desktop.
    desk.open("two");
    assert_eq!(on_screen(&mut desk), ["Test", "Test"]);
    desk.person("desktop", "os.go_space", json!({ "id": space.id }));
    assert_eq!(on_screen(&mut desk), ["Map", "Talk"]);

    desk.person("desktop", "os.remove_space", json!({ "id": space.id }));
    assert!(desk.os.run_until_idle(Duration::from_secs(10)));
    assert_eq!(on_screen(&mut desk), ["Test", "Test"]);
    assert!(desk.os.visits.is_empty() && desk.os.system_info().spaces.is_empty());
}

#[test]
fn a_workspace_whose_host_is_gone_can_be_tried_again() {
    let (mut desk, lines) = marta();
    let mut host = answers_with(&lines, true);
    host.shows("Tasks", plan("Train"));
    joins(&mut desk);
    let id = desk.os.system_info().windows[0].id.clone();
    let space = desk.os.system_info().spaces[0].id.clone();
    host.to_guest.send(Err(OsError::Network("closed".into()))).unwrap();
    desk.os.tick();
    let sign = desk.os.desktop().signs.remove(&id).unwrap();
    let links: Vec<_> = sign.links.iter().filter_map(|link| link.id()).collect();
    assert_eq!(links, ["os.join", &format!("os.remove_space:{space}")]);

    let mut host = answers_with(&lines, true);
    host.shows("Tasks 2", plan("Train"));
    desk.person(&id, "os.join", json!({}));
    assert!(desk.os.run_until_idle(Duration::from_secs(10)));
    assert_eq!(on_screen(&mut desk), ["Tasks 2"]);
    assert_eq!(desk.os.system_info().spaces.len(), 1);
}

#[test]
fn a_window_gets_its_size_with_its_content() {
    let (mut desk, lines) = marta();
    let mut host = answers(&lines);
    let invitation = json!({ "link": "quic://dani", "title": "Trip plan" });
    desk.person("desktop", "os.join", invitation);
    host.shows("Trip plan", plan("Lisbon"));
    assert!(desk.os.run_until_idle(Duration::from_secs(10)));
    let UiNode::Window { w, h, .. } = desk.window("joined") else { panic!("no window") };
    assert!(w >= 700 && h >= 500, "{w}x{h}");
}

#[test]
fn a_newer_host_costs_only_what_is_new_and_the_sign_says_why() {
    let (mut desk, lines) = marta();
    let mut host = answers(&lines);
    host.is_newer();
    let future = json!({ "type": "hologram", "id": "x" });
    host.shows("Trip plan", json!([future, { "type": "button", "id": "go", "label": "Go" }]));
    joins(&mut desk);
    let UiNode::Window { children, .. } = desk.window("joined") else { panic!() };
    assert!(format!("{:?}", children[0]).contains("This part needs a newer SalmOS"));
    let own = Version::own();
    let why = format!("Dani has SalmOS 99.1.0, and you have {own}. Update to see everything");
    assert_eq!(sign(&mut desk), (why, vec!["os.close".into()]));

    // The rest still works.
    host.heard();
    desk.person("joined", "go", json!({}));
    assert!(matches!(&host.heard()[..], [NetPacket::Dispatch { .. }]));
    host.shows("Trip plan", plan("Train"));
    desk.os.tick();
    assert_eq!(sign(&mut desk).0, "From Dani's computer. You can use it");
}

#[test]
fn a_host_that_speaks_differently_is_not_said_to_be_away() {
    let (mut desk, lines) = marta();
    let mut host = answers(&lines);
    host.shows("Trip plan", plan("Train"));
    joins(&mut desk);
    host.to_guest.send(Err(OsError::OtherVersion)).unwrap();
    desk.os.tick();
    let (text, links) = sign(&mut desk);
    assert_eq!(text, "Dani has another version of SalmOS. Update both to see everything");
    assert_eq!(links, ["os.join", "os.close"]);
}

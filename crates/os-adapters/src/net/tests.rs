//! A host and its clients together, over a real connection on this computer.
//!
//! Tests wait for the `on_wake` callbacks, never for time to pass.

use std::net::TcpStream;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use os_core::{
    Actor, Desktop, Message, NetPacket, OsError, PatchOp, TextAlign, TextStyle, Transport, UiNode,
};
use serde_json::json;

use super::{DesktopServer, LocalChannelTransport, RemoteDesktop, Wake, WebSocketTransport};

const VIEWER: &str = "viewer-token";
const EDITOR: &str = "editor-token";

fn desktop(text: &str) -> Desktop {
    let content =
        UiNode::Text { content: text.into(), style: TextStyle::Normal, align: TextAlign::Left };
    let window = UiNode::Window {
        id: "notes".into(),
        title: "Notes".into(),
        x: 10,
        y: 20,
        w: 300,
        h: 200,
        modal: false,
        flush: false,
        children: vec![content, UiNode::Progress { value: 0.1, max: 1.0 }],
    };
    Desktop { theme: "win95".into(), windows: vec![window], ..Desktop::default() }
}

fn click(msg_type: &str) -> Message {
    Message::new(Actor::Human, "notes", msg_type, json!({ "arg": "1" }))
}

fn wake_signal() -> (Wake, Receiver<()>) {
    let (sender, signal) = channel();
    let wake = move || {
        // It fails when the test has ended and nobody listens any more.
        let _ = sender.send(());
    };
    (Box::new(wake), signal)
}

fn wait_until(signal: &Receiver<()>, mut done: impl FnMut() -> bool) {
    while !done() {
        signal.recv_timeout(Duration::from_secs(10)).expect("nothing arrived in time");
    }
}

struct Host {
    server: DesktopServer,
    signal: Receiver<()>,
}

impl Host {
    fn start() -> Self {
        let server = DesktopServer::start("127.0.0.1:0", VIEWER, EDITOR).unwrap();
        let (wake, signal) = wake_signal();
        server.on_wake(wake);
        Host { server, signal }
    }

    fn connect(&self, name: &str, token: &str) -> (WebSocketTransport, Receiver<()>) {
        let url = format!("ws://{}", self.server.address());
        let transport = WebSocketTransport::connect(&url, name, token).unwrap();
        let (wake, signal) = wake_signal();
        transport.on_wake(wake);
        (transport, signal)
    }

    /// A client that already shows the published desktop.
    fn join(&self, name: &str, token: &str) -> Guest {
        let (transport, signal) = self.connect(name, token);
        let mut remote = RemoteDesktop::new(Box::new(transport)).unwrap();
        wait_until(&signal, || remote.poll().unwrap());
        Guest { remote, signal }
    }

    fn next_messages(&mut self) -> Vec<Message> {
        let mut messages = Vec::new();
        wait_until(&self.signal, || {
            messages = self.server.poll();
            !messages.is_empty()
        });
        messages
    }

    fn wait_for_person(&self, name: &str, window_id: Option<&str>) {
        wait_until(&self.signal, || {
            self.server.people().get(name).is_some_and(|id| id.as_deref() == window_id)
        });
    }
}

struct Guest {
    remote: RemoteDesktop,
    signal: Receiver<()>,
}

impl Guest {
    fn wait_for(&mut self, done: impl Fn(&RemoteDesktop) -> bool) {
        wait_until(&self.signal, || {
            self.remote.poll().unwrap();
            done(&self.remote)
        });
    }
}

/// Waits until the host closes the connection, and returns the reason.
fn wait_for_goodbye(transport: &mut WebSocketTransport, signal: &Receiver<()>) -> String {
    let mut reason = String::new();
    wait_until(signal, || match transport.try_recv() {
        Ok(packet) => {
            assert_eq!(packet, None);
            false
        }
        Err(error) => {
            reason = error.to_string();
            true
        }
    });
    reason
}

#[test]
fn an_editor_sees_the_desktop_and_uses_it() {
    let mut host = Host::start();
    host.server.publish(&desktop("one")).unwrap();
    let mut guest = host.join("ana", EDITOR);
    assert_eq!(guest.remote.desktop(), &desktop("one"));

    host.server.publish(&desktop("two")).unwrap();
    guest.wait_for(|remote| remote.desktop() == &desktop("two"));

    // The client claims to be the person at the host. The host knows better.
    guest.remote.send(click("save")).unwrap();
    let expected = Message { actor: Actor::Remote("ana".into()), ..click("save") };
    assert_eq!(host.next_messages(), [expected]);
}

#[test]
fn publishing_sends_a_patch_only_when_something_changed() {
    let mut host = Host::start();
    host.server.publish(&desktop("one")).unwrap();
    let (mut transport, signal) = host.connect("ana", VIEWER);
    transport.send(&NetPacket::Subscribe).unwrap();
    let mut next = || {
        let mut packet = None;
        wait_until(&signal, || {
            packet = transport.try_recv().unwrap();
            packet.is_some()
        });
        packet.unwrap()
    };
    assert_eq!(next(), NetPacket::Snapshot { version: 1, desktop: desktop("one").into() });
    host.server.publish(&desktop("one")).unwrap();
    host.server.publish(&desktop("two")).unwrap();
    let path = "/windows/0/children/0/content".into();
    let ops = vec![PatchOp::Set { path, value: json!("two") }];
    assert_eq!(next(), NetPacket::Patch { version: 2, ops });
}

#[test]
fn messages_that_are_not_allowed_never_arrive() {
    let mut host = Host::start();
    let mut viewer = host.join("vic", VIEWER);
    viewer.remote.send(click("save")).unwrap();
    viewer.remote.send(click("os.permit")).unwrap();
    // The host handles packets in order. When it knows the place, it has seen the messages.
    host.server.publish(&desktop("one")).unwrap();
    viewer.remote.look_at(Some("notes".into())).unwrap();
    host.wait_for_person("vic", Some("notes"));
    assert_eq!(host.server.poll(), []);

    let mut editor = host.join("eve", EDITOR);
    for msg_type in ["os.permit", "os.deny", "os.accept_ghost", "save"] {
        editor.remote.send(click(msg_type)).unwrap();
    }
    let arrived = host.next_messages();
    assert_eq!(arrived.len(), 1);
    assert_eq!(arrived[0].msg_type, "save");
}

#[test]
fn a_wrong_token_closes_the_connection() {
    let host = Host::start();
    let (mut transport, signal) = host.connect("eve", "editor-tokem");
    let reason = wait_for_goodbye(&mut transport, &signal);
    assert!(reason.contains("wrong token"), "{reason}");
    assert!(host.server.people().is_empty());
}

#[test]
fn hello_must_come_first() {
    let host = Host::start();
    let url = format!("ws://{}", host.server.address());
    let stream = TcpStream::connect(host.server.address()).unwrap();
    let (mut socket, _) = tokio_tungstenite::tungstenite::client(url, stream).unwrap();
    let subscribe = serde_json::to_string(&NetPacket::Subscribe).unwrap();
    socket.send(subscribe.into()).unwrap();
    assert!(socket.read().unwrap().is_close());
}

#[test]
fn packets_that_are_too_large_end_the_connection() {
    let mut host = Host::start();
    let (mut transport, signal) = host.connect("ana", EDITOR);
    let message = Message { payload: json!("x".repeat(2_000_000)), ..click("save") };
    transport.send(&NetPacket::Dispatch { message }).unwrap();
    wait_for_goodbye(&mut transport, &signal);
    assert_eq!(host.server.poll(), []);
}

#[test]
fn guests_see_a_question_without_the_id_that_an_answer_needs() {
    let mut host = Host::start();
    let question = |id: &str| UiNode::Permission {
        id: id.into(),
        actor: "agent:salmos".into(),
        action: "The agent wants to delete a.txt".into(),
        detail: String::new(),
        lasting: String::new(),
        diff: Vec::new(),
    };
    host.server.publish(&Desktop { permission: Some(question("7")), ..desktop("one") }).unwrap();
    let guest = host.join("ana", EDITOR);
    assert_eq!(guest.remote.desktop().permission, Some(question("")));
}

#[test]
fn people_see_where_the_others_look() {
    let mut host = Host::start();
    host.server.publish(&desktop("one")).unwrap();
    let mut first = host.join("ana", VIEWER);
    let mut second = host.join("ana", EDITOR);
    first.remote.look_at(Some("notes".into())).unwrap();
    second.wait_for(|remote| remote.people().get("ana") == Some(&Some("notes".into())));

    // The second Ana got another name, and somebody who comes later knows where she is.
    second.remote.look_at(Some("notes".into())).unwrap();
    host.wait_for_person("ana 2", Some("notes"));
    let mut late = host.join("late", VIEWER);
    late.wait_for(|remote| remote.people().len() == 2);

    // A window that doesn't exist counts as nowhere.
    first.remote.look_at(Some("nonsense".into())).unwrap();
    host.wait_for_person("ana", None);
    late.wait_for(|remote| !remote.people().contains_key("ana"));
}

#[test]
fn a_client_that_leaves_is_forgotten() {
    let mut host = Host::start();
    host.server.publish(&desktop("one")).unwrap();
    let mut stays = host.join("ana", VIEWER);
    let leaves = host.join("bob", VIEWER);
    assert_eq!(host.server.people().len(), 2);

    drop(leaves);
    wait_until(&host.signal, || !host.server.people().contains_key("bob"));
    host.server.publish(&desktop("two")).unwrap();
    stays.wait_for(|remote| remote.desktop() == &desktop("two"));
}

#[test]
fn clients_notice_when_sharing_stops_and_the_port_is_free_again() {
    let host = Host::start();
    let address = host.server.address().to_string();
    let mut guest = host.join("ana", VIEWER);
    drop(host);
    wait_until(&guest.signal, || guest.remote.poll().is_err());
    DesktopServer::start(&address, VIEWER, EDITOR).unwrap();
}

#[test]
fn a_client_that_falls_behind_gets_a_new_snapshot() {
    let mut host = Host::start();
    let (mut transport, signal) = host.connect("slow", VIEWER);
    transport.send(&NetPacket::Subscribe).unwrap();
    // Far more than the queues and the network buffers hold, while the client reads nothing.
    let last = 600;
    for number in 1..=last {
        host.server.publish(&desktop(&format!("{number}{}", "x".repeat(50_000)))).unwrap();
    }

    let mut version = 0;
    let mut snapshots = 0;
    wait_until(&signal, || {
        while let Some(packet) = transport.try_recv().unwrap() {
            match packet {
                NetPacket::Snapshot { version: new, .. } => {
                    snapshots += 1;
                    version = new;
                }
                NetPacket::Patch { version: new, .. } => {
                    assert_eq!(new, version + 1);
                    version = new;
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        version == last
    });
    assert!(snapshots >= 2, "the client was never behind");
}

#[test]
fn a_missed_patch_leads_to_a_new_snapshot() {
    let (viewer_end, mut host_end) = LocalChannelTransport::pair();
    let mut remote = RemoteDesktop::new(Box::new(viewer_end)).unwrap();
    assert_eq!(host_end.try_recv().unwrap(), Some(NetPacket::Subscribe));
    let patch = |version, text: &str| {
        let path = "/windows/0/children/0/content".into();
        NetPacket::Patch { version, ops: vec![PatchOp::Set { path, value: json!(text) }] }
    };

    host_end.send(&NetPacket::Snapshot { version: 1, desktop: desktop("one").into() }).unwrap();
    host_end.send(&patch(1, "old news")).unwrap();
    host_end.send(&patch(2, "two")).unwrap();
    assert!(remote.poll().unwrap());
    assert_eq!(remote.desktop(), &desktop("two"));

    host_end.send(&patch(4, "four")).unwrap();
    host_end.send(&patch(5, "five")).unwrap();
    assert!(!remote.poll().unwrap());
    assert_eq!(remote.desktop(), &desktop("two"));
    assert_eq!(host_end.try_recv().unwrap(), Some(NetPacket::Subscribe));
    assert_eq!(host_end.try_recv().unwrap(), None);

    host_end.send(&NetPacket::Snapshot { version: 5, desktop: desktop("five").into() }).unwrap();
    assert!(remote.poll().unwrap());
    assert_eq!(remote.desktop(), &desktop("five"));

    drop(host_end);
    assert!(matches!(remote.poll(), Err(OsError::Network(_))));
}

#[test]
fn sharing_needs_two_different_tokens() {
    for (viewer, editor) in [("", "b"), ("a", ""), ("same", "same")] {
        assert!(DesktopServer::start("127.0.0.1:0", viewer, editor).is_err());
    }
}

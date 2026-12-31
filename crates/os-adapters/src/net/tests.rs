//! A host and its clients together, over a real connection on this computer: every rule once with
//! WebSocket and once with QUIC.
//!
//! Tests wait for the `on_wake` callbacks, never for time to pass.

mod parts;

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use os_core::remote::WIRE;
use os_core::{
    Actor, Desktop, Message, NetPacket, OsError, PatchOp, PictureFit, Role, Scope, TextAlign,
    TextStyle, Tone, Transport, UiNode, Version, Welcome,
};
use serde_json::{Value, json};

use super::diff::apply;
use super::packing::{self, Packet};
use super::wire::{self, Ended};
use super::{
    Access, DesktopServer, Link, LocalChannelTransport, NetworkTransport, RemoteDesktop, Wake,
};

const VIEWER: &str = "viewer-token";
const EDITOR: &str = "editor-token";

fn access(token: &str, role: Role, scope: Scope) -> Access {
    Access { token: token.into(), role, scope, title: String::new(), name: None, screen: None }
}

/// Everybody may see the whole desktop.
fn accesses() -> Vec<Access> {
    let everything = |token, role| access(token, role, Scope::Desktop);
    vec![everything(VIEWER, Role::Viewer), everything(EDITOR, Role::Editor)]
}

/// A free port of this computer, with each protocol.
const BOTH: [&str; 2] = ["127.0.0.1:0", "quic://127.0.0.1:0"];

fn desktop(text: &str) -> Desktop {
    let content = UiNode::Text {
        content: text.into(),
        style: TextStyle::Normal,
        align: TextAlign::Left,
        tone: Tone::Neutral,
    };
    let window = UiNode::Window {
        menus: Vec::new(),
        takes: Vec::new(),
        id: "notes".into(),
        title: "Notes".into(),
        x: 10,
        y: 20,
        w: 300,
        h: 200,
        modal: false,
        flush: false,
        children: vec![content, UiNode::Progress { value: 0.1, max: 1.0, tone: Tone::Neutral }],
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
    fn start(address: &str) -> Self {
        // Only shown when the test fails.
        println!("sharing on {address}");
        let mut server = DesktopServer::start(address).unwrap();
        server.let_in(accesses()).unwrap();
        let (wake, signal) = wake_signal();
        server.on_wake(wake);
        Host { server, signal }
    }

    fn publish(&mut self, desktop: &Desktop) {
        self.server.publish(|part| part.scope.part_of(desktop.clone(), &[]));
    }

    fn link(&self, token: &str) -> Link {
        self.server.link(token)
    }

    fn connect(&self, name: &str, token: &str) -> (NetworkTransport, Receiver<()>) {
        let transport = NetworkTransport::connect(&self.link(token), name).unwrap();
        let (wake, signal) = wake_signal();
        transport.on_wake(wake);
        (transport, signal)
    }

    /// The same for somebody who may come in and was welcomed.
    fn enter(&self, name: &str, token: &str) -> (NetworkTransport, Receiver<()>) {
        let (mut transport, signal) = self.connect(name, token);
        wait_until(&signal, || matches!(transport.try_recv(), Ok(Some(NetPacket::Welcome(_)))));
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
fn wait_for_goodbye(transport: &mut NetworkTransport, signal: &Receiver<()>) -> String {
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
    for address in BOTH {
        let mut host = Host::start(address);
        host.publish(&desktop("one"));
        let mut guest = host.join("ana", EDITOR);
        assert_eq!(guest.remote.desktop(), &desktop("one"));

        host.publish(&desktop("two"));
        guest.wait_for(|remote| remote.desktop() == &desktop("two"));

        // The client claims to be the person at the host. The host knows better.
        guest.remote.send(click("save")).unwrap();
        let expected = Message { actor: Actor::Remote("ana".into()), ..click("save") };
        assert_eq!(host.next_messages(), [expected]);
    }
}

#[test]
fn publishing_sends_a_patch_only_when_something_changed() {
    for address in BOTH {
        let mut host = Host::start(address);
        host.publish(&desktop("one"));
        let (mut transport, signal) = host.enter("ana", VIEWER);
        transport.send(&NetPacket::Subscribe { pictures: true }).unwrap();
        let mut next = || {
            let mut packet = None;
            wait_until(&signal, || {
                packet = transport.try_recv().unwrap();
                packet.is_some()
            });
            packet.unwrap()
        };
        assert_eq!(next(), NetPacket::Snapshot { version: 1, desktop: json!(desktop("one")) });
        host.publish(&desktop("one"));
        host.publish(&desktop("two"));
        let path = "/windows/0/children/0/content".into();
        let ops = vec![PatchOp::Set { path, value: json!("two") }];
        assert_eq!(next(), NetPacket::Patch { version: 2, ops });
    }
}

#[test]
fn messages_that_are_not_allowed_never_arrive() {
    for address in BOTH {
        let mut host = Host::start(address);
        let mut viewer = host.join("vic", VIEWER);
        viewer.remote.send(click("save")).unwrap();
        viewer.remote.send(click("os.permit")).unwrap();
        // The host handles packets in order. When it knows the place, it has seen the messages.
        host.publish(&desktop("one"));
        viewer.remote.look_at(Some("notes".into())).unwrap();
        host.wait_for_person("vic", Some("notes"));
        assert_eq!(host.server.poll(), []);

        let mut editor = host.join("eve", EDITOR);
        for msg_type in ["os.permit", "os.deny", "os.suggest", "os.accept_idea", "save"] {
            editor.remote.send(click(msg_type)).unwrap();
        }
        let arrived = host.next_messages();
        assert_eq!(arrived.len(), 1);
        assert_eq!(arrived[0].msg_type, "save");
    }
}

#[test]
fn a_wrong_token_closes_the_connection() {
    for address in BOTH {
        let host = Host::start(address);
        let (mut transport, signal) = host.connect("eve", "editor-tokem");
        let reason = wait_for_goodbye(&mut transport, &signal);
        assert!(reason.contains("wrong token"), "{reason}");
        assert!(host.server.people().is_empty());
    }
}

#[test]
fn hello_must_come_first() {
    for address in BOTH {
        let host = Host::start(address);
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let link = host.link(EDITOR);
            let (mut sender, mut receiver) = wire::connect(&link, 1_000).await.ok().unwrap();
            let subscribe =
                serde_json::to_string(&NetPacket::Subscribe { pictures: true }).unwrap();
            sender.send(Packet::Text(subscribe.into())).await.unwrap();
            let Err(Ended::Closed(reason)) = receiver.next().await else { panic!("still open") };
            assert_eq!(reason, "the first packet must be HELLO");
        });
    }
}

#[test]
fn packets_that_are_too_large_end_the_connection() {
    for address in BOTH {
        let mut host = Host::start(address);
        let (mut transport, signal) = host.enter("ana", EDITOR);
        let message = Message { payload: json!("x".repeat(2_000_000)), ..click("save") };
        transport.send(&NetPacket::Dispatch { message }).unwrap();
        wait_for_goodbye(&mut transport, &signal);
        assert_eq!(host.server.poll(), []);
    }
}

#[test]
fn guests_see_a_question_without_the_id_that_an_answer_needs() {
    for address in BOTH {
        let mut host = Host::start(address);
        let question = |id: &str| UiNode::Permission {
            id: id.into(),
            actor: "agent:salmos".into(),
            run: String::new(),
            action: "The agent wants to delete a.txt".into(),
            because: String::new(),
            detail: String::new(),
            words: None,
            lasting: String::new(),
            trust: String::new(),
            diff: Vec::new(),
        };
        host.publish(&Desktop { questions: vec![question("7")], ..desktop("one") });
        let guest = host.join("ana", EDITOR);
        assert_eq!(guest.remote.desktop().questions, [question("")]);
    }
}

#[test]
fn guests_get_menus_and_selections_and_use_them() {
    let shared = |selected: &[usize], disabled: bool| -> Desktop {
        let window = json!({
            "type": "window", "id": "files", "title": "Files",
            "menus": [{ "of": "pick", "items": [
                { "id": "bin", "label": "Bin", "keys": "delete", "disabled": disabled },
            ] }],
            "children": [{ "type": "list", "id": "pick", "items": ["a", "b"],
                "selected": selected, "drops": [1] }],
        });
        let icon_menu = json!([{ "of": "os.open:files", "items": [{ "id": "x", "label": "X" }] }]);
        Desktop {
            windows: vec![serde_json::from_value(window).unwrap()],
            menus: serde_json::from_value(icon_menu).unwrap(),
            ..Desktop::default()
        }
    };
    for address in BOTH {
        let mut host = Host::start(address);
        host.publish(&shared(&[], true));
        let mut guest = host.join("ana", EDITOR);
        assert_eq!(guest.remote.desktop(), &shared(&[], true));

        guest.remote.send(click("bin")).unwrap();
        let actor = Actor::Remote("ana".into());
        assert_eq!(host.next_messages(), [Message { actor, ..click("bin") }]);

        for next in [shared(&[0, 1], false), shared(&[1], false), Desktop::default()] {
            host.publish(&next);
            guest.wait_for(|remote| remote.desktop() == &next);
        }
    }
}

#[test]
fn people_see_where_the_others_look() {
    for address in BOTH {
        let mut host = Host::start(address);
        host.publish(&desktop("one"));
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
}

#[test]
fn a_client_that_leaves_is_forgotten() {
    for address in BOTH {
        let mut host = Host::start(address);
        host.publish(&desktop("one"));
        let mut stays = host.join("ana", VIEWER);
        let leaves = host.join("bob", VIEWER);
        assert_eq!(host.server.people().len(), 2);

        drop(leaves);
        wait_until(&host.signal, || !host.server.people().contains_key("bob"));
        host.publish(&desktop("two"));
        stays.wait_for(|remote| remote.desktop() == &desktop("two"));
    }
}

#[test]
fn clients_notice_when_sharing_stops_and_the_port_is_free_again() {
    for address in BOTH {
        let host = Host::start(address);
        let scheme = if address.starts_with("quic") { "quic://" } else { "" };
        let same_port = format!("{scheme}{}", host.server.address());
        let mut guest = host.join("ana", VIEWER);
        drop(host);
        wait_until(&guest.signal, || guest.remote.poll().is_err());
        DesktopServer::start(&same_port).unwrap();
    }
}

#[test]
fn a_client_that_falls_behind_goes_on_with_what_is_there_now() {
    for address in BOTH {
        let mut host = Host::start(address);
        let (mut transport, signal) = host.enter("slow", VIEWER);
        transport.send(&NetPacket::Subscribe { pictures: true }).unwrap();
        // Far more than what can be on the way, while the client doesn't say that anything arrived.
        let text = |number: u32| {
            let words = (0..30_000).map(|n: u32| n.wrapping_mul(number + 7_919) % 9973);
            format!("{number} {}", words.map(|n| n.to_string()).collect::<String>())
        };
        for number in 1..=20 {
            host.publish(&desktop(&text(number)));
        }
        let mut count = 0;
        let mut last = Value::Null;
        wait_until(&signal, || {
            while let Some(packet) = transport.try_recv().unwrap() {
                let version = match packet {
                    NetPacket::Snapshot { version, desktop } => {
                        last = desktop;
                        version
                    }
                    NetPacket::Patch { version, ops } => {
                        apply(&mut last, &ops).unwrap();
                        version
                    }
                    other => panic!("unexpected {other:?}"),
                };
                count += 1;
                assert_eq!(version, count);
                transport.send(&NetPacket::Got { version }).unwrap();
            }
            last == json!(desktop(&text(20)))
        });
        assert!(count < 20, "it got everything");
    }
}

#[test]
fn nothing_but_text_comes_before_the_welcome() {
    for address in BOTH {
        let host = Host::start(address);
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let link = host.link(EDITOR);
            let (mut sender, mut receiver) = wire::connect(&link, 1_000).await.ok().unwrap();
            let name = "ana".repeat(200);
            let hello = NetPacket::Hello { name, token: link.token.clone(), wire: WIRE };
            let zipped = packing::pack(serde_json::to_string(&hello).unwrap());
            assert!(matches!(zipped, Packet::Binary(_)));
            sender.send(zipped).await.unwrap();
            let Err(Ended::Closed(reason)) = receiver.next().await else { panic!("still open") };
            assert_eq!(reason, "the first packet must be HELLO");
        });
    }
}

#[test]
fn a_picture_arrives_and_moves_on() {
    let with_picture = |color: u32| {
        let pixels = vec![color; 5000];
        let mut desktop = desktop("one");
        let picture =
            UiNode::BitmapBox { w: 100, h: 50, pixels, fit: PictureFit::None, id: String::new() };
        desktop.windows.push(UiNode::window("Photo", vec![picture]));
        desktop
    };
    for address in BOTH {
        let mut host = Host::start(address);
        host.publish(&with_picture(1));
        let mut guest = host.join("ana", VIEWER);
        assert_eq!(guest.remote.desktop(), &with_picture(1));
        host.publish(&with_picture(0xff8800));
        guest.wait_for(|remote| remote.desktop() == &with_picture(0xff8800));
        guest.remote.want_pictures(false).unwrap();
        host.publish(&desktop("two"));
        guest.wait_for(|remote| remote.desktop() == &desktop("two"));
    }
}

#[test]
fn a_missed_patch_leads_to_a_new_snapshot() {
    let (viewer_end, mut host_end) = LocalChannelTransport::pair();
    let mut remote = RemoteDesktop::new(Box::new(viewer_end)).unwrap();
    assert_eq!(host_end.try_recv().unwrap(), Some(NetPacket::Subscribe { pictures: true }));
    let patch = |version, text: &str| {
        let path = "/windows/0/children/0/content".into();
        NetPacket::Patch { version, ops: vec![PatchOp::Set { path, value: json!(text) }] }
    };

    host_end.send(&NetPacket::Snapshot { version: 1, desktop: json!(desktop("one")) }).unwrap();
    host_end.send(&patch(1, "old news")).unwrap();
    host_end.send(&patch(2, "two")).unwrap();
    assert!(remote.poll().unwrap());
    assert_eq!(remote.desktop(), &desktop("two"));

    host_end.send(&patch(4, "four")).unwrap();
    host_end.send(&patch(5, "five")).unwrap();
    assert!(!remote.poll().unwrap());
    assert_eq!(remote.desktop(), &desktop("two"));
    assert_eq!(host_end.try_recv().unwrap(), Some(NetPacket::Subscribe { pictures: true }));
    assert_eq!(host_end.try_recv().unwrap(), None);

    host_end.send(&NetPacket::Snapshot { version: 5, desktop: json!(desktop("five")) }).unwrap();
    assert!(remote.poll().unwrap());
    assert_eq!(remote.desktop(), &desktop("five"));

    drop(host_end);
    assert!(matches!(remote.poll(), Err(OsError::Network(_))));
}

#[test]
fn everybody_needs_a_token_of_their_own() {
    let mut host = Host::start(BOTH[0]);
    for (viewer, editor) in [("", "b"), ("a", ""), ("same", "same")] {
        let both = [
            access(viewer, Role::Viewer, Scope::Desktop),
            access(editor, Role::Editor, Scope::Desktop),
        ];
        assert!(host.server.let_in(both.into()).is_err());
    }
}

#[test]
fn a_client_that_leaves_at_once_still_gets_its_last_message_through() {
    for address in BOTH {
        let mut host = Host::start(address);
        let (mut transport, _) = host.connect("ana", EDITOR);
        transport.send(&NetPacket::Dispatch { message: click("save") }).unwrap();
        drop(transport);
        assert_eq!(host.next_messages()[0].msg_type, "save");
        wait_until(&host.signal, || host.server.people().is_empty());
    }
}

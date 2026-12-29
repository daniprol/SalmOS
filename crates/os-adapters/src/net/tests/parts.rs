//! Guests who see one window, and the person at another computer of their own.

use super::*;

const WINDOW: &str = "window-token";
const LAPTOP: &str = "laptop-token";

fn two_windows() -> Desktop {
    let mail = json!({ "type": "window", "id": "mail", "title": "Mail" });
    let mut desktop = desktop("one");
    desktop.windows.push(serde_json::from_value(mail).unwrap());
    desktop
}

/// Somebody who gets the window `notes`, somebody who gets everything, and the person's laptop.
fn host(address: &str) -> Host {
    let mut host = Host::start(address);
    let laptop = access(LAPTOP, Role::Owner, Scope::Desktop);
    let accesses = vec![
        access(WINDOW, Role::Editor, Scope::window("notes")),
        access(EDITOR, Role::Editor, Scope::Desktop),
        Access { name: Some("laptop".into()), ..laptop },
    ];
    host.server.let_in(accesses).unwrap();
    host.publish(&two_windows()).unwrap();
    host
}

#[test]
fn a_guest_learns_whose_window_it_is_and_what_they_may_do() {
    for address in BOTH {
        let mut host = Host::start(address);
        host.server.set_host("Dani");
        let window = access(WINDOW, Role::Viewer, Scope::window("notes"));
        let named = |title: &str| Access { title: title.into(), ..window.clone() };
        host.server.let_in(vec![named("Notes")]).unwrap();
        host.publish(&two_windows()).unwrap();
        let mut ana = host.join("ana", WINDOW);
        let welcome = Welcome {
            host: "Dani".into(),
            title: "Notes".into(),
            role: Role::Viewer,
            is_space: false,
            salmos: Version::own().to_string(),
        };
        assert_eq!(ana.remote.welcome(), Some(&welcome));

        // Another title is no reason to go.
        host.server.let_in(vec![named("Shopping")]).unwrap();
        host.publish(&desktop("two")).unwrap();
        ana.wait_for(|remote| remote.desktop() == &desktop("two"));
    }
}

#[test]
fn a_guest_of_one_window_gets_and_uses_only_that() {
    for address in BOTH {
        let mut host = host(address);
        let mut ana = host.join("ana", WINDOW);
        assert_eq!(ana.remote.desktop(), &desktop("one"));

        for (window, msg_type) in [("mail", "send"), ("notes", "os.close"), ("notes", "save")] {
            ana.remote.send(Message { window_id: window.into(), ..click(msg_type) }).unwrap();
        }
        let actor = Actor::Remote("ana".into());
        assert_eq!(host.next_messages(), [Message { actor, ..click("save") }]);

        // Nobody tells her about the other window.
        let mut ben = host.join("ben", EDITOR);
        ben.remote.look_at(Some("mail".into())).unwrap();
        host.wait_for_person("ben", Some("mail"));
        ben.remote.look_at(Some("notes".into())).unwrap();
        ana.wait_for(|remote| {
            let place = remote.people().get("ben").cloned().flatten();
            assert_ne!(place.as_deref(), Some("mail"));
            place.as_deref() == Some("notes")
        });
    }
}

#[test]
fn the_person_at_another_computer_answers_questions() {
    for address in BOTH {
        let mut host = host(address);
        let question = json!({
            "type": "permission", "id": "7", "actor": "agent:a", "action": "x", "detail": "",
        });
        let questions = vec![serde_json::from_value(question).unwrap()];
        host.publish(&Desktop { questions, ..two_windows() }).unwrap();
        // Whatever the program there says, it has the name that the person gave it.
        let mut laptop = host.join("ana", LAPTOP);
        assert_eq!(laptop.remote.desktop().questions[0].id(), Some("7"));
        laptop.remote.send(click("os.permit")).unwrap();
        let actor = Actor::Device("laptop".into());
        assert_eq!(host.next_messages(), [Message { actor, ..click("os.permit") }]);
        assert_eq!(host.join("ana", EDITOR).remote.desktop().questions[0].id(), Some(""));
    }
}

#[test]
fn who_is_not_invited_any_more_has_to_go() {
    for address in BOTH {
        let mut host = host(address);
        let mut ana = host.join("ana", WINDOW);
        let mut ben = host.join("ben", EDITOR);
        let editor = access(EDITOR, Role::Editor, Scope::Desktop);
        host.server.let_in(vec![editor.clone()]).unwrap();
        wait_until(&ana.signal, || ana.remote.poll().is_err());
        host.publish(&desktop("two")).unwrap();
        ben.wait_for(|remote| remote.desktop() == &desktop("two"));

        // Invited again, she sees what there is now, and nothing from before.
        let window = access(WINDOW, Role::Editor, Scope::window("notes"));
        host.server.let_in(vec![editor, window]).unwrap();
        let (mut transport, signal) = host.enter("ana", WINDOW);
        transport.send(&NetPacket::Subscribe).unwrap();
        let mut packet = None;
        wait_until(&signal, || {
            packet = transport.try_recv().unwrap();
            packet.is_some()
        });
        let Some(NetPacket::Snapshot { desktop: now, .. }) = packet else { panic!("{packet:?}") };
        assert_eq!(now, json!(Desktop::default()));
        host.publish(&desktop("three")).unwrap();
        let mut ana = host.join("ana", WINDOW);
        ana.wait_for(|remote| remote.desktop() == &desktop("three"));
    }
}

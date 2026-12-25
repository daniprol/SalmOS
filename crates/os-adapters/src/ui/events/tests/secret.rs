//! What a person types in an input for a key stays on their screen, as stars.

use super::*;

fn person_with_key_input() -> Person {
    person(vec![window(
        "settings",
        [60, 40, 300, 180],
        json!([
            { "type": "input", "id": "os.secret:anthropic", "secret": true, "placeholder": "Key" },
            { "type": "input", "id": "name", "value": "" }
        ]),
    )])
}

fn shown(person: &mut Person) -> String {
    person.see(|_, desktop, _| match desktop.windows[0].find("os.secret:anthropic") {
        Some(UiNode::Input { value, .. }) => value.clone(),
        _ => panic!("no input"),
    })
}

#[test]
fn a_key_is_sent_once_and_only_with_enter() {
    let mut person = person_with_key_input();
    person.clicks("settings", "os.secret:anthropic");
    for text in ["sk-1", "2 \n", "ñ3"] {
        assert_eq!(person.does(Input::Text(text.into())), []);
    }
    assert_eq!(shown(&mut person), "******");
    let sent = person.presses(Key::Enter);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].msg_type, "os.secret");
    let payload = json!({ "arg": "anthropic", "value": "sk-123", "submit": true });
    assert_eq!(sent[0].payload, payload);
    assert_eq!(shown(&mut person), "");
    assert_eq!(person.presses(Key::Enter), [], "an empty one would remove the key");
}

#[test]
fn a_key_cannot_be_copied_and_is_gone_when_the_focus_moves() {
    let mut person = person_with_key_input();
    person.clicks("settings", "os.secret:anthropic");
    person.does(Input::Text("sk-123".into()));
    for key in ['a', 'c'] {
        person.presses_ctrl(Key::Char(key));
    }
    person.clicks("settings", "name");
    assert_eq!(person.presses_ctrl(Key::Char('v')), []);
    person.clicks("settings", "os.secret:anthropic");
    assert_eq!(shown(&mut person), "");
}

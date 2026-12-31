//! What is said although the keyboard is somewhere else.

use super::*;

fn chat(lines: &[(&str, bool)]) -> Value {
    let line = |(text, own): &(&str, bool)| json!({ "who": "ana", "text": text, "own": own });
    let lines: Vec<Value> = lines.iter().map(line).collect();
    json!([{ "type": "chat_log", "id": "talk", "lines": lines }])
}

fn window_with(it: &mut Listener, children: Value) {
    it.desktop.windows = listener(children).desktop.windows;
}

#[test]
fn what_was_there_before_is_no_news() {
    let mut it = listener(chat(&[("hello", false)]));
    assert_eq!(it.news(), None);
}

#[test]
fn new_lines_of_others_are_said_even_the_same_twice() {
    let mut it = listener(chat(&[("hello", false)]));
    it.hear();
    window_with(&mut it, chat(&[("hello", false), ("hi", true), ("ok", false)]));
    assert_eq!(it.news().as_deref(), Some("ana: ok"));
    let first = it.told().nodes.iter().find(|(_, node)| node.live().is_some()).unwrap().0;
    window_with(&mut it, chat(&[("hello", false), ("hi", true), ("ok", false), ("ok", false)]));
    assert_eq!(it.news().as_deref(), Some("ana: ok"));
    let second = it.told().nodes.iter().find(|(_, node)| node.live().is_some()).unwrap().0;
    assert_ne!(first, second);
}

#[test]
fn a_new_error_in_the_window_in_front_is_said() {
    let mut it = listener(json!([]));
    it.hear();
    let error = json!([{ "type": "text", "content": "No such address", "style": "error" }]);
    window_with(&mut it, error);
    assert_eq!(it.news().as_deref(), Some("No such address"));
}

#[test]
fn a_notice_is_said_and_can_be_sent_away() {
    let mut it = listener(json!([]));
    it.hear();
    it.desktop.notices.push(
        serde_json::from_value(json!({
            "window": "mail", "app": "Mail", "icon": "mail", "title": "Ana", "text": "Lunch?", "at_ms": 5
        }))
        .unwrap(),
    );
    assert_eq!(it.news().as_deref(), Some("Mail, Ana, Lunch?"));
    let away = it.press("Dismiss “Ana”");
    assert_eq!((&*away[0].msg_type, &*away[0].window_id), ("os.dismiss_notice", "mail"));
}

#[test]
fn what_a_command_wrote_is_said_without_what_was_typed() {
    let terminal = |lines: &[(&str, &str)]| {
        let lines = lines.iter().map(|(text, style)| json!({ "text": text, "style": style }));
        json!([{ "type": "terminal", "id": "line", "lines": lines.collect::<Vec<_>>() }])
    };
    let mut it = listener(terminal(&[("Type a command", "dim")]));
    it.hear();
    let after = [
        ("Type a command", "dim"),
        ("~ $ ls", "command"),
        ("a.txt", "output"),
        ("b.txt", "output"),
    ];
    window_with(&mut it, terminal(&after));
    assert_eq!(it.news().as_deref(), Some("a.txt. b.txt"));
}

/// A screen reader follows each choice that it hears about.
#[test]
fn a_list_beside_the_keyboard_tells_its_choice_only_in_words() {
    let mut it = listener(json!([
        { "type": "input", "id": "words", "value": "" },
        { "type": "list", "id": "rows", "items": ["one", "two"], "selected_index": 0 },
    ]));
    it.controller.view.focus = Some(crate::ui::WidgetKey::new("app", "words"));
    assert!(it.hear().contains("ListBoxOption \"one\" (1 of 2, \"chosen\")"), "{}", it.hear());
    it.controller.view.focus = Some(crate::ui::WidgetKey::new("app", "rows"));
    assert!(it.hear().contains("> ListBoxOption \"one\" (selected, 1 of 2)"), "{}", it.hear());
}

#[test]
fn where_pasted_rows_go_is_said_each_time() {
    let mut it = listener(json!([{ "type": "text", "content": "Nothing yet" }]));
    if let UiNode::Window { takes, .. } = &mut it.desktop.windows[0] {
        let entries = json!([{ "id": "add", "entries": true, "fields": ["shop", "total"] }]);
        *takes = serde_json::from_value(entries).unwrap();
    }
    it.hear();
    it.controller.clipboard = "Shop\tTotal\tPhone\nRuiz\t3,50\t91\nPaz\t007\t92".into();
    let paste = || Input::Key { key: Key::Char('v'), mods: Mods { ctrl: true, ..Mods::default() } };
    let said = "Add 2 entries, App · without Phone";
    let sent = it.input(paste());
    assert_eq!(sent[0].msg_type, "os.hand_over");
    assert_eq!(it.news().as_deref(), Some(said));
    let of_news = |it: &Listener| {
        it.told().nodes.iter().find(|(_, node)| node.live().is_some()).map(|(id, _)| *id)
    };
    let first = of_news(&it);
    it.input(paste());
    assert_eq!(it.news().as_deref(), Some(said));
    assert_ne!(of_news(&it), first);
}

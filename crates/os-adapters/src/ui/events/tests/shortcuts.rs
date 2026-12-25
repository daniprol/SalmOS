//! Shortcuts: what they do, the window switcher, and new keys for them.

use os_core::shortcut::ChangedKeys;
use os_core::{Outcome, Run, Shortcuts};

use super::*;

/// `files` and `notes` are on the screen, with `notes` in front. `todo` is minimized.
fn three_windows() -> Person {
    let mut person = notes_and_files();
    let button = |id: &str| json!({ "type": "button", "id": format!("window:{id}"), "label": id });
    let bar =
        json!({ "type": "row", "children": [button("files"), button("notes"), button("todo")] });
    person.desktop.bar = Some(node(bar));
    person
}

fn with_keys(person: &mut Person, action: &str, keys: &str) {
    let changed = ChangedKeys::from([(action.into(), keys.into())]);
    person.desktop.shortcuts = Shortcuts::in_use(&changed, |app| Some(app.into()));
}

fn chosen(person: &mut Person) -> Option<String> {
    person.view().switcher.as_ref().map(|it| it.windows[it.chosen].clone())
}

#[test]
fn alt_and_ctrl_with_tab_go_to_the_window_before_and_back() {
    for keys in ["alt+tab", "ctrl+tab"] {
        let mut person = three_windows();
        assert_sent(&person.holds(keys), &[]);
        assert_eq!(chosen(&mut person).as_deref(), Some("files"));
        assert_sent(&person.lets_go(), &["files os.focus {}"]);
        assert_eq!(chosen(&mut person), None);
    }
}

#[test]
fn the_switcher_goes_through_all_windows_and_the_minimized_ones_are_last() {
    let mut person = three_windows();
    person.holds("alt+tab");
    let mut seen = Vec::new();
    for keys in ["alt+tab", "alt+tab", "alt+shift+tab", "alt+right", "alt+left"] {
        person.holds(keys);
        seen.extend(chosen(&mut person));
    }
    assert_eq!(seen, ["todo", "notes", "todo", "notes", "todo"]);
    assert_sent(&person.types("x"), &[]);
    // Shift alone does not hold the switcher open, and does not close it.
    let alt = Mods { alt: true, ..Mods::default() };
    assert_sent(&person.does(Input::Mods(alt)), &[]);
    assert_sent(&person.lets_go(), &["todo os.focus {}"]);

    person.holds("alt+shift+tab");
    assert_eq!(chosen(&mut person).as_deref(), Some("todo"), "backwards starts at the end");
    assert_sent(&person.holds("alt+escape"), &[]);
    assert_sent(&person.lets_go(), &[]);
}

#[test]
fn the_mouse_chooses_in_the_switcher() {
    let mut person = three_windows();
    person.holds("ctrl+tab");
    let tile = person.see(|_, _, layout| layout.switcher.as_ref().unwrap().tiles[2].rect);
    assert_sent(&person.clicks_at(tile.x + 5, tile.y + 5), &["todo os.focus {}"]);
    assert_sent(&person.lets_go(), &[]);
    person.holds("ctrl+tab");
    assert_sent(&person.clicks_at(1, 1), &[]);
    assert_sent(&person.lets_go(), &[]);
}

#[test]
fn the_switcher_closes_when_a_window_goes_away_or_a_question_comes() {
    let mut person = three_windows();
    person.holds("alt+tab");
    person.desktop.windows.remove(0);
    person.desktop.bar = None;
    assert_eq!(chosen(&mut person), None);

    let mut person = three_windows();
    person.holds("alt+tab");
    person.asked("7");
    assert_sent(&person.lets_go(), &[]);
    assert_sent(&person.holds("alt+tab"), &[]);
    assert_eq!(chosen(&mut person), None);
}

#[test]
fn windows_go_where_the_arrows_point() {
    let mut person = three_windows();
    for (keys, message) in [
        ("alt+left", r#"notes os.snap {"side":"left"}"#),
        ("alt+right", r#"notes os.snap {"side":"right"}"#),
        ("alt+up", "notes os.zoom {}"),
        ("alt+down", "notes os.minimize {}"),
    ] {
        assert_sent(&person.holds(keys), &[message]);
    }
    let mut empty = person_without_windows();
    assert_sent(&empty.holds("alt+left"), &[]);
}

fn person_without_windows() -> Person {
    person(Vec::new())
}

#[test]
fn the_desktop_shows_and_the_same_windows_come_back() {
    let mut person = three_windows();
    let away = person.holds("ctrl+shift+d");
    assert_sent(&away, &["files os.minimize {}", "notes os.minimize {}"]);
    person.desktop.windows.clear();
    person.desktop.focused = None;
    let back = person.holds("ctrl+shift+d");
    assert_sent(&back, &["files os.focus {}", "notes os.focus {}"]);
    assert_sent(&person.holds("ctrl+shift+d"), &[]);
}

#[test]
fn nothing_keeps_a_person_in_full_screen() {
    let mut person = three_windows();
    person.presses(Key::F(11));
    assert!(person.view().full_screen);
    person.asked("7");
    assert_sent(&person.presses(Key::F(11)), &[]);
    assert!(!person.view().full_screen, "also while a question is open");
    person.presses(Key::F(11));
    assert!(!person.view().full_screen, "but not into it");

    let mut person = three_windows();
    person.presses(Key::F(11));
    with_keys(&mut person, "full_screen", "");
    assert_sent(&person.presses(Key::F(11)), &[]);
    assert!(person.view().full_screen);
    assert_sent(&person.clicks("desktop", "leave_full_screen"), &[]);
    assert!(!person.view().full_screen);
}

#[test]
fn the_list_of_shortcuts_opens_and_closes() {
    let mut person = three_windows();
    for close in ["f1", "escape"] {
        person.presses(Key::F(1));
        assert!(person.see(|_, _, layout| layout.shortcut_list.is_some()));
        assert_sent(&person.types("x"), &[]);
        assert_sent(&person.holds(close), &[]);
        assert!(!person.view().shows_shortcuts);
    }
    person.presses(Key::F(1));
    assert_sent(&person.clicks("notes", "save"), &[]);
    assert!(!person.view().shows_shortcuts);
    person.presses(Key::F(1));
    assert_sent(&person.holds("ctrl+w"), &["notes os.close {}"]);
    assert!(!person.view().shows_shortcuts, "other shortcuts work at once");
}

#[test]
fn a_person_uses_their_own_keys_and_not_the_usual_ones() {
    let mut person = three_windows();
    with_keys(&mut person, "close", "alt+x");
    assert_sent(&person.holds("ctrl+w"), &[]);
    assert_sent(&person.holds("alt+x"), &["notes os.close {}"]);
    with_keys(&mut person, "open:notes", "ctrl+shift+n");
    let open = r#"desktop os.open {"app":"notes","reuse":true}"#;
    assert_sent(&person.holds("ctrl+shift+n"), &[open]);
}

#[test]
fn a_saved_request_goes_the_way_of_a_typed_one() {
    let mut person = three_windows();
    with_keys(&mut person, "ask:tidy up", "ctrl+shift+u");
    person.holds("ctrl+k");
    person.types("half a sentence");
    let sent = person.holds("ctrl+shift+u");
    assert_sent(&sent, &[r#"notes os.ask {"prompt":"tidy up"}"#]);
    assert!(person.view().agent_box.open);
    assert_eq!(person.view().agent_box.draft, "half a sentence");

    let mut person = three_windows();
    with_keys(&mut person, "ask:tidy up", "ctrl+shift+u");
    person.desktop.agent.connected = false;
    let sent = person.holds("ctrl+shift+u");
    assert_eq!(sent[0].payload["app"], "settings", "there is nobody to ask");
}

#[test]
fn the_stop_key_never_stops_an_agent_at_random() {
    let run = |id: &str, conversation: &str, outcome| Run {
        id: id.into(),
        conversation: conversation.into(),
        outcome,
        ..Run::default()
    };
    let mut person = three_windows();
    assert_sent(&person.holds("ctrl+shift+x"), &[]);

    let files = run("1", "files", Outcome::Working);
    let helper = Run { parent: Some("1".into()), ..run("2", "helper", Outcome::Working) };
    let paused = Run { paused: true, ..run("3", "desktop", Outcome::Working) };
    person.desktop.agent.runs = vec![files, helper, paused];
    assert_sent(&person.holds("ctrl+shift+x"), &[r#"desktop os.cancel {"id":"1"}"#]);

    person.desktop.agent.runs.push(run("4", "todo", Outcome::Working));
    let sent = person.holds("ctrl+shift+x");
    assert_sent(&sent, &[r#"desktop os.open {"app":"agents","reuse":true}"#]);

    // The window in front comes first, with what waits for its turn there.
    person.desktop.agent.runs.push(run("5", "notes", Outcome::Working));
    person.desktop.agent.runs.push(run("6", "notes", Outcome::Waiting));
    let both = [r#"desktop os.cancel {"id":"6"}"#, r#"desktop os.cancel {"id":"5"}"#];
    assert_sent(&person.holds("ctrl+shift+x"), &both);
}

/// A window with a button that waits for keys.
fn settings() -> Person {
    let button = json!([
        { "type": "button", "id": "record_keys:close", "label": "ctrl+w" },
        { "type": "input", "id": "name" }
    ]);
    person(vec![window("settings", [50, 50, 300, 120], button)])
}

#[test]
fn a_button_waits_for_new_keys_which_then_do_nothing_else() {
    for (keys, recorded) in [
        ("ctrl+shift+q", "ctrl+shift+q"),
        ("ctrl+w", "ctrl+w"),
        ("f11", "f11"),
        ("alt+tab", "alt+tab"),
        ("ctrl+space", "ctrl+space"),
        ("backspace", ""),
        // The app says that these are for typing.
        ("a", "a"),
        ("space", "space"),
    ] {
        let mut person = settings();
        assert_sent(&person.clicks("settings", "record_keys:close"), &[]);
        let expected = format!(r#"settings record_keys {{"arg":"close","keys":"{recorded}"}}"#);
        assert_sent(&person.holds(keys), &[&expected]);
        assert_eq!(person.view().recording, None);
        assert!(!person.view().full_screen);
    }
}

#[test]
fn escape_a_click_and_a_question_stop_the_waiting() {
    let mut person = settings();
    person.clicks("settings", "record_keys:close");
    assert_sent(&person.presses(Key::Escape), &[]);
    assert_eq!(person.view().recording, None);

    person.clicks("settings", "record_keys:close");
    person.clicks("settings", "name");
    assert_eq!(person.view().recording, None);

    person.clicks("settings", "record_keys:close");
    person.asked("7");
    assert_sent(&person.holds("ctrl+shift+q"), &[]);
    assert_eq!(person.view().recording, None);
}

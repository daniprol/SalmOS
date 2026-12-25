//! Choosing a theme with the mouse and with the keys.

use super::*;

/// Two groups of previews, three in a row: `a b c / d`, then `e f`. `e` is chosen.
fn themes() -> Person {
    let grid = |ids: &[&str]| {
        let preview = |id: &&str| {
            json!({ "type": "preview", "id": format!("theme:{id}"), "theme": "win95",
                    "label": id, "selected": *id == "e" })
        };
        json!({ "type": "grid", "cols": 3, "children": ids.iter().map(preview).collect::<Vec<_>>() })
    };
    let page = json!([{ "type": "scroll", "id": "page", "children": [
        grid(&["a", "b", "c", "d"]), { "type": "text", "content": "Old" }, grid(&["e", "f"])
    ] }]);
    person(vec![window("settings", [40, 20, 420, 200], page)])
}

fn focused(person: &mut Person) -> String {
    let focus = person.view().focus.clone().expect("something has the keyboard");
    focus.widget.trim_start_matches("theme:").into()
}

#[test]
fn a_click_chooses_a_preview() {
    let mut person = themes();
    let sent = person.clicks("settings", "theme:b");
    assert_sent(&sent, &[r#"settings theme {"arg":"b"}"#]);
}

#[test]
fn arrows_go_from_preview_to_preview_and_enter_chooses() {
    let mut person = themes();
    let clip = person.look_at(&key("settings", "theme:e"), |placed| placed.clip);
    assert!(person.rect("settings", "theme:e").bottom() > clip.bottom(), "it is out of view");
    assert_eq!(person.presses(Key::Down), []);
    assert_eq!(focused(&mut person), "e", "the first key goes to the chosen one");
    assert!(person.rect("settings", "theme:e").bottom() <= clip.bottom(), "and shows it");

    let steps = [
        (Key::Right, "f"),
        (Key::Right, "f"),
        (Key::Up, "d"),
        (Key::Up, "a"),
        (Key::Right, "b"),
        (Key::Down, "d"),
        (Key::Down, "e"),
        (Key::Down, "e"),
        (Key::Home, "a"),
        (Key::Left, "a"),
        (Key::End, "f"),
    ];
    for (pressed, expected) in steps {
        assert_eq!(person.presses(pressed), []);
        assert_eq!(focused(&mut person), expected, "{pressed:?}");
    }
    assert_sent(&person.presses(Key::Enter), &[r#"settings theme {"arg":"f"}"#]);
    assert_sent(&person.does(Input::Text(" ".into())), &[r#"settings theme {"arg":"f"}"#]);
}

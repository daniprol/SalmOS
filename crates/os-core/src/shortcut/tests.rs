//! Reading keys, the usual ones, and what the person can change.

use super::*;

fn keys(text: &str) -> Keys {
    text.parse().unwrap()
}

fn changed(changes: &[(&str, &str)]) -> ChangedKeys {
    changes.iter().map(|(action, keys)| (action.to_string(), keys.to_string())).collect()
}

fn problem(result: Result<ChangedKeys, OsError>) -> String {
    result.unwrap_err().to_string()
}

#[test]
fn keys_are_read_in_any_order_and_written_in_one() {
    assert_eq!(keys("Shift+Ctrl+D").to_string(), "ctrl+shift+d");
    assert_eq!(keys("ctrl+plus").key, "plus");
    assert_eq!(keys("win+f24").to_string(), "super+f24");
    for wrong in ["", "ctrl+", "ctrl", "hyper+a", "f0", "f25", "ctrl++", "ab"] {
        assert!(wrong.parse::<Keys>().is_err(), "{wrong}");
    }
    if cfg!(not(target_os = "macos")) {
        assert_eq!(keys("ctrl+shift+pageup").for_people(), "Ctrl+Shift+Page Up");
    }
}

#[test]
fn the_usual_keys_can_all_be_used_and_no_two_actions_share_them() {
    let mut seen: Vec<Keys> = Vec::new();
    for action in ACTIONS {
        for text in action.keys.split(' ') {
            let keys = keys(text);
            assert_eq!(keys.problem(), None, "{}", action.id);
            assert_eq!(keys.to_string(), text, "written as it is read");
            // Ctrl and Alt together are AltGr on many keyboards.
            assert!(!(keys.ctrl && keys.alt), "{text}");
            assert!(!seen.contains(&keys), "{text}");
            seen.push(keys);
        }
    }
    let first_ids = ACTIONS.map(|action| action.id);
    assert!(first_ids.iter().enumerate().all(|(at, id)| !first_ids[..at].contains(id)));
}

#[test]
fn keys_that_type_or_edit_a_text_cannot_be_used() {
    for text in ["d", "shift+d", "enter", "tab", "shift+left", "space", "plus"] {
        assert!(keys(text).problem().unwrap().contains("is for typing"), "{text}");
    }
    for text in ["ctrl+c", "ctrl+shift+c", "ctrl+enter", "ctrl+shift+left", "ctrl+v"] {
        assert!(keys(text).problem().unwrap().contains("is always for this"), "{text}");
    }
    assert!(keys("ctrl+alt+q").problem().unwrap().contains("some keyboards"));
    for text in ["f5", "ctrl+shift+v", "alt+enter", "ctrl+alt+left", "super+d", "ctrl+space"] {
        assert_eq!(keys(text).problem(), None, "{text}");
    }
}

#[test]
fn the_person_changes_keys_and_goes_back() {
    let mine = with_keys(&ChangedKeys::new(), "ask", Some("Alt+Space ctrl+k")).unwrap();
    assert_eq!(mine, changed(&[("ask", "alt+space ctrl+k")]));
    let mine = with_keys(&mine, "undo", Some("")).unwrap();
    let in_use = Shortcuts::in_use(&mine, |_| None);
    assert_eq!(in_use.find(&keys("alt+space")).unwrap().action, "ask");
    assert_eq!(in_use.find(&keys("ctrl+z")), None);
    assert_eq!(in_use.hint("undo"), None);
    let mine = with_keys(&mine, "undo", None).unwrap();
    // The usual keys are no change, whoever wrote them.
    assert_eq!(with_keys(&mine, "ask", Some("ctrl+k")).unwrap(), ChangedKeys::new());
}

#[test]
fn keys_belong_to_one_action() {
    let taken = problem(with_keys(&ChangedKeys::new(), "ask", Some("ctrl+w")));
    assert!(taken.contains(r#"is taken by "Close the window""#), "{taken}");
    // After it was taken away from the other one it is free, but then the other can't go back.
    let mine = with_keys(&ChangedKeys::new(), "close", Some("")).unwrap();
    let mine = with_keys(&mine, "ask", Some("ctrl+w")).unwrap();
    assert!(problem(with_keys(&mine, "close", None)).contains("is taken by"));
    // A new version can have a new action with keys that the person uses already.
    let mine = changed(&[("open:notes", "ctrl+w")]);
    let in_use = Shortcuts::in_use(&mine, |app| Some(app.to_uppercase()));
    assert_eq!(in_use.find(&keys("ctrl+w")).unwrap().name, "Open NOTES");
    assert_eq!(in_use.keys_of("close"), []);
}

#[test]
fn apps_and_requests_can_have_keys_too() {
    let mine = with_keys(&ChangedKeys::new(), "open:notes", Some("alt+n")).unwrap();
    let mine = with_keys(&mine, "ask:Tidy my desk.", Some("alt+t")).unwrap();
    let in_use = Shortcuts::in_use(&mine, |_| None);
    assert_eq!(in_use.find(&keys("alt+n")), None, "the app is gone");
    assert_eq!(in_use.find(&keys("alt+t")).unwrap().name, "Tidy my desk.");
    assert_eq!(in_use.without_requests().find(&keys("alt+t")), None);
    for keys in [Some(""), None] {
        assert_eq!(with_keys(&mine, "ask:Tidy my desk.", keys).unwrap().len(), 1);
    }
    for action in ["ask:", "open: ", "dance"] {
        assert!(problem(with_keys(&mine, action, Some("alt+x"))).contains("no action"));
    }
}

#[test]
fn an_old_file_with_unknown_keys_still_works() {
    let mine = changed(&[("ask", "hyper+q alt+q"), ("dance", "alt+d")]);
    let in_use = Shortcuts::in_use(&mine, |_| None);
    assert_eq!(in_use.keys_of("ask"), [keys("alt+q")]);
    assert_eq!(in_use.0.len(), ACTIONS.len());
}

#[test]
fn the_docs_have_the_usual_keys() {
    let docs = include_str!("../../../../docs/get-started/keys.md");
    let in_docs = |keys: &str| {
        let keys = keys.replace(',', "comma").replace('=', "equal").replace('-', "minus");
        format!("++{keys}++")
    };
    // The table has no place for the other keys of a Mac.
    let on_a_mac = cfg!(target_os = "macos");
    for action in ACTIONS.iter().filter(|action| !on_a_mac || action.id != "suggest") {
        let keys = action.keys.split(' ').map(in_docs);
        let row = format!("| {} | {} |", action.name, keys.collect::<Vec<_>>().join(", "));
        assert!(docs.contains(&row), "docs/get-started/keys.md has no {row}");
    }
}

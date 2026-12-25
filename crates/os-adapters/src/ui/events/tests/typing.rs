use super::*;
use crate::ui::view_state::MAGIC_BAR;

#[test]
fn every_change_sends_the_whole_text_and_enter_submits_it() {
    let mut person = notes_and_files();
    person.clicks("notes", "title");
    person.presses(Key::End);
    let sent = person.types("s!");
    assert_sent(
        &sent,
        &[r#"notes title {"value":"Salmons"}"#, r#"notes title {"value":"Salmons!"}"#],
    );
    assert_sent(&person.presses(Key::Backspace), &[r#"notes title {"value":"Salmons"}"#]);
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"notes title {"submit":true,"value":"Salmons"}"#]);
    assert_sent(&person.presses(Key::Left), &[]);
}

#[test]
fn enter_starts_a_new_line_in_an_editor() {
    let mut person = notes_and_files();
    person.clicks("notes", "body");
    person.presses_ctrl(Key::Home);
    assert_sent(&person.presses(Key::Enter), &[r#"notes body {"value":"\none\ntwo"}"#]);
    assert_eq!(person.view().caret.position, 1);
}

#[test]
fn up_and_down_keep_the_column_across_a_short_line() {
    let mut person = notes_and_files();
    person.app_sets("notes", "body", "mmmmm\ni\nmmmmm");
    person.clicks("notes", "body");
    person.presses_ctrl(Key::Home);
    (0..4).for_each(|_| drop(person.presses(Key::Right)));
    person.presses(Key::Down);
    assert_eq!(person.view().caret.position, 7);
    person.presses(Key::Down);
    assert_eq!(person.view().caret.position, 8 + 4);
    person.presses_shift(Key::Up);
    person.presses_shift(Key::Up);
    assert_eq!((person.view().caret.position, person.view().caret.anchor), (4, 12));
    person.presses(Key::Home);
    assert_eq!(person.view().caret.position, 0);
    person.presses(Key::End);
    assert_eq!(person.view().caret.position, 5);
}

#[test]
fn words_can_be_jumped_over_and_deleted() {
    let mut person = notes_and_files();
    person.app_sets("notes", "title", "cold salmon soup");
    person.clicks("notes", "title");
    person.presses(Key::End);
    person.presses_ctrl(Key::Left);
    let sent = person.presses_ctrl(Key::Backspace);
    assert_sent(&sent, &[r#"notes title {"value":"cold soup"}"#]);
}

#[test]
fn text_moves_through_the_clipboard_and_becomes_one_line() {
    let mut person = notes_and_files();
    person.clicks("notes", "body");
    person.presses_ctrl(Key::Char('a'));
    assert_sent(&person.presses_ctrl(Key::Char('x')), &[r#"notes body {"value":""}"#]);
    person.clicks("notes", "title");
    person.presses_ctrl(Key::Char('a'));
    let sent = person.presses_ctrl(Key::Char('v'));
    assert_sent(&sent, &[r#"notes title {"value":"one two"}"#]);
}

#[test]
fn a_fast_typist_loses_nothing_while_the_host_is_slow() {
    let mut person = notes_and_files();
    person.clicks("notes", "title");
    person.presses_ctrl(Key::Char('a'));
    let sent = person.types("abc");
    assert_eq!(person.reads("notes", "title"), "abc");
    for (arrived, typed) in [(0, "abcd"), (2, "abcde")] {
        person.app_echoes(&sent[arrived..=arrived]);
        assert_eq!(person.reads("notes", "title"), &typed[..typed.len() - 1]);
        person.types(&typed[typed.len() - 1..]);
        assert_eq!(person.reads("notes", "title"), typed);
    }
    assert_eq!(person.view().caret.position, 5);
    person.app_sets("notes", "title", "abcde");
    assert_eq!(person.reads("notes", "title"), "abcde");
    assert_eq!(person.view().caret.position, 5);
    assert!(!person.controller.is_waiting());
}

#[test]
fn typing_the_same_text_again_does_not_confuse_the_echoes() {
    let mut person = notes_and_files();
    person.app_sets("notes", "title", "");
    person.clicks("notes", "title");
    let mut sent = person.types("a");
    sent.extend(person.presses(Key::Backspace));
    sent.extend(person.types("a"));
    for message in &sent {
        person.app_echoes(std::slice::from_ref(message));
        assert_eq!(person.reads("notes", "title"), "a");
    }
    assert!(!person.controller.is_waiting());
}

#[test]
fn an_app_that_changes_the_text_is_right() {
    let mut person = notes_and_files();
    person.clicks("notes", "title");
    person.presses_ctrl(Key::Char('a'));
    person.types("ls");
    person.app_sets("notes", "title", "LS");
    assert_eq!(person.reads("notes", "title"), "LS");
    person.app_sets("notes", "title", "");
    assert_sent(&person.types("x"), &[r#"notes title {"value":"x"}"#]);
}

#[test]
fn an_app_that_ignores_typing_wins_after_a_moment() {
    let mut person = notes_and_files();
    person.clicks("notes", "title");
    person.types("x");
    assert_ne!(person.reads("notes", "title"), "Salmon");
    person.now_ms += PATIENCE_MS;
    assert_eq!(person.reads("notes", "title"), "Salmon");
}

#[test]
fn the_magic_bar_keeps_a_draft_per_window() {
    let mut person = notes_and_files();
    person.clicks("notes", MAGIC_BAR);
    assert_sent(&person.presses(Key::Enter), &[]);
    assert_sent(&person.types("add tags"), &[]);
    assert_eq!(person.reads("notes", MAGIC_BAR), "add tags");
    assert_eq!(person.reads("files", MAGIC_BAR), "");
    let sent = person.presses(Key::Enter);
    assert_sent(&sent, &[r#"notes os.ask {"prompt":"add tags"}"#]);
    assert_eq!(person.reads("notes", MAGIC_BAR), "");
}

#[test]
fn a_busy_magic_bar_can_be_cancelled_and_does_not_ask_again() {
    let busy = json!([{ "type": "magic_bar", "value": "add tags", "hint": "", "busy": true }]);
    let mut person = person(vec![window("notes", [50, 50, 200, 100], busy)]);
    person.presses_ctrl(Key::Char('k'));
    person.types("next");
    assert_sent(&person.presses(Key::Enter), &[]);
    assert_sent(&person.presses(Key::Escape), &["notes os.cancel {}"]);
    assert_eq!(person.reads("notes", MAGIC_BAR), "next");
}

#[test]
fn control_characters_are_not_text() {
    let mut person = notes_and_files();
    person.clicks("notes", "title");
    assert_sent(&person.types("\u{8}\r\u{1b}"), &[]);
}

#[test]
fn undo_in_a_magic_bar_is_about_the_draft() {
    let mut person = notes_and_files();
    person.clicks("notes", MAGIC_BAR);
    person.types("add tags");
    assert_sent(&person.presses_ctrl(Key::Char('z')), &[]);
    assert_eq!(person.reads("notes", MAGIC_BAR), "");
    assert_sent(&person.presses_ctrl(Key::Char('z')), &[]);
    assert_eq!(person.reads("notes", MAGIC_BAR), "add tags");
    person.presses(Key::Enter);
    assert_sent(&person.presses_ctrl(Key::Char('z')), &["desktop os.undo {}"]);
}

//! Keep beside Undo, for the apps that a run changed.

use super::together::{busy_desk, reply};
use super::undo::SEPARATOR;
use super::*;

#[test]
fn undo_of_a_run_also_takes_back_that_its_change_was_kept() {
    let script = vec![vec![patch("pad", WORD_COUNT), patch("one", SEPARATOR)], vec![reply("Ok.")]];
    let (mut desk, _) = busy_desk(vec![("count", script)]);
    let run = desk.done("pad", "count");
    let state = |desk: &TestDesk| (desk.run_for("count").can_keep, desk.run_for("count").is_kept);
    assert_eq!(state(&desk), (true, false));
    desk.person("desktop", "os.keep_changes", json!({ "run": run }));
    assert_eq!(state(&desk), (false, true));
    assert_eq!(desk.os.kept_changes.len(), 2, "all apps that it changed, as one step");
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(state(&desk), (true, false));
    desk.person("desktop", "os.redo", json!({}));

    desk.undo_run(&run);
    assert!(!desk.has_count() && desk.os.kept_changes.is_empty());
    assert_eq!(state(&desk), (false, false));
    desk.person("desktop", "os.undo", json!({}));
    assert!(desk.has_count() && desk.os.kept_changes.len() == 2);
}

#[test]
fn undo_of_a_run_leaves_what_was_kept_before() {
    let more = WORD_COUNT.replace("'count'", "'more'");
    let (mut desk, _) = busy_desk(vec![
        ("count", vec![vec![patch("pad", WORD_COUNT)], vec![reply("Ok.")]]),
        ("more", vec![vec![patch("pad", &more)], vec![reply("Ok.")]]),
    ]);
    for request in ["count", "more"] {
        let run = desk.done("pad", request);
        desk.person("desktop", "os.keep_changes", json!({ "run": run }));
    }
    let second = desk.run_for("more").id;
    desk.undo_run(&second);
    assert_eq!(desk.os.kept_changes["pad"], [WORD_COUNT]);
    assert!(desk.run_for("count").is_kept);
}

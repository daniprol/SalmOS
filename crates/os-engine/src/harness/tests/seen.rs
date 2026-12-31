//! Two agents, or an agent and the person, change the same thing.
//!
//! A shell command is the gate that orders them: the first agent waits for the person's answer to it
//! while something else happens.

use std::fs;

use super::together::{busy_desk, reply, write};
use super::*;

const GATE: &str = "echo gate";

pub(super) fn read(path: &str) -> ToolCall {
    ToolCall::FsOps {
        op: FsOp::Read,
        path: path.into(),
        content: String::new(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    }
}

fn delete(path: &str) -> ToolCall {
    ToolCall::FsOps {
        op: FsOp::Delete,
        path: path.into(),
        content: String::new(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    }
}

fn inspect(window_id: &str) -> ToolCall {
    ToolCall::InspectUi { window_id: Some(window_id.into()), code_lines: None }
}

fn button(id: &str) -> String {
    WORD_COUNT.replace("count", id)
}

/// An agent that looks with `look`, waits at the gate, and then goes on with `answers`.
pub(super) fn gated(look: Vec<ToolCall>, answers: Vec<Vec<ToolCall>>) -> Vec<Vec<ToolCall>> {
    let mut first = look;
    first.push(shell(GATE));
    std::iter::once(first).chain(answers).collect()
}

impl TestDesk {
    /// The person says yes to the oldest question of an agent.
    pub(super) fn permit(&mut self, request: &str) {
        let run = self.run_for(request).id;
        self.answer_run(&run, "os.permit", json!({}));
    }
}

/// What came of the calls of an agent, as its model saw it the last time it was asked.
pub(super) fn results(seen: &Mutex<Seen>, request: &str) -> Vec<ToolResult> {
    let last = requests(seen).into_iter().rfind(|it| it.prompt == request).unwrap();
    last.history.into_iter().map(|(_, result)| result).collect()
}

#[track_caller]
fn assert_last_failed(seen: &Mutex<Seen>, request: &str, expected: &str) {
    let result = results(seen, request).pop().unwrap();
    assert!(!result.ok, "{result:?}");
    assert_eq!(result.output, expected);
}

#[test]
fn an_edit_keeps_what_the_person_wrote_elsewhere_in_the_file() {
    let edit = |old: &str, new: &str| ToolCall::FsOps {
        op: FsOp::Edit,
        path: "a.txt".into(),
        content: new.into(),
        old: old.into(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let steps = vec![edit("two", "2"), edit("one", "1"), write("a.txt", "all mine")];
    let first = gated(vec![read("a.txt")], vec![steps, vec![reply("Done.")]]);
    let (mut desk, seen) = busy_desk(vec![("first", first)]);
    desk.write("a.txt", "one\ntwo\nthree");
    desk.ask("pad", "first");
    desk.wait();
    desk.write("a.txt", "title\none!\ntwo\nthree");
    desk.permit("first");
    desk.permit("first");
    desk.permit("first");
    let failed = results(&seen, "first").into_iter().find(|result| !result.ok).unwrap();
    assert!(failed.output.to_string().contains("Read it again"), "{failed:?}");
    assert_eq!(desk.read("a.txt").unwrap(), "title\n1!\n2\nthree");

    let run = desk.run_for("first").id;
    desk.person("desktop", "os.undo_run", json!({ "arg": run }));
    assert_eq!(desk.read("a.txt").unwrap(), "title\none!\ntwo\nthree");
}

#[test]
fn the_second_agent_reads_a_file_again_before_it_writes() {
    let again = vec![vec![write("a.txt", "blind")], vec![read("a.txt")]];
    let end = vec![vec![write("a.txt", "both")], vec![reply("Done.")]];
    let first =
        gated(vec![read("a.txt")], [vec![vec![write("a.txt", "mine")]], again, end].concat());
    let (mut desk, seen) = busy_desk(vec![
        ("first", first),
        ("second", vec![vec![read("a.txt"), write("a.txt", "theirs")], vec![reply("Done.")]]),
    ]);
    desk.write("a.txt", "old");
    desk.ask("pad", "first");
    desk.ask("one", "second");
    desk.wait();
    desk.permit("second");
    assert_eq!(desk.read("a.txt").unwrap(), "theirs");
    desk.permit("first");

    let message = "`a.txt` was changed by another agent since you last saw it. Read it again with \
                   `fs_ops`, then decide";
    let history = results(&seen, "first");
    let failed: Vec<&Value> =
        history.iter().filter(|result| !result.ok).map(|result| &result.output).collect();
    assert_eq!(failed, [message, message], "it has to look, and trying again doesn't help");
    assert_eq!(history.last().unwrap().output["content"], "theirs");
    assert_eq!(desk.read("a.txt").unwrap(), "theirs", "the person is asked first, as always");
    desk.permit("first");
    assert_eq!(desk.read("a.txt").unwrap(), "both");
    assert_eq!(desk.run_for("first").outcome, Outcome::Done);
}

#[test]
fn the_agent_hears_who_changed_a_file() {
    type Change = fn(&mut TestDesk);
    let by_app: Change = |desk| {
        let (path, content) = ("a.txt".into(), "new".into());
        desk.run("one", Command::WriteFile { path, content });
    };
    let by_editor: Change = |desk| desk.write("a.txt", "new");
    let removed: Change = |desk| fs::remove_file(desk.os.workspace.root().join("a.txt")).unwrap();
    let cases = [
        (by_app, "changed by the person"),
        (by_editor, "changed by somebody else"),
        (removed, "removed by somebody else"),
    ];
    for (change, expected) in cases {
        for call in [write("a.txt", "mine"), delete("a.txt")] {
            let first = gated(vec![read("a.txt")], vec![vec![call]]);
            let (mut desk, seen) = busy_desk(vec![("first", first)]);
            desk.write("a.txt", "old");
            desk.ask("pad", "first");
            desk.wait();
            change(&mut desk);
            desk.permit("first");
            let message = format!(
                "`a.txt` was {expected} since you last saw it. Read it again with `fs_ops`, then decide"
            );
            assert_last_failed(&seen, "first", &message);
            assert_eq!(desk.question(), None, "nobody is asked in vain");
        }
    }
}

#[test]
fn a_new_file_of_somebody_else_is_not_overwritten() {
    let answers = vec![vec![read("a.txt")], vec![shell(GATE)], vec![write("a.txt", "mine")]];
    let (mut desk, seen) = busy_desk(vec![("first", answers)]);
    desk.ask("pad", "first");
    desk.wait();
    desk.write("a.txt", "theirs");
    desk.permit("first");
    let result = results(&seen, "first").pop().unwrap();
    assert!(result.output.as_str().unwrap().contains("changed by somebody else"), "{result:?}");
    assert_eq!(desk.read("a.txt").unwrap(), "theirs");
}

#[test]
fn a_folder_with_a_changed_file_is_not_deleted() {
    let first = gated(vec![read("docs/a.txt")], vec![vec![delete("docs")]]);
    let (mut desk, seen) = busy_desk(vec![("first", first)]);
    fs::create_dir(desk.os.workspace.root().join("docs")).unwrap();
    desk.write("docs/a.txt", "old");
    desk.ask("pad", "first");
    desk.wait();
    desk.write("docs/a.txt", "new");
    desk.permit("first");
    let result = results(&seen, "first").pop().unwrap();
    assert!(result.output.as_str().unwrap().starts_with("`docs/a.txt` was changed"), "{result:?}");
}

#[test]
fn an_agent_is_not_stopped_by_its_own_work() {
    let by_app = json!({ "commands": [{ "cmd": "write_file", "path": "a.txt", "content": "2" }] });
    for has_copies in [true, false] {
        let calls = [
            write("a.txt", "1"),
            send("one", "run", by_app.clone()),
            write("a.txt", "3"),
            writes("4", "a.txt"),
            write("a.txt", "5"),
            delete("a.txt"),
            write("a.txt", "6"),
        ];
        let answers = std::iter::once(vec![read("a.txt")]).chain(calls.map(|call| vec![call]));
        let (mut desk, seen) =
            busy_desk(vec![("work", answers.chain([vec![reply("Done.")]]).collect())]);
        desk.write("a.txt", "0");
        if !has_copies {
            // No folder for copies, so the history can't tell what the command changed.
            without_a_trash(&desk);
        }
        desk.ask("pad", "work");
        desk.wait();
        while desk.question().is_some() {
            desk.permit("work");
        }
        let history = results(&seen, "work");
        // Without a trash nothing can be deleted.
        let failed = history.iter().position(|result| !result.ok);
        assert_eq!(failed, (!has_copies).then_some(6), "{history:?}");
        assert_eq!(desk.read("a.txt").unwrap(), "6");
    }
}

#[test]
fn the_second_agent_looks_at_a_window_again_before_it_patches() {
    let mine = || vec![patch("pad", &button("mine"))];
    let first = gated(vec![], vec![mine(), vec![inspect("pad")], mine(), vec![reply("Done.")]]);
    let (mut desk, seen) = busy_desk(vec![
        ("first", first),
        ("second", vec![vec![patch("pad", &button("theirs"))], vec![reply("Done.")]]),
    ]);
    desk.ask("pad", "first");
    desk.ask("one", "second");
    desk.wait();
    assert_eq!(desk.run_for("second").outcome, Outcome::Done);
    desk.permit("first");

    let history = results(&seen, "first");
    let message = "the code of `pad` was changed by another agent since you last saw it. Look at it \
                   again with `inspect_ui`, then decide";
    assert_eq!((history[1].ok, &history[1].output), (false, &json!(message)));
    assert_eq!(
        history[2].output["code"],
        json!([PAD, button("theirs")]),
        "it sees the other's work"
    );
    assert!(history[3].ok);
    let window = desk.window("pad");
    assert!(window.find("mine").is_some() && window.find("theirs").is_some());
}

#[test]
fn undo_by_the_person_changes_the_code_too() {
    let calls = vec![patch("pad", &button("a")), patch("pad", &button("b"))];
    let first = gated(calls, vec![vec![patch("pad", &button("c"))]]);
    let (mut desk, seen) = busy_desk(vec![("first", first)]);
    desk.ask("pad", "first");
    desk.wait();
    desk.person("desktop", "os.undo", json!({}));
    desk.permit("first");
    let message = "the code of `pad` was changed by the person since you last saw it. Look at it \
                   again with `inspect_ui`, then decide";
    assert_last_failed(&seen, "first", message);
}

#[test]
fn typing_and_other_files_and_windows_do_not_matter() {
    let work = vec![write("a.txt", "mine"), patch("pad", &button("mine")), reply("Done.")];
    let first = gated(vec![read("a.txt"), read("b.txt")], vec![work]);
    let second = vec![write("b.txt", "theirs"), patch("one", r#"{ "type": "separator" }"#)];
    let (mut desk, _) = busy_desk(vec![("first", first), ("second", vec![second])]);
    desk.write("a.txt", "old");
    desk.write("b.txt", "old");
    desk.ask("pad", "first");
    desk.ask("one", "second");
    desk.wait();
    desk.person("pad", "body", json!({ "value": "typed" }));
    desk.permit("second");
    assert_eq!(desk.run_for("second").outcome, Outcome::Done);
    desk.permit("first");
    desk.permit("first");
    assert_eq!(desk.run_for("first").outcome, Outcome::Done);
    assert_eq!(
        (desk.read("a.txt").unwrap(), desk.read("b.txt").unwrap()),
        ("mine".into(), "theirs".into())
    );
    assert!(desk.window("pad").find("mine").is_some());
    assert_eq!(desk.model("pad")["body"], "typed");
}

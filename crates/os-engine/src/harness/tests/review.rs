//! What the person sees before the agent overwrites files, and afterwards.

use os_core::{DiffKind, DiffLine};

use super::*;

fn write(path: &str, content: &str) -> ToolCall {
    ToolCall::FsOps {
        op: FsOp::Write,
        path: path.into(),
        content: content.into(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    }
}

/// The sentence of the question, and what is added, removed or a name of a file.
fn review(desk: &mut TestDesk) -> (String, Vec<String>) {
    let Some(UiNode::Permission { action, diff, .. }) =
        desk.os.desktop().questions.into_iter().next()
    else {
        panic!("nothing is asked")
    };
    (action, signs(&diff))
}

fn signs(lines: &[DiffLine]) -> Vec<String> {
    let sign = |line: &DiffLine| match line.kind {
        DiffKind::Added => Some(format!("+{}", line.text)),
        DiffKind::Removed => Some(format!("-{}", line.text)),
        DiffKind::File => Some(format!("#{}", line.text)),
        DiffKind::Same | DiffKind::Skipped => None,
    };
    lines.iter().filter_map(sign).collect()
}

fn answer(desk: &mut TestDesk, payload: Value) {
    let (id, ..) = desk.question().unwrap();
    let mut payload = payload;
    payload["arg"] = json!(id);
    desk.person("desktop", "os.permit", payload);
    desk.wait();
}

/// Two files that the agent wants to overwrite, and a new one between them.
fn desk_with_files(answers: Vec<Vec<ToolCall>>) -> TestDesk {
    let (mut desk, _) = desk(answers);
    desk.write("a.txt", "one\ntwo\n");
    desk.write("b.txt", "old");
    desk.ask("desktop", "tidy up");
    desk.wait();
    desk
}

fn three_writes() -> Vec<ToolCall> {
    vec![write("a.txt", "one\nTWO\n"), write("new.txt", "hello"), write("b.txt", "new")]
}

#[test]
fn one_question_shows_all_files_of_an_answer_and_counts_for_them() {
    let mut desk = desk_with_files(vec![three_writes(), vec![write("b.txt", "newer")]]);
    let expected = ["#a.txt", "-two", "+TWO", "#b.txt", "-old", "+new"].map(String::from);
    assert_eq!(review(&mut desk), ("The agent wants to overwrite 2 files".into(), expected.into()));
    answer(&mut desk, json!({}));
    assert_eq!(desk.read("a.txt").unwrap(), "one\nTWO\n");
    assert_eq!(
        (desk.read("new.txt").unwrap(), desk.read("b.txt").unwrap()),
        ("hello".into(), "new".into())
    );

    // Another text was not in the question.
    let expected = ["-new", "+newer"].map(String::from);
    assert_eq!(review(&mut desk), ("The agent wants to overwrite b.txt".into(), expected.into()));
}

#[test]
fn allow_for_this_request_counts_for_every_text_of_these_files() {
    let again = vec![write("b.txt", "newer"), write("a.txt", "")];
    let mut desk = desk_with_files(vec![three_writes(), again]);
    answer(&mut desk, json!({ "always": true }));
    assert!(desk.question().is_none());
    assert_eq!(
        (desk.read("b.txt").unwrap(), desk.read("a.txt").unwrap()),
        ("newer".into(), "".into())
    );
}

#[test]
fn a_no_changes_none_of_the_files() {
    let mut desk = desk_with_files(vec![three_writes()]);
    let (id, ..) = desk.question().unwrap();
    desk.person("desktop", "os.deny", json!({ "arg": id }));
    desk.wait();
    assert!(desk.question().is_none());
    let files = ["a.txt", "b.txt", "new.txt"].map(|path| desk.read(path));
    assert_eq!(files, [Some("one\ntwo\n".into()), Some("old".into()), None]);
}

#[test]
fn a_yes_counts_only_for_the_file_that_the_person_saw() {
    let mut desk = desk_with_files(vec![three_writes()]);
    desk.write("b.txt", "mine");
    answer(&mut desk, json!({ "always": true }));
    assert_eq!(desk.read("a.txt").unwrap(), "one\ntwo\n", "nothing happens before the next answer");
    assert_eq!(review(&mut desk).1[3..], ["#b.txt", "-mine", "+new"]);
    answer(&mut desk, json!({}));
    assert_eq!(desk.read("b.txt").unwrap(), "new");
}

#[test]
fn a_command_between_two_files_is_not_part_of_the_question() {
    let calls = vec![write("a.txt", "x"), writes("hi\n", "b.txt"), write("b.txt", "new")];
    let mut desk = desk_with_files(vec![calls]);
    assert_eq!(review(&mut desk).0, "The agent wants to overwrite a.txt");
    answer(&mut desk, json!({}));
    assert_eq!(review(&mut desk).0, "The agent wants to run a shell command");
    answer(&mut desk, json!({}));
    assert_eq!(review(&mut desk).1, ["-hi", "+new"]);
}

#[test]
fn what_a_request_changed_can_be_looked_at_and_undone() {
    let code = "local old = view\nfunction view(m) return old(m) end";
    let mut desk = desk_with_files(vec![vec![write("a.txt", "one\n"), patch("pad", code)], vec![]]);
    desk.open("one");
    answer(&mut desk, json!({}));
    let run = desk.latest_run();
    let (from, to) = run.changed.unwrap();
    desk.run("one", Command::ReadChanges { from, to, run: None });
    let (name, payload) = desk.result("one");
    assert_eq!(name, "changes_read");
    let lines: Vec<DiffLine> = serde_json::from_value(payload["lines"].clone()).unwrap();
    let code: Vec<_> = code.lines().map(|line| format!("+{line}")).collect();
    let expected = [vec!["#a.txt".into(), "-two".into(), "#Pad, code".into()], code].concat();
    assert_eq!(signs(&lines), expected);
    assert!(desk.os.events().all(|event| event.message.msg_type != "changes_read"));

    desk.person("desktop", "os.travel", json!({ "position": from }));
    assert_eq!(desk.read("a.txt").unwrap(), "one\ntwo\n");

    desk.open("weak");
    desk.run("weak", Command::ReadChanges { from, to, run: None });
    assert_eq!(desk.result("weak").0, "effect_failed");
}

#[test]
fn undo_brings_back_the_files_that_a_command_of_the_agent_changed() {
    let command = [
        test_shell::writes("one\nTWO\n", "a.txt"),
        "rm b.txt".into(),
        test_shell::writes("hi\n", "c.txt"),
    ];
    let mut desk = desk_with_files(vec![vec![shell(&command.join("; "))], vec![]]);
    answer(&mut desk, json!({}));
    assert_eq!((desk.read("a.txt").unwrap(), desk.read("b.txt")), ("one\nTWO\n".into(), None));
    let change = desk.os.system_info().changes.pop().unwrap();
    assert_eq!(change.label, "A command changed 3 files");
    assert_eq!(change.actor, crate::harness::agent(), "a yes doesn't make it the person's work");

    let run = desk.latest_run();
    let (from, to) = run.changed.unwrap();
    let expected = ["#a.txt", "-two", "+TWO", "#b.txt", "-old", "#c.txt", "+hi"];
    desk.open("one");
    let compared = |desk: &mut TestDesk| {
        desk.run("one", Command::ReadChanges { from, to, run: None });
        signs(&serde_json::from_value::<Vec<_>>(desk.result("one").1["lines"].clone()).unwrap())
    };
    assert_eq!(compared(&mut desk), expected);

    desk.person("desktop", "os.travel", json!({ "position": from }));
    let files = ["a.txt", "b.txt", "c.txt"].map(|path| desk.read(path));
    assert_eq!(files, [Some("one\ntwo\n".into()), Some("old".into()), None]);
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!((desk.read("b.txt"), desk.read("c.txt").unwrap()), (None, "hi\n".into()));
}

#[test]
fn a_command_that_the_person_wrote_is_not_in_the_history() {
    let (mut desk, _) = desk(Vec::new());
    desk.open("one");
    let before = desk.os.system_info().changes.len();
    let command = test_shell::writes("hi\n", "a.txt");
    let mode = os_core::ShellMode::Quick;
    desk.run("one", Command::RunShell { command, ask_first: false, network: false, mode });
    desk.wait();
    assert_eq!(desk.read("a.txt").unwrap(), "hi\n");
    let changes = desk.os.system_info().changes;
    assert!(changes[before..].iter().all(|change| !change.label.contains("command")));
}

#[test]
fn a_command_that_ends_in_the_past_keeps_what_can_be_redone() {
    let wait = by_system(
        "until [ -e go ]; do sleep 0.01; done",
        "while (-not (Test-Path go)) { Start-Sleep -m 10 }",
    );
    let command = format!("{wait}; {}", test_shell::writes("hi\n", "c.txt"));
    let mut desk = desk_with_files(vec![vec![write("n.txt", "x"), shell(&command)], vec![]]);
    let (id, ..) = desk.question().unwrap();
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    let changes = desk.os.system_info().changes.len();
    desk.person("desktop", "os.undo", json!({}));
    desk.write("go", "");
    desk.wait();
    assert_eq!(desk.read("c.txt").unwrap(), "hi\n");
    let info = desk.os.system_info();
    assert_eq!((info.changes.len(), info.position), (changes, changes - 1));
}

#[test]
fn a_command_without_copies_says_so_in_the_history() {
    let mut desk = desk_with_files(vec![vec![writes("new\n", "b.txt")], vec![]]);
    // There is no place for copies.
    without_a_trash(&desk);
    answer(&mut desk, json!({}));
    assert_eq!(desk.read("b.txt").unwrap(), "new\n");
    let label = desk.os.system_info().changes.pop().unwrap().label;
    assert!(label.contains("undo can't take it back"), "{label}");
    assert_eq!(desk.latest_run().changed, None);
    let undone = desk.send(os_core::Actor::Human, "desktop", "os.undo", json!({}));
    assert!(undone.unwrap_err().to_string().contains("no copies"));
    assert_eq!(desk.read("b.txt").unwrap(), "new\n");
}

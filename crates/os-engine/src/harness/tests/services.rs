//! The agent and the tools of outside services.

use super::foreign::{mode, page, read, with_page};
use super::together::{busy_desk, reply, write};
use super::*;
use crate::services::tests::{connect, switch};

fn using(name: &str, arguments: Value) -> ToolCall {
    ToolCall::UseService { name: name.into(), arguments }
}

fn issues(owner: &str) -> ToolCall {
    using("github.list_issues", json!({ "owner": owner }))
}

fn comment() -> ToolCall {
    using("github.add_issue_comment", json!({ "body": "Hi" }))
}

const COMMENT: &str = "The agent wants to use GitHub: add issue comment";

/// What the person is asked, without the runs.
fn questions(desk: &mut TestDesk) -> Vec<String> {
    desk.asked().into_iter().map(|(_, action)| action).collect()
}

#[test]
fn the_agent_learns_the_tools_that_are_on_and_reads_without_a_question() {
    let steps = vec![vec![issues("ana"), issues("ben")], vec![reply("Two issues.")]];
    let (mut desk, seen) = busy_desk(vec![("go", steps)]);
    let heard = connect(&mut desk);
    desk.ask("pad", "go");
    desk.wait();
    let first = requests(&seen).remove(0).services.join("\n");
    assert!(first.contains("github.list_issues { owner, repo"), "{first}");
    assert!(first.contains("gmail.") && !first.contains("google_calendar."), "{first}");
    assert!(!first.contains("add_issue_comment"), "{first}");
    assert_eq!((desk.question(), heard.lock().unwrap().len()), (None, 2));
    let run = desk.run_for("go");
    assert_eq!(run.reply, "Two issues.");
    assert_eq!(run.steps[0].label, "Read from GitHub: list issues");
    assert_eq!(run.foreign.len(), 1, "two answers are one source");
}

#[test]
fn a_change_asks_in_every_mode() {
    for name in ["ask", "auto", "yolo"] {
        let (mut desk, _) = busy_desk(vec![("go", vec![vec![comment()], vec![reply("Done.")]])]);
        let heard = connect(&mut desk);
        switch(&mut desk, json!({ "github.add_issue_comment": true }));
        mode(&mut desk, "pad", name);
        desk.ask("pad", "go");
        desk.wait();
        assert_eq!((questions(&mut desk), heard.lock().unwrap().len()), (vec![COMMENT.into()], 0));
        let run = desk.run_for("go").id;
        desk.answer_run(&run, "os.permit", json!({ "always": true, "trust": true }));
        assert_eq!(heard.lock().unwrap().len(), 1);
    }
}

#[test]
fn what_a_page_said_does_not_go_to_a_service_without_a_question() {
    let mails = using("gmail.search_threads", json!({ "query": "from:bank" }));
    let steps = vec![vec![read("page.md")], vec![issues("ana")], vec![mails], vec![reply("ok")]];
    let (mut desk, _) = busy_desk(vec![("go", steps)]);
    let heard = connect(&mut desk);
    with_page(&mut desk);
    mode(&mut desk, "pad", "yolo");
    desk.ask("pad", "go");
    desk.wait();
    assert_eq!(questions(&mut desk), ["The agent wants to read from GitHub: list issues"]);
    let run = desk.run_for("go").id;
    desk.answer_run(&run, "os.permit", json!({ "trust": true }));
    // The page is fine now, but nobody said that about what GitHub answered.
    assert_eq!(questions(&mut desk), ["The agent wants to read from Gmail: search threads"]);
    assert_eq!(heard.lock().unwrap().len(), 1);
    let foreign = desk.run_for("go").foreign;
    assert!(foreign.contains(&page()) && foreign.len() == 2);
}

#[test]
fn after_an_answer_the_agent_asks_before_it_changes_a_file() {
    for owner in ["ana", "nobody"] {
        let steps = vec![vec![issues(owner)], vec![write("new.txt", "x")], vec![reply("ok")]];
        let (mut desk, _) = busy_desk(vec![("go", steps)]);
        connect(&mut desk);
        mode(&mut desk, "pad", "yolo");
        desk.ask("pad", "go");
        desk.wait();
        assert_eq!(questions(&mut desk), ["The agent wants to make the file new.txt"]);
        assert_eq!(desk.read("new.txt"), None);
    }
}

#[test]
fn undo_says_what_stays_at_a_service() {
    let steps = vec![vec![write("a.txt", "x"), comment()], vec![reply("Done.")]];
    let (mut desk, _) = busy_desk(vec![("go", steps)]);
    connect(&mut desk);
    switch(&mut desk, json!({ "github.add_issue_comment": true }));
    desk.ask("pad", "go");
    desk.wait();
    let run = desk.run_for("go").id;
    desk.answer_run(&run, "os.permit", json!({}));
    desk.person("desktop", "os.undo_run", json!({ "arg": run }));
    assert_eq!(desk.read("a.txt"), None);
    let front = desk.os.windows.front().unwrap();
    assert_eq!(
        front.error.as_deref(),
        Some("Could not take back GitHub: add issue comment, because it is not on this computer.")
    );
}

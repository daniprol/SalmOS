//! The page Copies of the app Agents, with agents that work on real copies.

use os_core::agent::FsOp;
use os_core::{Branch, BranchState, ToolCall};

use super::*;
use crate::harness::MockBrain;

const PATIENCE: Duration = Duration::from_secs(20);

fn files(op: FsOp, path: &str, content: &str) -> ToolCall {
    let (path, content, old) = (path.into(), content.into(), String::new());
    ToolCall::FsOps {
        op,
        path,
        content,
        old,
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    }
}

fn reply(text: &str) -> ToolCall {
    ToolCall::Reply { text: text.into() }
}

/// The agent changes, deletes and makes a file, each on a copy.
fn tidied(copies: usize) -> Desk {
    let turn = |number: usize| {
        vec![
            files(FsOp::Write, "a.txt", "one\nagent\n"),
            files(FsOp::Delete, "b.txt", ""),
            files(FsOp::Write, "new/c.txt", &format!("{number}")),
            reply("It is tidy."),
        ]
    };
    let answers = (0..copies).map(turn).chain([vec![reply("Look at them.")]]).collect();
    let brain = Some(Box::new(MockBrain::new(answers)) as Box<dyn Brain>);
    let mut desk = desk_with(&[("a.txt", "one\ntwo\n"), ("b.txt", "b"), (".env", "KEY=1")], brain);
    desk.open("agents");
    desk.os("os.ask", json!({ "prompt": "tidy up\nplease", "copies": copies }));
    desk.wait();
    desk
}

impl Desk {
    fn wait(&mut self) {
        assert!(self.os.run_until_idle(PATIENCE));
    }

    fn copies(&self) -> Vec<Branch> {
        self.os.system_info().branches
    }

    fn use_page(&mut self, widget: &str) {
        self.click("agents", widget);
        self.wait();
    }

    /// The path, the end of the row, and whether it is chosen.
    fn rows(&mut self) -> Vec<(String, String, bool)> {
        let window = self.window("agents");
        let mut left = vec![&window];
        let mut rows = Vec::new();
        while let Some(node) = left.pop() {
            left.extend(node.children().into_iter().rev());
            let UiNode::Row { children, .. } = node else { continue };
            if let [UiNode::Checkbox { label, checked, .. }, UiNode::Text { content, .. }, ..] =
                &children[..]
            {
                rows.push((label.clone(), content.clone(), *checked));
            }
        }
        rows
    }

    #[track_caller]
    fn agents_shows(&mut self, words: &[&str]) {
        let text = self.text("agents");
        words.iter().for_each(|words| assert!(text.contains(words), "no {words:?} in {text}"));
    }

    fn check(&mut self, path: &str, checked: bool) {
        self.act("agents", &format!("choose:{path}"), Interaction::Toggle(checked));
    }
}

fn row(path: &str, note: &str, checked: bool) -> (String, String, bool) {
    (path.into(), note.into(), checked)
}

#[test]
fn the_person_looks_at_every_change_and_keeps_some() {
    let mut desk = tidied(1);
    desk.agents_shows(&["Copies: 1 waits"]);
    desk.use_page("copies");
    assert_eq!(desk.items("agents", "copy"), ["tidy up"]);
    let changes =
        [row("a.txt", "+1 −1", true), row("b.txt", "deleted", true), row("new/c.txt", "new", true)];
    assert_eq!(desk.rows(), changes);
    desk.agents_shows(&[
        "3 files, +2 −2. Your files are as before.",
        "Keep 3 files",
        "very large: .env",
    ]);
    desk.check("b.txt", false);
    desk.agents_shows(&["Keep 2 files"]);

    desk.click("agents", "keep");
    desk.wait();
    assert_eq!(desk.file("a.txt").as_deref(), Some("one\nagent\n"));
    assert!(desk.file("b.txt").is_some() && desk.file("new/c.txt").is_some());
    desk.agents_shows(&["You kept 2 of 3 files", "Kept"]);
    assert!(desk.rows().is_empty() && desk.window("agents").find("keep").is_none());
    desk.click("agents", "all_steps");
    desk.agents_shows(&["On a copy, kept 2 of 3 files", "It is tidy."]);
}

#[test]
fn a_file_that_the_person_changed_too_needs_their_decision() {
    let mut desk = tidied(1);
    desk.use_page("copies");
    desk.open("files");
    desk.double_click("a.txt");
    desk.write("notes", "body", "mine");
    desk.pause(1000);
    desk.wait();
    assert_eq!(desk.rows()[0], row("a.txt", "you too", false), "the page looked again");
    desk.agents_shows(&["You changed the files at the top too", "Keep 2 files"]);
    desk.check("a.txt", true);
    desk.agents_shows(&["Keep 3 files"]);
    desk.check("a.txt", false);
    desk.click("agents", "keep");
    desk.wait();
    assert_eq!((desk.file("a.txt").as_deref(), desk.file("b.txt")), (Some("mine"), None));
    desk.os("os.undo", json!({}));
    assert_eq!(desk.file("b.txt").as_deref(), Some("b"));
}

#[test]
fn a_new_window_opens_with_the_copy() {
    let mut desk = tidied(1);
    desk.os.dispatch(Message::new(Actor::Human, "agents", "os.close", json!({}))).unwrap();
    let show = json!({ "msg_type": "show", "payload": { "copy": desk.copies()[0].id } });
    desk.os("os.open", json!({ "app": "agents", "reuse": true, "message": show }));
    desk.wait();
    assert!(desk.text("agents-2").contains("Keep 3 files"));
}

#[test]
fn a_discarded_copy_comes_back() {
    let mut desk = tidied(1);
    desk.use_page("copies");
    desk.use_page("discard");
    desk.agents_shows(&["You discarded it", "Discarded"]);
    assert!(desk.rows().is_empty() && desk.window("agents").find("discard").is_none());
    desk.use_page("reopen");
    assert_eq!(desk.rows().len(), 3);
}

#[test]
fn one_of_three_attempts_is_kept() {
    let mut desk = tidied(3);
    assert_eq!(desk.copies().len(), 3);
    desk.use_page("copies");
    assert_eq!(desk.items("agents", "copy"), ["tidy up"], "they are one task");
    desk.agents_shows(&["3 attempts", "Attempt 3", "It is tidy.", "Keep this attempt"]);
    desk.act("agents", "attempt", Interaction::Pick(1));
    desk.wait();
    assert_eq!(desk.rows().len(), 3);
    desk.click("agents", "keep");
    desk.wait();
    let states: Vec<_> = desk.copies().iter().map(|it| it.state).collect();
    let (kept, left) = (BranchState::Kept, BranchState::Discarded);
    let number = |it: &Branch| it.attempt.as_ref().unwrap().number;
    let kept_one = desk.copies().into_iter().find(|it| it.state == kept).unwrap();
    assert_eq!(number(&kept_one), 2);
    assert_eq!(states.iter().filter(|state| **state == left).count(), 2);
}

#[test]
fn only_the_person_chooses_and_only_what_is_on_the_screen() {
    let mut desk = tidied(1);
    desk.use_page("copies");
    let agent = Actor::Agent("claude".into());
    let is_same = |desk: &mut Desk, actor: &Actor, msg_type: &str, payload: Value| {
        let before = desk.text("agents");
        drop(desk.os.dispatch(Message::new(actor.clone(), "agents", msg_type, payload)));
        desk.wait();
        before == desk.text("agents")
    };
    for (msg_type, payload) in
        [("choose", json!({ "arg": "a.txt", "checked": false })), ("keep", json!({}))]
    {
        assert!(is_same(&mut desk, &agent, msg_type, payload), "{msg_type}");
    }
    let made_up = json!({ "branch": desk.copies()[0].id, "files": [], "more": 0 });
    assert!(is_same(&mut desk, &Actor::Human, "branch_read", made_up));
    assert_eq!(desk.file("b.txt").as_deref(), Some("b"));
}

#[test]
fn another_computer_of_the_person_keeps_a_copy_too() {
    let mut desk = tidied(1);
    let does = |desk: &mut Desk, actor: Actor, msg_type: &str| {
        let _ = desk.os.dispatch(Message::new(actor, "agents", msg_type, json!({})));
        desk.wait();
    };
    desk.use_page("copies");
    does(&mut desk, Actor::Remote("ana".into()), "keep");
    assert_eq!(desk.file("a.txt").as_deref(), Some("one\ntwo\n"), "a guest decides nothing");
    does(&mut desk, Actor::Device("Laptop".into()), "keep");
    assert_eq!(desk.file("a.txt").as_deref(), Some("one\nagent\n"));
}

/// What the document in Code shows, with `-` before the lines that are gone and `+` before new ones.
fn compared(desk: &mut Desk) -> Vec<String> {
    let Some(UiNode::Document { seen: Some(seen), .. }) = desk.window("code").find("text").cloned()
    else {
        panic!("no document")
    };
    assert_eq!(seen.problem, "");
    let mut lines = Vec::new();
    for (index, line) in seen.lines.iter().enumerate() {
        let gone = seen.changes.iter().filter(|change| change.at == index);
        lines.extend(gone.flat_map(|change| &change.old).map(|line| format!("-{line}")));
        let is_new = seen.changes.iter().any(|it| (it.at..it.at + it.count).contains(&index));
        lines.push(format!("{}{}", if is_new { "+" } else { " " }, line.text));
    }
    lines
}

#[test]
fn a_person_corrects_the_copy_in_code_before_they_keep_it() {
    let mut desk = tidied(1);
    desk.use_page("copies");
    desk.use_page("review:a.txt");
    assert_eq!(compared(&mut desk), [" one", "-two", "+agent", " "]);
    assert!(desk.text("code").contains("Change 1 of 1"), "{}", desk.text("code"));

    // They write over a line of the agent.
    let step =
        json!({ "step": "lines", "at": 1, "old": ["agent"], "new": ["agent and me", "three"] });
    let edit = json!({ "id": "text", "version": 1, "steps": [step] });
    desk.os.dispatch(Message::new(Actor::Human, "code", "os.edit", edit)).unwrap();
    assert_eq!(compared(&mut desk), [" one", "-two", "+agent and me", "+three", " "]);
    assert_eq!(desk.file("a.txt").unwrap(), "one\ntwo\n", "their own file is as before");

    desk.use_page("keep");
    assert_eq!(desk.file("a.txt").unwrap(), "one\nagent and me\nthree\n");
    let copy = desk.window("code");
    assert!(format!("{copy:?}").contains("this copy is not open any more"), "{copy:?}");
    // Undo brings back their files, and what they typed in the copy is not in the way.
    for _ in 0..2 {
        desk.os("os.undo", json!({}));
    }
    assert_eq!(desk.file("a.txt").unwrap(), "one\ntwo\n");
}

#[test]
fn a_change_of_the_copy_can_be_taken_back_alone() {
    let mut desk = tidied(1);
    desk.use_page("copies");
    desk.use_page("review:a.txt");
    desk.click("code", "take_back");
    assert_eq!(compared(&mut desk), [" one", " two", " "]);
    assert!(desk.text("code").contains("Nothing is different"));
    desk.os("os.undo", json!({}));
    assert_eq!(compared(&mut desk), [" one", "-two", "+agent", " "]);
}

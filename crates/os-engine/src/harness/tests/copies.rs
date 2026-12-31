//! Agents that work on a copy of the person's files, and what the person does with it.

use os_core::agent::Helper;
use os_core::{Actor, Branch, BranchState, OsError};

use super::together::{busy_desk, reply, write};
use super::*;
use crate::branches::Branches;

fn delete(path: &str) -> ToolCall {
    let (path, content, old) = (path.into(), String::new(), String::new());
    ToolCall::FsOps {
        op: FsOp::Delete,
        path,
        content,
        old,
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    }
}

impl TestDesk {
    fn ask_on_copies(&mut self, prompt: &str, copies: usize) {
        self.person("desktop", "os.ask", json!({ "prompt": prompt, "copies": copies }));
        self.wait();
    }

    fn copies(&self) -> Vec<Branch> {
        self.os.agent_status().branches
    }

    /// The only copy that there is.
    #[track_caller]
    fn copy(&self) -> Branch {
        let copies = self.copies();
        assert_eq!(copies.len(), 1, "{copies:?}");
        copies[0].clone()
    }

    fn decide(&mut self, what: &str, payload: Value) -> Result<(), OsError> {
        let result = self.send(Actor::Human, "one", what, payload);
        self.wait();
        result
    }

    fn error(&self, window_id: &str) -> Option<String> {
        self.os.windows.get(window_id).unwrap().error.clone()
    }
}

/// The agent overwrites, deletes and makes a file without a question.
fn tidy() -> (TestDesk, Arc<Mutex<Seen>>) {
    let work = vec![write("a.txt", "agent"), delete("b.txt"), write("new/c.txt", "c")];
    let (desk, seen) = busy_desk(vec![("tidy up", vec![work, vec![reply("Tidy.")]])]);
    desk.write("a.txt", "person");
    desk.write("b.txt", "b");
    (desk, seen)
}

#[test]
fn work_on_a_copy_asks_nothing_and_changes_nothing_of_the_person() {
    let (mut desk, seen) = tidy();
    desk.write(".env", "KEY=1");
    let before = desk.os.history.position();
    desk.ask_on_copies("tidy up", 1);
    let run = desk.latest_run();
    assert_eq!((run.outcome, run.reply.as_str()), (Outcome::Done, "Tidy."));
    assert_eq!(run.steps[0].label, "Made a copy of your files");
    assert_eq!(desk.read("a.txt").as_deref(), Some("person"));
    assert!(desk.read("b.txt").is_some() && desk.read("new/c.txt").is_none());
    assert_eq!(desk.os.history.position(), before, "nothing for Undo");

    let copy = desk.copy();
    assert_eq!((copy.state, &copy.id), (BranchState::Ready, run.branch.as_ref().unwrap()));
    assert_eq!((copy.changed.changed, copy.changed.added, copy.changed.removed), (1, 1, 1));
    assert_eq!(copy.left_out, [".env"]);
    let requests = requests(&seen);
    let about = requests[0].on_copy.as_ref().unwrap();
    assert!(about.contains("work on a copy") && about.contains(".env"), "{about}");
    assert!(super::super::prompt::render_request(&requests[0]).contains("\nON A COPY: You work"));
}

#[test]
fn keeping_is_one_step_that_undo_takes_back() {
    let (mut desk, _) = tidy();
    desk.ask_on_copies("tidy up", 1);
    let (id, before) = (desk.copy().id, desk.os.history.position());
    desk.decide("os.keep_branch", json!({ "branch": id })).unwrap();
    assert_eq!(desk.read("a.txt").as_deref(), Some("agent"));
    assert!(desk.read("b.txt").is_none() && desk.read("new/c.txt").is_some());
    let copy = desk.copy();
    assert_eq!((copy.state, copy.kept), (BranchState::Kept, Some(3)));
    let change = desk.os.history.part(before..before + 1)[0].clone();
    assert_eq!(change.label, "Kept 3 files of “tidy up”");
    assert_eq!((change.run.unwrap(), change.actor), (copy.run, Actor::Human));

    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.read("a.txt").as_deref(), Some("person"));
    assert!(desk.read("b.txt").is_some() && desk.read("new/c.txt").is_none());
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.read("a.txt").as_deref(), Some("agent"));
    assert!(desk.decide("os.keep_branch", json!({ "branch": id })).is_err(), "only once");
}

#[test]
fn the_next_request_goes_on_in_the_copy_until_the_person_decides() {
    let (mut desk, seen) = busy_desk(vec![
        ("one", vec![vec![write("a.txt", "1"), reply("a")]]),
        ("two", vec![vec![write("b.txt", "2"), reply("b")]]),
        ("real", vec![vec![write("c.txt", "3"), reply("c")]]),
        ("three", vec![vec![write("d.txt", "4"), reply("d")]]),
    ]);
    desk.ask_on_copies("one", 1);
    let id = desk.copy().id;
    desk.ask("desktop", "two");
    desk.wait();
    let copy = desk.copy();
    assert_eq!((&copy.id, copy.changed.added, copy.request.as_str()), (&id, 2, "one"));
    assert_eq!(copy.run, desk.run_for("two").id, "the latest");
    assert!(requests(&seen).last().unwrap().on_copy.is_some());
    // Another conversation, or the wish for the real files.
    desk.ask("one", "real");
    desk.wait();
    assert_eq!(desk.read("c.txt").as_deref(), Some("3"));
    desk.decide("os.discard_branch", json!({ "branch": id })).unwrap();
    desk.ask("desktop", "three");
    desk.wait();
    assert_eq!((desk.read("d.txt").as_deref(), desk.read("a.txt")), (Some("4"), None));

    desk.decide("os.reopen_branch", json!({ "branch": id })).unwrap();
    assert_eq!(desk.copy().state, BranchState::Ready);
    desk.decide("os.keep_branch", json!({ "branch": id, "leave": ["b.txt"] })).unwrap();
    assert_eq!((desk.read("a.txt").as_deref(), desk.read("b.txt")), (Some("1"), None));
}

#[test]
fn a_conversation_that_is_forgotten_leaves_its_copy() {
    let (mut desk, _) = busy_desk(vec![
        ("one", vec![vec![write("a.txt", "1"), reply("a")]]),
        ("two", vec![vec![write("b.txt", "2"), reply("b")]]),
    ]);
    desk.ask_on_copies("one", 1);
    desk.person("desktop", "os.clear_chat", json!({}));
    desk.ask("desktop", "two");
    desk.wait();
    assert_eq!((desk.read("a.txt"), desk.read("b.txt").as_deref()), (None, Some("2")));
    assert_eq!(desk.copy().state, BranchState::Ready, "the person can still decide about it");
}

#[test]
fn a_copy_without_changes_is_gone() {
    let (op, path) = (FsOp::Read, "a.txt".into());
    let read = ToolCall::FsOps {
        op,
        path,
        content: String::new(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let (mut desk, _) = busy_desk(vec![("look", vec![vec![read], vec![reply("Nothing.")]])]);
    desk.write("a.txt", "a");
    desk.ask_on_copies("look", 1);
    assert_eq!((desk.latest_run().outcome, desk.copies()), (Outcome::Done, vec![]));
}

#[test]
fn a_command_on_a_copy_changes_only_the_copy() {
    let answers = vec![vec![writes("agent", "a.txt")], vec![reply("Done.")]];
    let (mut desk, _) = desk(answers);
    desk.write("a.txt", "person");
    let is_confined = desk.os.confines;
    desk.ask_on_copies("go", 1);
    assert_eq!(desk.question().is_none(), is_confined, "it asks where nothing can confine it");
    if let Some((id, ..)) = desk.question() {
        desk.person("desktop", "os.permit", json!({ "arg": id }));
        desk.wait();
    }
    assert_eq!(desk.read("a.txt").as_deref(), Some("person"));
    assert_eq!(desk.copy().changed.changed, 1);
    assert!(desk.os.system_info().changes.is_empty());
}

#[test]
fn what_has_no_copy_can_not_change_from_there() {
    let call = send("pad", "clear", json!({}));
    let (mut desk, seen) = desk(vec![vec![call], vec![reply("It can't.")]]);
    desk.person("pad", "body", json!({ "value": "hello" }));
    desk.ask_on_copies("go", 1);
    let result = last_result(&seen).output.to_string();
    assert!(result.contains("there is no copy of anything else"), "{result}");
    assert_eq!(desk.model("pad")["body"], "hello");
}

#[test]
fn private_files_ask_in_a_copy_too() {
    let (mut desk, _) = desk(vec![vec![write(".env", "KEY=2")], vec![reply("Done.")]]);
    desk.ask_on_copies("go", 1);
    assert!(desk.question().is_some());
}

#[test]
fn without_a_copy_nobody_touches_the_real_files() {
    let (mut desk, _) = tidy();
    // No folder can be made there.
    std::fs::write(desk.folder.path().join(".home-copies"), "").unwrap();
    desk.ask_on_copies("tidy up", 1);
    let problem = desk.failure().unwrap();
    assert!(problem.starts_with("file error: the copy did not work: "), "{problem}");
    assert_eq!((desk.read("a.txt").as_deref(), desk.copies()), (Some("person"), vec![]));
}

#[test]
fn a_model_can_ask_for_a_copy_itself_and_its_helpers_share_it() {
    let helper = Helper { name: "Docs".into(), goal: "docs".into(), window_id: None };
    let start = ToolCall::StartAgents { agents: vec![helper] };
    let (mut desk, _) = busy_desk(vec![
        ("go", vec![vec![ToolCall::WorkOnCopy { attempts: 1 }, start], vec![reply("Done.")]]),
        ("docs", vec![vec![write("docs.txt", "d"), reply("Written.")]]),
    ]);
    desk.ask("desktop", "go");
    desk.wait();
    assert_eq!(desk.read("docs.txt"), None);
    let copy = desk.copy();
    assert_eq!((copy.state, copy.changed.added), (BranchState::Ready, 1));
    assert_eq!(copy.run, desk.run_for("go").id);
}

#[test]
fn three_attempts_are_compared_and_keeping_one_discards_the_others() {
    let work = |text: &str| vec![write("a.txt", text), reply("Mine is good.")];
    let answers = vec![work("1"), work("2"), work("3"), vec![reply("Take the second.")]];
    let (mut desk, seen) = busy_desk(vec![("tidy up", answers)]);
    desk.write("a.txt", "person");
    desk.ask_on_copies("tidy up", 3);
    let runs = desk.os.agent_status().runs;
    let parent = runs.iter().find(|run| run.parent.is_none()).unwrap();
    assert_eq!((parent.reply.as_str(), &parent.branch), ("Take the second.", &None));
    let names: Vec<_> = runs.iter().filter(|it| it.parent.is_some()).map(|it| &*it.name).collect();
    assert_eq!(names, ["Attempt 1", "Attempt 2", "Attempt 3"]);
    let copies = desk.copies();
    let numbers: Vec<_> = copies.iter().map(|it| it.attempt.as_ref().unwrap().number).collect();
    assert_eq!(numbers, [1, 2, 3]);
    assert!(copies.iter().all(|it| it.state == BranchState::Ready && it.changed.changed == 1));

    let requests = requests(&seen);
    let compares = requests.last().unwrap();
    let result = compares.history[0].1.output.to_string();
    assert!(result.contains("-person") && result.contains("+3"), "{result}");
    assert!(requests[1].on_copy.as_ref().unwrap().contains("Other agents try the same"));
    // Nobody knows which of them the next request would mean.
    assert_eq!(desk.os.agent_status().runs.len(), 4);

    let second = &copies[1].id;
    desk.decide("os.keep_branch", json!({ "branch": second })).unwrap();
    let states: Vec<_> = desk.copies().iter().map(|it| it.state).collect();
    assert_eq!(states, [BranchState::Discarded, BranchState::Kept, BranchState::Discarded]);
    assert_ne!(desk.read("a.txt").as_deref(), Some("person"));
}

#[test]
fn a_file_that_both_changed_waits_for_a_decision() {
    let (mut desk, _) = tidy();
    desk.ask_on_copies("tidy up", 1);
    desk.write("a.txt", "person again");
    let id = desk.copy().id;
    desk.decide("os.keep_branch", json!({ "branch": id })).unwrap();
    let error = desk.error("one").unwrap();
    assert_eq!(error, "file error: you changed a.txt too. Decide which version you want");
    assert_eq!((desk.copy().state, desk.read("b.txt").is_some()), (BranchState::Ready, true));
    desk.run("one", Command::ReadBranch { branch: id.clone() });
    desk.wait();
    let (msg_type, answer) = desk.result("one");
    assert_eq!(
        (msg_type.as_str(), &answer["files"][0]["is_conflict"]),
        ("branch_read", &json!(true))
    );
    assert_eq!((desk.copy().changed.conflicts, answer["more"].as_u64()), (1, Some(0)));
    desk.decide("os.keep_branch", json!({ "branch": id, "replace": ["a.txt"] })).unwrap();
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.read("a.txt").as_deref(), Some("person again"));
}

#[test]
fn only_the_person_decides() {
    let (mut desk, _) = tidy();
    desk.ask_on_copies("tidy up", 1);
    let id = desk.copy().id;
    for actor in [Actor::Agent("salmos".into()), Actor::Remote("ana".into()), Actor::System] {
        for what in ["os.keep_branch", "os.discard_branch", "os.reopen_branch"] {
            let sent = desk.send(actor.clone(), "one", what, json!({ "branch": id }));
            assert!(sent.is_err(), "{actor} {what}");
        }
    }
    let guest = desk.send(
        Actor::Remote("ana".into()),
        "desktop",
        "os.ask",
        json!({ "prompt": "tidy up", "copies": 1 }),
    );
    guest.unwrap();
    assert_eq!(desk.read("a.txt").as_deref(), Some("person"));
}

#[test]
fn a_copy_is_still_there_after_a_restart() {
    let (mut desk, _) = tidy();
    desk.ask_on_copies("tidy up", 1);
    let before = desk.copy();
    let place = desk.folder.path().join(".home-copies");
    std::fs::create_dir(place.join("copy-0")).unwrap();
    desk.os.branches = Branches::open(&desk.os.workspace);
    assert_eq!(desk.copy(), before, "half a copy is gone");
    assert_eq!(std::fs::read_dir(&place).unwrap().count(), 1);
    desk.decide("os.discard_branch", json!({ "branch": before.id })).unwrap();
    desk.now.set(desk.now.get() + 8 * 24 * 3600 * 1000);
    desk.os.load_branches();
    desk.wait();
    assert_eq!((desk.copies(), std::fs::read_dir(&place).unwrap().count()), (vec![], 0));
}

#[test]
fn whoever_stops_an_agent_can_still_look_at_its_copy() {
    let (mut desk, _) = busy_desk(vec![(
        "go",
        vec![vec![write("a.txt", "1"), write(".env", "KEY=1")], vec![reply("Done.")]],
    )]);
    desk.ask_on_copies("go", 1);
    assert_eq!(desk.copy().state, BranchState::Working);
    desk.person("desktop", "os.cancel", json!({}));
    desk.wait();
    assert_eq!((desk.copy().state, desk.copy().changed.added), (BranchState::Ready, 1));
}

//! Taking back one run while others went on after it.

use os_core::{Actor, DiffKind, DiffLine};

use super::together::{busy_desk, reply, write};
use super::*;

/// One more widget for the app `one`.
pub(super) const SEPARATOR: &str = r#"{ "type": "separator" }"#;

/// An app that goes on by itself as soon as it is open.
const CLOCK: &str = "app = { title = 'Clock', messages = { 'files_changed', 'go', 'tick' } }
    function init() return { n = 0, on = false } end
    function update(m, msg)
      local starts = msg.type == 'files_changed' and not m.on
      if starts then m.on = true end
      if msg.type == 'go' then m.n = m.n + 100 end
      if msg.type == 'tick' then m.n = m.n + 1 end
      if starts or msg.type == 'tick' then return m, { cmd.schedule(1000, 'tick') } end
      return m
    end
    function view(m) return Window('Clock', { Text(m.n), Button { id = 'go', label = 'Go' } }) end";

impl TestDesk {
    /// Asks for something and waits for its end. Returns the id of the run.
    pub(super) fn done(&mut self, window_id: &str, request: &str) -> String {
        self.ask(window_id, request);
        self.wait();
        self.run_for(request).id
    }

    pub(super) fn undo_run(&mut self, id: &str) {
        self.person("desktop", "os.undo_run", json!({ "arg": id }));
    }

    /// A second goes by.
    fn later(&mut self) {
        self.now.set(self.now.get() + 1000);
        self.wait();
    }

    fn can_undo(&self, request: &str) -> bool {
        self.run_for(request).can_undo
    }

    fn patches(&self, window_id: &str) -> usize {
        self.os.app(window_id).unwrap().snapshot().patches.len()
    }

    pub(super) fn has_count(&mut self) -> bool {
        self.window("pad").find("count").is_some()
    }

    fn has(&self, window_id: &str) -> bool {
        self.os.windows.get(window_id).is_some()
    }

    /// What the last step of a run says, and what the front window says.
    fn told(&self, request: &str) -> (String, String) {
        let step = self.run_for(request).steps.pop().unwrap();
        assert_eq!(self.os.windows.front().unwrap().error.as_ref(), Some(&step.output));
        (step.label, step.output)
    }
}

fn new_app(id: &str) -> ToolCall {
    ToolCall::PatchWindow {
        window_id: id.into(),
        lua: CLOCK.into(),
        new_window: true,
        old: String::new(),
    }
}

/// The desk where `first` waits for an answer while `second` does all of its work.
fn interleaved() -> TestDesk {
    let first = vec![
        vec![write("a.txt", "1"), writes("1\n", "c.txt")],
        vec![patch("pad", WORD_COUNT)],
        vec![reply("Done.")],
    ];
    let second = vec![vec![write("b.txt", "2"), patch("one", SEPARATOR)], vec![reply("Done.")]];
    let (mut desk, _) = busy_desk(vec![("first", first), ("second", second)]);
    desk.ask("pad", "first");
    desk.wait();
    desk.done("one", "second");
    let first = desk.run_for("first").id;
    desk.answer_run(&first, "os.permit", json!({}));
    assert!(desk.has_count() && desk.read("c.txt").is_some());
    desk
}

#[test]
fn what_the_other_agent_did_in_between_stays() {
    let mut desk = interleaved();
    let first = desk.run_for("first").id;
    assert!(desk.can_undo("first") && desk.can_undo("second"));

    desk.undo_run(&first);
    assert_eq!((desk.read("a.txt"), desk.read("c.txt"), desk.has_count()), (None, None, false));
    assert_eq!((desk.read("b.txt").unwrap(), desk.patches("one")), ("2".into(), 1));
    assert!(!desk.can_undo("first") && desk.can_undo("second"));
    let step = desk.run_for("first").steps.pop().unwrap();
    assert_eq!((step.label.as_str(), step.output.as_str()), ("Took back what it changed", ""));
    let again = desk.send(Actor::Human, "desktop", "os.undo_run", json!({ "arg": first }));
    assert!(again.unwrap_err().to_string().contains("nothing to undo"));

    // One step, by the person.
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(
        (desk.read("a.txt").unwrap(), desk.read("c.txt").unwrap()),
        ("1".into(), "1\n".into())
    );
    assert!(desk.has_count() && desk.can_undo("first"));
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!((desk.read("a.txt"), desk.read("c.txt"), desk.has_count()), (None, None, false));
    let change = desk.os.system_info().changes.pop().unwrap();
    assert_eq!((change.label.as_str(), change.actor), ("Took back: Created a.txt", Actor::Human));

    // What was taken back already is in nobody's way.
    let second = desk.run_for("second").id;
    desk.undo_run(&second);
    assert_eq!((desk.read("b.txt"), desk.patches("one")), (None, 0));
}

#[test]
fn an_agent_that_works_goes_on_when_the_latest_change_of_another_one_is_taken_back() {
    let first = vec![vec![shell("true")], vec![write("a.txt", "1")], vec![reply("Done.")]];
    let second = vec![vec![write("b.txt", "2")], vec![reply("Done.")]];
    let (mut desk, _) = busy_desk(vec![("first", first), ("second", second)]);
    desk.ask("pad", "first");
    desk.wait();
    desk.done("one", "second");
    let (first, second) = (desk.run_for("first").id, desk.run_for("second").id);
    desk.undo_run(&second);
    assert_eq!(desk.read("b.txt"), None);

    desk.answer_run(&first, "os.permit", json!({}));
    assert_eq!((desk.read("a.txt").as_deref(), desk.read("b.txt")), (Some("1"), None));
}

#[test]
fn the_changes_of_a_run_can_be_read_after_it_was_taken_back() {
    let mut desk = interleaved();
    let run = desk.run_for("first");
    let shown = |desk: &mut TestDesk, (from, to): (usize, usize), run: Option<String>| {
        desk.open("two");
        let window = desk.os.windows.front().unwrap().id.clone();
        desk.run(&window, Command::ReadChanges { from, to, run });
        let lines = desk.result(&window).1["lines"].clone();
        let lines: Vec<DiffLine> = serde_json::from_value(lines).unwrap();
        let is_worth_it = |line: &DiffLine| line.kind != DiffKind::Same;
        lines.into_iter().filter(is_worth_it).map(|it| (it.kind, it.text)).collect::<Vec<_>>()
    };
    let range = run.changed.unwrap();
    let before = shown(&mut desk, range, Some(run.id.clone()));
    assert_eq!(before[..2], [(DiffKind::File, "a.txt".into()), (DiffKind::Added, "1".into())]);
    assert!(before.iter().all(|(_, text)| text != "b.txt"));

    desk.undo_run(&run.id);
    assert_eq!(desk.run_for("first").changed, Some(range));
    let everything = (range.0, desk.os.history.position());
    assert_eq!(shown(&mut desk, everything, Some(run.id)), before);
    // The step itself shows the way back.
    let step = shown(&mut desk, (everything.1 - 1, everything.1), None);
    assert_eq!(step, [(DiffKind::File, "a.txt".into()), (DiffKind::Removed, "1".into())]);
}

#[test]
fn a_file_that_the_person_changed_later_stays_and_is_named() {
    let calls = vec![write("a.txt", "1"), write("b.txt", "1"), write("c.txt", "1")];
    let (mut desk, _) = busy_desk(vec![("write", vec![calls, vec![reply("Done.")]])]);
    let run = desk.done("pad", "write");
    let save = Command::WriteFile { path: "./b.txt".into(), content: "mine".into() };
    desk.run("one", save);
    if let Some((id, ..)) = desk.question() {
        desk.person("desktop", "os.permit", json!({ "arg": id }));
    }
    // SalmOS doesn't know about this one yet.
    desk.write("c.txt", "from outside");
    desk.undo_run(&run);
    let files = ["a.txt", "b.txt", "c.txt"].map(|path| desk.read(path));
    assert_eq!(files, [None, Some("mine".into()), Some("from outside".into())]);
    let (label, problem) = desk.told("write");
    assert_eq!(label, "Took back a part of what it changed");
    let expected = "Could not take back c.txt: `c.txt` was changed by something else. \
                    Could not take back b.txt, because somebody changed that later.";
    assert_eq!(problem, expected);

    // Nothing is left that could be taken back, and the history stays as it is.
    let position = desk.os.history.position();
    let again = desk.send(Actor::Human, "desktop", "os.undo_run", json!({ "arg": run }));
    assert!(again.unwrap_err().to_string().contains(expected));
    assert_eq!(desk.os.history.position(), position);
}

#[test]
fn the_words_of_the_person_stay_when_the_new_code_goes() {
    let (mut desk, _) =
        busy_desk(vec![("count", vec![vec![patch("pad", WORD_COUNT)], vec![reply("Done.")]])]);
    let run = desk.done("pad", "count");
    desk.person("pad", "body", json!({ "value": "my words" }));
    desk.undo_run(&run);
    assert_eq!((desk.has_count(), desk.model("pad")["body"].clone()), (false, json!("my words")));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!((desk.has_count(), desk.model("pad")["body"].clone()), (true, json!("my words")));
}

#[test]
fn a_window_that_somebody_uses_or_closed_is_not_touched() {
    let type_it = send("pad", "body", json!({ "value": "by the agent" }));
    let calls = vec![type_it, patch("one", SEPARATOR), write("a.txt", "1")];
    let (mut desk, _) = busy_desk(vec![("work", vec![calls, vec![reply("Done.")]])]);
    let run = desk.done("desktop", "work");
    desk.person("pad", "body", json!({ "value": "by the agent and me" }));
    desk.person("one", "os.close", json!({}));
    desk.undo_run(&run);
    assert_eq!(desk.model("pad")["body"], "by the agent and me");
    assert_eq!((desk.read("a.txt"), desk.has("one")), (None, false));
    let expected = "Could not take back Test, because the window is closed. \
                    Could not take back Pad, because somebody changed that later.";
    assert_eq!(desk.told("work").1, expected);
    assert!(!desk.can_undo("work"));
}

#[test]
fn what_the_helpers_did_goes_too() {
    let mut desk = interleaved();
    let (first, second) = (desk.run_for("first").id, desk.run_for("second").id);
    desk.person("one", "add", json!({}));
    let helper = desk.os.harness.runs.iter_mut().find(|run| run.id == second).unwrap();
    helper.parent = Some(first.clone());
    desk.undo_run(&second);
    assert_eq!((desk.read("a.txt"), desk.read("b.txt")), (Some("1".into()), None));
    assert!(desk.can_undo("first") && !desk.can_undo("second"));
    desk.person("desktop", "os.undo", json!({}));
    desk.undo_run(&first);
    assert_eq!((desk.read("a.txt"), desk.read("b.txt"), desk.patches("one")), (None, None, 0));
    assert_eq!(desk.model("one")["count"], 1, "that was the person");
    assert!(!desk.can_undo("first") && !desk.can_undo("second"));
}

#[test]
fn a_window_that_the_run_opened_closes_unless_somebody_uses_it() {
    let calls = vec![new_app("clock"), new_app("mine")];
    let (mut desk, _) = busy_desk(vec![("clocks", vec![calls, vec![reply("Done.")]])]);
    let run = desk.done("desktop", "clocks");
    desk.person("mine", "go", json!({}));
    desk.later();
    assert_eq!(desk.model("clock")["n"], 1);
    desk.undo_run(&run);
    assert!(!desk.has("clock") && desk.has("mine"));
    assert_eq!(
        desk.told("clocks").1,
        "Could not take back Clock, because somebody changed that later."
    );
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("clock")["n"], 1, "it is as it was at the end");
    desk.later();
    assert_eq!(desk.model("clock")["n"], 2, "and it goes on");
}

#[test]
fn an_app_that_goes_on_by_itself_is_nobody_elses_work() {
    let (mut desk, _) =
        busy_desk(vec![("clock", vec![vec![new_app("clock")], vec![reply("Done.")]])]);
    let position = desk.os.history.position();
    let run = desk.done("desktop", "clock");
    for _ in 0..3 {
        desk.later();
    }
    assert_eq!(desk.model("clock")["n"], 3);
    assert_eq!(desk.os.history.position(), position + 2, "the first tick is in the history");
    desk.undo_run(&run);
    assert_eq!((desk.has("clock"), desk.os.history.position()), (false, position));
}

#[test]
fn what_an_app_saves_by_itself_belongs_to_the_change_of_the_agent() {
    let save = json!({ "cmd": "write_file", "path": "a.txt", "content": "saved" });
    let later = json!({ "cmd": "schedule", "delay_ms": 1000, "msg_type": "run",
        "payload": { "commands": [save] } });
    let calls =
        vec![send("one", "run", json!({ "commands": [later] })), send("one", "add", json!({}))];
    let (mut desk, _) = busy_desk(vec![("add", vec![calls, vec![reply("Done.")]])]);
    let run = desk.done("one", "add");
    desk.later();
    assert_eq!(desk.read("a.txt").unwrap(), "saved");
    desk.person("pad", "body", json!({ "value": "my words" }));
    desk.undo_run(&run);
    assert_eq!((desk.read("a.txt"), desk.model("one")["count"].clone()), (None, json!(0)));
    assert_eq!(desk.model("pad")["body"], "my words");
}

#[test]
fn a_command_without_copies_is_named() {
    let calls = vec![patch("pad", WORD_COUNT), writes("new\n", "b.txt")];
    let (mut desk, _) = busy_desk(vec![("run", vec![calls, vec![reply("Done.")]])]);
    // There is no place for copies.
    without_a_trash(&desk);
    let run = desk.done("pad", "run");
    desk.answer_run(&run, "os.permit", json!({}));
    desk.person("one", "add", json!({}));
    desk.undo_run(&run);
    assert_eq!((desk.has_count(), desk.read("b.txt").unwrap()), (false, "new\n".into()));
    let expected =
        "Could not take back what a command changed, because there is no copy from before.";
    assert_eq!(desk.told("run").1, expected);
    assert!(!desk.can_undo("run"));
}

#[test]
fn it_works_after_a_restart_in_between() {
    let store = SharedStore::default();
    let scripts = vec![(
        "work",
        vec![vec![patch("pad", WORD_COUNT), new_app("clock")], vec![reply("Done.")]],
    )];
    let brain = MockBrain::for_requests(scripts);
    let mut desk = TestDesk::with_brain(Box::new(store.clone()), Some(Box::new(brain)));
    desk.open("pad");
    let run = desk.done("pad", "work");
    desk.person("pad", "body", json!({ "value": "my words" }));

    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    assert!(desk.can_undo("work"));
    desk.undo_run(&run);
    assert!(!desk.has_count() && !desk.has("clock"));

    let mut desk = TestDesk::with_store(Box::new(store));
    assert!(!desk.can_undo("work") && !desk.has_count());
    desk.person("desktop", "os.undo", json!({}));
    assert!(desk.has_count() && desk.has("clock") && desk.can_undo("work"));
    assert_eq!(desk.model("pad")["body"], "my words");
}

#[test]
fn everything_since_yolo_began_goes_at_once() {
    let one = |path: &str| vec![vec![write(path, "1")], vec![reply("Done.")]];
    let (mut desk, _) = busy_desk(vec![
        ("before", one("before.txt")),
        ("first", one("first.txt")),
        ("other", one("other.txt")),
        ("second", one("second.txt")),
    ]);
    let payload = json!({ "conversation": "pad" });
    desk.done("pad", "before");
    let undo = desk.send(Actor::Human, "desktop", "os.undo_run", payload.clone());
    assert!(undo.unwrap_err().to_string().contains("nothing to undo"));
    desk.set_mode("pad", "yolo");
    desk.done("pad", "first");
    desk.done("one", "other");
    desk.done("pad", "second");
    let by_agent = desk.send(crate::harness::agent(), "desktop", "os.undo_run", payload.clone());
    assert!(matches!(by_agent, Err(OsError::Denied(_))));
    desk.person("desktop", "os.undo_run", payload.clone());
    let there = ["before", "first", "other", "second"]
        .map(|name| desk.read(&format!("{name}.txt")).is_some());
    assert_eq!(there, [true, false, true, false]);
    assert!(desk.can_undo("before") && !desk.can_undo("first") && !desk.can_undo("second"));

    let undo = desk.send(Actor::Human, "desktop", "os.undo_run", payload);
    assert!(undo.unwrap_err().to_string().contains("nothing to undo"));
}

#[test]
fn undo_since_yolo_also_reaches_requests_that_are_forgotten() {
    let names: Vec<String> = (0..15).map(|number| format!("file{number}")).collect();
    let scripts = names.iter().map(|name| {
        (name.as_str(), vec![vec![write(&format!("{name}.txt"), "1")], vec![reply("Done.")]])
    });
    let (mut desk, _) = busy_desk(scripts.collect());
    desk.done("pad", &names[0]);
    desk.set_mode("pad", "yolo");
    names[1..].iter().for_each(|name| drop(desk.done("pad", name)));
    desk.done("one", &names[0]);
    assert!(desk.os.agent_status().runs.iter().all(|run| run.request != names[1]));
    desk.person("desktop", "os.undo_run", json!({ "conversation": "pad" }));
    let there = names.iter().filter(|name| desk.read(&format!("{name}.txt")).is_some());
    assert_eq!(there.collect::<Vec<_>>(), [&names[0]]);
}

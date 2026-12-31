use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::{Actor, DiffKind, Entry, InMemoryEventStore, Line, Run, Step, UiNode};
use serde_json::json;

use super::*;
use crate::harness::MockBrain;
use crate::harness::brains::Seen;
use crate::runtime::test_app::TestDesk;

/// Like an app that nobody made for this.
const LIST: &str = "app = { title = 'List' }
    function init() return { rows = { 'milk', 'bread', 'salt' } } end
    function update(m, msg)
      if msg.type == 'change' then m.rows[tonumber(msg.arg)] = msg.value
      elseif msg.type == 'add' then table.insert(m.rows, msg.value) end
      return m
    end
    function view(m)
      local rows = {}
      for i, row in ipairs(m.rows) do rows[i] = Input { id = 'change:' .. i, value = row } end
      return Window('List', { Column { rows }, Input { id = 'add', value = '' } })
    end";

fn desk_with(brain: MockBrain) -> (TestDesk, Arc<Mutex<Seen>>) {
    let seen = brain.seen();
    let store = Box::new(InMemoryEventStore::default());
    (TestDesk::with_brain(store, Some(Box::new(brain))), seen)
}

impl TestDesk {
    fn settle(&mut self) {
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    fn goes_on(&mut self, window_id: &str) {
        self.person(window_id, "os.ask", json!({ "go_on": true }));
        self.settle();
    }

    fn says(&mut self, answer: &str) {
        let (id, ..) = self.question().expect("a question");
        self.person("desktop", answer, json!({ "arg": id }));
        self.settle();
    }

    fn run_now(&self) -> Run {
        self.os.agent_status().runs.pop().unwrap()
    }

    /// A person fills in the first row of `choir.csv` in the window `one`.
    fn begins(&mut self) {
        self.write("choir.csv", "name,age\n");
        self.open("one");
        self.person("one", "show", json!({ "path": "choir.csv" }));
        self.writes_row(1, &[""], &["Oliver,34", ""]);
    }

    fn writes_row(&mut self, at: usize, old: &[&str], new: &[&str]) {
        let lines = |texts: &[&str]| texts.iter().map(|text| Line::from(*text)).collect();
        let step = Step::Lines { at, old: lines(old), new: lines(new) };
        let version = self.result("one").1["version"].clone();
        let payload = json!({ "id": "doc", "version": version, "steps": [step] });
        self.person("one", "os.edit", payload);
    }
}

fn row(new: &str, unsure: &str) -> LineChange {
    LineChange { line: 0, old: String::new(), new: vec![new.into()], unsure: unsure.into() }
}

fn rows() -> Changes {
    let lines = vec![row("Rivas,16", ""), row("Falk,", "No age in the letter")];
    Changes { lines, note: "Greta does not sing.".into(), ..Changes::default() }
}

fn entry(msg_type: &str, payload: Value) -> Entry {
    Entry { msg_type: msg_type.into(), payload, unsure: String::new() }
}

#[test]
fn the_rest_of_a_table_is_one_question_and_one_step_of_undo() {
    let (mut desk, seen) = desk_with(MockBrain::new(vec![]).with_changes(rows()));
    desk.begins();
    desk.write("letters.txt", "I am Jon Rivas, 16");
    desk.open("two");
    desk.person("two", "show", json!({ "path": "letters.txt" }));
    desk.goes_on("one");
    let state = seen.lock().unwrap().wishes[0].1.clone();
    assert_eq!(
        state["did"],
        json!([{ "at": "choir.csv, line 2", "before": "", "after": "Oliver,34" }])
    );
    assert_eq!(state["file"]["lines"], json!([[1, "name,age"], [2, "Oliver,34"]]));
    let letters = json!([{ "path": "letters.txt", "text": "I am Jon Rivas, 16" }]);
    assert_eq!(state["beside"][0]["files"], letters, "{state}");

    desk.says("os.permit");
    let all = "name,age\nOliver,34\nRivas,16\nFalk,\n";
    assert_eq!(desk.read("choir.csv").unwrap(), all);
    let run = desk.run_now();
    assert_eq!(run.outcome, Outcome::Done);
    assert!(run.reply.contains("2 changes. Greta does not sing."), "{}", run.reply);
    assert!(run.reply.contains("- Falk,: No age in the letter"), "{}", run.reply);
    assert_eq!((run.unsure.len(), run.unsure[0].path.as_deref()), (1, Some("choir.csv")));
    assert!(seen.lock().unwrap().requests.is_empty(), "the usual agent has nothing to do");
    let marks = desk.os.desktop().marks;
    let doubts = marks.values().flat_map(|it| &it.marks).filter_map(|it| it.doubt.as_deref());
    assert_eq!(doubts.collect::<Vec<_>>(), ["No age in the letter"]);
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.read("choir.csv").unwrap(), "name,age\nOliver,34\n");
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.read("choir.csv").unwrap(), all);
}

#[test]
fn an_app_gets_the_messages_that_the_person_would_send() {
    let entries = vec![
        entry("change:2", json!({ "value": "BREAD" })),
        entry("change", json!({ "arg": "3", "value": "SALT" })),
    ];
    let brain = MockBrain::new(vec![]).with_changes(Changes { entries, ..Changes::default() });
    let (mut desk, seen) = desk_with(brain);
    desk.os.open_app_from_source(Actor::Human, "list", LIST).unwrap();
    for text in ["M", "MILK"] {
        desk.person("list", "change", json!({ "arg": "1", "value": text }));
    }
    assert!(desk.os.can_go_on("list"));
    desk.goes_on("list");
    let state = seen.lock().unwrap().wishes[0].1.clone();
    assert_eq!(state["did"], json!([{ "at": "rows[1]", "before": "milk", "after": "MILK" }]));
    let sent = json!([{ "msg_type": "change", "payload": { "arg": "1", "value": "MILK" } }]);
    assert_eq!(state["sent"], sent);
    assert_eq!(desk.model("list")["rows"], json!(["MILK", "BREAD", "SALT"]));
    assert!(desk.run_now().reply.contains("List: 2 changes"), "{}", desk.run_now().reply);
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("list")["rows"], json!(["MILK", "bread", "salt"]), "one step");
}

/// It saves after each message, like To-do.
const SAVING: &str = "app = { title = 'List', capabilities = { 'fs_read', 'fs_write' }, messages = { 'add', 'remove' } }
    function init() return { rows = { 'milk', 'bread', 'salt' } } end
    function update(m, msg)
      if msg.type == 'add' then table.insert(m.rows, msg.value) end
      if msg.type == 'remove' then table.remove(m.rows, tonumber(msg.arg)) end
      if msg.type == 'add' or msg.type == 'remove' then
        return m, { cmd.write_file('list.txt', table.concat(m.rows, ' ')) }
      end
      return m
    end
    function view(m) return Window('List', { Text(table.concat(m.rows, ' ')) }) end";

fn bread_and_salt() -> Changes {
    let add = |text: &str| entry("add", json!({ "value": text }));
    let entries =
        vec![entry("remove:1", json!({})), add("BREAD"), entry("remove:1", json!({})), add("SALT")];
    Changes { entries, ..Changes::default() }
}

fn desk_that_saves() -> TestDesk {
    let (mut desk, _) = desk_with(MockBrain::new(vec![]).with_changes(bread_and_salt()));
    desk.os.open_app_from_source(Actor::Human, "list", SAVING).unwrap();
    desk.person("list", "remove", json!({ "arg": "1" }));
    desk.person("list", "add", json!({ "value": "MILK" }));
    desk.says("os.permit");
    desk.goes_on("list");
    desk
}

#[test]
fn an_app_that_saves_each_time_asks_once_and_shows_the_end() {
    let mut desk = desk_that_saves();
    let desktop = desk.os.desktop();
    let Some(UiNode::Permission { diff, .. }) = desktop.questions.first() else { panic!() };
    let new: Vec<&str> =
        diff.iter().filter(|it| it.kind == DiffKind::Added).map(|it| &*it.text).collect();
    assert_eq!(new, ["MILK BREAD SALT"]);
    assert_eq!(desk.read("list.txt").unwrap(), "bread salt MILK");
    desk.says("os.permit");
    assert_eq!(desk.question(), None, "one yes is enough");
    assert_eq!(desk.read("list.txt").unwrap(), "MILK BREAD SALT");
    assert_eq!(desk.run_now().outcome, Outcome::Done);
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.read("list.txt").unwrap(), "bread salt MILK");
}

#[test]
fn a_no_to_an_app_leaves_it_as_it_was() {
    let mut desk = desk_that_saves();
    desk.says("os.deny");
    assert_eq!(desk.run_now().reply, "Then everything stays as it is.");
    assert_eq!(desk.model("list")["rows"], json!(["bread", "salt", "MILK"]));
    assert_eq!(desk.read("list.txt").unwrap(), "bread salt MILK");
}

#[test]
fn messages_that_do_nothing_or_take_away_what_the_person_wrote_are_not_sent() {
    // After the first two, the third one is what the person wrote.
    let entries = vec![
        entry("remove:1", json!({})),
        entry("remove:1", json!({})),
        entry("remove:1", json!({})),
    ];
    let wrong = |entries| Changes { entries, ..Changes::default() };
    let done = || vec![ToolCall::Reply { text: "Done.".into() }];
    let brain = MockBrain::new(vec![done(), done()]).with_changes(wrong(entries));
    let nothing = vec![entry("remove", json!({ "row": 1 }))];
    let (mut desk, seen) = desk_with(brain.with_changes(wrong(nothing)));
    desk.os
        .open_app_from_source(
            Actor::Human,
            "list",
            &SAVING.replace("cmd.write_file('list.txt', table.concat(m.rows, ' '))", ""),
        )
        .unwrap();
    desk.person("list", "remove", json!({ "arg": "1" }));
    desk.person("list", "add", json!({ "value": "MILK" }));
    for time in 1..=2 {
        desk.goes_on("list");
        assert_eq!(desk.run_now().reply, "Done.");
        assert_eq!(seen.lock().unwrap().requests.len(), time, "the usual agent");
    }
    assert_eq!(desk.model("list")["rows"], json!(["bread", "salt", "MILK"]));
}

#[test]
fn the_usual_agent_does_what_the_quick_answer_cannot() {
    let cant = Changes { cant: "it is on a web page".into(), ..Changes::default() };
    let wrong = LineChange { line: 1, old: "other".into(), ..LineChange::default() };
    let wrong = Changes { lines: vec![wrong], ..Changes::default() };
    let done = || vec![ToolCall::Reply { text: "Done.".into() }];
    let brain = MockBrain::new(vec![done(), done(), done()])
        .with_changes(cant)
        .with_changes(wrong)
        .with_failure("no JSON");
    let (mut desk, seen) = desk_with(brain);
    desk.begins();
    for time in 1..=3 {
        desk.goes_on("one");
        assert_eq!((desk.run_now().reply.as_str(), desk.question()), ("Done.", None));
        let seen = seen.lock().unwrap();
        assert_eq!((seen.wishes.len(), seen.requests.len()), (time, time));
        assert_eq!(seen.requests[time - 1].just_did[0].after, "Oliver,34");
        assert_eq!(seen.requests[time - 1].prompt, "Go on with the rest");
    }
}

#[test]
fn a_no_ends_it() {
    let (mut desk, seen) = desk_with(MockBrain::new(vec![]).with_changes(rows()));
    desk.begins();
    desk.goes_on("one");
    desk.says("os.deny");
    let run = desk.run_now();
    assert_eq!((run.outcome, run.unsure.len()), (Outcome::Done, 0));
    assert_eq!(run.reply, "Then everything stays as it is.");
    assert_eq!(desk.read("choir.csv").unwrap(), "name,age\nOliver,34\n");
    assert!(seen.lock().unwrap().requests.is_empty());
}

#[test]
fn what_was_done_goes_along_with_every_request_of_the_person_and_no_other() {
    let (mut desk, seen) = desk_with(MockBrain::new(vec![]));
    desk.begins();
    desk.person("one", "os.ask", json!({ "prompt": "do the others like this" }));
    desk.settle();
    desk.send(
        Actor::Remote("ana".into()),
        "one",
        "os.ask",
        json!({ "prompt": "x", "go_on": true }),
    )
    .unwrap();
    desk.settle();
    let seen = seen.lock().unwrap();
    let counts: Vec<usize> = seen.requests.iter().map(|it| it.just_did.len()).collect();
    assert_eq!((counts, seen.wishes.len()), (vec![1, 0], 0), "a guest can't use it");
}

#[test]
fn nothing_goes_on_without_an_example() {
    let brain = MockBrain::new(vec![vec![ToolCall::Reply { text: "With what?".into() }]]);
    let (mut desk, seen) = desk_with(brain);
    desk.os.open_app_from_source(Actor::Human, "list", LIST).unwrap();
    assert!(!desk.os.can_go_on("list"));
    desk.goes_on("list");
    assert_eq!(desk.run_now().reply, "With what?");
    assert!(seen.lock().unwrap().wishes.is_empty());
}

//! Marks in apps that know nothing about them, with an agent whose answers are written here.

use std::time::Duration;

use os_core::agent::FsOp;
use os_core::{AgentMark, InMemoryEventStore, MarkKind, Remark, ToolCall, WindowMarks};
use serde_json::{Value, json};

use crate::harness::MockBrain;
use crate::runtime::test_app::TestDesk;

const TODO: &str = include_str!("../../../../apps/todo.lua");

/// Costs in its model, and no file.
const COSTS: &str = r#"
app = { title = "Costs", messages = { "add", "set", "drop" } }
function init()
  return { rows = { { "2026-11-04", "Luna", "ES12 0001 0001 0001 0001 0001", "214.60" },
                    { "2026-11-12", "Sol", "ES34 0002 0002 0002 0002 0002", "48.35" } } }
end
function update(m, msg)
  if msg.type == "add" then table.insert(m.rows, msg.row) end
  if msg.type == "set" then m.rows[msg.at][msg.column] = msg.value end
  if msg.type == "drop" then table.remove(m.rows, msg.at) end
  return m
end
function view(m)
  return Window("Costs", {
    Table { id = "costs", headers = { "Date", "Name", "Account", "Total" }, rows = m.rows },
    Text(#m.rows .. " rows"),
  })
end"#;

/// Every row begins with a box of the same name.
const LENT: &str = r#"
app = { title = "Lent", messages = { "back" } }
function init()
  return { things = { { name = "Drill" }, { name = "Tent" }, { name = "Ladder", back = true } } }
end
function update(m, msg)
  if msg.type == "back" then m.things[tonumber(msg.arg)].back = msg.checked end
  return m
end
function view(m)
  local rows = {}
  for i, it in ipairs(m.things) do
    rows[i] = Row { Checkbox { id = "back:" .. i, label = "Returned", checked = it.back }, Text(it.name) }
  end
  return Window("Lent", rows)
end"#;

const LETTER: &str =
    "# Offer\n\nWe fit the kitchen in three days.\n\nIt costs 1,900 euros.\n\nBye\n";

/// Shows a file.
const PAGE: &str = r#"
app = { title = "Page", capabilities = { "fs_read", "fs_write" } }
function init() return {} end
function update(m, msg)
  if msg.type == "load" then return m, { cmd.open_document("letter.md") } end
  return m
end
function view(m)
  return Window("Page", { Document { id = "page", path = "letter.md" } })
end"#;

fn send(window_id: &str, msg_type: &str, payload: Value) -> ToolCall {
    ToolCall::SendMessage { window_id: window_id.into(), msg_type: msg_type.into(), payload }
}

fn desk(id: &str, app: &str, answers: Vec<Vec<ToolCall>>) -> TestDesk {
    let brain = Some(Box::new(MockBrain::new(answers)) as Box<dyn os_core::Brain>);
    let mut desk = TestDesk::with_brain(Box::new(InMemoryEventStore::default()), brain);
    desk.write("todo.txt", "[ ] Buy milk\n[ ] Pay 1,900 € to Ben\n");
    desk.write("letter.md", LETTER);
    desk.os.open_app_from_source(os_core::Actor::Human, id, app).unwrap();
    desk
}

impl TestDesk {
    fn agent_works_in(&mut self, window: &str) {
        self.person(window, "os.ask", json!({ "prompt": "go on" }));
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
        // The app of a test counts as one that an agent wrote, so the person is asked.
        while let Some((id, ..)) = self.question() {
            self.person("desktop", "os.permit", json!({ "arg": id }));
            assert!(self.os.run_until_idle(Duration::from_secs(20)));
        }
    }

    fn marks(&mut self, window: &str) -> WindowMarks {
        self.os.desktop().marks.remove(window).unwrap_or_default()
    }

    #[track_caller]
    fn mark(&mut self, window: &str, is_it: impl Fn(&AgentMark) -> bool) -> AgentMark {
        let marks = self.marks(window).marks;
        marks.iter().find(|mark| is_it(mark)).cloned().unwrap_or_else(|| panic!("{marks:#?}"))
    }

    fn put_back(&mut self, window: &str, mark: &AgentMark) {
        self.person(window, "os.put_back", json!({ "arg": mark.id.to_string() }));
    }

    fn undo_once(&mut self) {
        self.person("desktop", "os.undo", json!({}));
    }
}

fn is_gone(mark: &AgentMark) -> bool {
    matches!(mark.kind, MarkKind::Gone { .. })
}

#[test]
fn tasks_that_an_agent_adds_have_marks_until_undo() {
    let add = |text| send("todo", "add", json!({ "value": text }));
    let mut desk = desk("todo", TODO, vec![vec![add("Call Ana"), add("Pay rent")]]);
    assert!(desk.marks("todo").marks.is_empty());
    desk.agent_works_in("todo");

    let marks = desk.marks("todo");
    assert_eq!(marks.words, ["2 new"], "{marks:#?}");
    // The whole row of the third task.
    assert_eq!(marks.marks[0].place.path, [1, 0, 2]);
    assert!(marks.marks.iter().all(|mark| mark.can_put_back));

    // Only one of them goes, and Undo brings it back with its mark.
    desk.put_back("todo", &marks.marks[0]);
    let rest = "[ ] Buy milk\n[ ] Pay 1,900 € to Ben\n[ ] Pay rent\n";
    assert_eq!(desk.read("todo.txt").as_deref(), Some(rest));
    assert_eq!(desk.marks("todo").words, ["1 new"]);
    desk.undo_once();
    assert_eq!(desk.marks("todo").words, ["2 new"]);
}

#[test]
fn a_box_among_others_with_its_name_goes_back_alone() {
    let back = |arg| send("lent", "back", json!({ "arg": arg, "checked": true }));
    let mut desk = desk("lent", LENT, vec![vec![back("1"), back("2")]]);
    desk.agent_works_in("lent");
    let marks = desk.marks("lent").marks;
    assert_eq!(marks.len(), 2, "{marks:#?}");
    assert!(marks.iter().all(|mark| mark.can_put_back), "{marks:#?}");

    desk.put_back("lent", &marks[1]);
    let things = desk.model("lent")["things"].clone();
    let is_back = |at: usize| things[at]["back"] == true;
    assert!(is_back(0) && !is_back(1) && is_back(2), "{things}");
}

#[test]
fn an_amount_that_is_gone_is_a_doubt_and_can_come_back() {
    let answers = vec![vec![send("todo", "remove", json!({ "arg": "2" }))]];
    let mut desk = desk("todo", TODO, answers);
    desk.agent_works_in("todo");
    let mark = desk.mark("todo", is_gone);
    assert_eq!(mark.kind, MarkKind::Gone { old: "Pay 1,900 € to Ben".into() });
    assert_eq!(mark.doubt.as_deref(), Some("An amount is gone: 1,900 €"));
    assert_eq!(desk.marks("todo").words, ["1 to look at"]);

    // It stays when the person types on, until they say that it is right.
    desk.person("todo", "draft", json!({ "value": "x" }));
    desk.mark("todo", is_gone);
    desk.put_back("todo", &mark);
    assert!(desk.read("todo.txt").unwrap().contains("Ben"));
    assert!(desk.marks("todo").marks.is_empty());
    desk.undo_once();
    desk.person("todo", "os.is_right", json!({ "id": mark.id }));
    assert!(desk.marks("todo").marks.is_empty());
}

#[test]
fn in_a_table_of_any_app_one_cell_can_be_put_back() {
    let row = ["2026-12-04", "Luna", "ES92 4402 4402 4402 4402 4402", "241.60"];
    let answers = vec![vec![
        send("costs", "add", json!({ "row": row })),
        send("costs", "set", json!({ "at": 2, "column": 4, "value": "84.35" })),
    ]];
    let mut desk = desk("costs", COSTS, answers);
    desk.agent_works_in("costs");
    let marks = desk.marks("costs");
    assert_eq!(marks.words, ["1 new", "1 changed", "1 to look at"], "{marks:#?}");
    let account = desk.mark("costs", |mark| mark.doubt.is_some());
    assert_eq!((account.place.rows, account.place.part), (Some((2, 1)), Some((2, 3))));

    let total = desk.mark("costs", |mark| matches!(mark.kind, MarkKind::Changed { .. }));
    desk.put_back("costs", &total);
    let model = desk.model("costs");
    assert_eq!((&model["rows"][1][3], &model["rows"][2][3]), (&json!("48.35"), &json!("241.60")));
    desk.undo_once();
    assert_eq!(desk.model("costs")["rows"][1][3], "84.35");
}

#[test]
fn what_the_person_does_meanwhile_has_no_mark() {
    let mut desk = desk("costs", COSTS, vec![vec![send("costs", "drop", json!({ "at": 1 }))]]);
    desk.person("costs", "add", json!({ "row": ["1", "Mine", "", "5"] }));
    desk.agent_works_in("costs");
    desk.person("costs", "add", json!({ "row": ["2", "Also mine", "", "6"] }));
    let marks = desk.marks("costs").marks;
    assert_eq!(marks.len(), 1, "{marks:#?}");
    assert!(is_gone(&marks[0]));
}

#[test]
fn in_a_letter_only_the_words_have_a_mark() {
    let edit = |old: &str, new: &str| ToolCall::FsOps {
        op: FsOp::Edit,
        path: "letter.md".into(),
        content: new.into(),
        old: old.into(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let answers = vec![vec![
        edit("three days.", "three days in March."),
        edit("It costs 1,900 euros.\n\n", ""),
    ]];
    let mut desk = desk("page", PAGE, answers);
    desk.person("page", "load", json!({}));
    desk.agent_works_in("page");
    let marks = desk.marks("page");
    assert_eq!(marks.words, ["1 new", "1 to look at"], "{marks:#?}");
    assert_eq!(marks.marks[0].place.rows, Some((2, 1)));

    // Lines above come and go, and the mark goes with its place.
    let mark = desk.mark("page", is_gone);
    desk.write("letter.md", &format!("New\n{}", desk.read("letter.md").unwrap()));
    desk.put_back("page", &mark);
    assert!(desk.read("letter.md").unwrap().contains("It costs 1,900 euros.\n"));
    assert_eq!(desk.marks("page").words, ["1 new"]);
}

#[test]
fn an_app_has_marks_for_what_the_agent_wrote_into_its_file() {
    let write = ToolCall::FsOps {
        op: FsOp::Edit,
        path: "todo.txt".into(),
        content: "Ben\n[ ] Call Ana".into(),
        old: "Ben".into(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let mut desk = desk("todo", TODO, vec![vec![write]]);
    desk.agent_works_in("todo");
    let marks = desk.marks("todo");
    assert_eq!(marks.words, ["1 new"], "{marks:#?}");
    desk.put_back("todo", &marks.marks[0]);
    assert!(desk.marks("todo").marks.is_empty());
}

#[test]
fn a_remark_is_beside_what_it_is_about() {
    let mut desk = desk("costs", COSTS, vec![vec![send("costs", "drop", json!({ "at": 1 }))]]);
    desk.person("costs", "os.ask", json!({ "prompt": "check" }));
    let run = desk.os.agent_status().runs[0].id.clone();
    let words = "This one is the largest";
    let remark = Remark { value: "48.35".into(), words: words.into(), ..Remark::default() };
    desk.os.remark(&run, "costs", remark);
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    let note = desk.mark("costs", |mark| matches!(mark.kind, MarkKind::Note { .. }));
    assert_eq!(note.kind, MarkKind::Note { words: words.into() });
    assert_eq!((note.place.rows, note.place.part), (Some((0, 1)), Some((3, 4))));
    assert!(!note.can_put_back);
}

//! What a person drags or copies from one window to another.

use os_core::{Changes, Entry, GivenRow, rows_given};

use super::mail_post::{MAIL, post_with};
use super::*;
use crate::harness::{MockBrain, agent};
use crate::runtime::test_app::SharedStore;

/// An app that nobody changed so that it takes anything.
pub(super) const CLAIMS: &str = r#"
app = { title = "Claims", fields = { add = { shop = "the name", amount = "such as 12.50", day = "2026-12-31" } } }
function init() return { rows = {} } end
function update(m, msg)
  if msg.type == "add" then table.insert(m.rows, { msg.shop, msg.amount, msg.day }) end
  return m
end
function view(m)
  return Window { title = "Claims", Table { id = "rows", headers = { "Shop", "Amount", "Day" }, rows = m.rows } }
end
"#;

const BILLS: &str =
    "Shop,Amount,Day,Note\nRuiz,\"1,385.00\",2026-12-03,lamp\nPaz,007,03/04/2026,\nNúñez,12.5,,x\n";

impl Desk {
    pub(super) fn wait(&mut self) {
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    pub(super) fn start_app(&mut self, id: &str, code: &str) {
        self.os.open_app_from_source(agent(), id, code).unwrap();
    }

    /// Takes rows of a widget to another window, as the mouse does.
    #[track_caller]
    fn carry(&mut self, from: (&str, &str), rows: &[usize], to: &str) {
        let node = self.window(from.0);
        let rows = rows_given(node.find(from.1).unwrap(), rows).expect("rows to give");
        self.hands_over(from.0, &rows, to).unwrap();
    }

    fn hands_over(&mut self, from: &str, rows: &[GivenRow], to: &str) -> Result<(), OsError> {
        let payload = json!({ "from": from, "rows": rows });
        let done = self.os.dispatch(Message::new(Actor::Human, to, "os.hand_over", payload));
        self.wait();
        done
    }

    /// Copies cells of a table with all of their columns, and pastes them in another window.
    fn paste_cells(&mut self, text: &str, to: &str) {
        let payload = json!({ "from": "sheets", "widget": "table", "column": 0, "text": text });
        self.os.dispatch(Message::new(Actor::Human, to, "os.hand_over", payload)).unwrap();
        self.wait();
    }

    pub(super) fn open_sheet(&mut self, path: &str) {
        self.os("os.open_path", json!({ "arg": path }));
        self.wait();
    }

    fn todo_list(&self) -> Vec<String> {
        let tasks = self.model("todo")["tasks"].as_array().cloned().unwrap_or_default();
        tasks.iter().map(|task| task["text"].as_str().unwrap().into()).collect()
    }
}

#[test]
fn rows_of_a_sheet_become_tasks_and_one_undo_takes_all_back() {
    let mut desk = desk(&[("bills.csv", BILLS), ("todo.txt", "[ ] milk\n")]);
    desk.open_sheet("bills.csv");
    desk.open("todo");
    desk.wait();
    desk.paste_cells(
        "Ruiz\t1,385.00\t2026-12-03\tlamp\nPaz\t007\t03/04/2026\t\nNúñez\t12.5\t\tx",
        "todo",
    );
    let all =
        ["milk", "Ruiz, 1,385.00, 2026-12-03, lamp", "Paz, 007, 03/04/2026", "Núñez, 12.5, x"];
    assert_eq!(desk.todo_list(), all);
    assert_eq!(desk.file("todo.txt").unwrap().lines().count(), 4);
    assert!(desk.os.desktop().questions.is_empty(), "it is the person's own hand");

    desk.os("os.undo", json!({}));
    desk.wait();
    assert_eq!(desk.todo_list(), ["milk"]);
    assert_eq!(desk.file("todo.txt").unwrap(), "[ ] milk\n");
    desk.os("os.redo", json!({}));
    desk.wait();
    assert_eq!(desk.todo_list(), all);
}

#[test]
fn an_app_that_nobody_changed_gets_each_value_to_the_letter() {
    let mut desk = desk(&[("bills.csv", BILLS)]);
    desk.open_sheet("bills.csv");
    desk.start_app("claims", CLAIMS);
    desk.paste_cells(
        "Shop\tAmount\tDay\tNote\nRuiz\t1,385.00\t2026-12-03\tlamp\nPaz\t007\t03/04/2026\t",
        "claims",
    );
    let rows = json!([["Ruiz", "1,385.00", "2026-12-03"], ["Paz", "007", "03/04/2026"]]);
    assert_eq!(desk.model("claims")["rows"], rows, "without the names of the columns");
    // And from there to another window of the same app.
    desk.start_app("claims-2", CLAIMS);
    desk.carry(("claims", "rows"), &[1], "claims-2");
    assert_eq!(desk.model("claims-2")["rows"], json!([rows[1]]));
    assert_eq!(desk.model("claims")["rows"], rows, "it is a copy");
}

#[test]
fn a_task_goes_to_another_app_and_the_apps_hear_nothing_of_each_other() {
    let store = SharedStore::default();
    let mut desk = desk_from(&[("todo.txt", "[ ] call Ann\n")], |config| {
        config.store = Box::new(store.clone());
    });
    desk.open("todo");
    desk.wait();
    let app = r#"
        app = { title = "Words" }
        function init() return { got = {} } end
        function update(m, msg)
          if msg.type == "add" then
            local names = {}
            for name in pairs(msg) do table.insert(names, name) end
            table.sort(names)
            table.insert(m.got, msg.value .. " " .. table.concat(names, ","))
          end
          return m
        end
        function view(m) return Window("Words", { Input { id = "add", value = "" } }) end"#;
    desk.start_app("words", app);
    let before = desk.model("todo");
    let view = desk.window("todo");
    let mut id = None;
    find_task(&view, &mut id);
    desk.carry(("todo", &id.unwrap()), &[0], "words");
    let got = desk.model("words")["got"][0].as_str().unwrap().to_string();
    assert!(got.starts_with("call Ann "), "{got}");
    assert!(!got.contains("from"), "{got}");
    assert_eq!(desk.model("todo"), before);
    let events = desk.os.store().events_since(0).unwrap();
    let handed = events.iter().find(|it| it.message.msg_type == "os.hand_over").unwrap();
    assert_eq!(handed.message.payload, json!({ "count": 1 }), "the history has no copy of it");
}

fn find_task(node: &UiNode, id: &mut Option<String>) {
    if let UiNode::Checkbox { id: this, done_style: true, .. } = node {
        *id = Some(this.clone());
    }
    node.children().into_iter().for_each(|child| find_task(child, id));
}

#[test]
fn a_letter_becomes_a_task_and_stays_foreign() {
    let mut post = post_with(&SharedStore::default(), None, |_| {});
    post.desk.open("todo");
    post.wait();
    let view = post.desk.window(MAIL);
    let Some(UiNode::Feed { id, first, .. }) = find_feed(&view) else { panic!("no list") };
    let (id, first) = (id.clone(), *first);
    let rows = rows_given(view.find(&id).unwrap(), &[first]).unwrap();
    post.desk
        .os
        .dispatch(Message::new(
            Actor::Human,
            "todo",
            "os.hand_over",
            json!({ "from": MAIL, "rows": rows }),
        ))
        .unwrap();
    post.wait();
    let tasks = post.desk.todo_list();
    assert_eq!(tasks.len(), 1, "{tasks:?}");
    assert!(tasks[0].contains("Boat") || tasks[0].contains("Lunch"), "{tasks:?}");
    assert!(!post.desk.os.foreign_in("todo").is_empty(), "others wrote it");
}

fn find_feed(node: &UiNode) -> Option<&UiNode> {
    if matches!(node, UiNode::Feed { .. }) {
        return Some(node);
    }
    node.children().into_iter().find_map(find_feed)
}

#[test]
fn only_a_person_carries_things() {
    let mut desk = desk(&[]);
    desk.open("todo");
    desk.wait();
    let payload = json!({ "from": "", "text": "milk" });
    let message = |actor| Message::new(actor, "todo", "os.hand_over", payload.clone());
    assert!(desk.os.dispatch(message(agent())).is_err());
    assert_eq!(desk.todo_list(), Vec::<String>::new());
    desk.os.dispatch(message(Actor::Human)).unwrap();
    desk.wait();
    assert_eq!(desk.todo_list(), ["milk"], "from another program");
}

#[test]
fn an_agent_sees_what_goes_where_and_the_values_stay_as_they_are() {
    let pattern = json!({ "shop": "{Tienda}", "amount": "{Total}", "day": "{Fecha}" });
    let entry =
        Entry { msg_type: "add".into(), payload: pattern, unsure: "The year is missing".into() };
    let brain =
        MockBrain::new(vec![]).with_changes(Changes { entries: vec![entry], ..Changes::default() });
    let seen = brain.seen();
    let mut desk = desk_with(&[("gastos.csv", "Tienda,Total,Fecha\n")], Some(Box::new(brain)));
    desk.open_sheet("gastos.csv");
    desk.start_app("claims", CLAIMS);
    let many: Vec<String> = (0..60).map(|at| format!("Shop {at}\t0{at},50 €\t3/{at}")).collect();
    desk.paste_cells(&many.join("\n"), "claims");
    let rows = desk.model("claims")["rows"].as_array().unwrap().clone();
    assert_eq!(rows.len(), 60, "{:?}", desk.os.agent_status().runs);
    assert_eq!(rows[7], json!(["Shop 7", "07,50 €", "3/7"]));
    let state = seen.lock().unwrap().wishes[0].1.clone();
    assert_eq!(state["rows"].as_array().unwrap().len(), 8, "only the first few");
    let run = desk.os.agent_status().runs.pop().unwrap();
    assert!(
        run.reply.contains("60 entries") && run.reply.contains("The year is missing"),
        "{}",
        run.reply
    );
    desk.os("os.undo", json!({}));
    assert_eq!(desk.model("claims")["rows"], json!([]), "one step");
}

#[test]
fn the_names_in_the_first_row_of_another_program_are_no_entry() {
    let pattern = json!({ "shop": "{Tienda}", "amount": "{Total} €", "day": "" });
    let entry = Entry { msg_type: "add".into(), payload: pattern, unsure: String::new() };
    let brain =
        MockBrain::new(vec![]).with_changes(Changes { entries: vec![entry], ..Changes::default() });
    let mut desk = desk_with(&[], Some(Box::new(brain)));
    desk.start_app("claims", CLAIMS);
    let text = "Tienda\tTotal\nRuiz\t3,50\nPaz\t007";
    let paste = Message::new(Actor::Human, "claims", "os.hand_over", json!({ "text": text }));
    desk.os.dispatch(paste).unwrap();
    desk.wait();
    assert_eq!(desk.model("claims")["rows"], json!([["Ruiz", "3,50 €", ""], ["Paz", "007 €", ""]]));
}

/// Without an answer that can be used, the usual agent does it. It hears nothing of what the person did before.
#[test]
fn the_usual_agent_knows_what_the_person_brought() {
    let other =
        Entry { msg_type: "remove".into(), payload: json!({ "arg": "1" }), ..Entry::default() };
    let brain =
        MockBrain::new(vec![]).with_changes(Changes { entries: vec![other], ..Changes::default() });
    let seen = brain.seen();
    let mut desk = desk_with(&[], Some(Box::new(brain)));
    desk.start_app("claims", CLAIMS);
    let own = json!({ "shop": "Sol", "amount": "1", "day": "" });
    desk.os.dispatch(Message::new(Actor::Human, "claims", "add", own)).unwrap();
    let text = "Ruiz\t3,50\nPaz\t007";
    let paste = Message::new(Actor::Human, "claims", "os.hand_over", json!({ "text": text }));
    desk.os.dispatch(paste).unwrap();
    desk.wait();
    let request = seen.lock().unwrap().requests[0].clone();
    assert!(request.just_did.is_empty() && request.input.unwrap().contains("Paz"));
    assert!(request.prompt.contains("nothing else"), "{}", request.prompt);
}

/// A list whose rows have buttons is no `Table`, and gives its rows all the same.
#[test]
fn a_row_with_buttons_goes_to_another_app() {
    const LENT: &str = r#"
app = { title = "Lent" }
function init() return { things = { { what = "Drill", who = "Marta" }, { what = "Tent", who = "Jon" } } } end
function update(m, msg) return m end
function view(m)
  local rows = {}
  for i, it in ipairs(m.things) do
    table.insert(rows, Row { gives = it, Text(it.what), Text("late", "badge"), Text("with " .. it.who), Button { id = "back:" .. i, label = "Back" } })
  end
  return Window { title = "Lent", Column(rows) }
end
"#;
    let mut desk = desk_with(&[], None);
    desk.start_app("lent", LENT);
    desk.open("todo");
    desk.carry(("lent", "os.row:1"), &[0], "todo");
    assert_eq!(desk.todo_list(), ["Tent, with Jon"]);
}

#[test]
fn without_an_agent_rows_that_do_not_fit_stay_where_they_are() {
    let mut desk = desk(&[]);
    desk.start_app("claims", CLAIMS);
    let row = GivenRow {
        line: "a".into(),
        values: serde_json::Map::from_iter([("x".into(), json!("a"))]),
    };
    let error = desk.hands_over("", &[row], "claims").unwrap_err().to_string();
    assert!(error.contains("needs an agent"), "{error}");
    assert_eq!(desk.model("claims")["rows"], json!([]));
}

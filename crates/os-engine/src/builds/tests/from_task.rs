//! An agent does something once, and the person makes an app from it.

use os_core::agent::{FsOp, Helper};
use os_core::{Actor, BuildState, Checks, Outcome, ToolCall};
use serde_json::{Value, json};

use super::agent::{check, desk, file, heard, reply, requests, write};
use super::*;
use crate::effects::test_shell;

/// Adds up the files that start with a month.
const APP: &str = r#"app = {
  title = "Invoices", icon = "calculator", remember = { "month" },
  capabilities = { "fs_read", "fs_write" },
}
function init() return { month = "nov", sum = 0, left = 0 } end
function update(m, msg)
  if msg.type == "month" then m.month = msg.value
  elseif msg.type == "add" then m.sum = 0 return m, { cmd.list_dir("in") }
  elseif msg.type == "dir_listed" then
    local reads = {}
    for _, entry in ipairs(msg.entries) do
      if entry.name:find(m.month, 1, true) == 1 then
        reads[#reads + 1] = cmd.read_file("in/" .. entry.name)
      end
    end
    m.left = #reads
    return m, reads
  elseif msg.type == "file_read" then
    m.sum, m.left = m.sum + tonumber(msg.content), m.left - 1
    if m.left == 0 then return m, { cmd.write_file("total.txt", "sum " .. math.tointeger(m.sum)) } end
  end
  return m
end
function view(m)
  return Window("Invoices", { Input("month", m.month), Button("add", "Add up"), Text("Sum " .. m.sum) })
end
"#;

const SAME: &str = r#"test("is the same as the task", function(app)
  app:send("add")
  app:same_as_task("total.txt")
end)
"#;

const REQUEST: &str = "Add up the invoices of November";

/// The answers for the task: two files are read, and one is written.
fn task() -> Vec<Vec<ToolCall>> {
    vec![
        vec![file(FsOp::Read, "in/nov-1.txt", "", ""), file(FsOp::Read, "in/nov-2.txt", "", "")],
        vec![write("total.txt", "sum 42\n")],
        vec![reply("It is 42.")],
    ]
}

/// A desk on which the task is done, and what the agent was asked.
fn after_the_task(
    answers: Vec<Vec<ToolCall>>,
) -> (TestDesk, std::sync::Arc<std::sync::Mutex<crate::harness::brains::Seen>>) {
    let (mut desk, seen) = desk(answers);
    std::fs::create_dir_all(desk.folder.path().join("home/in")).unwrap();
    for (path, text) in [("in/nov-1.txt", "40"), ("in/nov-2.txt", "2"), ("in/dec-1.txt", "9")] {
        desk.write(path, text);
    }
    desk.person("desktop", "os.ask", json!({ "prompt": REQUEST }));
    desk.wait_for_agent();
    (desk, seen)
}

impl TestDesk {
    fn last_task(&self) -> os_core::Run {
        self.os.agent_status().runs.pop().unwrap()
    }

    fn allow_everything(&mut self) {
        self.wait_for_agent();
        while let Some((id, ..)) = self.question() {
            self.person("desktop", "os.permit", json!({ "arg": id }));
            self.wait_for_agent();
        }
    }

    fn make_app(&mut self, run: &str, goal: &str) {
        self.person("desktop", "os.build", json!({ "run": run, "goal": goal }));
        self.wait_for_agent();
    }

    fn build_file(&self, build: &str, path: &str) -> Option<String> {
        self.os.builds.get(build).unwrap().files.get(path).cloned()
    }

    fn record(&self, build: &str) -> Value {
        serde_json::from_str(&self.build_file(build, "task/steps.json").unwrap()).unwrap()
    }
}

#[test]
fn a_finished_task_becomes_an_app_that_comes_to_the_same() {
    let answers = [
        task(),
        vec![
            vec![write("main.lua", APP), write("tests.lua", SAME), check()],
            vec![reply("Choose a month, and it adds up the invoices.")],
        ],
    ];
    let (mut desk, seen) = after_the_task(answers.concat());
    let run = desk.last_task();
    assert!(run.can_be_app() && run.build.is_none());
    // What happens later is no part of the task.
    desk.write("in/nov-1.txt", "1000");
    desk.make_app(&run.id, "the month");

    let build = desk.build("add-up-the-invoices");
    assert_eq!(build.state, BuildState::Ready, "{:?}", build.checks);
    let same_as_task = vec!["total.txt".to_string()];
    assert_eq!(build.checks, Some(Checks { passed: 1, problems: Vec::new(), same_as_task }));
    assert_eq!(build.from_run.as_ref(), Some(&run.id));
    assert!(build.goal.contains(REQUEST) && build.goal.contains("Different each time: the month"));
    let made = desk.os.agent_status().runs.into_iter().find(|it| it.id == run.id).unwrap();
    assert_eq!(made.build.as_deref(), Some("add-up-the-invoices"));

    let first = &requests(&seen)[3];
    assert_eq!(first.window_id, "build:add-up-the-invoices");
    let files = &first.state["files"];
    assert_eq!(files["samples/in/nov-1.txt"], "40", "as it was then");
    assert_eq!(files["samples/in/dec-1.txt"], Value::Null, "the task didn't look at it");
    assert_eq!(files["samples/total.txt"], Value::Null, "the task made it");
    assert_eq!(files["task/wrote/total.txt"], "sum 42\n");
    let record = desk.record("add-up-the-invoices");
    assert_eq!((&record["request"], &record["reply"]), (&json!(REQUEST), &json!("It is 42.")));
    let steps = record["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 3, "{steps:?}");
    assert_eq!(steps[0]["result"], "the text is in samples/in/nov-1.txt");

    // The second click of two makes nothing new.
    desk.make_app(&run.id, "");
    assert_eq!(desk.os.system_info().builds.len(), 1);
}

#[test]
fn an_app_that_comes_to_something_else_is_not_ready() {
    let wrong = APP.replace("local reads = {}", "local reads = {} m.sum = 1");
    let other = r#"test("another", function(app) app:same_as_task("gone.txt") end)"#;
    let tests = format!("{SAME}{other}");
    let answers =
        [task(), vec![vec![write("main.lua", &wrong), write("tests.lua", &tests), check()]]];
    let (mut desk, _) = after_the_task(answers.concat());
    let run = desk.last_task().id;
    desk.make_app(&run, "");
    let build = desk.build("add-up-the-invoices");
    assert!(matches!(build.state, BuildState::Stopped { .. }));
    let checks = build.checks.unwrap();
    assert_eq!(checks.same_as_task, Vec::<String>::new());
    let problems = checks.problems.join("\n");
    assert!(problems.contains(r#"Line 1 is "sum 43", and was "sum 42""#), "{problems}");
    assert!(problems.contains("the task wrote no `gone.txt`. It wrote total.txt"), "{problems}");
}

#[test]
fn the_agent_can_read_what_the_task_did_but_not_change_it() {
    let calls = [
        file(FsOp::Read, "task/steps.json", "", ""),
        write("task/wrote/total.txt", "sum 1"),
        file(FsOp::Edit, "task/wrote/total.txt", "42", "1"),
        file(FsOp::Delete, "task/steps.json", "", ""),
    ];
    let calls = calls.into_iter().map(|call| vec![call]).collect();
    let (mut desk, seen) = after_the_task([task(), calls].concat());
    let run = desk.last_task().id;
    desk.make_app(&run, "");
    let last = requests(&seen).pop().unwrap();
    let worked: Vec<bool> = (0..4).map(|index| heard(&last, index).0).collect();
    assert_eq!(worked, [true, false, false, false]);
    let build = "add-up-the-invoices";
    assert_eq!(desk.build_file(build, "task/wrote/total.txt").unwrap(), "sum 42\n");

    // It is still there after a restart.
    let again = super::super::Projects::open(desk.folder.path().join("builds"));
    assert_eq!(again.get(build).unwrap().files, desk.os.builds.get(build).unwrap().files);
    assert!(again.get(build).unwrap().build.from_run.is_some());
}

#[test]
fn files_are_as_they_were_before_the_task_also_after_a_command() {
    let change =
        ToolCall::RunCommand { command: test_shell::writes("new", "plan.txt"), network: false };
    let answers = vec![
        vec![file(FsOp::Read, "plan.txt", "", ""), change],
        vec![file(FsOp::Delete, "old.txt", "", ""), write("plan.txt", "newest")],
        vec![reply("Done")],
    ];
    let (mut desk, _) = desk(answers);
    desk.write("plan.txt", "first");
    desk.write("old.txt", "old");
    desk.person("desktop", "os.ask", json!({ "prompt": "tidy up" }));
    desk.allow_everything();
    let run = desk.last_task();
    assert_eq!(run.outcome, Outcome::Done);
    desk.make_app(&run.id, "");
    let text = |path: &str| desk.build_file("tidy-up", path);
    assert_eq!(text("samples/plan.txt").as_deref(), Some("first"));
    assert_eq!(text("samples/old.txt").as_deref(), Some("old"));
    assert_eq!(text("task/wrote/plan.txt").as_deref(), Some("newest"));
    assert_eq!(text("task/wrote/old.txt"), None);
}

#[test]
fn helpers_are_in_the_record_and_private_files_are_not() {
    let helper =
        |name: &str, goal: &str| Helper { name: name.into(), goal: goal.into(), window_id: None };
    let answers = vec![
        vec![file(FsOp::Read, ".env", "", "")],
        vec![ToolCall::StartAgents { agents: vec![helper("Sums", "add them up")] }],
        vec![write("sum.txt", "3"), reply("It is 3")],
        vec![reply("Done")],
    ];
    let (mut desk, _) = desk(answers);
    desk.write(".env", "KEY=secret-word");
    desk.person("desktop", "os.ask", json!({ "prompt": "add up" }));
    desk.allow_everything();
    let status = desk.os.agent_status();
    let run = status.runs.iter().find(|run| run.parent.is_none()).unwrap();
    assert!(run.can_be_app(), "{run:?}");
    desk.make_app(&run.id, "");
    let record = desk.record("add-up");
    assert_eq!(record["helpers"][0]["name"], "Sums");
    assert_eq!(record["helpers"][0]["steps"][0]["call"]["path"], "sum.txt");
    assert_eq!(record["files_not_copied"], json!([".env"]));
    let files = format!("{:?}", desk.os.builds.get("add-up").unwrap().files);
    assert!(!files.contains("secret-word"), "{files}");
}

#[test]
fn only_the_person_makes_an_app_and_only_from_finished_work() {
    let (mut desk, _) = after_the_task([task(), vec![vec![reply("42")]]].concat());
    let run = desk.last_task().id;
    let order = json!({ "run": run });
    for actor in [Actor::Remote("ana".into()), crate::harness::agent()] {
        assert!(desk.send(actor, "desktop", "os.build", order.clone()).is_err());
    }
    desk.person("desktop", "os.ask", json!({ "prompt": "How much was it?" }));
    desk.wait_for_agent();
    let answer = desk.last_task();
    assert!(!answer.can_be_app());
    for run in [answer.id.as_str(), "task-0"] {
        let error = desk.send(Actor::Human, "desktop", "os.build", json!({ "run": run }));
        assert!(error.unwrap_err().to_string().contains("no finished task"));
    }
    assert_eq!(desk.os.system_info().builds.len(), 0);
}

use std::time::Duration;

use os_core::{Command, Source};
use serde_json::{Value, json};

use crate::harness::agent;
use crate::runtime::test_app::TestDesk;

fn compute(files: &[&str], input: Value) -> Command {
    Command::Compute { files: files.iter().map(|it| it.to_string()).collect(), input }
}

fn desk() -> TestDesk {
    let mut desk = TestDesk::new();
    desk.write("may.csv", "1");
    desk.write("june.csv", "2");
    desk.write(".env", "KEY=1");
    desk.open("one");
    desk
}

impl TestDesk {
    /// What a window hears when all is done.
    fn computed(&mut self, window_id: &str, command: Command) -> (String, Value) {
        self.run(window_id, command);
        self.finish_work();
        self.result(window_id)
    }

    fn finish_work(&mut self) {
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }
}

#[test]
fn a_program_gets_the_files_that_it_named_and_answers_later() {
    let mut desk = desk();
    let heard = desk.computed("one", compute(&["may.csv", "june.csv"], json!(null)));
    let answer = json!({ "answer": [["may.csv", "1"], ["june.csv", "2"]] });
    assert_eq!(heard, ("computed".into(), answer));
    let is_logged = desk.os.events().any(|event| event.message.msg_type == "computed");
    assert!(!is_logged, "it can be long, and the app can ask again");
}

#[test]
fn it_needs_the_right_to_read_and_stays_in_the_workspace() {
    let mut desk = desk();
    for path in ["gone.csv", "../may.csv", "/etc/passwd", "."] {
        let (name, payload) = desk.computed("one", compute(&["may.csv", path], json!(null)));
        assert_eq!(
            (name.as_str(), &payload["cmd"]),
            ("effect_failed", &json!("compute")),
            "{path}"
        );
    }
    desk.open("weak");
    let (name, payload) = desk.computed("weak", compute(&["may.csv"], json!(null)));
    assert!(name == "effect_failed" && payload.to_string().contains("fs_read"), "{payload}");
    let (name, _) = desk.computed("weak", compute(&[], json!(null)));
    assert_eq!(name, "computed", "without files there is nothing to allow");
    // Its app is no program.
    desk.open("two");
    assert_eq!(desk.computed("two", compute(&[], json!(null))).0, "effect_failed");
}

#[test]
fn a_private_file_asks_when_the_person_did_not_want_it() {
    let mut desk = desk();
    let run = json!({ "commands": [compute(&["may.csv", ".env"], json!(null))] });
    desk.send(agent(), "one", "run", run).unwrap();
    let (id, _, action) = desk.question().expect("a question");
    assert!(action.contains("read may.csv, .env"), "{action}");
    assert_eq!(desk.model("one")["result"], json!(null));
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    desk.finish_work();
    assert_eq!(desk.result("one").0, "computed");
}

#[test]
fn what_is_foreign_in_a_file_is_foreign_in_the_window() {
    let mut desk = desk();
    let source = Source::Page { site: "a.example".into() };
    desk.os.mark_files(["june.csv"], std::slice::from_ref(&source));
    desk.computed("one", compute(&["may.csv"], json!(null)));
    assert_eq!(desk.os.foreign_in("one"), []);
    desk.computed("one", compute(&["may.csv", "june.csv"], json!(null)));
    assert_eq!(desk.os.foreign_in("one"), [source]);
}

#[test]
fn only_the_newest_work_of_a_window_has_an_answer() {
    let mut desk = desk();
    desk.run("one", compute(&["may.csv"], json!("wait")));
    desk.open("weak");
    // Another window is another matter.
    assert_eq!(desk.computed_beside("weak"), "computed");
    let heard = desk.computed("one", compute(&["june.csv"], json!(null)));
    assert_eq!(heard.1["answer"], json!([["june.csv", "2"]]));

    desk.run("one", compute(&[], json!("wait")));
    desk.person("one", "os.close", json!({}));
    desk.finish_work();
}

impl TestDesk {
    /// Lets a window compute while others are still at work.
    fn computed_beside(&mut self, window_id: &str) -> String {
        self.run(window_id, compute(&[], json!(null)));
        let is_done = |desk: &mut TestDesk| desk.result(window_id).0 == "computed";
        for _ in 0..200 {
            if is_done(self) {
                break;
            }
            self.os.run_until_idle(Duration::from_millis(50));
        }
        self.result(window_id).0
    }
}

#[test]
fn in_a_workspace_a_program_knows_only_the_names_there() {
    let mut desk = desk();
    desk.person("desktop", "os.new_space", json!({ "name": "Trip" }));
    desk.write("Workspaces/Trip/costs.csv", "3");
    desk.open("one");
    let window = desk.os.system_info().windows.last().unwrap().id.clone();
    let heard = desk.computed(&window, compute(&["costs.csv"], json!(null)));
    assert_eq!(heard.1["answer"], json!([["costs.csv", "3"]]), "{heard:?}");
    let (name, _) = desk.computed(&window, compute(&["may.csv"], json!(null)));
    assert_eq!(name, "effect_failed");
}

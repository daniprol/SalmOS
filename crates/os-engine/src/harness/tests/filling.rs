//! Filling the rest of a column: the person drags the corner or presses Ctrl+E, and a model gets one question.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::{
    Actor, Cells, DiffKind, FilledRow, InMemoryEventStore, MarkKind, Outcome, Quick, Run, ToolCall,
    UiNode,
};
use serde_json::{Value, json};

use crate::harness::MockBrain;
use crate::harness::brains::Seen;
use crate::runtime::test_app::TestDesk;

const BANK: &str =
    "Text,Group\nREPSOL,Vehicle\nSALTOKI,Stock\nBAR PEPE,Food\nCEPSA,\nMAKRO,\nREXEL,\n";

fn cells(rows: &[(usize, &str, &str)]) -> Cells {
    let row = |(row, text, unsure): &(usize, &str, &str)| FilledRow {
        row: *row,
        text: vec![text.to_string()],
        unsure: unsure.to_string(),
    };
    Cells { cells: rows.iter().map(row).collect(), ..Cells::default() }
}

fn groups() -> Cells {
    cells(&[(5, "Vehicle", ""), (6, "Food", "Makro sells food and tools"), (7, "Stock", "")])
}

fn desk(brain: Option<MockBrain>) -> (TestDesk, Arc<Mutex<Seen>>) {
    let seen = brain.as_ref().map(MockBrain::seen).unwrap_or_default();
    let store = Box::new(InMemoryEventStore::default());
    let mut desk = TestDesk::with_brain(store, brain.map(|brain| Box::new(brain) as _));
    desk.write("bank.csv", BANK);
    desk.open("one");
    desk.person("one", "show", json!({ "path": "bank.csv" }));
    (desk, seen)
}

fn fills(desk: &mut TestDesk, payload: Value) {
    let mut payload = payload;
    payload["id"] = json!("doc");
    desk.person("one", "os.fill", payload);
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
}

fn drags(desk: &mut TestDesk) {
    fills(desk, json!({ "at": "B2:B7", "from": "B2:B4" }));
}

fn says(desk: &mut TestDesk, answer: &str) {
    let (id, ..) = desk.question().expect("a question");
    desk.person("desktop", answer, json!({ "arg": id }));
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
}

fn run_now(desk: &TestDesk) -> Run {
    desk.os.agent_status().runs.pop().unwrap()
}

/// The file as it is on the screen, because typing is saved a moment later.
fn table(desk: &mut TestDesk) -> String {
    let Some(UiNode::Document { seen: Some(seen), .. }) = desk.window("one").find("doc").cloned()
    else {
        panic!("no table")
    };
    seen.lines.iter().map(|line| line.text.clone()).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_corner_fills_groups_with_one_question_and_one_step_of_undo() {
    let (mut desk, seen) = desk(Some(MockBrain::new(vec![]).with_cells(groups())));
    drags(&mut desk);
    let (about, state) = seen.lock().unwrap().wishes[0].clone();
    assert_eq!(about, Quick::Fill);
    assert_eq!(state["rest"], json!([[5, ["CEPSA", ""]], [6, ["MAKRO", ""]], [7, ["REXEL", ""]]]));

    let desktop = desk.os.desktop();
    let Some(UiNode::Permission { diff, .. }) = desktop.questions.first() else { panic!() };
    let new = diff.iter().filter(|it| it.kind == DiffKind::Added).map(|it| &*it.text);
    assert_eq!(new.collect::<Vec<_>>(), ["CEPSA,Vehicle", "MAKRO,Food", "REXEL,Stock"]);
    says(&mut desk, "os.permit");
    let done = BANK.replace("CEPSA,", "CEPSA,Vehicle").replace("MAKRO,", "MAKRO,Food");
    let done = done.replace("REXEL,", "REXEL,Stock");
    assert_eq!(desk.read("bank.csv").unwrap(), done);

    let run = run_now(&desk);
    assert_eq!(
        (run.outcome, run.request.as_str()),
        (Outcome::Done, "Fill B2:B7 like the examples")
    );
    assert!(run.reply.starts_with("Filled 3 rows like your examples."), "{}", run.reply);
    assert!(run.reply.ends_with("- 6: Food. Makro sells food and tools"), "{}", run.reply);
    assert!(seen.lock().unwrap().requests.is_empty(), "the usual agent has nothing to do");

    let marks = desk.os.desktop().marks.remove("one").unwrap().marks;
    let told: Vec<_> = marks.iter().map(|it| (it.place.part, it.doubt.is_some())).collect();
    assert_eq!(told, [(Some((1, 2)), false), (Some((1, 2)), true), (Some((1, 2)), false)]);
    assert!(marks.iter().all(|it| it.kind == MarkKind::New), "{marks:?}");

    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.read("bank.csv").unwrap(), BANK);
}

#[test]
fn the_cells_can_be_copied_instead() {
    let (mut desk, _) = desk(Some(MockBrain::new(vec![]).with_cells(groups())));
    drags(&mut desk);
    says(&mut desk, "os.permit");
    let run = run_now(&desk);
    let mut fill = json!(run.fill.unwrap());
    (fill["copy"], fill["instead_of"]) = (true.into(), run.id.into());
    fills(&mut desk, fill);
    let copied = "CEPSA,Vehicle\nMAKRO,Stock\nREXEL,Food";
    assert!(table(&mut desk).contains(copied), "{}", table(&mut desk));
}

#[test]
fn without_an_agent_the_corner_copies_and_ctrl_e_says_why_not() {
    let (mut desk, _) = desk(None);
    let error = desk.send(Actor::Human, "one", "os.fill", json!({ "id": "doc", "at": "B5" }));
    assert!(format!("{error:?}").contains("only the agent"), "{error:?}");
    drags(&mut desk);
    assert!(table(&mut desk).contains("CEPSA,Vehicle\nMAKRO,Stock\nREXEL,Food"));
}

#[test]
fn rows_without_an_answer_stay_empty() {
    let answer = cells(&[(5, "Vehicle", ""), (6, "", "it could be food or tools")]);
    let again = cells(&[(6, "", "still unclear"), (7, "Stock", "")]);
    let brain = MockBrain::new(vec![]).with_cells(answer).with_cells(again);
    let (mut desk, _) = desk(Some(brain));
    fills(&mut desk, json!({ "at": "B5" }));
    says(&mut desk, "os.permit");
    assert!(table(&mut desk).contains("CEPSA,Vehicle\nMAKRO,\nREXEL,"));
    let reply = run_now(&desk).reply;
    assert!(reply.starts_with("Filled 1 row like your examples. 2 rows stay empty."), "{reply}");
    assert!(reply.ends_with("- 6: it could be food or tools"), "{reply}");
    let marks = desk.os.desktop().marks.remove("one").unwrap().marks;
    assert!(marks.iter().any(|it| it.doubt.is_some()), "the row that stays empty: {marks:?}");

    // Asked again, it has one note and not two. After Undo, nothing is left of it.
    fills(&mut desk, json!({ "at": "B7" }));
    says(&mut desk, "os.permit");
    let doubts = |desk: &mut TestDesk| {
        let marks = desk.os.desktop().marks.remove("one").unwrap_or_default().marks;
        marks.iter().filter(|it| it.doubt.is_some()).count()
    };
    assert_eq!(doubts(&mut desk), 1);
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(doubts(&mut desk), 0);
}

#[test]
fn a_guest_never_asks_the_agent() {
    let (mut desk, seen) = desk(Some(MockBrain::new(vec![]).with_cells(groups())));
    let guest = Actor::Remote("ana".into());
    let at = json!({ "id": "doc", "at": "B5" });
    assert!(desk.send(guest.clone(), "one", "os.fill", at).is_err());
    let drag = json!({ "id": "doc", "at": "B2:B7", "from": "B2:B4" });
    desk.send(guest, "one", "os.fill", drag.clone()).unwrap();
    assert!(desk.send(Actor::Agent("x".into()), "one", "os.fill", drag).is_err());
    assert!(seen.lock().unwrap().wishes.is_empty() && desk.os.agent_status().runs.is_empty());
}

#[test]
fn a_row_that_changed_meanwhile_stays_as_it_is() {
    let (mut desk, _) = desk(Some(MockBrain::new(vec![]).with_cells(groups())));
    desk.person("one", "os.fill", json!({ "id": "doc", "at": "B5" }));
    let version = desk.result("one").1["version"].clone();
    let step = json!({ "step": "lines", "at": 4, "old": [{ "text": "CEPSA," }], "new": [{ "text": "CEPSA,Mine" }] });
    desk.person("one", "os.edit", json!({ "id": "doc", "version": version, "steps": [step] }));
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    says(&mut desk, "os.permit");
    assert!(table(&mut desk).contains("CEPSA,Mine\nMAKRO,Food\nREXEL,Stock"));
    assert!(run_now(&desk).reply.contains("1 row has changed"), "{}", run_now(&desk).reply);
}

#[test]
fn the_usual_agent_goes_on_when_the_answer_is_no_use() {
    let done = || vec![ToolCall::Reply { text: "Done.".into() }];
    let cant = Cells { cant: "it is on a web page".into(), ..Cells::default() };
    let formula = cells(&[(5, "=WEBSERVICE(A5)", "")]);
    let elsewhere = cells(&[(2, "Mine", "")]);
    let twice = cells(&[(5, "a", ""), (5, "b", "")]);
    let answers = [cant, formula, elsewhere, twice];
    let brain = MockBrain::new(answers.iter().map(|_| done()).collect());
    let brain = answers.iter().cloned().fold(brain, MockBrain::with_cells);
    let (mut desk, seen) = desk(Some(brain));
    for time in 1..=answers.len() {
        fills(&mut desk, json!({ "at": "B5" }));
        assert_eq!((run_now(&desk).reply.as_str(), desk.question()), ("Done.", None));
        assert_eq!(seen.lock().unwrap().requests.len(), time);
    }
    assert_eq!(desk.read("bank.csv").unwrap(), BANK);
}

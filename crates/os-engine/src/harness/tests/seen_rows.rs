//! An agent changes a table while the person puts rows into it.

use super::seen::{gated, read, results};
use super::together::{busy_desk, reply};
use super::*;

#[test]
fn an_agent_never_writes_into_a_row_that_has_moved() {
    let put = |at: &str, text: &str| {
        let table = json!([{ "change": "put", "at": at, "text": text }]);
        let command = json!({ "cmd": "edit_document", "path": "a.csv", "table": table });
        send("one", "run", json!({ "commands": [command] }))
    };
    let steps = vec![
        vec![put("B2", "2"), put("B4", "4")],
        vec![read("a.csv")],
        vec![put("B5", "4"), reply("Done.")],
    ];
    let first = gated(vec![read("a.csv")], steps);
    let (mut desk, seen) = busy_desk(vec![("first", first)]);
    desk.write("a.csv", "day,sum\nMon,\nTue,\nWed,\n");
    desk.person("one", "show", json!({ "path": "a.csv" }));
    desk.ask("pad", "first");
    desk.wait();
    let insert =
        json!([{ "change": "insert", "at": "3" }, { "change": "put", "at": "A3", "text": "new" }]);
    let command = json!({ "cmd": "edit_document", "path": "a.csv", "table": insert });
    desk.person("one", "run", json!({ "commands": [command] }));
    desk.permit("first");
    desk.permit("first");
    // What it wanted to put into the row of Wed would now be in the one of Tue.
    desk.permit("first");
    let failed: Vec<_> = results(&seen, "first").into_iter().filter(|result| !result.ok).collect();
    assert!(
        failed.len() == 1 && failed[0].output.to_string().contains("Read it again"),
        "{failed:?}"
    );
    assert_eq!(desk.read("a.csv").unwrap(), "day,sum\nMon,2\nnew,\nTue,\nWed,4\n");
}

#[test]
fn an_agent_never_edits_the_text_of_a_table_whose_rows_have_moved() {
    let edit = |old: &str, content: &str| ToolCall::FsOps {
        op: FsOp::Edit,
        path: "a.csv".into(),
        content: content.into(),
        old: old.into(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let steps = vec![vec![edit("Mon,2", "Mon,2,=B2"), edit("Tue,3", "Tue,3,=B3"), reply("Done.")]];
    let first = gated(vec![read("a.csv")], steps);
    let (mut desk, seen) = busy_desk(vec![("first", first)]);
    desk.write("a.csv", "day,sum\nMon,2\nTue,3\n");
    desk.person("one", "show", json!({ "path": "a.csv" }));
    desk.ask("pad", "first");
    desk.wait();
    let insert =
        json!([{ "change": "insert", "at": "3" }, { "change": "put", "at": "A3", "text": "new" }]);
    let command = json!({ "cmd": "edit_document", "path": "a.csv", "table": insert });
    desk.person("one", "run", json!({ "commands": [command] }));
    // The row of Mon is still the second one. The row of Tue isn't the third any more.
    desk.permit("first");
    desk.permit("first");
    let failed: Vec<_> = results(&seen, "first").into_iter().filter(|result| !result.ok).collect();
    assert!(
        !failed.is_empty() && failed[0].output.to_string().contains("Read it again"),
        "{failed:?}"
    );
    assert_eq!(desk.read("a.csv").unwrap(), "day,sum\nMon,2,=B2\nnew,\nTue,3\n");
}

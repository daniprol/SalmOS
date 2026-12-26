use os_core::{Actor, AppState};
use serde_json::json;

use super::*;

/// Each line as a sign, its number and the text.
fn shown(lines: &[DiffLine]) -> Vec<String> {
    let sign = |line: &DiffLine| match line.kind {
        DiffKind::Same => "=",
        DiffKind::Added => "+",
        DiffKind::Removed => "-",
        DiffKind::Skipped => "…",
        DiffKind::File => "#",
    };
    let number = |line: &DiffLine| line.number.map(|it| it.to_string()).unwrap_or_default();
    lines.iter().map(|line| format!("{}{} {}", sign(line), number(line), line.text)).collect()
}

fn change(kind: ChangeKind) -> Change {
    let label = "Notes: save".into();
    Change {
        seq: 1,
        at_ms: 1,
        actor: Actor::Human,
        window_id: "notes".into(),
        label,
        why: None,
        run: None,
        kind,
    }
}

fn written(path: &str, before: Option<&str>, after: &str) -> Change {
    change(ChangeKind::FileWritten {
        path: path.into(),
        before: before.map(String::from),
        after: after.into(),
        made_folder: None,
    })
}

#[test]
fn only_what_differs_is_shown_with_a_few_lines_around_it() {
    let old: Vec<String> = (1..=20).map(|number| format!("line {number}")).collect();
    let mut new = old.clone();
    new[9] = "line ten".into();
    new.push("the end".into());
    let expected = [
        "… 6 unchanged lines",
        "=7 line 7",
        "=8 line 8",
        "=9 line 9",
        "-10 line 10",
        "+10 line ten",
        "=11 line 11",
        "=12 line 12",
        "=13 line 13",
        "… 4 unchanged lines",
        "=18 line 18",
        "=19 line 19",
        "=20 line 20",
        "+21 the end",
    ];
    assert_eq!(shown(&compare(&old.join("\n"), &new.join("\n"))), expected);
    let back = shown(&compare(&new.join("\n"), &old.join("\n")));
    assert_eq!(back.last().unwrap(), "-21 the end");
}

#[test]
fn a_change_that_no_line_shows_is_still_told() {
    assert_eq!(compare("a\n", "a\n"), []);
    assert_eq!(shown(&compare("", "a\nb")), ["+1 a", "+2 b"]);
    assert_eq!(shown(&compare("a", "")), ["-1 a"]);
    for (before, after) in [("a", "a\n"), ("a\nb", "a\r\nb")] {
        assert_eq!(shown(&compare(before, after)), ["… Only the ends of the lines are different"]);
    }
}

#[test]
fn too_much_to_read_is_cut_openly() {
    let lines = shorten(compare("", &format!("{}\n{}", "ä".repeat(503), "b\n".repeat(1200))));
    assert_eq!(lines.len(), MAX_LINES + 1);
    assert!(lines[0].text.ends_with("ä… (3 more letters)"));
    assert_eq!(lines[MAX_LINES].text, "201 more lines are not shown");
}

#[test]
fn a_part_of_the_history_is_compared_from_its_beginning_to_its_end() {
    let folder = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(&folder.path().join("home")).unwrap();
    let state = |body: &str, patches: &[&str]| AppState {
        model: json!({ "body": body, "tags": ["x", { "n": 1 }], "open": null }),
        patches: patches.iter().map(|patch| patch.to_string()).collect(),
    };
    let app = |before, after| change(ChangeKind::App { before, after });
    let changes = [
        written("a.txt", Some("one"), "two"),
        app(state("hi", &[]), state("hi\nyou", &["x = 1"])),
        written("a.txt", Some("two"), "three"),
        written("same.txt", Some("same"), "other"),
        written("same.txt", Some("other"), "same"),
        change(ChangeKind::FileTrashed { path: "b".into(), trash_path: "c".into() }),
    ];
    let expected = [
        "# a.txt",
        "-1 one",
        "+1 three",
        "# Notes, code",
        "+1 x = 1",
        "# Notes, data",
        "-1 body: hi",
        "+1 body:",
        "+2   hi",
        "+3   you",
        "=4 open: null",
        "=5 tags:",
        "=6   - x",
        "… 2 unchanged lines",
    ];
    assert_eq!(shown(&compare_changes(&changes, &workspace)), expected);
    assert_eq!(compare_changes(&changes[5..], &workspace), []);
}

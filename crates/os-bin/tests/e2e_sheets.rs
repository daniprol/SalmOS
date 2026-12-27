//! A person makes an Excel file in the real program, and finds it as they left it after a new start. Another
//! `salmos` program reads, calculates and writes it.

use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

/// Runs commands that must all work, and returns what they printed.
fn run(folder: &TempDir, commands: &[&str]) -> String {
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps");
    let mut program = Command::new(env!("CARGO_BIN_EXE_salmos"));
    program.current_dir(folder.path()).arg("--headless").arg("--apps").arg(apps);
    program.arg("--keys").arg(folder.path().join("keys.json"));
    commands.iter().for_each(|command| {
        program.args(["--run", command]);
    });
    let output = program.output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{text}{}", String::from_utf8_lossy(&output.stderr));
    text
}

#[test]
fn an_excel_file_is_made_changed_and_opened_again() {
    let folder = tempfile::tempdir().unwrap();
    let changes = r##"send sheets change {"changes":[
        {"change":"put","at":"A1","text":"Prices"},{"change":"merge","at":"A1:B1"},
        {"change":"put","at":"A2","text":"Tea\t3\nCake\t4.5"},{"change":"put","at":"B4","text":"=SUM(B2:B3)"},
        {"change":"look","at":"A1","look":"bold"},{"change":"look","at":"B4","look":{"format":"0.00"}},
        {"change":"look","at":"A4","look":{"ground":"#fff2b3"}},{"change":"width","at":"A","letters":24}]}"##;
    let first = run(
        &folder,
        &[
            "open sheets",
            "wait",
            "click sheets new",
            "submit sheets name:1 prices",
            "wait",
            &changes.replace('\n', " "),
            "wait",
            // The fifth one makes a sheet.
            "pick sheets insert 4",
            r#"send sheets change {"changes":[{"change":"put","at":"A1","text":"=Sheet1!B4*2"}]}"#,
            "click sheets rename_sheet",
            "submit sheets sheet_name:2 Twice",
            "wait",
            "pick sheets sheets 0",
            r#"send sheets change {"changes":[{"change":"insert","at":"3:3"}]}"#,
            "wait",
            "json",
        ],
    );
    assert!(first.contains("\"7.50\""), "{first}");

    let second = run(
        &folder,
        &[
            "wait",
            "send sheets show_sheet {\"name\":\"Twice\"}",
            "wait",
            "assert =Sheet1!B5*2",
            "json",
        ],
    );
    assert!(second.contains("\"text\": \"15\""), "{second}");
    let third = run(&folder, &["wait", "pick sheets sheets 0", "wait", "json"]);
    for part in ["\"bold\"", "#fff2b3", "\"merged\": 1", "\"width\": 24", "\"7.50\"", "\"Saved\""] {
        assert!(third.contains(part), "{part} is missing in {third}");
    }
}

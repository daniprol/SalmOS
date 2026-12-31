//! A person makes a Word file in the real program, and finds it as they left it after a new start. Another
//! `salmos` program reads and writes it.

use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

const PICTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/images/water.png");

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
fn a_word_file_is_made_written_and_opened_again() {
    let folder = tempfile::tempdir().unwrap();
    let mut keys = vec!["open write", "wait", "click write new_word_file", "wait"];
    keys.extend(["mouse-click write text", "key ctrl+1", "write Our trip", "key enter"]);
    keys.extend(["write We leave on", "key space", "key ctrl+b", "write Friday", "key ctrl+b"]);
    keys.extend(["key space", "write early.", "key enter", "click write line:6", "write Tent"]);
    keys.extend(["key enter", "key tab", "write Poles", "key enter", "key enter", "write Food"]);
    keys.extend(["key enter", "key enter", "click write table", "click write columns:2", "wait"]);
    keys.extend(["write What", "key tab", "write Price", "key tab", "write Camping", "key tab"]);
    keys.extend(["write 84", "key tab", "key tab", "key tab", "write Food", "key tab"]);
    keys.extend(["write 120", "key down", "click write side:end", "write Signed", "wait"]);
    keys.extend(["click write make_pdf", "wait", "assert Untitled.pdf"]);
    run(&folder, &keys);

    let again = run(&folder, &["wait", "assert Our trip", "json"]);
    let has = |part: &str| assert!(again.contains(part), "{part} is missing in {again}");
    has(r#""text": "We leave on Friday early.""#);
    has(r#""numbers""#);
    for number in [r#""1.""#, r#""a.""#, r#""2.""#] {
        has(number);
    }
    has(r#""text": "What\u001fPrice""#);
    has(r#""text": "Food\u001f120""#);
    has(r#""align": "end""#);
    let text = run(&folder, &["wait", "tree"]);
    assert!(text.contains("Camping | 84"), "{text}");
}

#[test]
fn pictures_that_are_dropped_go_into_the_text_without_a_question() {
    let folder = tempfile::tempdir().unwrap();
    let outer = folder.path().join("outer");
    std::fs::create_dir(&outer).unwrap();
    for name in ["sea.png", "sun.png"] {
        std::fs::copy(PICTURE, outer.join(name)).unwrap();
    }
    let keys = ["open write", "wait", "click write new_word_file", "wait"];
    let held = run(&folder, &[&keys[..], &["hold-files outer/sea.png to write"]].concat());
    assert!(held.contains("Put it into the text\nsea.png · Untitled"), "{held}");

    let drop = ["wait", "drop outer/sea.png, outer/sun.png to write", "wait", "tree"];
    let text = run(&folder, &drop);
    assert!(text.contains("[picture 1][picture 2]"), "{text}");
    assert!(!text.contains("question"), "{text}");
    // Nothing of a text file goes into a document, so that opens in its own app.
    std::fs::write(outer.join("letter.txt"), "Dear Ana").unwrap();
    let text = run(&folder, &["wait", "drop outer/letter.txt to write", "wait", "tree"]);
    assert!(text.contains("Dear Ana") && text.contains("window #notes"), "{text}");
}

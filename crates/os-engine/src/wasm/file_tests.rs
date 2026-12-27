//! What a program can do with files, and how it is stopped. It is written by hand, as in [`super::tests`].

use std::fs::File;
use std::io::Write;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use super::program::{Limits, Program};

/// A program with what it needs to open a file. `$open` opens the one whose name is at 100, and ends the
/// program with the number of the problem when there is one. `$say` writes from 200.
fn program(name: &str, how: i32, body: &str) -> Program {
    let code = format!(
        r#"(module
          (import "wasi_snapshot_preview1" "path_open"
            (func $path_open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
          (import "wasi_snapshot_preview1" "fd_pread"
            (func $pread (param i32 i32 i32 i64 i32) (result i32)))
          (import "wasi_snapshot_preview1" "fd_read"
            (func $read (param i32 i32 i32 i32) (result i32)))
          (import "wasi_snapshot_preview1" "fd_seek"
            (func $seek (param i32 i64 i32 i32) (result i32)))
          (import "wasi_snapshot_preview1" "fd_write"
            (func $write (param i32 i32 i32 i32) (result i32)))
          (import "wasi_snapshot_preview1" "fd_close" (func $close (param i32) (result i32)))
          (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
          (memory (export "memory") 1)
          (data (i32.const 0) "\c8\00\00\00\04\00\00\00")
          (data (i32.const 100) "{name}")
          (func $check (param $problem i32)
            (if (local.get $problem) (then (call $exit (local.get $problem)))))
          (func $open (result i32)
            (call $check (call $path_open (i32.const 3) (i32.const 0) (i32.const 100)
              (i32.const {length}) (i32.const {how}) (i64.const 0) (i64.const 0) (i32.const 0)
              (i32.const 8)))
            (i32.load (i32.const 8)))
          (func $say (call $check
            (call $write (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 16))))
          (func (export "_start") (local $file i32) {body}))"#,
        length = name.len()
    );
    Program::new(&wat::parse_str(code).unwrap()).unwrap()
}

/// Runs it with a file `sales/may.csv` that has the letters from a to h.
fn run(program: &Program) -> Result<String, String> {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(b"abcdefgh").unwrap();
    let files = vec![("sales/may.csv".to_string(), file)];
    let output = program.run_within(Limits::COMPUTE, Vec::new(), files, &AtomicBool::new(false));
    output.map(|it| String::from_utf8(it).unwrap()).map_err(|error| error.to_string())
}

/// Reads four letters from the second on, and then with the usual reading the first four and, after a
/// step back, from the third on.
const PARTS: &str = "(local.set $file (call $open))
    (call $check (call $pread (local.get $file) (i32.const 0) (i32.const 1) (i64.const 1) (i32.const 16)))
    (call $say)
    (call $check (call $read (local.get $file) (i32.const 0) (i32.const 1) (i32.const 16)))
    (call $say)
    (call $check (call $seek (local.get $file) (i64.const -2) (i32.const 1) (i32.const 24)))
    (call $check (call $read (local.get $file) (i32.const 0) (i32.const 1) (i32.const 16)))
    (call $say)
    (call $check (call $seek (local.get $file) (i64.const -4) (i32.const 2) (i32.const 24)))
    (call $check (call $read (local.get $file) (i32.const 0) (i32.const 1) (i32.const 16)))
    (call $say)
    (call $check (call $close (local.get $file)))";

#[test]
fn a_program_reads_any_part_of_its_file() {
    assert_eq!(run(&program("sales/may.csv", 0, PARTS)).unwrap(), "bcdeabcdcdefefgh");
    assert_eq!(run(&program("./sales/may.csv", 0, PARTS)).unwrap(), "bcdeabcdcdefefgh");
}

#[test]
fn it_reaches_no_other_file_and_changes_none() {
    let open = "(drop (call $open))";
    for (name, how, problem) in [
        ("sales/june.csv", 0, "44"),
        ("sales", 0, "44"),
        ("../sales/may.csv", 0, "44"),
        ("/etc/passwd", 0, "44"),
        ("sales/may.csv", 1, "69"),
        ("sales/may.csv", 8, "69"),
    ] {
        let error = run(&program(name, how, open)).unwrap_err();
        assert!(error.contains(problem), "{name}: {error}");
    }
    // The number of the file after it was closed, and one that never was.
    for number in ["(local.get $file)", "(i32.const 77)", "(i32.const -1)"] {
        let body = format!(
            "(local.set $file (call $open)) (call $check (call $close (local.get $file)))
             (call $check (call $read {number} (i32.const 0) (i32.const 1) (i32.const 16)))"
        );
        assert!(run(&program("sales/may.csv", 0, &body)).unwrap_err().contains('8'), "{number}");
    }
    let write = "(local.set $file (call $open))
        (call $check (call $write (local.get $file) (i32.const 0) (i32.const 1) (i32.const 16)))";
    assert!(run(&program("sales/may.csv", 0, write)).unwrap_err().contains('8'));
}

#[test]
fn an_ordinary_call_has_no_files() {
    let error = program("sales/may.csv", 0, "(drop (call $open))").run(Vec::new()).unwrap_err();
    assert!(error.to_string().contains('8'), "{error}");
}

#[test]
fn a_program_may_go_on_for_longer_but_not_for_ever() {
    let endless = program("a", 0, "(loop (br 0))");
    let is_over = AtomicBool::new(true);
    let short = Limits { time: Duration::from_millis(1), ..Limits::COMPUTE };
    for (limits, is_over) in [(Limits::COMPUTE, is_over), (short, AtomicBool::new(false))] {
        let stopped = endless.run_within(limits, Vec::new(), Vec::new(), &is_over).unwrap_err();
        assert!(stopped.to_string().contains("took too long"), "{stopped}");
    }

    // A loop with more steps than a call may have.
    let long = "(local.set $file (i32.const 300000000))
        (loop (local.set $file (i32.sub (local.get $file) (i32.const 1)))
          (br_if 0 (local.get $file)))
        (call $say)";
    let long = program("a", 0, long);
    assert!(long.run(Vec::new()).unwrap_err().to_string().contains("took too long"));
}

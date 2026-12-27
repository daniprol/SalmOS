//! Excel files as documents. A file can come from anywhere, and formulas can take minutes, so a second `salmos`
//! program reads and writes them, see [`apart`].

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use os_core::{FileFormat, FileLines, Language, Line, OsError, language, tr};
use os_xlsx::Calculator;

use super::{reading, writing};
use crate::apart;

/// The first argument of the program for Excel files. The second one says what to do, and the third one is the
/// language of its errors.
pub const BOOKS: &str = "book";
const ENDINGS: &[&str] = &["xlsx", "xlsm"];
const READ: &str = "read";
const WRITE: &str = "write";
/// Without the results of formulas, which Excel finds when it opens the file.
const WRITE_ONLY: &str = "write-only";
const TIMEOUT: Duration = Duration::from_secs(30);
const MOST_BYTES: u64 = 1024 * 1024 * 1024;

/// `program` is the path of `salmos` itself.
pub fn format(program: PathBuf) -> FileFormat {
    let writer = program.clone();
    FileFormat {
        endings: ENDINGS,
        read: Arc::new(move |bytes| {
            let answer = ask(&program, READ, bytes.to_vec()).ok_or_else(broken)??;
            Ok(serde_json::from_slice(&answer)?)
        }),
        write: Arc::new(move |original, lines| {
            let input = joined(original, lines)?;
            let answer = ask(&writer, WRITE, input.clone());
            // Or the formulas are too much for this computer.
            answer.or_else(|| ask(&writer, WRITE_ONLY, input)).ok_or_else(broken)?
        }),
    }
}

/// `None` when the program has crashed, or took too long.
fn ask(program: &Path, what: &str, input: Vec<u8>) -> Option<Result<Vec<u8>, OsError>> {
    let mut command = Command::new(program);
    command.args([BOOKS, what, language::spoken().code()]);
    understand(apart::ask(command, input, TIMEOUT, MOST_BYTES).ok()?)
}

fn broken() -> OsError {
    OsError::File(tr("this file is broken, or too much for this computer").into())
}

/// The length of the file, the file, and then the lines.
fn joined(original: &[u8], lines: &[Line]) -> Result<Vec<u8>, OsError> {
    let mut input = (original.len() as u64).to_le_bytes().to_vec();
    input.extend(original);
    serde_json::to_writer(&mut input, lines)?;
    Ok(input)
}

fn taken_apart(input: &[u8]) -> Option<(&[u8], Vec<Line>)> {
    let (length, rest) = input.split_first_chunk()?;
    let (original, lines) = rest.split_at_checked(u64::from_le_bytes(*length).try_into().ok()?)?;
    Some((original, serde_json::from_slice(lines).ok()?))
}

/// The other side: gets bytes from stdin and writes others to stdout.
pub fn work_from_stdin(what: &str, spoken: &str) -> std::io::Result<()> {
    apart::limit_myself(TIMEOUT)?;
    language::speak(Language::of_locale(spoken));
    let input = apart::input()?;
    let done = match what {
        READ => reading::read(&input).and_then(|read: FileLines| Ok(serde_json::to_vec(&read)?)),
        _ => {
            let calculator = if what == WRITE { Calculator::IronCalc } else { Calculator::Excel };
            let (original, lines) = taken_apart(&input)
                .ok_or_else(|| std::io::Error::other("the lines are missing"))?;
            writing::write(original, &lines, calculator)
        }
    };
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(&answer(done))?;
    stdout.flush()
}

/// The bytes, their length, and whether they are a file or the words of an error. IronCalc can print something before
/// it, so the length is at the end.
fn answer(done: Result<Vec<u8>, OsError>) -> Vec<u8> {
    let (mut bytes, is_right) = match done {
        Ok(bytes) => (bytes, true),
        Err(OsError::File(reason)) => (reason.into_bytes(), false),
        Err(error) => (error.to_string().into_bytes(), false),
    };
    bytes.extend((bytes.len() as u64).to_le_bytes());
    bytes.push(is_right.into());
    bytes
}

/// `None` when the answer stops in the middle.
fn understand(mut answer: Vec<u8>) -> Option<Result<Vec<u8>, OsError>> {
    let is_right = answer.pop()? == 1;
    let length = u64::from_le_bytes(*answer.last_chunk()?);
    let end = answer.len() - size_of::<u64>();
    let start = end.checked_sub(usize::try_from(length).ok()?)?;
    let bytes = answer[start..end].to_vec();
    Some(match is_right {
        true => Ok(bytes),
        false => Err(OsError::File(String::from_utf8_lossy(&bytes).into_owned())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_found_behind_other_words() {
        let sent = |done| [b"printed by a library\n".to_vec(), answer(done)].concat();
        assert_eq!(understand(sent(Ok(vec![1, 2]))).unwrap().unwrap(), [1, 2]);
        let refused = understand(sent(Err(OsError::File("no".into())))).unwrap();
        assert!(matches!(refused, Err(OsError::File(reason)) if reason == "no"));
        assert!(understand(b"crashed".to_vec()).is_none());
        assert!(understand(Vec::new()).is_none());
    }

    #[test]
    fn a_file_and_its_lines_travel_together() {
        let lines = vec![Line { origin: Some(3), ..Line::from("a") }];
        let input = joined(b"file", &lines).unwrap();
        assert_eq!(taken_apart(&input), Some((&b"file"[..], lines)));
        assert_eq!(taken_apart(&input[..9]), None);
    }
}

//! Word and Excel files as documents. A file can come from anywhere, and formulas can take minutes, so a second `salmos`
//! program reads and writes them, see [`apart`].

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use os_core::document::{PictureAdder, PictureFinder};
use os_core::{FileFormat, FileLines, Language, Line, OsError, PictureInText, language, tr};
use os_xlsx::Calculator;

use crate::apart;
use crate::picture::in_text;
use crate::table::{reading, writing};

type Writes = fn(&[u8], &[Line]) -> Result<Vec<u8>, OsError>;
type Adds = fn(&[u8], &[u8]) -> Result<(Vec<u8>, char), OsError>;
type Pictures = fn(&[u8], u32) -> Result<Vec<PictureInText>, OsError>;

/// One kind of files. The program gets its name as the first argument, then what to do, and then the language of its
/// errors.
struct Kind {
    name: &'static str,
    endings: &'static [&'static str],
    read: fn(&[u8]) -> Result<FileLines, OsError>,
    write: Writes,
    /// The pictures in its text, with at most so many pixels.
    pictures: Option<Pictures>,
    /// One more picture in a file.
    add_picture: Option<Adds>,
    /// A way to write that does less, for when the other one is too much for this computer.
    write_less: Option<Writes>,
}

const KINDS: [Kind; 2] = [
    Kind {
        name: "book",
        endings: &["xlsx", "xlsm"],
        read: reading::read,
        write: |original, lines| writing::write(original, lines, Calculator::IronCalc),
        pictures: None,
        add_picture: None,
        // Without the results of formulas, which Excel finds when it opens the file.
        write_less: Some(|original, lines| writing::write(original, lines, Calculator::Excel)),
    },
    Kind {
        name: "word",
        endings: os_docx::ENDINGS,
        read: os_docx::read,
        write: os_docx::write,
        pictures: Some(in_text::read),
        add_picture: Some(in_text::add),
        write_less: None,
    },
];

const READ: &str = "read";
const WRITE: &str = "write";
const PICTURES: &str = "pictures";
const ADD_PICTURE: &str = "add-picture";
const WRITE_LESS: &str = "write-less";
const TIMEOUT: Duration = Duration::from_secs(30);
const MOST_BYTES: u64 = 1024 * 1024 * 1024;

/// `program` is the path of `salmos` itself.
pub fn formats(program: PathBuf) -> Vec<FileFormat> {
    KINDS.iter().map(|kind| format(kind, program.clone())).collect()
}

fn format(kind: &'static Kind, program: PathBuf) -> FileFormat {
    let (writer, finder, adder) = (program.clone(), program.clone(), program.clone());
    FileFormat {
        endings: kind.endings,
        read: Arc::new(move |bytes| {
            let answer = ask_or_broken(&program, kind, READ, bytes.to_vec())?;
            Ok(serde_json::from_slice(&answer)?)
        }),
        write: Arc::new(move |original, lines| {
            let input = joined(original, &serde_json::to_vec(lines)?);
            if let Some(answer) = ask(&writer, kind, WRITE, input.clone()) {
                return answer;
            }
            // The program crashed or took too long: try once more with the way that does less, if there is one.
            if kind.write_less.is_none() {
                return Err(broken());
            }
            ask_or_broken(&writer, kind, WRITE_LESS, input)
        }),
        pictures: kind.pictures.map(|_| -> PictureFinder {
            Arc::new(move |bytes, most| {
                let input = [&most.to_le_bytes(), bytes].concat();
                let answer = ask_or_broken(&finder, kind, PICTURES, input)?;
                Ok(serde_json::from_slice(&answer)?)
            })
        }),
        add_picture: kind.add_picture.map(|_| -> PictureAdder {
            Arc::new(move |file, picture| {
                let input = joined(file, picture);
                let answer = ask_or_broken(&adder, kind, ADD_PICTURE, input)?;
                let (file, letter) = taken_apart(&answer).ok_or_else(broken)?;
                let letter = std::str::from_utf8(letter).ok().and_then(|it| it.chars().next());
                Ok((file.to_vec(), letter.ok_or_else(broken)?))
            })
        }),
    }
}

/// `None` when the program has crashed, or took too long.
fn ask(
    program: &Path,
    kind: &Kind,
    what: &str,
    input: Vec<u8>,
) -> Option<Result<Vec<u8>, OsError>> {
    let mut command = Command::new(program);
    command.args([kind.name, what, language::spoken().code()]);
    understand(apart::ask(command, input, TIMEOUT, MOST_BYTES).ok()?)
}

/// Like [`ask`], but a crash or a timeout is an error too.
fn ask_or_broken(
    program: &Path,
    kind: &Kind,
    what: &str,
    input: Vec<u8>,
) -> Result<Vec<u8>, OsError> {
    match ask(program, kind, what, input) {
        Some(answer) => answer,
        None => Err(broken()),
    }
}

fn broken() -> OsError {
    OsError::File(tr("this file is broken, or too much for this computer").into())
}

/// The length of the file, the file, and then its lines as JSON or a picture.
fn joined(file: &[u8], other: &[u8]) -> Vec<u8> {
    [&(file.len() as u64).to_le_bytes(), file, other].concat()
}

fn taken_apart(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = input.split_first_chunk()?;
    rest.split_at_checked(u64::from_le_bytes(*length).try_into().ok()?)
}

/// The other side: gets bytes from stdin and writes others to stdout. `None` when the program was started for
/// something else.
pub fn work_from_stdin(mut arguments: impl Iterator<Item = String>) -> Option<std::io::Result<()>> {
    let name = arguments.next()?;
    let kind = KINDS.iter().find(|kind| kind.name == name)?;
    Some(work(kind, &arguments.next()?, &arguments.next()?))
}

fn work(kind: &Kind, what: &str, spoken: &str) -> std::io::Result<()> {
    apart::limit_myself(TIMEOUT)?;
    language::speak(Language::of_locale(spoken));
    let input = apart::input()?;
    let done = match what {
        READ => (kind.read)(&input).and_then(|read| Ok(serde_json::to_vec(&read)?)),
        PICTURES => {
            let Some(find) = kind.pictures else {
                return Err(std::io::Error::other("there are no pictures"));
            };
            let Some((most, file)) = input.split_first_chunk() else {
                return Err(std::io::Error::other("there are no pictures"));
            };
            find(file, u32::from_le_bytes(*most)).and_then(|found| Ok(serde_json::to_vec(&found)?))
        }
        ADD_PICTURE => {
            let Some(add) = kind.add_picture else {
                return Err(std::io::Error::other("there is no picture"));
            };
            let Some((file, picture)) = taken_apart(&input) else {
                return Err(std::io::Error::other("there is no picture"));
            };
            add(file, picture).map(|(file, letter)| joined(&file, letter.to_string().as_bytes()))
        }
        WRITE | WRITE_LESS => {
            // A kind without a way to write less writes the usual way.
            let write = match kind.write_less {
                Some(write_less) if what == WRITE_LESS => write_less,
                _ => kind.write,
            };
            let Some((original, lines)) = taken_apart(&input) else {
                return Err(std::io::Error::other("the lines are missing"));
            };
            let lines: Vec<Line> = serde_json::from_slice(lines)?;
            write(original, &lines)
        }
        _ => return Err(std::io::Error::other(format!("there is no work called {what}"))),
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
    if is_right {
        Some(Ok(bytes))
    } else {
        Some(Err(OsError::File(String::from_utf8_lossy(&bytes).into_owned())))
    }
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
        let input = joined(b"file", b"lines");
        assert_eq!(taken_apart(&input), Some((&b"file"[..], &b"lines"[..])));
        assert_eq!(taken_apart(&input[..9]), None);
    }
}

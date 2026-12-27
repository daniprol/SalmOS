//! What has to be true after a task: about the files, about what the agent said, and about what SalmOS shows
//! after a new start.

use std::collections::VecDeque;
use std::fs;
use std::path::{self, Path};
use std::process::Command;

use crate::list;
use crate::model::Model;
use crate::salmos::{Report, Salmos};

/// Everything that is wrong. `before` has the files as they were, and `folder` those of now in `files`.
pub fn check<'a>(
    lines: impl Iterator<Item = &'a str>,
    report: &Report,
    before: &Path,
    folder: &Path,
) -> Vec<String> {
    let files = folder.join("files");
    let nobody = Model::Recorded(VecDeque::new());
    let mut salmos = match Salmos::start(&files, &folder.join("check"), nobody) {
        Ok(salmos) => salmos,
        Err(problem) => return vec![problem],
    };
    let mut problems = Vec::new();
    for line in lines {
        let result = check_line(line, report, before, &files, &mut salmos);
        problems.extend(result.err().map(|problem| format!("{line}: {problem}")));
    }
    problems
}

fn check_line(
    line: &str,
    report: &Report,
    before: &Path,
    files: &Path,
    salmos: &mut Salmos,
) -> Result<(), String> {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    match word {
        "file" => {
            let words = [" has ", " lacks "].iter().filter_map(|word| rest.find(word));
            let (path, wanted) = rest.split_at(words.min().ok_or("a path and what is in it")?);
            let wanted = wanted.trim_start();
            let path = &with_star(path, changed(before, files, ""));
            let is_table = path.ends_with(".xlsx") || path.ends_with(".docx");
            let text = match is_table {
                true => salmos.read(path)?,
                false => fs::read_to_string(files.join(path)).map_err(|error| error.to_string())?,
            };
            has(&text, wanted)
        }
        "reply" => has(&report.replies.join("\n"), rest),
        "asked" => has(&report.questions.join("\n"), rest),
        "called" => {
            let calls: Vec<_> = report.calls.iter().map(ToString::to_string).collect();
            has(&calls.join("\n"), rest)
        }
        "only" => {
            let changed = changed(before, files, "");
            let wanted = rest.split(" | ").filter(|path| !path.is_empty());
            let mut wanted: Vec<_> = wanted.map(|path| with_star(path, changed.clone())).collect();
            wanted.sort();
            match changed == wanted {
                true => Ok(()),
                false => Err(format!("changed: {}", changed.join(" | "))),
            }
        }
        "runs" => runs(rest, before, files),
        _ => salmos.step(line),
    }
}

/// `has a | b` wants one of these texts, and `lacks a | b` none of them. Capital letters and the number of
/// spaces make no difference, nor do the commas in `1,234`.
fn has(text: &str, wanted: &str) -> Result<(), String> {
    let (word, choices) = wanted.split_once(' ').ok_or("`has` or `lacks`, and a text")?;
    let text = plain(text);
    let found = choices.split(" | ").find(|choice| text.contains(&plain(choice)));
    match (word, found) {
        ("has", Some(_)) | ("lacks", None) => Ok(()),
        ("has", None) => Err("it isn't there".into()),
        ("lacks", Some(found)) => Err(format!("{found} is there")),
        _ => Err("`has` or `lacks`".into()),
    }
}

/// The changed file that `answer-*.csv` means, for a name with the time in it. Any other path stays as it is.
fn with_star(path: &str, changed: Vec<String>) -> String {
    let Some((start, end)) = path.split_once('*') else { return path.into() };
    let mut changed = changed.into_iter();
    changed.find(|it| it.starts_with(start) && it.ends_with(end)).unwrap_or(path.into())
}

/// Small letters, one space between words, and `1,234.50` as `1234.50`.
fn plain(text: &str) -> String {
    let spaces = [' ', '\t', '\r', '\n', '\u{a0}'];
    let words: Vec<_> = text.split(spaces).filter(|word| !word.is_empty()).collect();
    let letters: Vec<char> = words.join(" ").to_lowercase().chars().collect();
    let is_digit = |at: usize| letters.get(at).is_some_and(char::is_ascii_digit);
    let is_in_number = |at: usize| {
        letters[at] == ','
            && at > 0
            && is_digit(at - 1)
            && (at + 1..at + 4).all(is_digit)
            && !is_digit(at + 4)
    };
    (0..letters.len()).filter(|at| !is_in_number(*at)).map(|at| letters[at]).collect()
}

/// The files that are new, different or gone.
fn changed(before: &Path, files: &Path, folder: &str) -> Vec<String> {
    let names = |root: &Path| match root.join(folder).is_dir() {
        true => list(&root.join(folder)),
        false => Vec::new(),
    };
    let all = names(before).into_iter().chain(names(files));
    let mut all: Vec<_> = all
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        // Python leaves this folder, and SalmOS its bin.
        .filter(|name| name != "__pycache__" && !name.starts_with(".salmos"))
        .map(|name| if folder.is_empty() { name } else { format!("{folder}/{name}") })
        .collect();
    all.sort();
    all.dedup();
    let changes = all.into_iter().flat_map(|path| {
        // SalmOS puts it there at its first start.
        if path == "notes/Welcome.txt" {
            return vec![];
        }
        let (old, new) = (before.join(&path), files.join(&path));
        if old.is_dir() || new.is_dir() {
            return changed(before, files, &path);
        }
        if fs::read(old).ok() == fs::read(new).ok() { vec![] } else { vec![path] }
    });
    changes.collect()
}

/// Runs a program in the folder with the files. A computer without this program can't check it.
fn runs(command: &str, before: &Path, files: &Path) -> Result<(), String> {
    let task = before.parent().map(path::absolute).ok_or("a task has a folder")?;
    let task = task.map_err(|error| error.to_string())?;
    // It can have spaces in it.
    let in_task = |word: &str| word.replace("{task}", &task.to_string_lossy());
    let mut words = command.split_whitespace().map(in_task);
    let mut program = Command::new(words.next().ok_or("a program")?);
    let output =
        program.args(words).current_dir(files).env("PYTHONDONTWRITEBYTECODE", "1").output();
    // Windows has a `python3` that only says where to get one, and ends with this number.
    let Some(output) = output.ok().filter(|it| it.status.code() != Some(9009)) else {
        println!("        `{command}` was not checked: this program is not here");
        return Ok(());
    };
    let text = [output.stdout, output.stderr].concat();
    match output.status.success() {
        true => Ok(()),
        false => Err(String::from_utf8_lossy(&text).into_owned()),
    }
}

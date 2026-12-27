//! The files of a build. All parts with code become one Lua file, because an app in the drawer is one:
//! what the person installs is letter for letter what was tested.
//!
//! | File | What it is |
//! | :-- | :-- |
//! | `main.lua` | The `app` table, `init`, `update` and `view`. It comes last |
//! | other `*.lua` | More functions, in the order of their names |
//! | `tests.lua` | The tests. Not a part of the app |
//! | `samples/*` | Files that are in the workspace when the app is tested or tried |
//! | `samples/remembered.json` | The fields of `app.remember`, as if the app had been used before |
//! | `task/steps.json` | What the agent did in the finished task that the app is made from. Only SalmOS writes in `task/` |
//! | `task/wrote/*` | The files that the task wrote |

use std::collections::BTreeMap;

use serde_json::Value;

use super::paths::check_path;
use crate::lua;

/// The text of each file by its path, such as `views.lua`.
pub type Files = BTreeMap<String, String>;

pub const MAIN: &str = "main.lua";
pub const TESTS: &str = "tests.lua";
pub const SAMPLES: &str = "samples/";
/// What the app remembers when it is tested or tried, as if it had been used before.
pub const REMEMBERED: &str = "samples/remembered.json";

/// What is known about the task that the app is made from. The agent can read it and not change it.
pub const TASK: &str = "task/";
pub const STEPS: &str = "task/steps.json";
pub const WROTE: &str = "task/wrote/";

/// The files with code of the app, in the order in which they run.
pub fn parts(files: &Files) -> impl Iterator<Item = (&str, &str)> {
    let is_part = |path: &str| path.ends_with(".lua") && path != TESTS && !path.contains('/');
    let others = files.iter().filter(move |(path, _)| is_part(path) && *path != MAIN);
    let main = files.get_key_value(MAIN);
    others.chain(main).map(|(path, text)| (path.as_str(), text.as_str()))
}

/// The app as one file. Each part has a scope of its own, so a `local` of one part is hidden from the
/// others, and what they share are global functions. An app with only one part stays as it is.
pub fn one_file(files: &Files) -> String {
    let parts: Vec<_> = parts(files).collect();
    match parts.as_slice() {
        [(_, text)] => (*text).into(),
        // The first line of a part is the first line after the `do`. A line of its own for the `end`
        // keeps it out of a comment.
        parts => parts.iter().map(|(path, text)| format!("do -- {path}\n{text}\nend\n")).collect(),
    }
}

/// The files of an app that [`one_file`] made. Any other app is one file.
pub fn split(code: &str) -> Files {
    let mut files = Files::new();
    let inside = code.strip_prefix("do -- ").and_then(|code| code.strip_suffix("\nend\n"));
    let parts = inside.into_iter().flat_map(|parts| parts.split("\nend\ndo -- "));
    for (path, text) in parts.filter_map(|part| part.split_once('\n')) {
        files.insert(path.into(), text.into());
    }
    let is_whole = files.contains_key(MAIN)
        && one_file(&files) == code
        && files.keys().all(|path| check_path(path).is_ok());
    if is_whole { files } else { Files::from([(MAIN.into(), code.into())]) }
}

/// The same error with the file and line of the part instead of those of the whole app.
/// `app_id` is the name under which the app was started.
pub fn in_parts(files: &Files, app_id: &str, error: &str) -> String {
    let name = format!("{app_id}.lua:");
    let mut result = String::new();
    let mut rest = error;
    while let Some(at) = rest.find(&name) {
        let (before, after) = (&rest[..at], &rest[at + name.len()..]);
        let digits = after.len() - after.trim_start_matches(|it: char| it.is_ascii_digit()).len();
        // Not the end of a longer name, such as `my-app.lua`.
        let is_name = !before.ends_with(|it: char| it.is_alphanumeric() || "-_/.".contains(it));
        let place = after[..digits].parse().ok().filter(|_| is_name);
        result += before;
        match place.and_then(|line| place_of(files, line)) {
            Some((path, line)) => result += &format!("{path}:{line}"),
            None => result += &rest[at..at + name.len() + digits],
        }
        rest = &after[digits..];
    }
    result + rest
}

/// The part that a line of the whole app is from, and the line there.
fn place_of(files: &Files, line: usize) -> Option<(&str, usize)> {
    if parts(files).count() == 1 {
        return parts(files).next().map(|(path, _)| (path, line));
    }
    let mut start = 0;
    for (path, text) in parts(files) {
        let lines = line_count(text);
        // The `do` and the `end` around it count as its first and its last line.
        if line <= start + lines + 2 {
            return Some((path, line.saturating_sub(start + 1).clamp(1, lines)));
        }
        start += lines + 2;
    }
    None
}

fn line_count(text: &str) -> usize {
    text.matches('\n').count() + 1
}

/// What is wrong with the files before anything runs. Each file is looked at alone, because in the
/// whole app a missing `end` would be a mistake at the end of the last part.
pub fn mistakes(files: &Files) -> Vec<String> {
    let mut mistakes = Vec::new();
    if !files.contains_key(MAIN) {
        mistakes.push(format!(
            "there is no `{MAIN}`. It has the `app` table and the functions `init`, `update` and `view`"
        ));
    }
    let tests = files.get_key_value(TESTS).map(|(path, text)| (path.as_str(), text.as_str()));
    mistakes.extend(parts(files).chain(tests).flat_map(|(path, text)| mistakes_in(path, text)));
    mistakes
}

/// What is wrong with the grammar of one file. A sample is never wrong.
pub fn mistakes_in(path: &str, text: &str) -> Vec<String> {
    let mut mistakes = Vec::new();
    if !path.starts_with(SAMPLES) {
        if let Err(error) = lua::check_syntax(path, text) {
            mistakes.push(error.to_string().replace("Lua error: ", ""));
        } else if path != TESTS && lua::check_syntax(path, &format!("{text}\ndo end")).is_err() {
            mistakes.push(format!(
                "{path}: a file can't end with `return`, because all files become one. Functions \
                 for other files are global"
            ));
        }
    }
    mistakes
}

/// The practice files, with their paths in the workspace.
pub fn samples(files: &Files) -> impl Iterator<Item = (&str, &str)> {
    let files = files.iter().filter(|(path, _)| *path != REMEMBERED);
    let samples = files.filter_map(|(path, text)| Some((path.strip_prefix(SAMPLES)?, text)));
    samples.map(|(path, text)| (path, text.as_str()))
}

/// What [`REMEMBERED`] says, if the build has it.
pub fn remembered(files: &Files) -> Result<Option<Value>, String> {
    let data = files.get(REMEMBERED).map(|text| serde_json::from_str(text)).transpose();
    data.map_err(|error| format!("{REMEMBERED}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(files: &[(&str, &str)]) -> Files {
        files.iter().map(|(path, text)| (path.to_string(), text.to_string())).collect()
    }

    #[test]
    fn parts_do_not_disturb_each_other() {
        let files = files(&[
            ("a.lua", "local x = 1\nfunction a() return x end -- no line after this"),
            ("b.lua", "function b() return x end\n"),
            ("main.lua", "app = { a = a(), b = b() }"),
            ("tests.lua", "not a part"),
            ("samples/c.lua", "not a part"),
        ]);
        assert_eq!(mistakes(&files), ["tests.lua:1: unexpected symbol near 'not'",]);
        let sandbox = lua::sandbox::Sandbox::new().unwrap();
        let app = sandbox.run("trip.lua", &(one_file(&files) + "return app"), ()).unwrap();
        let app = lua::data::from_lua(app, "app").unwrap();
        assert_eq!(app, serde_json::json!({ "a": 1 }), "the local `x` is hidden from b.lua");
    }

    #[test]
    fn one_part_stays_as_it_is() {
        let files = files(&[("main.lua", "app = {}\n"), ("tests.lua", "")]);
        assert_eq!(one_file(&files), "app = {}\n");
        assert_eq!(in_parts(&files, "a", "a.lua:7: no"), "main.lua:7: no");
    }

    #[test]
    fn a_new_version_begins_with_the_same_files() {
        let several =
            files(&[("a.lua", "x = 1\n\nend"), ("b.lua", ""), ("main.lua", "app = {}\n")]);
        assert_eq!(split(&one_file(&several)), several);
        let odd = files(&[("a.lua", "--[[\nend\ndo -- b\n]]"), ("main.lua", "app = {}")]);
        for code in ["app = {}", "", "do -- a.lua\nx\nend", &one_file(&odd)] {
            assert_eq!(split(code), files(&[("main.lua", code)]));
        }
    }

    #[test]
    fn errors_name_the_part() {
        let files = files(&[
            ("a.lua", "local x\n\nerror('a')\n"),
            ("b.lua", "error('b')"),
            ("main.lua", "\nerror('main')"),
        ]);
        let whole = one_file(&files);
        for (text, place) in [("'a'", "a.lua:3"), ("'b'", "b.lua:1"), ("'main'", "main.lua:2")] {
            let line = whole.lines().position(|line| line.contains(text)).unwrap() + 1;
            let error = format!("Lua error: trip.lua:{line}: x (trip.lua:{line})");
            let expected = format!("Lua error: {place}: x ({place})");
            assert_eq!(in_parts(&files, "trip", &error), expected);
        }
        for same in ["my-trip.lua:3: x", "trip.lua: x", "trip.lua:900: x", "trip.lua:"] {
            assert_eq!(in_parts(&files, "trip", same), same);
        }
    }

    #[test]
    fn mistakes_are_found_in_their_own_file() {
        for (text, expected) in [
            ("function a()\n  if x then\nend", "a.lua:3: 'end' expected"),
            ("function a() end\nend", "a.lua:2: <eof> expected near 'end'"),
            ("local M = {}\nreturn M", "a.lua: a file can't end with `return`"),
            ("local M = {}\nreturn -- nothing", "a.lua: a file can't end with `return`"),
        ] {
            let mistakes = mistakes(&files(&[("a.lua", text), ("main.lua", "")]));
            assert_eq!(mistakes.len(), 1);
            assert!(mistakes[0].contains(expected), "{mistakes:?}");
        }
        assert!(mistakes(&files(&[]))[0].contains("there is no `main.lua`"));
    }
}

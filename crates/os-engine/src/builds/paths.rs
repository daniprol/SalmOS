//! Which files a build can have, and how a part of one is replaced. The errors say what would have
//! worked, because a model reads them and tries again.

use os_core::OsError;

use super::code::{Files, SAMPLES, STEPS, WROTE};
use crate::effects::are_ordinary;

const MAX_FILES: usize = 60;
const MAX_FILE_BYTES: usize = 1024 * 1024;
const MAX_BYTES: usize = 4 * MAX_FILE_BYTES;
const MAX_PATH: usize = 120;

/// Fails for a path that is no file of a build: only `views.lua` and `samples/a/b.json` are.
pub fn check_path(path: &str) -> Result<(), OsError> {
    let is_name = |name: &str| !name.is_empty() && !name.starts_with('.');
    let is_code = |name: &str| {
        let letters = |it: char| it.is_ascii_alphanumeric() || "-_".contains(it);
        !name.is_empty() && name.chars().all(letters)
    };
    let fits = match (path.strip_prefix(SAMPLES), path.strip_suffix(".lua")) {
        (Some(sample), _) => sample.split('/').all(is_name),
        (None, Some(name)) => is_code(name),
        _ => false,
    };
    if fits && are_ordinary(path) && path.len() <= MAX_PATH {
        return Ok(());
    }
    Err(OsError::Invalid(format!(
        "`{path}` can't be a file of a build. Code is in files such as `views.lua`, without a \
         folder, and practice files are in `{SAMPLES}`, such as `{SAMPLES}notes.txt`"
    )))
}

/// The same for a file that SalmOS puts there itself, which can also be one of the task.
pub fn check_any_path(path: &str) -> Result<(), OsError> {
    match path.strip_prefix(WROTE) {
        Some(written) => check_path(&format!("{SAMPLES}{written}")),
        None if path == STEPS => Ok(()),
        None => check_path(path),
    }
}

/// Fails when a build would become too large with the new text of `path`.
pub fn check_limits(files: &Files, path: &str) -> Result<(), OsError> {
    if files.get(path).is_some_and(|text| text.len() > MAX_FILE_BYTES) {
        return Err(OsError::Invalid(format!(
            "`{path}` would be larger than 1 MB. Divide it into several files"
        )));
    }
    if files.len() > MAX_FILES {
        return Err(OsError::Invalid(format!(
            "a build has at most {MAX_FILES} files. Delete one or put more into the others"
        )));
    }
    if files.values().map(String::len).sum::<usize>() > MAX_BYTES {
        return Err(OsError::Invalid(format!(
            "all files together would be larger than {} MB. Make the samples smaller",
            MAX_BYTES / MAX_FILE_BYTES
        )));
    }
    // On Windows and on a Mac these are the same file.
    let twin = files.keys().find(|known| *known != path && known.eq_ignore_ascii_case(path));
    match twin {
        Some(twin) => Err(OsError::Invalid(format!("there is `{twin}` already. Change that one"))),
        None => Ok(()),
    }
}

/// The text with `new` in the place of `old`, which must be there exactly once.
pub fn replace_once(path: &str, text: &str, old: &str, new: &str) -> Result<String, OsError> {
    let problem = match text.matches(old).count() {
        _ if old.is_empty() => "say which text to replace".into(),
        1 => return Ok(text.replacen(old, new, 1)),
        0 => format!("`{path}` doesn't have this text. Read the file again and copy it exactly"),
        count => format!("`{path}` has this text {count} times. Take more of the lines around it"),
    };
    Err(OsError::Invalid(problem))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_code_and_samples_have_a_place() {
        for path in ["main.lua", "my_views-2.lua", "tests.lua", "samples/a/b c.json"] {
            assert_eq!(check_path(path), Ok(()), "{path}");
        }
        for path in [
            "",
            ".lua",
            "a.b.lua",
            "../main.lua",
            "/etc/x.lua",
            "lib/views.lua",
            "notes.txt",
            "samples",
            "samples/",
            "samples//a",
            "samples/../main.lua",
            "samples/.hidden",
            "samples/a\\b",
            "samples/a\nb",
            "samples/nul.txt",
            "con.lua",
            &format!("samples/{}", "a".repeat(MAX_PATH)),
        ] {
            let error = check_path(path).unwrap_err().to_string();
            assert!(error.contains("such as `views.lua`"), "{path}: {error}");
        }
        for path in ["task/steps.json", "task/wrote/a/b.csv"] {
            assert!(check_path(path).is_err() && check_any_path(path).is_ok(), "{path}");
        }
        assert!(check_any_path("task/wrote/../../main.lua").is_err());
    }

    #[test]
    fn a_build_does_not_grow_for_ever() {
        let with = |files: &[(String, usize)]| {
            let files = files.iter().map(|(path, size)| (path.clone(), "x".repeat(*size)));
            check_limits(&files.collect(), "a.lua").map_err(|error| error.to_string())
        };
        let many = |count| (0..count).map(|number| (format!("a{number}.lua"), 1));
        assert_eq!(with(&many(MAX_FILES).collect::<Vec<_>>()), Ok(()));
        assert!(with(&many(MAX_FILES + 1).collect::<Vec<_>>()).unwrap_err().contains("60 files"));
        let large = ("a.lua".to_string(), MAX_FILE_BYTES + 1);
        assert!(with(&[large]).unwrap_err().contains("1 MB"));
        let several = (0..5).map(|number| (format!("samples/{number}"), MAX_FILE_BYTES));
        assert!(with(&several.collect::<Vec<_>>()).unwrap_err().contains("4 MB"));
        let twins = ["a.lua", "A.lua"].map(|path| (path.to_string(), 1));
        assert!(with(&twins).unwrap_err().contains("`A.lua` already"));
    }

    #[test]
    fn an_edit_is_for_one_place() {
        let edit = |old: &str| replace_once("a.lua", "one two two", old, "new");
        assert_eq!(edit("one").unwrap(), "new two two");
        for (old, expected) in [("two", "2 times"), ("three", "Read the file"), ("", "which text")]
        {
            let error = edit(old).unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
        }
    }
}

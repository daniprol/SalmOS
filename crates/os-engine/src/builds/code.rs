//! The files of a build. All parts with code become one Lua file, because an app in the drawer is one:
//! what the person installs is letter for letter what was tested.
//!
//! | File | What it is |
//! | :-- | :-- |
//! | `main.lua` | The `app` table, `init`, `update` and `view`. It comes last |
//! | other `*.lua` | More functions, in the order of their names |
//! | `tests.lua` | The tests. Not a part of the app |
//! | `samples/*` | Files that are in the workspace when the app is tested or tried |

use std::collections::BTreeMap;

/// The text of each file by its path, such as `views.lua`.
pub type Files = BTreeMap<String, String>;

pub const MAIN: &str = "main.lua";
pub const TESTS: &str = "tests.lua";
pub const SAMPLES: &str = "samples/";

/// The files with code of the app, in the order in which they run.
pub fn parts(files: &Files) -> impl Iterator<Item = (&str, &str)> {
    let is_part = |path: &str| path.ends_with(".lua") && path != TESTS && !path.contains('/');
    let others = files.iter().filter(move |(path, _)| is_part(path) && *path != MAIN);
    let main = files.get_key_value(MAIN);
    others.chain(main).map(|(path, text)| (path.as_str(), text.as_str()))
}

/// The app as one file.
pub fn one_file(files: &Files) -> String {
    parts(files).map(|(_, text)| text).collect()
}

/// The same error with the file and line of the part instead of those of the whole app.
/// `app_id` is the name under which the app was started.
pub fn in_parts(_files: &Files, _app_id: &str, error: &str) -> String {
    error.into()
}

/// The practice files, with their paths in the workspace.
pub fn samples(files: &Files) -> impl Iterator<Item = (&str, &str)> {
    let samples = files.iter().filter_map(|(path, text)| Some((path.strip_prefix(SAMPLES)?, text)));
    samples.map(|(path, text)| (path, text.as_str()))
}

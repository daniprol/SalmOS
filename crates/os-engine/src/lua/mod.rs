//! Apps and live patches written in Lua.
//!
//! - [`app`]: an app that is one Lua file. Start reading here.
//! - [`hooks`]: Lua patches for the built-in Rust apps.
//! - [`console`]: a line of Lua in the terminal.
//! - `dsl.lua`: the widgets and commands that Lua code can use; `check.lua` explains mistakes.
//! - `script`: a sandbox with an app's code loaded, shared by these three.
//! - `sandbox`: the locked-down Lua state and its limits, which `meter` counts.
//! - `library`: a few functions of Lua's own library that respect those limits. Skip it at first.
//! - `data`: moves models, widgets, messages and commands between Rust and Lua.

use std::fs;
use std::path::Path;

use os_core::{App, AppInfo, OsError};

pub mod app;
pub mod console;
mod data;
pub mod hooks;
mod library;
mod meter;
mod sandbox;
mod script;

pub use app::{LuaApp, load};
pub use hooks::LuaHooks;

/// The date and time of a moment where the person is, such as `Friday 2026-12-25 19:30`. Lua knows
/// the time zone, and apps get the same from `os.date`.
pub fn local_time(at_ms: u64) -> Result<String, OsError> {
    let format = "return os.date('%A %Y-%m-%d %H:%M', ...)";
    sandbox::Sandbox::new()?.run("clock", format, at_ms / 1000)
}

/// What the clock on the wall shows, such as `19:30`.
pub fn wall_clock(at_ms: u64) -> String {
    local_time(at_ms).ok().and_then(|time| Some(time.split(' ').nth(2)?.into())).unwrap_or_default()
}

/// The same as `local_time` for many moments at once, such as `2026-12-25 19:30`.
pub fn local_times(at_ms: &[u64]) -> Result<Vec<String>, OsError> {
    let code = "local times = {}
                for i, at in ipairs(...) do times[i] = os.date('%Y-%m-%d %H:%M', at) end
                return times";
    let seconds: Vec<u64> = at_ms.iter().map(|at_ms| at_ms / 1000).collect();
    sandbox::Sandbox::new()?.run("clock", code, seconds)
}

/// Opens a new, fresh copy of an app.
pub type AppMaker = Box<dyn Fn() -> Result<Box<dyn App>, OsError>>;

/// Finds the Lua apps in a folder, sorted by name. `notes.lua` becomes the app `notes`. The
/// second list explains what is wrong with the files that can't be used.
pub fn find_apps(dir: &Path) -> (Vec<(AppInfo, AppMaker)>, Vec<OsError>) {
    let mut apps = Vec::new();
    let mut problems = Vec::new();
    let mut paths = match fs::read_dir(dir) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
        Err(error) => {
            problems.push(OsError::File(format!("{}: {error}", dir.display())));
            Vec::new()
        }
    };
    paths.sort();
    for path in paths.iter().filter(|path| path.extension().is_some_and(|end| end == "lua")) {
        match read_app(path) {
            Ok(app) => apps.push(app),
            Err(error) => problems.push(error),
        }
    }
    (apps, problems)
}

fn read_app(path: &Path) -> Result<(AppInfo, AppMaker), OsError> {
    let id = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let source = fs::read_to_string(path)
        .map_err(|error| OsError::File(format!("{}: {error}", path.display())))?;
    let info = load(&id, &source)?.info();
    let make: AppMaker = Box::new(move || Ok(Box::new(load(&id, &source)?)));
    Ok((info, make))
}

#[cfg(test)]
mod app_tests;
#[cfg(test)]
mod bundled_tests;
#[cfg(test)]
mod dsl_tests;
#[cfg(test)]
mod limit_tests;
#[cfg(test)]
mod notes_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_does_not_hide_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let good = "app = { title = 'Good', icon = 'info' }
            function update(m) end
            function view(m) return Window('Good', {}) end";
        fs::write(dir.path().join("good.lua"), good).unwrap();
        fs::write(dir.path().join("broken.lua"), "function (").unwrap();
        fs::write(dir.path().join("readme.txt"), "not an app").unwrap();

        let (apps, problems) = find_apps(dir.path());
        assert_eq!(apps.len(), 1);
        assert_eq!((apps[0].0.id.as_str(), apps[0].0.title.as_str()), ("good", "Good"));
        assert_eq!(apps[0].1().unwrap().id(), "good");
        assert_eq!(problems.len(), 1);
        assert!(problems[0].to_string().contains("broken.lua:1:"));
    }

    #[test]
    fn a_missing_folder_is_a_problem_and_not_a_crash() {
        let (apps, problems) = find_apps(Path::new("/nowhere/at/all"));
        assert!(apps.is_empty());
        assert_eq!(problems.len(), 1);
    }
}

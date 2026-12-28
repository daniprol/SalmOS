//! Apps and live patches written in Lua.
//!
//! - [`app`]: an app that is one Lua file. Start reading here.
//! - [`hooks`]: Lua patches for the built-in Rust apps.
//! - [`console`]: a line of Lua in the terminal.
//! - `dsl.lua`: the widgets and commands that Lua code can use; `check.lua` explains mistakes.
//! - `parts.lua`: parts that are made of these widgets, such as `StatCard`.
//! - `script`: a sandbox with an app's code loaded, shared by these three.
//! - `sandbox`: the locked-down Lua state and its limits, which `meter` counts.
//! - `pin`: the line at the top of a shared app that limits what it may do.
//! - `library`: a few functions of Lua's own library that respect those limits. Skip it at first.
//! - `data`: moves models, widgets, messages and commands between Rust and Lua.

use std::fs;
use std::path::Path;

use os_core::{App, AppInfo, Date, OsError, Plan};
use serde_json::{Value, json};

use crate::wasm::look;

pub mod app;
pub mod console;
pub(crate) mod data;
pub mod hooks;
mod library;
pub(crate) mod meter;
pub(crate) mod pin;
pub(crate) mod sandbox;
mod script;

pub use app::{LuaApp, load};
pub use hooks::LuaHooks;
pub(crate) use library::error_at_call;

/// Fails when this is not Lua. Nothing in it runs.
pub(crate) fn check_syntax(name: &str, source: &str) -> Result<(), OsError> {
    sandbox::Sandbox::new()?.compile(name, source).map(drop)
}

/// The date and time of a moment where the person is, such as `Friday 2026-12-25 19:30`. Lua knows
/// the time zone, and apps get the same from `os.date`.
pub fn local_time(at_ms: u64) -> Result<String, OsError> {
    let format = "return os.date('%A %Y-%m-%d %H:%M', ...)";
    sandbox::Sandbox::new()?.run("clock", format, at_ms / 1000)
}

/// What the clock and the calendar on the wall show, such as `19:30` and the day.
pub fn wall_clock(at_ms: u64) -> (String, Option<Date>) {
    let time = local_time(at_ms).unwrap_or_default();
    let mut parts = time.split(' ').skip(1);
    let today = parts.next().and_then(Date::read);
    (parts.next().unwrap_or_default().to_string(), today)
}

/// The same as `local_time` for many moments at once, such as `2026-12-25 19:30`.
pub fn local_times(at_ms: &[u64]) -> Result<Vec<String>, OsError> {
    let code = "local times = {}
                for i, at in ipairs(...) do times[i] = os.date('%Y-%m-%d %H:%M', at) end
                return times";
    let seconds: Vec<u64> = at_ms.iter().map(|at_ms| at_ms / 1000).collect();
    sandbox::Sandbox::new()?.run("clock", code, seconds)
}

/// How many minutes the clock on the wall is ahead of UTC at a moment.
pub(crate) fn utc_offset(at_ms: u64) -> Result<i32, OsError> {
    let code = "local at = ...
                local here, there = os.date('*t', at), os.date('!*t', at)
                local minutes = (here.hour - there.hour) * 60 + here.min - there.min
                if here.day == there.day then return minutes end
                local is_ahead = os.date('%Y%m%d', at) > os.date('!%Y%m%d', at)
                return minutes + (is_ahead and 1440 or -1440)";
    sandbox::Sandbox::new()?.run("clock", code, at_ms / 1000)
}

/// Moments in as few words as possible, seen from `now_ms`: `15:00` today, `Tomorrow, 08:00`,
/// `Yesterday, 08:00`, `Fri, 17:00` within a week, and else `2026-12-25, 08:00`.
pub fn short_times(at_ms: &[u64], now_ms: u64) -> Result<Vec<String>, OsError> {
    let code = "local moments, now = ...
                local today = os.date('*t', now)
                local function day(offset)
                  return os.date('%Y-%m-%d', os.time({ year = today.year, month = today.month,
                    day = today.day + offset, hour = 12 }))
                end
                local names = {}
                for offset = -6, 6 do names[day(offset)] = '%a, ' end
                names[day(-1)], names[day(0)], names[day(1)] = 'Yesterday, ', '', 'Tomorrow, '
                local times = {}
                for i, at in ipairs(moments) do
                  local name = names[os.date('%Y-%m-%d', at)] or '%Y-%m-%d, '
                  times[i] = os.date(name .. '%H:%M', at)
                end
                return times";
    let seconds: Vec<u64> = at_ms.iter().map(|at_ms| at_ms / 1000).collect();
    sandbox::Sandbox::new()?.run("clock", code, (seconds, now_ms / 1000))
}

/// The next moment after `after_ms` that a plan is for, where the person is. Days without that time,
/// because the clocks change, get the one that comes closest.
pub fn next_time(after_ms: u64, plan: &Plan) -> Result<u64, OsError> {
    let code = "local after, repeats, day, hour, minute = ...
                local now = os.date('*t', after)
                if repeats == 'hourly' then
                  local this_hour = after - now.min * 60 - now.sec + minute * 60
                  return this_hour > after and this_hour or this_hour + 3600
                end
                for days = 0, 8 do
                  local at = os.time({ year = now.year, month = now.month, day = now.day + days,
                    hour = hour, min = minute, sec = 0 })
                  local name = os.date('%A', at):lower()
                  local is_weekend = name == 'saturday' or name == 'sunday'
                  local fits = (repeats == 'daily' or repeats == 'weekdays' or not day or name == day)
                    and (repeats ~= 'weekdays' or not is_weekend)
                  if at > after and fits then return at end
                end";
    let (hour, minute) = plan.clock_time().unwrap_or_default();
    let name = |value: Value| value.as_str().map(String::from);
    let (repeat, day) = (name(json!(plan.repeat)), name(json!(plan.day)));
    let arguments = (after_ms / 1000, repeat, day, hour, minute);
    let next: u64 = sandbox::Sandbox::new()?.run("clock", code, arguments)?;
    Ok(next * 1000)
}

/// Opens a new, fresh copy of an app.
pub type AppMaker = Box<dyn Fn() -> Result<Box<dyn App>, OsError>>;

/// Finds the apps in a folder, sorted by name. `notes.lua` becomes the app `notes`, and so does a
/// program `notes.wasm`, see [`crate::wasm`]. The second list explains what is wrong with the files that can't be used.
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
    for path in &paths {
        let read = match path.extension().and_then(|ending| ending.to_str()) {
            Some("lua") => read_app(path),
            Some("wasm") => read_program(path),
            _ => continue,
        };
        match read {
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

fn read_program(path: &Path) -> Result<(AppInfo, AppMaker), OsError> {
    let id = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let failed = |error: String| OsError::File(format!("{}: {error}", path.display()));
    let bytes = fs::read(path).map_err(|error| failed(error.to_string()))?;
    let info = look(&id, &bytes).map_err(|error| failed(error.to_string()))?.info();
    let make: AppMaker = Box::new(move || Ok(Box::new(look(&id, &bytes)?)));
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
mod parts_tests;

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
    fn a_plan_finds_its_next_day_and_hour() {
        let plan = |repeat: &str, time: &str, day: Option<&str>| -> Plan {
            let plan = json!({ "prompt": "", "repeat": repeat, "time": time, "day": day });
            serde_json::from_value(plan).unwrap()
        };
        // A Friday, at whatever time it is here.
        let friday = 1_782_475_200_000;
        for (plan, expected) in [
            (plan("weekly", "09:05", Some("tuesday")), "Tuesday 2026-06-30 09:05"),
            (plan("once", "09:05", Some("sunday")), "Sunday 2026-06-28 09:05"),
        ] {
            assert_eq!(local_time(next_time(friday, &plan).unwrap()).unwrap(), expected);
        }
        let mut at_ms = friday;
        let mut days = Vec::new();
        for _ in 0..6 {
            at_ms = next_time(at_ms, &plan("weekdays", "23:00", None)).unwrap();
            days.push(local_time(at_ms).unwrap().split(' ').next().unwrap().to_string());
        }
        assert!(days.iter().all(|day| !day.starts_with('S')), "{days:?}");
        assert_eq!(days[0], days[5], "five days, and then the first again");
        let hourly = plan("hourly", "00:15", None);
        let first = next_time(friday, &hourly).unwrap();
        assert!(local_time(first).unwrap().ends_with(":15"));
        assert_eq!(next_time(first, &hourly).unwrap(), first + 60 * 60 * 1000);
    }

    #[test]
    fn a_moment_is_told_as_a_person_would() {
        const HOUR: u64 = 60 * 60 * 1000;
        let noon = 1_782_475_200_000;
        let at = [0, 24, 48, 24 * 9].map(|hours| noon + hours * HOUR);
        let times = short_times(&[&at[..], &[noon - 24 * HOUR]].concat(), noon).unwrap();
        let time = &times[0];
        assert_eq!(times[1], format!("Tomorrow, {time}"));
        assert_eq!(times[2], format!("Sun, {time}"));
        assert_eq!(times[3], format!("2026-07-05, {time}"));
        assert_eq!(times[4], format!("Yesterday, {time}"));
    }

    #[test]
    fn a_missing_folder_is_a_problem_and_not_a_crash() {
        let (apps, problems) = find_apps(Path::new("/nowhere/at/all"));
        assert!(apps.is_empty());
        assert_eq!(problems.len(), 1);
    }
}

//! Runs `tests.lua`, where the agent says what its app has to do. The tests have a sandbox of their
//! own, and use the app only through [`Handle`].

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::{Function, Value as LuaValue};
use os_core::OsError;

use super::handle::Handle;
use super::problems::{Fits, Problems, short};
use super::running::Running;
use super::stage::{Stage, set_clock};
use super::vocabulary::{Notebook, install};
use super::widgets::outline;
use crate::builds::code::TESTS;
use crate::lua::sandbox::Sandbox;

const MAX_TESTS: usize = 100;
/// How long one test may take.
const TEST_TIME: Duration = Duration::from_secs(5);
/// How much of the model and of the view stands below a test that failed, in characters.
const MAX_STATE: usize = 400;

const EXAMPLE: &str = "test(\"adds a trip\", function(app) app:send(\"add\") \
                       assert(#app.model.trips == 1) end)";

/// What came out of the tests.
#[derive(Default)]
pub struct Said {
    /// How many passed.
    pub passed: usize,
    pub printed: Vec<String>,
    /// The files that were the same as those of the task.
    pub same_as_task: Vec<String>,
}

pub fn run_tests(
    stage: &Stage,
    app: Running,
    ends: Instant,
    problems: &mut Problems,
    fits: &mut Fits,
) -> Said {
    let Some(source) = stage.files.get(TESTS) else {
        problems
            .add("", &format!("there are no tests. Write some in `{TESTS}`, such as {EXAMPLE}"));
        return Said::default();
    };
    let notebook = Rc::new(RefCell::new(Notebook::default()));
    let passed = run_all(stage, app, source, ends, &notebook, problems, fits);
    let passed = passed.unwrap_or_else(|error| {
        problems.add("", &without_kind(&error));
        0
    });
    let Notebook { printed, same_as_task, .. } = notebook.take();
    Said { passed, printed, same_as_task: same_as_task.into_iter().collect() }
}

fn run_all(
    stage: &Stage,
    app: Running,
    source: &str,
    ends: Instant,
    notebook: &Rc<RefCell<Notebook>>,
    problems: &mut Problems,
    fits: &mut Fits,
) -> Result<usize, OsError> {
    let sandbox = Sandbox::new()?;
    install(&sandbox, notebook)?;
    sandbox.run::<()>(TESTS, source, ())?;
    let tests = std::mem::take(&mut notebook.borrow_mut().tests);
    if tests.is_empty() {
        problems.add("", &format!("`{TESTS}` has no test. Write some, such as {EXAMPLE}"));
    }
    if tests.len() > MAX_TESTS {
        let text = format!("`{TESTS}` has {} tests, and only {MAX_TESTS} can run", tests.len());
        problems.add("", &text);
    }
    set_clock(&sandbox, &app.clock)?;
    let handle = Handle::new(app, sandbox.meter(), notebook.clone());
    let mut passed = 0;
    for (index, (name, test)) in tests.iter().take(MAX_TESTS).enumerate() {
        if Instant::now() > ends {
            let left = tests.len() - index;
            problems.add("", &format!("out of time: {left} tests did not run, from {name:?} on"));
            break;
        }
        notebook.borrow_mut().test = name.clone();
        match run_one(stage, &sandbox, &handle, (name, test), ends, fits) {
            Ok(()) => passed += 1,
            Err(error) => problems.add(&format!("test {name:?}"), &error),
        }
    }
    Ok(passed)
}

/// Runs one test with a new window of the app.
fn run_one(
    stage: &Stage,
    sandbox: &Sandbox,
    handle: &Handle,
    (name, test): (&str, &Function),
    ends: Instant,
    fits: &mut Fits,
) -> Result<(), String> {
    handle
        .restart(stage, ends.min(Instant::now() + TEST_TIME))
        .map_err(|error| format!("when the app opens: {error}"))?;
    let result = sandbox.call::<LuaValue>(test, handle.clone());
    let result = result
        .map_err(|error| with_line(&without_kind(&error), &stage.files[TESTS]))
        .and_then(|_| handle.check_error());
    let mut app = handle.app.borrow_mut();
    fits.look(&format!("In the test {name:?}"), std::mem::take(&mut app.views));
    result.map_err(|error| {
        let (model, view) = (app.model().to_string(), outline(&app.view));
        let (model, view) = (short(&model, MAX_STATE), short(&view, MAX_STATE));
        format!("{error}\nThe model then: {model}\nThe view then:\n{view}")
    })
}

fn without_kind(error: &OsError) -> String {
    error.to_string().replace("Lua error: ", "")
}

/// Adds the line of the test that an error is from.
fn with_line(error: &str, source: &str) -> String {
    let place = error.strip_prefix(TESTS).and_then(|rest| rest.strip_prefix(':'));
    let number = place.and_then(|rest| rest.split(':').next()?.parse::<usize>().ok());
    let line = number.and_then(|number| source.lines().nth(number.checked_sub(1)?));
    match line {
        Some(line) => format!("{error}\n  {}", short(line.trim(), 200)),
        None => error.into(),
    }
}

//! The tasks in `evals/`: a person asks the agent for something in the real program, and then the files
//! are looked at. `evals/README.md` says how a task is written.
//!
//! - Usually the answers of a model come from a recording, so this costs nothing and is always the same.
//! - With `SALMOS_EVAL_MODEL`, the name of a program, that program answers, and the answers are recorded.
//!
//! - With `SALMOS_EVAL_MODEL=gateway`, the model of the variables for `--brain http` answers, such as `SALMOS_MODEL`.
//!   `SALMOS_EVAL_TIMES` says how often it does each task, because a model that did it once can fail the next time.
//! - With `SALMOS_EVALS`, the tasks are those in that folder, such as the ones for apps of another repository.
//!
//! [`salmos`] starts the program and plays the person, [`model`] is who answers, and [`checks`] looks at
//! what came out.

mod apps;
mod checks;
mod model;
mod salmos;
mod widgets;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{env, fs, thread};

use model::Model;
use salmos::{Report, Salmos};

const AT_ONCE: usize = 4;
/// Providers count the tokens of a minute, and whoever has to wait for new ones looks slow.
const LIVE_AT_ONCE: usize = 1;

/// One task with whoever answers it.
struct Run {
    task: PathBuf,
    /// The recording, unless a program answers.
    recording: Option<PathBuf>,
    /// Which try of a live model this is.
    time: usize,
}

impl Run {
    fn name(&self) -> String {
        let name = |path: &Path| path.file_stem().unwrap().to_string_lossy().into_owned();
        let model = self.recording.as_deref().map_or_else(|| format!("live {}", self.time), name);
        format!("{} ({model})", name(&self.task))
    }

    /// Lets the person do what the task says, and then checks it.
    fn go(&self) -> Result<Report, String> {
        let text = fs::read_to_string(self.task.join("task.txt")).map_err(|e| e.to_string())?;
        let lines =
            || text.lines().map(str::trim).filter(|it| !it.is_empty() && !it.starts_with('#'));
        let steps = lines().take_while(|line| *line != "check");
        let checks = lines().skip_while(|line| *line != "check").skip(1);
        let folder = Folder::new(&self.name());
        copy(&self.task.join("files"), &folder.path.join("files"));
        let model = match &self.recording {
            Some(recording) => Model::recorded(recording)?,
            None => match env::var("SALMOS_EVAL_MODEL").unwrap().as_str() {
                "gateway" => Model::gateway(&folder.path)?,
                program => Model::program(program, &folder.path)?,
            },
        };
        let mut salmos = Salmos::start(&folder.path.join("files"), &folder.path, model)?;
        for step in steps {
            // An app that is kept first, because that is no part of what the person does.
            let app =
                step.strip_prefix("app ").map(|names| install(&self.task, names)).transpose()?;
            salmos
                .step(app.as_deref().unwrap_or(step))
                .map_err(|problem| format!("{step}: {problem}"))?;
        }
        let report = salmos.end()?;
        let before = self.task.join("files");
        let problems = checks::check(checks, &report, &before, &folder.path);
        if problems.is_empty() {
            Ok(report)
        } else {
            Err(format!("{}\n  {report}", problems.join("\n  ")))
        }
    }
}

/// `<folder>` or `<folder> <file>`: an app beside the tasks, and what it remembers.
fn install(task: &Path, names: &str) -> Result<String, String> {
    let mut names = names.split_whitespace();
    let folder = task.join("../..").join(names.next().ok_or("the folder of an app")?);
    apps::install(&folder, names.next().map(|name| task.join(name)).as_deref())
}

/// Where a task happens. With `SALMOS_EVAL_KEEP` it is still there afterwards.
struct Folder {
    path: PathBuf,
    _until_the_end: Option<tempfile::TempDir>,
}

impl Folder {
    fn new(name: &str) -> Self {
        if let Ok(keep) = env::var("SALMOS_EVAL_KEEP") {
            let path = Path::new(&keep).join(name);
            assert!(!path.exists(), "{} is there already", path.display());
            return Folder { path, _until_the_end: None };
        }
        let folder = tempfile::tempdir().unwrap();
        Folder { path: folder.path().into(), _until_the_end: Some(folder) }
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    // A task can be without files.
    for entry in from.read_dir().into_iter().flatten().map(Result::unwrap) {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Everything in a folder, in the order of the names.
fn list(folder: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = folder.read_dir().unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    paths
}

fn is_live() -> bool {
    env::var("SALMOS_EVAL_MODEL").is_ok()
}

/// Every task with each of its recordings, or once for a live model.
fn all_runs() -> Vec<Run> {
    let wanted = env::var("SALMOS_EVAL").unwrap_or_default();
    let times = env::var("SALMOS_EVAL_TIMES").map_or(1, |times| times.parse().unwrap());
    let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../evals");
    let tasks = list(&env::var("SALMOS_EVALS").map_or(ours, PathBuf::from));
    let tasks = tasks.into_iter().filter(|it| it.join("task.txt").exists());
    let tasks = tasks.filter(|it| it.file_name().unwrap().to_string_lossy().contains(&wanted));
    let runs = tasks.flat_map(|task| {
        if is_live() {
            let live = |time| Run { task: task.clone(), recording: None, time };
            return (1..=times).map(live).collect::<Vec<_>>();
        }
        let recordings =
            list(&task).into_iter().filter(|it| it.extension().is_some_and(|it| it == "jsonl"));
        recordings.map(|it| Run { task: task.clone(), recording: Some(it), time: 1 }).collect()
    });
    runs.collect()
}

#[test]
fn the_agent_does_what_the_person_wants() {
    let runs = all_runs();
    let (next, failed) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    thread::scope(|scope| {
        for _ in 0..if is_live() { LIVE_AT_ONCE } else { AT_ONCE } {
            scope.spawn(|| {
                while let Some(run) = runs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match run.go() {
                        Ok(report) => println!("ok      {}: {report}", run.name()),
                        Err(problem) => {
                            println!("FAILED  {}\n  {problem}", run.name());
                            failed.lock().unwrap().push(format!("{}\n  {problem}", run.name()));
                        }
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    assert!(failed.is_empty(), "{} of {} failed\n{}", failed.len(), runs.len(), failed.join("\n"));
}

//! Finds everything that a confined program started, and ends it. A process group is not enough, because a program can put
//! its commands into groups of their own, and those could go on with the files when the program is gone.
//!
//! From Linux 6.12 on, a confined program can only end what has the same limits. So a thread with these limits, the
//! [`Family::keeper`], tries to end every program, and Linux lets it end exactly those of this command, however they hide. In an
//! older Linux we look for parents and for a variable, and a program that hides on purpose can stay.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};

/// A program that was ended needs a moment to go, and can start others until then. One that waits for a broken disk
/// never goes.
const PATIENCE: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_millis(1);

/// Programs to end, and where to say which of them it could reach.
type Task = (Vec<u32>, Sender<Vec<u32>>);

/// All programs with the limits of one command.
#[derive(Clone)]
pub struct Family {
    /// The folder in their variables, which no other program has.
    private: PathBuf,
    born: Arc<OnceLock<Born>>,
}

struct Born {
    /// When the first one could start, in the time of the system. An older program is never one of them.
    since: u64,
    /// The thread with the same limits, on a Linux where that helps.
    keeper: Option<Mutex<Sender<Task>>>,
}

/// One line of the list of all programs.
struct Entry {
    state: char,
    parent: u32,
    since: u64,
}

impl Family {
    pub fn new(private: &Path) -> Self {
        Family { private: private.into(), born: Arc::default() }
    }

    /// Call it on the thread that has just got the limits, before it starts anything. `since` is from [`now`].
    pub fn begin(&self, since: u64, has_borders: bool) -> io::Result<()> {
        let keeper = has_borders.then(keeper).transpose()?.map(Mutex::new);
        self.born.get_or_init(|| Born { since, keeper });
        Ok(())
    }

    /// Ends the program with the number `first` and all that came from it, and waits until they are gone.
    pub fn end(&self, first: u32) {
        let Some(born) = self.born.get() else { return };
        let mut known = BTreeSet::from([first]);
        let until = Instant::now() + PATIENCE;
        while self.end_once(born, &mut known) && Instant::now() < until {
            thread::sleep(PAUSE);
        }
    }

    /// Returns whether there was any.
    fn end_once(&self, born: &Born, known: &mut BTreeSet<u32>) -> bool {
        let ours = std::process::id();
        let all = fs::read_dir("/proc").into_iter().flatten().flatten();
        let ids: BTreeSet<u32> =
            all.filter_map(|it| it.file_name().to_str()?.parse().ok()).collect();
        let mut running = Vec::new();
        // Whoever is younger usually has a larger number, so its parent is known by then.
        for id in ids {
            let Some(entry) = entry_of(&format!("/proc/{id}/stat")) else { continue };
            if id == ours || entry.since < born.since {
                continue;
            }
            let is_known = born.keeper.is_some()
                || known.contains(&id)
                || known.contains(&entry.parent)
                || self.is_in_variables_of(id);
            if is_known {
                known.insert(id);
            }
            // A child that was ended stays in the list until somebody asks how, and doesn't count.
            if is_known && !matches!(entry.state, 'Z' | 'X') {
                running.push(id);
            }
        }
        if running.is_empty() {
            return false;
        }
        match &born.keeper {
            Some(keeper) => {
                let (answer, reached) = channel();
                let keeper = keeper.lock().unwrap_or_else(PoisonError::into_inner);
                let is_asked = keeper.send((running, answer)).is_ok();
                is_asked && reached.recv().is_ok_and(|reached| !reached.is_empty())
            }
            None => !end_all(running).is_empty(),
        }
    }

    fn is_in_variables_of(&self, id: u32) -> bool {
        let variables = fs::read(format!("/proc/{id}/environ")).unwrap_or_default();
        let mut variables = variables.split(|byte| *byte == 0);
        variables.any(|it| it.strip_prefix(b"TMPDIR=") == Some(self.private.as_os_str().as_bytes()))
    }
}

/// When this thread began, in the time that Linux has for programs.
pub fn now() -> io::Result<u64> {
    let entry = entry_of("/proc/thread-self/stat");
    entry.map(|it| it.since).ok_or_else(|| io::Error::other("there is no /proc"))
}

/// A thread with the limits of the one that calls this. It ends with the family.
fn keeper() -> io::Result<Sender<Task>> {
    let (sender, tasks): (_, Receiver<Task>) = channel();
    thread::Builder::new().spawn(move || {
        for (ids, answer) in tasks {
            let _ = answer.send(end_all(ids));
        }
    })?;
    Ok(sender)
}

/// Returns those that this thread may end.
fn end_all(ids: Vec<u32>) -> Vec<u32> {
    let end = |id: &u32| {
        let id = i32::try_from(*id).ok().and_then(Pid::from_raw);
        id.is_some_and(|id| kill_process(id, Signal::KILL).is_ok())
    };
    ids.into_iter().filter(end).collect()
}

/// From a line such as `12 (a name) S 1 …`. The name can have anything in it.
fn entry_of(place: &str) -> Option<Entry> {
    let line = fs::read_to_string(place).ok()?;
    let words: Vec<&str> = line.rsplit_once(')')?.1.split_whitespace().collect();
    Some(Entry {
        state: words.first()?.chars().next()?,
        parent: words.get(1)?.parse().ok()?,
        since: words.get(19)?.parse().ok()?,
    })
}

//! Finds everything that a confined program started, and ends it. A process group is not enough, because a program can put
//! its commands into groups of their own, and those could go on with the files when the program is gone.
//!
//! From Linux 6.12 on, a confined program can only end what has the same limits. So a thread with these limits, the
//! [`Family::keeper`], tries to end every program, and Linux lets it end exactly those of this command, however they hide. In an
//! older Linux we look for parents and for a variable, and a program that hides on purpose can stay.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

/// A program that was ended needs a moment to go, and can start others until then. One that waits for a broken disk
/// never goes.
const PATIENCE: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_millis(1);
/// A program has no variables for a moment while it becomes another one. After so many looks it really has none.
const LOOKS: u32 = 20;
/// The newest numbers, where the successor of a program is that ends all the time.
const NEWEST: u32 = 64;

/// Programs to end, and where to say whether it could reach any.
type Task = (Vec<u32>, Sender<bool>);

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

/// What we know from the looks before.
struct Seen {
    ours: BTreeSet<u32>,
    /// How often a program had no variables.
    bare: BTreeMap<u32, u32>,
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
        let mut seen = Seen { ours: BTreeSet::from([first]), bare: BTreeMap::new() };
        let until = Instant::now() + PATIENCE;
        while self.end_once(born, &mut seen) && Instant::now() < until {
            thread::sleep(PAUSE);
        }
    }

    /// Returns whether there was any, or could be one that it missed.
    fn end_once(&self, born: &Born, seen: &mut Seen) -> bool {
        let salmos = std::process::id();
        let newest = newest();
        if let (Some(keeper), Some(newest)) = (&born.keeper, newest) {
            // Before the slow look at all of them, or a program that ends all the time is always one step ahead.
            let near = newest.saturating_sub(NEWEST)..=newest.saturating_add(NEWEST);
            ask(keeper, near.filter(|id| *id != salmos).collect());
        }
        let all = fs::read_dir("/proc").into_iter().flatten().flatten();
        let ids: BTreeSet<u32> =
            all.filter_map(|it| it.file_name().to_str()?.parse().ok()).collect();
        let (mut running, mut is_unsure) = (Vec::new(), false);
        // Whoever is younger usually has a larger number, so its parent is known by then.
        for id in ids {
            let Some(entry) = entry_of(&format!("/proc/{id}/stat")) else { continue };
            if id == salmos || entry.since < born.since {
                continue;
            }
            // A child that was ended stays in the list until somebody asks how, and doesn't count.
            let is_over = matches!(entry.state, 'Z' | 'X');
            let is_ours = born.keeper.is_some()
                || seen.ours.contains(&id)
                || seen.ours.contains(&entry.parent)
                || match self.is_in_variables_of(id) {
                    Some(is_in) => is_in,
                    None => {
                        let looks = seen.bare.entry(id).or_default();
                        *looks += 1;
                        is_unsure |= !is_over && *looks < LOOKS;
                        false
                    }
                };
            if is_ours {
                seen.ours.insert(id);
                if !is_over {
                    running.push(id);
                }
            }
        }
        let any = !running.is_empty()
            && match &born.keeper {
                Some(keeper) => ask(keeper, running),
                None => end_all(running),
            };
        // One that started since can have come from one that was still there.
        any || is_unsure || newest != self::newest()
    }

    /// `None` when the program has no variables.
    fn is_in_variables_of(&self, id: u32) -> Option<bool> {
        let Ok(variables) = fs::read(format!("/proc/{id}/environ")) else { return Some(false) };
        if variables.is_empty() {
            return None;
        }
        let mut variables = variables.split(|byte| *byte == 0);
        let ours = self.private.as_os_str().as_bytes();
        Some(variables.any(|it| it.strip_prefix(b"TMPDIR=") == Some(ours)))
    }
}

/// The number of the program or thread that started last.
fn newest() -> Option<u32> {
    fs::read_to_string("/proc/loadavg").ok()?.split_whitespace().last()?.parse().ok()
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

/// Returns whether the keeper could reach any of them.
fn ask(keeper: &Mutex<Sender<Task>>, ids: Vec<u32>) -> bool {
    let (answer, reached) = channel();
    let keeper = keeper.lock().unwrap_or_else(PoisonError::into_inner);
    keeper.send((ids, answer)).is_ok() && reached.recv().unwrap_or(false)
}

/// Ends those that this thread may end, and returns whether there was any.
fn end_all(ids: Vec<u32>) -> bool {
    let end = |id: u32| {
        let id = i32::try_from(id).ok().and_then(Pid::from_raw)?;
        // Unlike `kill`, this refuses the number of a thread, which could be one of SalmOS.
        let program = pidfd_open(id, PidfdFlags::empty()).ok()?;
        pidfd_send_signal(program, Signal::KILL).ok()
    };
    ids.into_iter().filter_map(end).count() > 0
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

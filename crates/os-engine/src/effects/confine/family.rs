//! Finds everything that a confined program started. A process group is not enough, because a program can put
//! its commands into groups of their own, and those could go on with the files when the program is gone.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use rustix::process::{Pid, Signal, kill_process};

/// A program can start others while they are ended.
const ROUNDS: usize = 5;

/// Ends the program with the number `first` and all that came from it. `private` is the folder in its variables,
/// which no other program has.
pub fn end(first: u32, private: &Path) {
    let mut family = BTreeSet::from([first]);
    for _ in 0..ROUNDS {
        let found = find(&mut family, private);
        if found.is_empty() {
            return;
        }
        for id in found {
            let id = i32::try_from(id).ok().and_then(Pid::from_raw);
            let _ = id.map(|id| kill_process(id, Signal::KILL));
        }
    }
}

/// Those that still run. A child that was ended stays in the list until somebody asks how, and doesn't count.
fn find(family: &mut BTreeSet<u32>, private: &Path) -> Vec<u32> {
    let ids = fs::read_dir("/proc").into_iter().flatten().flatten();
    let ids: BTreeSet<u32> = ids.filter_map(|it| it.file_name().to_str()?.parse().ok()).collect();
    let mut found = Vec::new();
    // Whoever is younger usually has a larger number, so its parent is known by then.
    for id in ids {
        let Some((state, parent)) = state_of(id) else { continue };
        if family.contains(&id) || family.contains(&parent) || has_folder(id, private) {
            family.insert(id);
            if !matches!(state, 'Z' | 'X') {
                found.push(id);
            }
        }
    }
    found
}

/// The state and the parent, from a line such as `12 (a name) S 1 …`. The name can have anything in it.
fn state_of(id: u32) -> Option<(char, u32)> {
    let line = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
    let mut words = line.rsplit_once(')')?.1.split_whitespace();
    Some((words.next()?.chars().next()?, words.next()?.parse().ok()?))
}

fn has_folder(id: u32, private: &Path) -> bool {
    let variables = fs::read(format!("/proc/{id}/environ")).unwrap_or_default();
    let mut variables = variables.split(|byte| *byte == 0);
    variables.any(|it| it.strip_prefix(b"TMPDIR=") == Some(private.as_os_str().as_bytes()))
}

//! What SalmOS takes of this computer: its own process, and the programs that it started.

use std::collections::HashMap;

use os_core::{Own, Share};
use sysinfo::{Pid, Process, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::browser::PROFILE;

/// Looks at all processes, because only that shows who started which. It has to be one look: the time
/// on the processor is counted from the look before.
pub fn refresh(system: &mut System) {
    let what = ProcessRefreshKind::nothing()
        .without_tasks()
        .with_cpu()
        .with_memory()
        // A process changes its command when it becomes another program.
        .with_cmd(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
}

/// From the last two calls of [`refresh`].
pub fn measure(system: &System) -> Own {
    let salmos = Pid::from_u32(std::process::id());
    let mut children: HashMap<Pid, Vec<&Process>> = HashMap::new();
    for process in system.processes().values() {
        if let Some(parent) = process.parent() {
            children.entry(parent).or_default().push(process);
        }
    }
    let of = |pid: Pid| children.get(&pid).into_iter().flatten().copied();
    let (mut browser, mut others) = (Vec::new(), Vec::new());
    for child in of(salmos) {
        let mut family = vec![child];
        let mut next = 0;
        while let Some(process) = family.get(next) {
            family.extend(of(process.pid()));
            next += 1;
        }
        if is_browser(child) { browser.extend(family) } else { others.extend(family) }
    }
    let share =
        |family: &[&Process]| (!family.is_empty()).then(|| add(family, system.cpus().len()));
    let itself: Vec<&Process> = system.process(salmos).into_iter().collect();
    Own {
        salmos: share(&itself).unwrap_or_default(),
        browser: share(&browser),
        others: share(&others),
    }
}

fn is_browser(process: &Process) -> bool {
    process.cmd().iter().any(|part| part.to_string_lossy().contains(PROFILE))
}

/// The processes of one program share a part of their memory. That counts once here, or Chromium would
/// look twice as large as it is.
fn add(family: &[&Process], processors: usize) -> Share {
    let shared = |process: &Process| shared_memory(process).min(process.memory());
    let alone: u64 = family.iter().map(|process| process.memory() - shared(process)).sum();
    let together = family.iter().map(|process| shared(process)).max().unwrap_or(0);
    let processor: f32 = family.iter().map(|process| process.cpu_usage()).sum();
    Share { processor: processor / processors.max(1) as f32, memory: alone + together }
}

/// How much of the memory of a process others can use too.
#[cfg(target_os = "linux")]
fn shared_memory(process: &Process) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{}/status", process.pid()));
    let status = status.unwrap_or_default();
    // Such as `RssFile:     1234 kB`.
    let shared = status
        .lines()
        .filter_map(|line| line.strip_prefix("RssFile:").or_else(|| line.strip_prefix("RssShmem:")))
        .filter_map(|size| size.split_whitespace().next()?.parse::<u64>().ok());
    shared.sum::<u64>() * 1024
}

/// Windows says how much belongs to the process alone. More than that is shared.
#[cfg(windows)]
fn shared_memory(process: &Process) -> u64 {
    process.memory().saturating_sub(process.virtual_memory())
}

/// Nobody says it here.
#[cfg(not(any(target_os = "linux", windows)))]
fn shared_memory(_: &Process) -> u64 {
    0
}

#[cfg(all(test, unix))]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    #[test]
    fn the_browser_is_told_apart_from_other_programs() {
        // Both wait for a line, which never comes. The word after the command is only its name.
        let start = |name: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", "read line; :", name]).stdin(Stdio::piped()).spawn().unwrap()
        };
        let mut programs = [start(PROFILE), start("something")];
        let mut system = System::new().unwrap();
        refresh(&mut system);
        let own = measure(&system);
        for program in &mut programs {
            program.kill().unwrap();
            program.wait().unwrap();
        }
        let (browser, others) = (own.browser.unwrap(), own.others.unwrap());
        assert!(browser.memory > 0 && others.memory > 0);
        assert_eq!(own.total().memory, own.salmos.memory + browser.memory + others.memory);
    }
}

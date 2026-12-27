//! Measures how busy this computer is. A thread does it, because a slow disk can take its time. It
//! starts with the first question, and measures only when somebody asks.

mod own;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, channel, sync_channel};
use std::thread;

use os_core::{Gauge, Reading};
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, System};

/// The name that this computer has in its network. Empty when it has none.
pub fn computer_name() -> String {
    let name = sysinfo::System::host_name().unwrap_or_default();
    // Macs say `Laptop.local`.
    name.split('.').next().unwrap_or_default().to_string()
}

/// Measures the disk that has the folder `workspace`.
pub fn connect(workspace: PathBuf) -> Gauge {
    let mut meter: Option<(SyncSender<()>, Receiver<Reading>)> = None;
    Box::new(move || {
        let (ask, readings) = meter.get_or_insert_with(|| start(workspace.clone()));
        // When the thread is still busy with the last question, its answer is good enough.
        let _ = ask.try_send(());
        readings.try_recv().ok()
    })
}

fn start(workspace: PathBuf) -> (SyncSender<()>, Receiver<Reading>) {
    let (ask, asked) = sync_channel(1);
    let (answer, readings) = channel();
    thread::spawn(move || {
        let Ok(mut system) = System::new() else { return };
        // The processor is measured between two moments, so the first number needs a pause.
        system.refresh_cpu_usage();
        own::refresh(&mut system);
        thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);
        while asked.recv().is_ok() && answer.send(measure(&mut system, &workspace)).is_ok() {}
    });
    (ask, readings)
}

fn measure(system: &mut System, workspace: &Path) -> Reading {
    system.refresh_cpu_usage();
    system.refresh_memory();
    own::refresh(system);
    let (disk_used, disk_total) = disk_of(workspace).unwrap_or_default();
    Reading {
        processor: system.global_cpu_usage(),
        processors: thread::available_parallelism().map_or(1, usize::from),
        memory_used: system.used_memory(),
        memory_total: system.total_memory(),
        disk_used,
        disk_total,
        own: own::measure(system),
    }
}

/// How much of the disk is used, and how large it is.
#[cfg(unix)]
fn disk_of(folder: &Path) -> Option<(u64, u64)> {
    let disk = rustix::fs::statvfs(folder).ok()?;
    let total = disk.f_blocks.saturating_mul(disk.f_frsize);
    Some((total.saturating_sub(disk.f_bavail.saturating_mul(disk.f_frsize)), total))
}

#[cfg(windows)]
fn disk_of(folder: &Path) -> Option<(u64, u64)> {
    let folder = std::path::absolute(folder).ok()?;
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    let holds_it = disks.iter().filter(|disk| folder.starts_with(disk.mount_point()));
    let disk = holds_it.max_by_key(|disk| disk.mount_point().as_os_str().len())?;
    Some((disk.total_space().saturating_sub(disk.available_space()), disk.total_space()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_measurement_makes_sense() {
        let reading = measure(&mut System::new().unwrap(), Path::new("."));
        assert!((0.0..=100.0).contains(&reading.processor));
        assert!(reading.memory_used > 0 && reading.memory_used <= reading.memory_total);
        assert!(reading.disk_used <= reading.disk_total);
        assert!(reading.own.salmos.memory > 0);
    }
}

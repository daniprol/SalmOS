//! Notices when another program changes a file in the workspace, so that windows with files are
//! always up to date.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use ignore::gitignore::Gitignore;
use notify::event::ModifyKind;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use os_core::OsError;

/// Changes that are closer together than this are told once. A program that writes a hundred files
/// would otherwise have every window look a hundred times.
const PAUSE: Duration = Duration::from_millis(300);
/// After this time they are told even when they don't stop.
const LONGEST_WAIT: Duration = Duration::from_secs(2);

/// Calls `changed` when it starts to watch, and then each time after something in the folder changed.
/// What is hidden or named in the folder's `.gitignore` doesn't count: a build changes it all the
/// time. Links are not followed, because they can lead to the whole disk.
///
/// It needs a thread of its own. Large folders take a while, and it returns only when it fails.
pub fn watch(folder: &Path, changed: impl Fn()) -> Result<(), OsError> {
    let failed = |error: notify::Error| OsError::File(format!("can't watch the files: {error}"));
    let folder = folder.canonicalize().map_err(|error| failed(notify::Error::io(error)))?;
    let (sender, events) = channel();
    let tell_us = move |event: notify::Result<Event>| {
        // It fails when nobody listens anymore.
        let _ = event.map(|event| sender.send(event));
    };
    let config = Config::default().with_follow_symlinks(false);
    let mut watcher = RecommendedWatcher::new(tell_us, config).map_err(failed)?;
    watcher.watch(&folder, RecursiveMode::Recursive).map_err(failed)?;
    changed();
    tell(&folder, &events, changed);
    Ok(())
}

/// Ends when nobody sends events anymore.
fn tell(folder: &Path, events: &Receiver<Event>, changed: impl Fn()) {
    while let Ok(event) = events.recv() {
        // Read again each time, because this file can change too.
        let (ignored, _) = Gitignore::new(folder.join(".gitignore"));
        if !matters(&event, folder, &ignored) {
            continue;
        }
        let latest = Instant::now() + LONGEST_WAIT;
        let mut until = Instant::now() + PAUSE;
        while let Some(rest) = until.min(latest).checked_duration_since(Instant::now()) {
            match events.recv_timeout(rest) {
                Ok(event) if matters(&event, folder, &ignored) => until = Instant::now() + PAUSE,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        changed();
    }
}

fn matters(event: &Event, folder: &Path, ignored: &Gitignore) -> bool {
    let is_change = match event.kind {
        EventKind::Create(_) | EventKind::Remove(_) => true,
        EventKind::Modify(kind) => !matches!(kind, ModifyKind::Metadata(_)),
        // Reading a file is an event too, and windows read files after each change.
        _ => false,
    };
    let is_visible = |path: &PathBuf| {
        let Ok(inside) = path.strip_prefix(folder) else { return false };
        let is_hidden = inside.iter().any(|part| part.to_string_lossy().starts_with('.'));
        !is_hidden && !ignored.matched_path_or_any_parents(inside, path.is_dir()).is_ignore()
    };
    is_change && event.paths.iter().any(is_visible)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::mpsc::sync_channel;
    use std::{fs, thread};

    use notify::event::{AccessKind, CreateKind};

    use super::*;

    #[test]
    fn only_visible_changes_matter() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(".gitignore"), "target/\n").unwrap();
        let (ignored, _) = Gitignore::new(folder.path().join(".gitignore"));
        let created = EventKind::Create(CreateKind::File);
        for (kind, path, expected) in [
            (created, "a.txt", true),
            (EventKind::Access(AccessKind::Read), "a.txt", false),
            (created, ".trash/a.txt", false),
            (created, "target/debug/a.o", false),
            (created, "notes/target.txt", true),
        ] {
            let event = Event::new(kind).add_path(folder.path().join(path));
            assert_eq!(matters(&event, folder.path(), &ignored), expected, "{path}");
        }
    }

    #[test]
    fn a_new_file_is_noticed_and_links_are_not_followed() {
        let (folder, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        #[cfg(unix)]
        std::os::unix::fs::symlink(elsewhere.path(), folder.path().join("link")).unwrap();
        let (sender, told) = channel();
        let path = folder.path().to_path_buf();
        thread::spawn(move || watch(&path, || sender.send(()).unwrap_or_default()));
        let is_told = || told.recv_timeout(Duration::from_secs(20)).is_ok();
        assert!(is_told(), "it watches now");
        fs::write(elsewhere.path().join("a.txt"), "x").unwrap();
        assert!(told.recv_timeout(PAUSE * 2).is_err());
        fs::write(folder.path().join("a.txt"), "x").unwrap();
        assert!(is_told());
    }

    #[test]
    fn a_program_that_never_stops_writing_hides_nothing() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(".gitignore"), "target/\n").unwrap();
        let created = |path: &str| {
            Event::new(EventKind::Create(CreateKind::File)).add_path(folder.path().join(path))
        };
        for noise in ["target/a.o", "a.log"] {
            let (sender, events) = sync_channel(1);
            let is_told = AtomicBool::new(false);
            sender.send(created("a.txt")).unwrap();
            let noise = created(noise);
            thread::scope(|scope| {
                let (folder, is_told) = (folder.path(), &is_told);
                scope.spawn(move || tell(folder, &events, || is_told.store(true, Relaxed)));
                // Ends only because it was told.
                while !is_told.load(Relaxed) {
                    sender.send(noise.clone()).unwrap();
                }
                drop(sender);
            });
        }
    }
}

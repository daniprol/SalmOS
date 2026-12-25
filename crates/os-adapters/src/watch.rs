//! Notices when another program changes a file in the workspace, so that windows with files are
//! always up to date.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use ignore::gitignore::Gitignore;
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use os_core::OsError;

/// Changes that are closer together than this are told once. A program that writes a hundred files
/// would otherwise have every window look a hundred times.
const PAUSE: Duration = Duration::from_millis(300);

/// Watches as long as it exists.
pub struct FileWatcher {
    _watcher: RecommendedWatcher,
}

/// Calls `changed` on another thread after something in the folder changed. What is hidden or named
/// in the folder's `.gitignore` doesn't count: a build changes it all the time.
pub fn watch(folder: &Path, changed: impl Fn() + Send + 'static) -> Result<FileWatcher, OsError> {
    let failed = |error: notify::Error| OsError::File(format!("can't watch the files: {error}"));
    let folder = folder.canonicalize().map_err(|error| failed(notify::Error::io(error)))?;
    let (sender, events) = channel();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        // It fails when nobody listens anymore.
        let _ = event.map(|event| sender.send(event));
    })
    .map_err(failed)?;
    watcher.watch(&folder, RecursiveMode::Recursive).map_err(failed)?;
    thread::spawn(move || tell(&folder, &events, changed));
    Ok(FileWatcher { _watcher: watcher })
}

/// Ends when the watcher is gone.
fn tell(folder: &Path, events: &Receiver<Event>, changed: impl Fn()) {
    while let Ok(event) = events.recv() {
        // Read again each time, because this file can change too.
        let (ignored, _) = Gitignore::new(folder.join(".gitignore"));
        if !matters(&event, folder, &ignored) {
            continue;
        }
        loop {
            match events.recv_timeout(PAUSE) {
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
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
    use std::fs;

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
    fn a_new_file_is_noticed() {
        let folder = tempfile::tempdir().unwrap();
        let (sender, told) = channel();
        let _watcher = watch(folder.path(), move || sender.send(()).unwrap()).unwrap();
        fs::write(folder.path().join("a.txt"), "x").unwrap();
        assert!(told.recv_timeout(Duration::from_secs(20)).is_ok());
    }
}

//! Files that the person drags here from another program. The computer tells about them one by one, and never where
//! the mouse is, so this collects them and [`Pointer`] looks for the mouse.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use os_core::{Handed, Held};

use super::pointer::Pointer;

/// How often to look where the mouse is.
const LOOKS: Duration = Duration::from_millis(40);

#[derive(Default)]
pub struct Dropping {
    /// Those over the window, as the person sees them.
    held: Vec<Held>,
    dropped: Vec<PathBuf>,
    pointer: Option<Pointer>,
    looks_at: Option<Instant>,
}

impl Dropping {
    /// One of them came over the window.
    pub fn hover(&mut self, path: PathBuf) {
        self.held.push(Handed::Path(path).look());
        self.pointer.get_or_insert_with(Pointer::find);
        self.looks_at = Some(Instant::now());
    }

    /// The person took them away again.
    pub fn leave(&mut self) {
        *self = Dropping::default();
    }

    /// They let go of one of them.
    pub fn drop(&mut self, path: PathBuf) {
        if self.dropped.is_empty() {
            self.held.clear();
        }
        self.held.push(Handed::Path(path.clone()).look());
        self.dropped.push(path);
        self.pointer.get_or_insert_with(Pointer::find);
    }

    pub fn pointer(&self) -> Option<&Pointer> {
        self.pointer.as_ref()
    }

    /// The files, when it is time to look where they are.
    pub fn held(&mut self, now: Instant) -> Option<Vec<Held>> {
        if self.dropped.is_empty() && self.looks_at.is_none_or(|at| at > now) {
            return None;
        }
        self.looks_at = Some(now + LOOKS);
        Some(self.held.clone())
    }

    pub fn looks_at(&self) -> Option<Instant> {
        self.looks_at
    }

    /// All that the person let go of. Then nobody holds anything any more.
    pub fn take(&mut self) -> Vec<Handed> {
        if self.dropped.is_empty() {
            return Vec::new();
        }
        std::mem::take(self).dropped.into_iter().map(Handed::Path).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_come_one_by_one_and_go_in_together() {
        let mut dropping = Dropping::default();
        assert!(dropping.take().is_empty());
        let names = ["a.pdf", "b.pdf"];
        names.iter().for_each(|name| dropping.hover(name.into()));
        assert_eq!(dropping.held(Instant::now()).unwrap().len(), 2);
        names.iter().for_each(|name| dropping.drop(name.into()));
        let held = dropping.held(Instant::now()).unwrap();
        assert_eq!(held.iter().map(|it| &*it.name).collect::<Vec<_>>(), names);
        assert_eq!(dropping.take(), names.map(|name| Handed::Path(name.into())));
        assert!(dropping.looks_at().is_none(), "nobody holds anything now");
    }

    #[test]
    fn files_that_leave_the_window_are_forgotten() {
        let mut dropping = Dropping::default();
        dropping.hover("a.pdf".into());
        dropping.leave();
        assert!(dropping.held(Instant::now()).is_none() && dropping.take().is_empty());
    }
}

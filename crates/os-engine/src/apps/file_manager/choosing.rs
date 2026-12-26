//! Which entries are selected. They are kept by name, because a new listing can have other rows.

use os_core::{Command, Message};

use super::{Entry, Model};
use crate::apps::widgets::chosen_rows;

impl Model {
    /// A click or a key on the rows. `selected` is there when a person can select several.
    pub fn choose(&mut self, msg: &Message) -> Vec<Command> {
        let index = msg.index("index");
        if msg.text("dropped").is_some() {
            let folder = index.and_then(|index| self.entries.get(index));
            let folder = folder.filter(|entry| entry.is_dir).map(|entry| self.path_of(&entry.name));
            return folder.map(|folder| self.move_into(&folder)).unwrap_or_default();
        }
        let is_double_click = msg.payload.get("open").is_some();
        let names = chosen_rows(msg).into_iter().filter_map(|row| self.entries.get(row));
        let names = names.map(|entry| entry.name.clone()).collect();
        self.cursor = index.and_then(|index| self.entries.get(index)).map(|it| it.name.clone());
        self.arrived.clear();
        (self.problem, self.naming) = (None, None);
        self.select(names);
        if is_double_click { self.open() } else { self.read_selected() }
    }

    pub fn select(&mut self, names: Vec<String>) {
        if names != self.selected {
            (self.selected, self.preview) = (names, None);
        }
    }

    /// The selected entries, from the top to the bottom.
    pub fn chosen(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| self.selected.contains(&entry.name))
    }

    /// The selected entry, when it is only one.
    pub fn only_chosen(&self) -> Option<&Entry> {
        let mut chosen = self.chosen();
        chosen.next().filter(|_| chosen.next().is_none())
    }

    pub fn chosen_paths(&self) -> Vec<String> {
        self.chosen().map(|entry| self.path_of(&entry.name)).collect()
    }

    /// Something new is here because of the person, so it is selected as soon as the listing has it.
    pub fn arrives(&mut self, path: &str) {
        let (folder, name) = path.rsplit_once('/').unwrap_or((super::ROOT, path));
        if folder == self.folder {
            self.cursor = None;
            self.arrived.push(name.into());
        }
    }

    /// Keeps the selection as long as the files exist. When all of them are gone, the next one is
    /// selected, so that the keyboard can go on from there.
    pub fn select_in(&self, new: &[Entry]) -> Vec<String> {
        let is_there = |name: &&String| new.iter().any(|entry| entry.name == **name);
        let arrived: Vec<String> = self.arrived.iter().filter(is_there).cloned().collect();
        if !arrived.is_empty() {
            return arrived;
        }
        let kept: Vec<String> = self.selected.iter().filter(is_there).cloned().collect();
        let last = self.entries.iter().rposition(|entry| self.selected.contains(&entry.name));
        let Some(last) = last.filter(|_| kept.is_empty()) else { return kept };
        let after = self.entries[last..].iter();
        let before = self.entries[..last].iter().rev();
        let next = after.chain(before).map(|entry| &entry.name).find(is_there);
        next.cloned().into_iter().collect()
    }
}

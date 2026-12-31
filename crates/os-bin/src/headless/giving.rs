//! The commands that bring files from outside of the workspace, as the person does when they drop them on the window
//! or paste them.

use std::path::Path;

use os_core::{Handed, Held, Target};

use super::Headless;
use super::commands::{Answer, news, text};

const HOW: &str = "it needs files and a place: `drop a.pdf, b.pdf to mail`";

impl Headless {
    pub(super) fn hold_files(&mut self, rest: &str) -> Answer {
        self.hold_there(rest)?;
        let held = self.look()?.controller.view.held.as_ref();
        Ok(held.map(|held| held.words.join("\n")).unwrap_or_default())
    }

    pub(super) fn drop_files(&mut self, rest: &str) -> Answer {
        let files = self.hold_there(rest)?;
        let target = self.look()?.controller.let_go_of_files();
        self.take_in(target.ok_or("nothing takes files there now")?, files)
    }

    pub(super) fn paste_files(&mut self, files: &str) -> Answer {
        let files = self.read_files(files)?;
        let desktop = self.desktop();
        let target = self.look()?.controller.paste_target(&desktop);
        self.take_in(target.ok_or("a paste is only for text there")?, files)
    }

    fn take_in(&mut self, target: Target, files: Vec<Handed>) -> Answer {
        let known = news(&self.desktop());
        self.runtime.take_in(target, files);
        self.outcome(&known)
    }

    fn hold_there(&mut self, rest: &str) -> Result<Vec<Handed>, String> {
        let (files, place) = rest.rsplit_once(" to ").ok_or(HOW)?;
        let files = self.read_files(files)?;
        // A window is a widget of itself.
        let whole = format!("{place} {place}");
        let at = self.find_place(if place.contains(' ') { place } else { &whole })?;
        let held: Vec<Held> = files.iter().map(Handed::look).collect();
        self.look()?.hold_files(held, at);
        Ok(files)
    }

    /// Whoever answers as the model is not the person, and must not bring files of the person in.
    fn read_files(&self, files: &str) -> Result<Vec<Handed>, String> {
        if self.guest_files.is_some() || self.devices.is_away() {
            return Err("only the person can do that, at their own computer".into());
        }
        let handed = |file: &str| match Path::new(file.trim()) {
            path if path.exists() => std::path::absolute(path).map(Handed::Path).map_err(text),
            path => Err(format!("there is no `{}`", path.display())),
        };
        files.split(',').map(handed).collect()
    }
}

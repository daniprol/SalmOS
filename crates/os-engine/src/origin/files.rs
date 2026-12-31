//! Foreign content in files, and in what a shell command says and writes.

use std::cell::RefCell;

use os_core::{ChangeKind, Command, Source};

use super::add_all;
use super::marks::PACKAGES;
use crate::apps::DRAWER_ID;
use crate::documents::in_copy;
use crate::effects::Request;
use crate::effects::paper::is_paper;
use crate::permissions::commands::{Origin, folder_of, installs, origin, script_of};
use crate::runtime::Runtime;

/// What a project needs is still the person's own list after an installation. The packages are not.
const LISTS: [&str; 10] = [
    "Cargo.lock",
    "Cargo.toml",
    "package-lock.json",
    "package.json",
    "pnpm-lock.yaml",
    "poetry.lock",
    "pyproject.toml",
    "requirements.txt",
    "uv.lock",
    "yarn.lock",
];

impl Runtime {
    pub(crate) fn foreign_file(&self, path: &str) -> Vec<Source> {
        if let Some((copy, _)) = in_copy(path) {
            let entry = self.branches.get(copy);
            return entry.map_or(Vec::new(), |it| it.branch.foreign.clone());
        }
        let path = self.real_path(path);
        let mut sources = self.marks.of_file(&path);
        add_all(&mut sources, self.being_written(&path));
        sources
    }

    /// The same for whoever reads what is in the file. Others made most PDFs and what is on most photos, and a page can have
    /// words that no person sees, so they count as foreign wherever the file is from.
    pub(crate) fn foreign_words(&self, path: &str) -> Vec<Source> {
        let mut sources = self.foreign_file(path);
        if sources.is_empty() && is_paper(path) {
            sources.push(Source::File { path: self.real_path(path) });
        }
        sources
    }

    /// The same for a folder that the person takes as a whole, such as one with a skill.
    pub(crate) fn foreign_folder(&self, path: &str) -> Vec<Source> {
        let mut sources = self.foreign_file(path);
        add_all(&mut sources, self.foreign_around(&self.real_path(path)));
        sources
    }

    /// The same for everything in a folder.
    fn foreign_around(&self, real_path: &str) -> Vec<Source> {
        let mut sources = self.marks.around(real_path);
        add_all(&mut sources, self.being_written(real_path));
        sources
    }

    /// A command that still runs may have written this. The file gets its mark only at the end.
    fn being_written(&self, real_path: &str) -> Vec<Source> {
        let mut sources = Vec::new();
        for request in self.writers_of(real_path) {
            let Command::RunShell { command, .. } = &request.command else { continue };
            add_all(&mut sources, self.foreign_of(request));
            // Without looking at files again, because those could be from this command too.
            if !origin(command, |_| true).files {
                add_all(&mut sources, vec![output_of(command)]);
            }
        }
        sources
    }

    /// Where the output of a command, or what it wrote, may be from. It is the command itself, or
    /// what is in the files that it names.
    fn foreign_of_command(&self, command: &str, is_own: impl Fn(Origin) -> bool) -> Vec<Source> {
        let named = RefCell::new(Vec::new());
        let is_in_reach = |path: &str| {
            let real = self.workspace.real(self.workspace.from_root(path));
            real.is_some_and(|real| {
                add_all(&mut named.borrow_mut(), self.foreign_around(&real));
                true
            })
        };
        if is_own(origin(command, is_in_reach)) {
            return named.into_inner();
        }
        vec![output_of(command)]
    }

    /// What the output of a command has that is not from the person.
    pub(crate) fn foreign_output(&self, command: &str) -> Vec<Source> {
        let folders = RefCell::new(Vec::new());
        let is_own = |path: &str| {
            let real = self.workspace.real(self.workspace.from_root(path));
            real.is_some_and(|real| {
                add_all(&mut folders.borrow_mut(), self.marks.of_file(&real));
                self.foreign_around(&real).is_empty()
            })
        };
        // Names of files are fine, also when one of them has something foreign. But in a folder that
        // came from elsewhere, somebody else chose them all.
        if origin(command, is_own).output {
            let mut sources = folders.into_inner();
            if let Some(folder) = folder_of(command) {
                add_all(&mut sources, self.foreign_file(self.workspace.from_root(&folder)));
            }
            return sources;
        }
        self.foreign_of_command(command, |origin| origin.output)
    }

    /// Follows foreign content into the files that a request changed.
    pub(crate) fn mark_changed_files(&mut self, request: &Request, change: &ChangeKind) {
        let mut sources = self.foreign_of(request);
        let mut is_install = false;
        match &request.command {
            // The drawer only writes what the person exports, and `mark_exported` knows more about that app.
            Command::WriteFile { .. } if request.ticket.is_none() && self.is_drawer(request) => {
                return;
            }
            Command::WriteFile { .. }
            | Command::EditDocument { .. }
            | Command::MakeFolder { .. } => {}
            Command::InsertPicture { picture, more, .. } => {
                for picture in std::iter::once(picture).chain(more) {
                    add_all(&mut sources, self.foreign_around(&self.real_path(picture)));
                }
            }
            // The file is gone, but the folder that it was in can still be a link.
            Command::RenamePath { path, .. }
            | Command::CopyPath { path, .. }
            | Command::ExportDocument { path, .. } => {
                sources = self.foreign_around(&self.real_path(path));
            }
            Command::KeepBranch { branch, .. } => {
                let branch = self.branches.get(branch);
                sources = branch.map(|it| it.branch.foreign.clone()).unwrap_or_default();
            }
            Command::RestorePath { item } => {
                sources = self.foreign_around(&self.workspace.place_of(item));
            }
            Command::RunShell { command, .. } => {
                add_all(&mut sources, self.foreign_of_command(command, |origin| origin.files));
                is_install = installs(command);
            }
            _ => return,
        }
        if sources.is_empty() {
            return;
        }
        // The person's files get the marks only when they keep the copy.
        if self.is_on_copy(request) {
            return self.learn(request.run().unwrap_or_default(), sources);
        }
        match change {
            ChangeKind::FileWritten { path, .. }
            | ChangeKind::Edited { path, .. }
            | ChangeKind::PathMade { path, .. } => self.mark_files([path.as_str()], &sources),
            ChangeKind::FileRenamed { new_path, .. } => {
                self.mark_files([new_path.as_str()], &sources);
            }
            ChangeKind::FilesChanged { files, missed, made_folders, .. } => {
                let files = files.iter().map(|file| &file.path).chain(missed);
                let files = files.map(|path| if is_install { package_of(path) } else { path });
                let files = files.filter(|path| !is_install || !LISTS.contains(&name_of(path)));
                let folders = made_folders.iter().map(String::as_str);
                self.mark_files(folders.chain(files), &sources);
            }
            _ => {}
        }
    }

    fn is_drawer(&self, request: &Request) -> bool {
        self.windows.get(&request.window_id).is_some_and(|window| window.app_id == DRAWER_ID)
    }

    /// The person exports an app from the drawer to a file.
    pub(crate) fn mark_exported(&mut self, app_id: &str, path: &str) {
        let sources = self.marks.of_app(app_id);
        self.mark_files([path], &sources);
    }
}

fn output_of(command: &str) -> Source {
    Source::Command { command: script_of(command).unwrap_or_else(|| command.into()) }
}

/// The folder with all packages, if a file is in one: they are thousands.
fn package_of(path: &str) -> &str {
    let folders = path.match_indices('/').map(|(end, _)| &path[..end]);
    folders.into_iter().find(|folder| PACKAGES.contains(&name_of(folder))).unwrap_or(path)
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

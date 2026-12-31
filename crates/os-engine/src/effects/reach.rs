//! Which files a command is about, for the rules in [`crate::permissions`]. This looks at the disk,
//! because a link can give a private file a harmless name.

use os_core::{Change, ChatAction, Command, MailAction, OsError};
use serde_json::json;

use super::workspace::Workspace;
use super::{Request, copies};
use crate::permissions::Reach;
use crate::permissions::commands::{Place, only_reads};
use crate::permissions::paths::{is_hidden, is_private, names_private};
use crate::runtime::Runtime;

/// The name of `opened_private` among the store's values.
const OPENED: &str = "opened_private";

impl Workspace {
    pub fn reach(&self, command: &Command) -> Reach {
        if let Command::RunShell { command, .. }
        | Command::LetProgram { what: command, is_command: true, .. } = command
        {
            return Reach {
                is_private: names_private(command),
                is_hidden: false,
                is_folder: false,
                only_reads: only_reads(command, cfg!(unix), |path| self.place(path)),
            };
        }
        let paths = self.paths_of(command);
        let real: Vec<String> = paths.iter().filter_map(|path| self.real(path)).collect();
        let is_copy = matches!(command, Command::CopyPath { .. });
        Reach {
            is_private: paths.iter().chain(&real).any(|path| is_private(path)),
            is_hidden: paths.iter().chain(&real).any(|path| is_hidden(path)),
            only_reads: false,
            is_folder: is_copy && paths.first().is_some_and(|path| self.folder(path).is_ok()),
        }
    }

    /// The files and folders that a command names. A shell command can reach others.
    pub(super) fn paths_of(&self, command: &Command) -> Vec<String> {
        match command {
            Command::ListDir { path }
            | Command::ReadFile { path, .. }
            | Command::OpenDocument { path }
            | Command::CloseDocument { path }
            | Command::OpenPath { path, .. }
            | Command::FindInDocument { path, .. }
            | Command::ReadCells { path, .. }
            | Command::OutlineDocument { path }
            | Command::EditDocument { path, .. }
            | Command::FindFiles { path, .. }
            | Command::OpenPicture { path, .. }
            | Command::WriteFile { path, .. }
            | Command::MakeFolder { path }
            | Command::DeletePath { path }
            | Command::Mail { action: MailAction::AttachFile { path, .. } } => vec![path.clone()],
            Command::RenamePath { path, new_path }
            | Command::CopyPath { path, new_path }
            | Command::ExportDocument { path, new_path } => {
                vec![path.clone(), new_path.clone()]
            }
            Command::InsertPicture { path, picture, more } => {
                [path, picture].into_iter().chain(more).cloned().collect()
            }
            Command::Compute { files, .. } => files.clone(),
            Command::RestorePath { item } => vec![self.place_of(item)],
            _ => Vec::new(),
        }
    }

    /// What a word of a shell command leads to. What is outside of the workspace, private or in the
    /// trash is out of reach.
    fn place(&self, path: &str) -> Place {
        let path = self.from_root(path);
        match self.real(path) {
            Some(real) if !is_private(path) && !is_private(&real) => {
                if self.root().join(real).is_dir() { Place::Folder } else { Place::File }
            }
            _ => Place::OutOfReach,
        }
    }
}

impl Runtime {
    /// Whether an app may do by itself what nobody asked for just now, such as reading its file again
    /// after a change. The agent could have put the name of a private file into the app before, so for
    /// those it has to be a file that the person opened in this window.
    pub(super) fn is_known(&self, request: &Request) -> bool {
        // Nobody was there who could have wanted it.
        if matches!(request.command, Command::UseService { .. }) {
            return false;
        }
        if matches!(&request.command, Command::Chat { action: ChatAction::Say { .. } }) {
            return false;
        }
        private_reads(&self.workspace, &request.command).into_iter().all(|path| {
            self.opened_private.contains(&(request.window_id.clone(), path.to_string()))
        })
    }

    /// A window gets something private. Nobody but the person sees more of it than they allow.
    pub(super) fn remember_private(&mut self, request: &Request) {
        let private = match &request.command {
            _ if request.ticket.is_some() => return,
            Command::RunShell { command, .. } if names_private(command) => vec![command.as_str()],
            command => private_reads(&self.workspace, command),
        };
        let before = self.opened_private.len();
        let private = private.into_iter().map(|it| (request.window_id.clone(), it.to_string()));
        self.opened_private.extend(private);
        if self.opened_private.len() > before {
            self.save_opened();
        }
    }

    pub(crate) fn load_opened(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(OPENED)?;
        self.opened_private =
            saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        Ok(())
    }

    fn save_opened(&mut self) {
        if let Err(error) = self.store.set_value(OPENED, &json!(self.opened_private)) {
            self.show_error("", error.to_string());
        }
    }

    /// A new window has the id of an older one.
    pub(crate) fn forget_opened(&mut self, window_id: &str) {
        let before = self.opened_private.len();
        self.opened_private.retain(|(id, _)| id != window_id);
        if self.opened_private.len() < before {
            self.save_opened();
        }
    }

    /// The private file that a window shows, or the command that named it. The window is about
    /// something else when neither of them is in it any more.
    pub(crate) fn private_in(&self, window_id: &str) -> Option<&str> {
        let mut opened = self.opened_private.iter().filter(|(id, _)| id == window_id).peekable();
        opened.peek()?;
        let state = self.app(window_id)?.state_json().to_string();
        let is_there = |(_, private): &&(String, String)| {
            state.contains(json!(private).to_string().trim_matches('"'))
        };
        opened.find(is_there).map(|(_, private)| private.as_str())
    }

    /// The changes of a part of the history that whoever asks may read.
    pub(super) fn without_private(
        &mut self,
        request: &Request,
        changes: Vec<Change>,
    ) -> Vec<Change> {
        let is_private_change = |change: &Change| {
            let paths = copies::paths(&change.kind);
            paths.iter().any(|path| is_private(path))
        };
        if request.is_for_person() != Some(true) {
            return changes.into_iter().filter(|change| !is_private_change(change)).collect();
        }
        for path in changes.iter().flat_map(|change| copies::paths(&change.kind)) {
            if is_private(path) {
                self.opened_private.insert((request.window_id.clone(), path.clone()));
            }
        }
        self.save_opened();
        changes
    }
}

/// The paths of the private files and folders that a command reads.
fn private_reads<'a>(workspace: &Workspace, command: &'a Command) -> Vec<&'a str> {
    match command {
        Command::Compute { files, .. } => {
            let is_private = |path: &&String| {
                let read = Command::ReadFile { path: path.to_string(), lines: None };
                workspace.reach(&read).is_private
            };
            files.iter().filter(is_private).map(String::as_str).collect()
        }
        Command::ListDir { path }
        | Command::ReadFile { path, .. }
        | Command::OpenDocument { path }
        | Command::OpenPath { path, .. }
        | Command::FindInDocument { path, .. }
        | Command::ReadCells { path, .. }
        | Command::OutlineDocument { path }
        | Command::OpenPicture { path, .. }
        | Command::FindFiles { path, .. } => {
            workspace.reach(command).is_private.then_some(path.as_str()).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use os_core::ShellMode;
    use tempfile::TempDir;

    use super::*;
    use crate::effects::links::{link_file, link_folder};

    #[test]
    fn a_link_does_not_make_a_private_file_harmless() {
        let folder = TempDir::new().unwrap();
        let workspace = Workspace::open(&folder.path().join("home")).unwrap();
        fs::write(workspace.root().join(".env"), "KEY=1").unwrap();
        fs::write(workspace.root().join("a.txt"), "a").unwrap();
        link_file(".env", workspace.root().join("b.txt")).unwrap();
        link_folder(TempDir::new().unwrap().path(), workspace.root().join("c")).unwrap();
        let read =
            |path: &str| workspace.reach(&Command::ReadFile { path: path.into(), lines: None });
        assert_eq!(read("a.txt"), Reach::default());
        assert!(read("b.txt").is_private && read(".env").is_private);
        if cfg!(windows) {
            return;
        }
        let shell = |command: &str| {
            let (command, mode) = (command.into(), ShellMode::Quick);
            workspace.reach(&Command::RunShell { command, ask_first: false, network: false, mode })
        };
        assert!(shell("cat a.txt").only_reads && shell("ls").only_reads);
        let full = format!("cat {}/a.txt", workspace.root().display());
        assert!(shell(&full).only_reads);
        for command in ["cat b.txt", "cat c/passwd", "ls c", "cd c && cat passwd", "ls .trash"] {
            assert!(!shell(command).only_reads, "{command}");
        }
        assert!(shell("cp .env a.txt").is_private);
    }

    #[test]
    fn both_names_of_a_file_count() {
        let folder = TempDir::new().unwrap();
        let workspace = Workspace::open(&folder.path().join("home")).unwrap();
        let (path, new_path) = ("a".into(), ".git/hooks/pre-commit".into());
        assert!(workspace.reach(&Command::RenamePath { path, new_path }).is_hidden);
    }
}

//! Which files a command is about, for the rules in [`crate::permissions`]. This looks at the disk,
//! because a link can give a private file a harmless name.

use os_core::Command;

use super::workspace::Workspace;
use crate::permissions::Reach;
use crate::permissions::commands::only_reads;
use crate::permissions::paths::{is_hidden, is_private, names_private};

impl Workspace {
    pub fn reach(&self, command: &Command) -> Reach {
        let paths: [&str; 2] = match command {
            Command::RunShell { command, .. } => {
                return Reach {
                    is_private: names_private(command),
                    is_hidden: false,
                    only_reads: only_reads(command, |path| self.is_ordinary(path)),
                };
            }
            Command::ListDir { path }
            | Command::ReadFile { path }
            | Command::FindFiles { path, .. }
            | Command::OpenPicture { path, .. }
            | Command::WriteFile { path, .. }
            | Command::DeletePath { path } => [path, ""],
            Command::RenamePath { path, new_path } => [path, new_path],
            _ => return Reach::default(),
        };
        let real = paths.map(|path| self.real(path).unwrap_or_default());
        let mut all = paths.into_iter().chain(real.iter().map(String::as_str));
        Reach {
            is_private: all.clone().any(is_private),
            is_hidden: all.any(is_hidden),
            only_reads: false,
        }
    }

    /// Whether anybody may read it. Not for what is outside of the workspace, private or in the trash.
    fn is_ordinary(&self, path: &str) -> bool {
        !is_private(path) && self.real(path).is_some_and(|real| !is_private(&real))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use os_core::ShellMode;
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn a_link_does_not_make_a_private_file_harmless() {
        let folder = TempDir::new().unwrap();
        let workspace = Workspace::open(folder.path()).unwrap();
        fs::write(folder.path().join(".env"), "KEY=1").unwrap();
        fs::write(folder.path().join("a.txt"), "a").unwrap();
        symlink(".env", folder.path().join("b.txt")).unwrap();
        symlink("/etc", folder.path().join("c")).unwrap();
        let read = |path: &str| workspace.reach(&Command::ReadFile { path: path.into() });
        assert_eq!(read("a.txt"), Reach::default());
        assert!(read("b.txt").is_private && read(".env").is_private);
        let shell = |command: &str| {
            let (command, mode) = (command.into(), ShellMode::Quick);
            workspace.reach(&Command::RunShell { command, ask_first: false, mode })
        };
        assert!(shell("cat a.txt").only_reads && shell("ls").only_reads);
        for command in ["cat b.txt", "cat c/passwd", "ls c", "cd c && cat passwd", "ls .trash"] {
            assert!(!shell(command).only_reads, "{command}");
        }
        assert!(shell("cp .env a.txt").is_private);
    }

    #[test]
    fn both_names_of_a_file_count() {
        let folder = TempDir::new().unwrap();
        let workspace = Workspace::open(folder.path()).unwrap();
        let (path, new_path) = ("a".into(), ".git/hooks/pre-commit".into());
        assert!(workspace.reach(&Command::RenamePath { path, new_path }).is_hidden);
    }
}

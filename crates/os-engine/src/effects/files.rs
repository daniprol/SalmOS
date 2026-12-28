//! The commands that read or change one file or folder. The desktop runs them in the person's
//! workspace, and a build that is tested or tried in an empty folder of its own.

use os_core::{Command, OsError};
use serde_json::json;

use super::{Outcome, Workspace};

/// The text of a file, or only some of its lines, from the first to the last one.
pub(crate) fn file_read(path: &str, content: &str, lines: Option<[usize; 2]>) -> Outcome {
    let payload = match lines {
        None => json!({ "path": path, "content": content }),
        Some([first, last]) => {
            let lines: Vec<&str> = content.split('\n').collect();
            let end = last.min(lines.len());
            let start = first.saturating_sub(1).min(end);
            json!({
                "path": path, "content": lines[start..end].join("\n"), "lines": [start + 1, end],
                "total": lines.len(),
            })
        }
    };
    Outcome { msg_type: "file_read", payload, ..Outcome::default() }
}

/// Runs a command about files at once. The others are an error.
pub(crate) fn carry_out(workspace: &Workspace, command: &Command) -> Result<Outcome, OsError> {
    match command {
        Command::ListDir { path } => workspace.list(path).map(|payload| Outcome {
            msg_type: "dir_listed",
            payload,
            ..Outcome::default()
        }),
        Command::ReadFile { path, lines } => {
            // A few lines can come from a file that is too long to read at once.
            let content = match lines {
                Some(_) => workspace.read_document(path)?.0,
                None => workspace.read(path)?,
            };
            Ok(file_read(path, &content, *lines))
        }
        Command::WriteFile { path, content } => {
            workspace.write(path, content).map(|change| Outcome {
                msg_type: "file_written",
                payload: json!({ "path": path }),
                files_changed: change.is_some(),
                change,
                ..Outcome::default()
            })
        }
        Command::DeletePath { path } => workspace.delete(path).map(|change| Outcome {
            msg_type: "path_deleted",
            payload: json!({ "path": path }),
            files_changed: true,
            change: Some(change),
            ..Outcome::default()
        }),
        Command::RenamePath { path, new_path } => {
            let made_folder = workspace.missing_folder(new_path);
            workspace.rename(path, new_path).map(|change| Outcome {
                msg_type: "path_renamed",
                payload: json!({ "path": path, "new_path": new_path }),
                files_changed: true,
                change: Some(change),
                made_folder,
                ..Outcome::default()
            })
        }
        Command::MakeFolder { path } => workspace.make_folder(path).map(|change| Outcome {
            msg_type: "folder_made",
            payload: json!({ "path": path }),
            files_changed: true,
            change: Some(change),
            ..Outcome::default()
        }),
        // The desktop does this one in the background, because a folder can be large.
        Command::CopyPath { path, new_path } => {
            let made_folder = workspace.missing_folder(new_path);
            workspace.copy(path, new_path).map(|(new_path, change)| Outcome {
                msg_type: "path_copied",
                payload: json!({ "path": path, "new_path": new_path }),
                files_changed: true,
                change: Some(change),
                made_folder,
                ..Outcome::default()
            })
        }
        Command::ListBin => workspace.list_bin().map(|payload| Outcome {
            msg_type: "bin_listed",
            payload,
            ..Outcome::default()
        }),
        Command::RestorePath { item } => {
            let made_folder = workspace.missing_folder(&workspace.place_of(item));
            workspace.restore(item).map(|(path, change)| Outcome {
                msg_type: "path_restored",
                payload: json!({ "item": item, "path": path }),
                files_changed: true,
                change: Some(change),
                made_folder,
                ..Outcome::default()
            })
        }
        // Undo can't take it back, so it is not in the history.
        Command::EmptyBin { items } => workspace.empty_bin(items).map(|()| Outcome {
            msg_type: "bin_emptied",
            payload: json!({ "items": items }),
            files_changed: true,
            ..Outcome::default()
        }),
        _ => Err(OsError::Invalid("this command is not about a file".into())),
    }
}

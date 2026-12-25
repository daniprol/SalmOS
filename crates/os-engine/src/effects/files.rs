//! The commands that read or change one file or folder. The desktop runs them in the person's
//! workspace, and a build that is tested or tried in an empty folder of its own.

use os_core::{Command, OsError};
use serde_json::json;

use super::{Outcome, Workspace};

/// Runs a command about files at once. The others are an error.
pub(crate) fn carry_out(workspace: &Workspace, command: &Command) -> Result<Outcome, OsError> {
    match command {
        Command::ListDir { path } => workspace.list(path).map(|payload| Outcome {
            msg_type: "dir_listed",
            payload,
            ..Outcome::default()
        }),
        Command::ReadFile { path } => workspace.read(path).map(|content| Outcome {
            msg_type: "file_read",
            payload: json!({ "path": path, "content": content }),
            ..Outcome::default()
        }),
        Command::WriteFile { path, content } => {
            workspace.write(path, content).map(|change| Outcome {
                msg_type: "file_written",
                payload: json!({ "path": path }),
                files_changed: change.is_some(),
                change,
            })
        }
        Command::DeletePath { path } => workspace.delete(path).map(|change| Outcome {
            msg_type: "path_deleted",
            payload: json!({ "path": path }),
            files_changed: true,
            change: Some(change),
        }),
        Command::RenamePath { path, new_path } => {
            workspace.rename(path, new_path).map(|change| Outcome {
                msg_type: "path_renamed",
                payload: json!({ "path": path, "new_path": new_path }),
                files_changed: true,
                change: Some(change),
            })
        }
        _ => Err(OsError::Invalid("this command is not about a file".into())),
    }
}

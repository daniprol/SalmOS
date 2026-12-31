//! The files of a workspace. An app in one has the folder `Workspaces/<name>` as if that was all there is:
//! its `todo.txt` is `Workspaces/Lisbon trip/todo.txt`. Its commands get the whole path here before anybody
//! checks them, and their results lose it again. So whoever is in the workspace can't reach other files.
//!
//! Agents have the whole folder of the person everywhere, and use whole paths.

use os_core::{Command, OsError, tr};
use serde_json::Value;

use super::Request;
use super::pass_on::is_page;
use crate::desktop::folder_of;
use crate::runtime::Runtime;

/// The fields with paths in a result.
const PATHS: [&str; 2] = ["path", "new_path"];

impl Runtime {
    /// The folder that a window has for itself.
    pub(crate) fn folder_of_window(&self, window_id: &str) -> Option<String> {
        self.space_of(window_id).and_then(folder_of)
    }

    /// The path from the workspace folder of what a window calls `path`.
    pub(crate) fn whole_path(&self, window_id: &str, path: &str) -> String {
        self.folder_of_window(window_id).map_or(path.into(), |folder| within(&folder, path))
    }

    /// Puts the whole paths into the command of an app.
    pub(super) fn with_whole_paths(&self, request: &mut Request) -> Result<(), OsError> {
        let Some(folder) = self.folder_of_window(&request.window_id) else { return Ok(()) };
        // What the person has copied elsewhere can be pasted here. Nobody else can do that.
        let is_owner = request.actor.is_owner();
        let is_copied = |path: &String| is_owner && self.copied_files.paths.contains(path);
        let is_moved = |path: &String, new: &str| {
            self.copied_files.cut && is_copied(path) && name_of(path) == name_of(new)
        };
        let whole = |path: &mut String| *path = within(&folder, path);
        match &mut request.command {
            Command::OpenPath { path, .. } if is_page(path) => {}
            Command::ListDir { path }
            | Command::FindFiles { path, .. }
            | Command::ReadFile { path, .. }
            | Command::OpenDocument { path }
            | Command::CloseDocument { path }
            | Command::OpenPath { path, .. }
            | Command::ReadCells { path, .. }
            | Command::OutlineDocument { path }
            | Command::OpenPicture { path, .. }
            | Command::WriteFile { path, .. }
            | Command::DeletePath { path }
            | Command::MakeFolder { path } => whole(path),
            Command::Compute { files, .. } => files.iter_mut().for_each(whole),
            Command::EditDocument { path, take_back, .. } => {
                whole(path);
                take_back.iter_mut().for_each(|it| whole(&mut it.against));
            }
            Command::FindInDocument { path, against, .. } => {
                whole(path);
                if !against.is_empty() {
                    whole(against);
                }
            }
            Command::CopyPath { path, new_path } => {
                if !is_copied(path) {
                    whole(path);
                }
                whole(new_path);
            }
            Command::ExportDocument { path, new_path } => {
                whole(path);
                whole(new_path);
            }
            Command::InsertPicture { path, picture, more } => {
                whole(path);
                whole(picture);
                more.iter_mut().for_each(whole);
            }
            Command::RenamePath { path, new_path } => {
                if !is_moved(path, new_path) {
                    whole(path);
                }
                whole(new_path);
            }
            Command::RunShell { .. }
            | Command::ListBin
            | Command::RestorePath { .. }
            | Command::EmptyBin { .. } => {
                return Err(OsError::Denied(
                    tr("in a workspace, apps can only use its folder").into(),
                ));
            }
            _ => {}
        }
        Ok(())
    }

    /// The result as the app knows it.
    pub(crate) fn without_folder(&self, window_id: &str, payload: &mut Value) {
        let Some(folder) = self.folder_of_window(window_id) else { return };
        shorten(payload, &folder);
        for found in payload["found"].as_array_mut().into_iter().flatten() {
            shorten(found, &folder);
        }
    }
}

fn shorten(payload: &mut Value, folder: &str) {
    for name in PATHS {
        if let Some(Value::String(path)) = payload.get_mut(name)
            && let Some(inner) = inside(folder, path)
        {
            *path = inner.into();
        }
    }
}

fn within(folder: &str, path: &str) -> String {
    if matches!(path, "" | ".") { folder.into() } else { format!("{folder}/{path}") }
}

/// What a path is called in the folder. `None` when it is somewhere else.
pub(crate) fn inside<'a>(folder: &str, path: &'a str) -> Option<&'a str> {
    let rest = path.strip_prefix(folder)?;
    if rest.is_empty() { Some(".") } else { rest.strip_prefix('/') }
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

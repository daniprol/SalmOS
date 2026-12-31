//! Where deleted files and the copies for undo are.
//!
//! They are next to the workspace, so that a command that is confined to the workspace can't reach them.
//! It could otherwise delete them, or put a link in their place and let SalmOS follow it. In paths and in
//! the history the folder is still called `.trash`, as if it was in the workspace.

use std::fs;
use std::path::{Path, PathBuf};

use super::TRASH;

/// Finds the folder for this workspace, such as `/home/ana/.SalmOS-trash`, and makes it the first time.
/// It is in the workspace only when nothing can move out of there.
pub fn place(root: &Path) -> PathBuf {
    let inside = root.join(TRASH);
    let (Some(folder), Some(name)) = (root.parent(), root.file_name()) else { return inside };
    let outside = folder.join(format!(".{}-trash", name.to_string_lossy()));
    if is_folder(&outside) {
        return outside;
    }
    // Moving the folder itself also takes along what an older SalmOS has put there. And it shows whether
    // the files of the workspace can move to this place.
    let _ = fs::create_dir(&inside);
    let has_moved =
        is_folder(&inside) && fs::rename(&inside, &outside).is_ok() && is_folder(&outside);
    if has_moved { outside } else { inside }
}

/// For a folder that no command runs in.
pub fn place_inside(root: &Path) -> PathBuf {
    let inside = root.join(TRASH);
    let _ = fs::create_dir(&inside);
    inside
}

/// A link is none: a command could have made it.
fn is_folder(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|details| details.is_dir())
}

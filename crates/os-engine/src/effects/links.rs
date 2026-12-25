//! Links for the tests, which every system makes in another way.

#[cfg(windows)]
use std::path::Path;

#[cfg(unix)]
pub use std::os::unix::fs::{symlink as link_folder, symlink as link_file};

/// Works only for an administrator, or with the developer mode.
#[cfg(windows)]
pub use std::os::windows::fs::symlink_file as link_file;

/// A junction, which everybody may make.
#[cfg(windows)]
pub fn link_folder(target: impl AsRef<Path>, link: impl AsRef<Path>) -> std::io::Result<()> {
    let mut command = std::process::Command::new("cmd");
    command.args(["/c", "mklink", "/J"]).arg(link.as_ref()).arg(target.as_ref());
    let is_made = command.output()?.status.success();
    if is_made { Ok(()) } else { Err(std::io::Error::other("mklink failed")) }
}

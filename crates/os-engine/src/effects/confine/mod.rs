//! Keeps a shell command in the workspace. The system enforces it, for the shell and everything that it
//! starts, whatever the command says. It is for commands that the person did not write themselves.
//!
//! A confined command can
//! - change files in the workspace and in a private folder of its own, which is gone afterwards,
//! - read the programs and settings of the system, and tools in the person's home from a short list,
//! - read the person's skills, which can have scripts,
//! - use the network only when it was asked for and allowed.
//!
//! When it ends, everything that it started ends too, see `family.rs`.
//!
//! On Linux this is Landlock for files and seccomp for the network, see `linux.rs`
//! and `calls.rs`. Both are in the
//! kernel, so nothing has to be installed. Other systems have nothing here yet, and then the question
//! and the warning before YOLO say so.

use os_core::tr;

#[cfg(target_os = "linux")]
mod calls;
#[cfg(target_os = "linux")]
mod family;
#[cfg(target_os = "linux")]
mod places;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(not(target_os = "linux"), path = "other.rs")]
mod system;
#[cfg(all(test, target_os = "linux"))]
mod tests;

use std::io;

#[cfg(target_os = "linux")]
pub use family::Family;
#[cfg(all(unix, not(target_os = "linux")))]
pub use system::Family;
pub use system::{Confinement, is_possible};

/// Starts a program with these limits, or without any.
pub fn start<T: Send>(
    limits: Option<&Confinement>,
    start: impl FnOnce() -> io::Result<T> + Send,
) -> io::Result<T> {
    match limits {
        Some(limits) => limits.start(start),
        None => start(),
    }
}

/// What a command may do, for the person who has to decide about it.
pub fn in_words(is_confined: bool, network: bool) -> &'static str {
    match (is_confined, network) {
        (true, false) => tr("The command is confined to your SalmOS folder and has no network."),
        (true, true) => {
            tr("The command is confined to your SalmOS folder, but it can use the network.")
        }
        (false, _) => tr(
            "This computer can't confine the command. It can read and change all your files and use \
             the network.",
        ),
    }
}

//! Work on a copy: an agent does what it wants on a copy of the person's files, and the person keeps or
//! discards what changed. The code says branch, because so much else is a copy.
//!
//! - [`folder`]: makes the copy, and knows what the person had when it was made. `compare` finds what is
//!   different now, and `keep` puts it into the person's files.
//! - [`list`]: all branches, and how they last over a restart.
//! - `work`: the agent's side. A run gets a branch, its tools work there, and at the end it is compared.
//! - `on_copy`: what that agent may do and has to know.
//! - `attempts`: several agents do the same request, each on a copy of its own.
//! - [`settling`]: puts the copy out of reach of all that the agent started, before the person looks at it.
//! - `deciding`: the person's side. They look at a branch, keep it, discard it or bring it back.
//!
//! A branch is about files only. Windows and outside services have no copy, so an agent on a branch can't
//! change them. What the person keeps is one step in the history, like the changes of a shell command.

mod attempts;
mod compare;
mod deciding;
mod folder;
mod keep;
mod list;
mod on_copy;
mod rows;
mod settling;
#[cfg(test)]
mod tests;
mod work;

pub(crate) use attempts::MAX_ATTEMPTS;
pub(crate) use deciding::BRANCH_READ;
pub(crate) use folder::Made;
pub(crate) use list::Branches;
pub(crate) use work::Compared;

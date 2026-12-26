//! Letters as they go over the network (MIME), and as SalmOS shows them.
//!
//! - [`read`]: takes a letter apart. Whoever wrote it may have wanted to break this.
//! - [`write`]: makes a letter from a draft.
//! - [`original`]: a letter as its sender designed it.

pub mod original;
pub mod read;
pub mod write;

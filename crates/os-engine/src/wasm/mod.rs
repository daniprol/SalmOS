//! Apps that are WebAssembly programs, made from Rust, Go, C or any other language with the target WASI.
//! What SalmOS says to them and what they answer is in [`os_core::program`].
//!
//! - [`app`]: such a program as an [`os_core::App`]. Start reading here.
//! - [`program`]: runs it for one call, with limits.
//! - `wasi`: the few things that it can ask for while it runs, and `files` the ones for reading files.
//! - [`programs`]: the folder of the drawer with the programs, and the line of code that stands for one.
//! - [`packages`]: such a program in a package, for somebody else.
//!
//! A program reaches nothing. It has no network and no other window, only its input and its output. All that
//! it wants from the world is a [`os_core::Command`] in an answer, which passes the permission gate like one of
//! a Lua app. That is also how it gets files: the command `compute` names them, and only that one call has them.

pub mod app;
#[cfg(test)]
mod file_tests;
mod files;
pub mod packages;
pub mod program;
pub mod programs;
#[cfg(test)]
pub(crate) mod tests;
mod wasi;

pub use app::{WasmApp, look};
pub use program::Program;
pub use programs::Programs;

//! Agents of others that work on a request inside SalmOS: Claude Code and Codex. Both speak the Agent Client Protocol
//! (ACP, <https://agentclientprotocol.com>), and use the windows through one MCP server.
//!
//! - [`known`]: which programs there are, how a person gets them, and how they start.
//! - [`account`]: who the person is for Codex, without the part that lasts.
//! - [`brain`]: speaks with a program that runs, and is a [`os_core::Brain`] for the harness.
//! - [`lines`]: the messages of the protocol.
//! - [`news`]: what a program tells about its own steps.
//! - [`offer`]: the windows and shared parts of SalmOS as an MCP server.
//!
//! The engine starts and stops the programs, because it keeps them in a copy of the files.

mod account;
mod brain;
mod known;
mod lines;
mod news;
pub(crate) mod offer;
#[cfg(test)]
mod tests;

pub use brain::Teach;
pub use known::programs;

//! The SalmOS plumbing: everything that touches the outside world.
//!
//! - [`ui`]: turns the widget tree into boxes, text or pixels. Works without a display.
//! - `window`: the real window on your screen (only with the `gui` feature).
//! - [`store_sqlite`]: the event bus and history on disk.
//! - [`net`]: sharing a desktop over WebSocket or QUIC.
//! - [`browser`]: web pages, read by a Chromium that nobody sees.
//! - [`chat`]: connections to IRC networks.
//! - [`online`]: the small server of SalmOS, for Agora and letters between people.
//! - [`other_agents`]: agents of others, such as Codex, that work on a request over the Agent Client Protocol.
//! - [`door`]: the way in for agents that the person started outside of SalmOS.
//! - [`package`]: apps and other things that somebody shares, from GitHub or behind a link.
//! - [`mail`]: letters, from and to the servers of the person.
//! - [`apart`]: reads files from anywhere in a program of its own.
//! - [`picture`]: photos and PDFs, read by a program of their own.
//! - [`paper`]: the words of PDFs, and pictures for a model that can see.
//! - [`table`]: the results of formulas, by a program of its own.
//! - [`gauge`]: how busy the computer is.
//! - [`gateway`]: the only way to the providers of language models.
//! - [`services`]: outside services with an account of the person, such as GitHub.
//! - `servers`: the servers that the person adds, any that speaks MCP.
//! - [`spelling`]: the dictionaries, and how words are spelled.
//! - [`secrets`]: keeps the keys for all of them.
//! - `http`: what every connection to a server shares.
//! - [`brain_stdio`]: a language model at the other end of a pipe.

#[cfg(not(target_family = "wasm"))]
mod apart;
#[cfg(not(target_family = "wasm"))]
pub mod brain_stdio;
#[cfg(not(target_family = "wasm"))]
pub mod browser;
#[cfg(not(target_family = "wasm"))]
pub mod chat;
#[cfg(not(target_family = "wasm"))]
pub mod door;
#[cfg(not(target_family = "wasm"))]
pub mod gateway;
#[cfg(not(target_family = "wasm"))]
pub mod gauge;
#[cfg(not(target_family = "wasm"))]
mod http;
#[cfg(not(target_family = "wasm"))]
mod lock;
#[cfg(not(target_family = "wasm"))]
pub mod mail;
#[cfg(not(target_family = "wasm"))]
pub mod net;
#[cfg(not(target_family = "wasm"))]
pub mod office;
#[cfg(not(target_family = "wasm"))]
pub mod online;
#[cfg(not(target_family = "wasm"))]
pub mod other_agents;
#[cfg(not(target_family = "wasm"))]
pub mod package;
#[cfg(not(target_family = "wasm"))]
pub mod paper;
#[cfg(not(target_family = "wasm"))]
pub mod picture;
#[cfg(not(target_family = "wasm"))]
pub mod secrets;
#[cfg(not(target_family = "wasm"))]
mod servers;
#[cfg(not(target_family = "wasm"))]
pub mod services;
#[cfg(not(target_family = "wasm"))]
pub mod spelling;
#[cfg(not(target_family = "wasm"))]
pub mod store_sqlite;
#[cfg(not(target_family = "wasm"))]
pub mod table;
pub mod ui;
#[cfg(not(target_family = "wasm"))]
pub mod watch;
#[cfg(feature = "gui")]
pub mod window;

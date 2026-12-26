//! The SalmOS plumbing: everything that touches the outside world.
//!
//! - [`ui`]: turns the widget tree into boxes, text or pixels. Works without a display.
//! - `window`: the real window on your screen (only with the `gui` feature).
//! - [`store_sqlite`]: the event bus and history on disk.
//! - [`net`]: sharing a desktop over WebSocket or QUIC.
//! - [`browser`]: web pages, read by a Chromium that nobody sees.
//! - [`link`]: apps that somebody shares as a link.
//! - [`picture`]: photos and PDFs, read by a program of their own.
//! - [`gauge`]: how busy the computer is.
//! - [`gateway`]: the only way to the providers of language models.
//! - [`services`]: outside services with an account of the person, such as GitHub.
//! - [`secrets`]: keeps the keys for all of them.
//! - `http`: what every connection to a server shares.
//! - [`brain_stdio`]: a language model at the other end of a pipe.

pub mod brain_stdio;
pub mod browser;
pub mod gateway;
pub mod gauge;
mod http;
pub mod link;
pub mod net;
pub mod picture;
pub mod secrets;
pub mod services;
pub mod store_sqlite;
pub mod ui;
pub mod watch;
#[cfg(feature = "gui")]
pub mod window;

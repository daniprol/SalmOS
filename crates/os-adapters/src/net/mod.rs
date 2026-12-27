//! Sharing a desktop with other computers without sending a single pixel. The host sends its
//! widget tree as JSON, then only what changed. Viewers draw the tree themselves, in their own
//! theme, and send messages back. The host decides everything.
//!
//! ```text
//! viewer                                   host
//! HELLO { name, token }            ──►     checks the token, which decides the role and the part
//! SUBSCRIBE                        ──►
//!                                  ◄──     SNAPSHOT { version: 7, desktop }
//!                                  ◄──     PATCH { version: 8, ops }
//! DISPATCH { message }             ──►     checks the role, replaces the actor
//! PRESENCE { window_id }          ◄──►     where everybody is looking
//! ```
//!
//! - [`server`]: the host's side, and `connection` for what happens with each client.
//! - [`client`]: the viewer's side.
//! - [`diff`]: finds and applies what changed.
//! - [`link`]: the secret link that a host gives away, which also says how to connect.
//! - `wire`: one connection, over `websocket` or `quic`. Nothing else knows the difference.
//! - [`local`]: a connection inside one program, for tests.
//!
//! QUIC is always encrypted, and the link says which certificate the host has. WebSocket is plain
//! `ws://`: anybody on the way can read the desktop and the tokens. Use it only in a network that
//! you trust, or through an SSH tunnel (`ssh -L 7070:localhost:7070 host`).

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

pub mod client;
mod connection;
pub mod diff;
pub mod link;
pub mod local;
mod quic;
pub mod server;
mod websocket;
mod wire;

#[cfg(test)]
mod tests;

pub use client::{NetworkTransport, RemoteDesktop};
pub use link::{Link, Protocol};
pub use local::LocalChannelTransport;
pub use server::{Access, DesktopServer};

/// Called from the network thread when something arrived. It must return quickly.
pub type Wake = Box<dyn Fn() + Send + Sync>;

/// The name of each person, and the id of the window they are looking at.
pub type People = BTreeMap<String, Option<String>>;

/// A place for the [`Wake`] callback, which the program can set after the thread started.
#[derive(Clone, Default)]
struct WakeUp(Arc<OnceLock<Wake>>);

impl WakeUp {
    /// Also calls `wake` once now, for anything that arrived before.
    fn set(&self, wake: Wake) {
        if self.0.set(wake).is_ok() {
            self.call();
        }
    }

    fn call(&self) {
        if let Some(wake) = self.0.get() {
            wake();
        }
    }
}

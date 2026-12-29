//! Sharing a desktop with other computers without sending a picture of it. The host sends its
//! widget tree as JSON, then only what changed. Viewers draw the tree themselves, in their own
//! theme, and send messages back. The host decides everything.
//!
//! ```text
//! viewer                                   host
//! HELLO { name, token, wire }      ──►     checks the token, which decides the role and the part
//!                                  ◄──     WELCOME { host, title, role, salmos, wire }
//! SUBSCRIBE { pictures }           ──►
//!                                  ◄──     PICTURE { name, picture }: a large one, before what needs it
//!                                  ◄──     SNAPSHOT { version: 1, desktop }
//!                                  ◄──     PATCH { version: 2, ops }
//! GOT { version }                  ──►     sends more when enough of it has arrived
//! DISPATCH { message }             ──►     checks the role, replaces the actor
//! PRESENCE { window_id }          ◄──►     where everybody is looking
//! FETCH { what }                   ──►     only for the person's own computers
//!                                  ◄──     PACKAGE { package }: settings, apps and files to take along
//! ```
//!
//! - [`server`]: the host's side, `hub` for what all its connections share, and `connection` for what happens
//!   with each client. `presence` says who is here.
//! - [`client`]: the viewer's side. [`RemoteDesktop`] keeps the copy.
//! - [`diff`]: finds what changed. `catching_up` decides what a viewer gets and when, from what is in `published`.
//! - `packing`: the form of a packet on the way, and `pictures` that of a large picture.
//! - `light`: what is left out because it would be too much.
//! - [`link`]: the secret link that a host gives away, which also says how to connect.
//! - `wire`: one connection, over `websocket` or `quic`. Nothing else knows the difference.
//! - [`pairing`]: how a new computer of the person gets in, with three words. `nearby` finds it in the network.
//! - [`device_keys`]: what a computer remembers of the others, and [`stay`] the connection to one of them.
//! - [`local`]: a connection inside one program, for tests.
//!
//! QUIC is always encrypted, and the link says which certificate the host has. WebSocket is plain
//! `ws://`: anybody on the way can read the desktop and the tokens. Use it only in a network that
//! you trust, or through an SSH tunnel (`ssh -L 7070:localhost:7070 host`).

use std::sync::{Arc, OnceLock};

mod catching_up;
pub mod client;
mod connection;
pub mod device_keys;
pub mod diff;
mod hub;
mod light;
pub mod link;
pub mod local;
mod nearby;
mod packing;
pub mod pairing;
mod pictures;
mod presence;
mod published;
mod quic;
pub mod server;
pub mod stay;
mod websocket;
mod wire;

#[cfg(test)]
mod tests;

pub use client::NetworkTransport;
pub use device_keys::{DeviceKeys, Identity, KnownDevice};
pub use hub::{Access, Fetch, Part};
pub use link::{Link, Protocol};
pub use local::LocalChannelTransport;
pub use nearby::PORT as NEARBY_PORT;
pub use os_core::{People, RemoteDesktop};
pub use pairing::{Asking, Introduction, Paired};
pub use server::DesktopServer;
pub use stay::Stay;

/// Called from the network thread when something arrived. It must return quickly.
pub type Wake = Box<dyn Fn() + Send + Sync>;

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

//! The small server of SalmOS, in `crates/os-server`. It lists apps, says who has which handle, keeps sealed
//! messages until their receiver is there, and joins two computers that can't reach each other.
//!
//! It has no accounts and no passwords. Who may do something is proved with a signature, see [`Signed`].
//! SalmOS works without it: only what is named above is missing then.
//!
//! | Request | Body | Answer |
//! | :-- | :-- | :-- |
//! | `GET /api/apps?words=trip` | [`Search`], in the address | `Vec<Listing>`, the best first |
//! | `POST /api/apps` | [`Publish`] | [`Listing`]. The server reads `salmos.json` from the repository itself |
//! | `POST /api/apps/got` | [`Got`] | Nothing |
//! | `GET /api/people/<handle>` | | [`Signed`] with a [`Card`] |
//! | `PUT /api/people/<handle>` | [`Signed`] with a [`Card`] | Nothing. The first key gets the handle |
//! | `POST /api/box` | [`Signed`] with an [`Envelope`] | Nothing |
//! | `POST /api/box/open` | [`Signed`] with an [`OpenBox`] | `Vec<Signed>` with an [`Envelope`] each, oldest first |
//! | `GET /api/relay/<room>` | | A WebSocket to the computer that waits in this room |
//!
//! Anything else than status 200 has [`Problem`] as its body.
//!
//! The host of a room is whoever knows its `secret`: `room` is the SHA-256 of it, in hex.
//!
//! 1. The host opens `/api/relay/<room>/host` and keeps it open. The secret is in the header
//!    `Authorization: Bearer <secret>`, so that it is in no log.
//! 2. When a guest comes, the server sends the host a text, the number of the guest.
//! 3. The host opens `/api/relay/<room>/host/<number>` in the same way. From then on, the server passes
//!    everything between this WebSocket and that of the guest, and closes one when the other one closes.
//!
//! So a relayed connection is a plain WebSocket at both ends, and `net/wire.rs` needs nothing new above it.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::OsError;
use crate::package::{Package, PackageKind};
use crate::people::Card;

/// How old the time in an [`OpenBox`] or a [`Card`] may be, so that nobody can send an old one again.
pub const MAX_AGE_MS: u64 = 5 * 60 * 1000;
/// How long the server keeps an envelope that nobody fetches.
pub const KEPT_DAYS: u64 = 14;
/// The largest body of a request.
pub const MAX_BODY: usize = 1024 * 1024;

/// An app in the marketplace. The code stays in the repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    /// Such as `ana/trips`.
    pub repo: String,
    /// What `salmos.json` says, without files.
    pub package: Package,
    /// The commit that the server saw.
    pub commit: String,
    /// When the repository last had something new.
    pub at_ms: u64,
    /// How many people got it.
    #[serde(default)]
    pub used: u64,
}

/// What to look for in the marketplace. Empty fields leave nothing out.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    /// All of them have to be in the name, the line about it, the tags or the repository.
    pub words: String,
    pub tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<PackageKind>,
    /// The newest first, instead of what most people use.
    pub newest: bool,
}

/// Puts a repository into the marketplace, or tells it about a new version. Everybody may do it, because
/// `salmos.json` in the repository already says that its owner wants it. When that file is gone, or has the
/// tag `unlisted`, the same request takes the app out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publish {
    pub repo: String,
}

/// Somebody got an app, so that others see how many people use it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Got {
    pub repo: String,
    /// The SHA-256, in hex, of something that only this person knows and of the repository. So each person
    /// counts once, and the server can't tell which apps the same person has.
    pub who: String,
}

/// A text that somebody signed. The signature is about exactly these bytes, so nobody has to agree on how
/// JSON is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signed {
    /// JSON.
    pub text: String,
    /// The public Ed25519 key, in base64.
    pub key: String,
    /// In base64.
    pub signature: String,
}

/// A message on its way. The server sees who gets it and how long it is, and not what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    pub id: String,
    /// The `key` of the receiver.
    pub to: String,
    pub at_ms: u64,
    /// A [`crate::PeerMessage`] as JSON, sealed for the receiver's `seal_key`, in base64.
    pub sealed: String,
}

/// Fetches what waits for the key that signed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenBox {
    pub at_ms: u64,
    /// The ids of the envelopes that arrived the last time. Now the server can forget them.
    pub arrived: Vec<String>,
}

/// Why the server said no, in English.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    pub problem: String,
}

/// Something from another person that is already opened, and whose signature is right.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arrived {
    pub id: String,
    /// The key of the sender.
    pub from: String,
    pub at_ms: u64,
    /// A [`crate::PeerMessage`] as JSON.
    pub text: String,
}

/// A text for somebody, before it is sealed.
#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    pub to: Card,
    /// A [`crate::PeerMessage`] as JSON.
    pub text: String,
}

/// A request to the server, which takes a while.
pub type Call<In, Out> = Arc<dyn Fn(In) -> Result<Out, OsError> + Send + Sync>;

/// The way to the server. Each function takes as long as it needs, and signs and seals by itself: the
/// private keys never leave it.
#[derive(Clone)]
pub struct Online {
    pub find_apps: Call<Search, Vec<Listing>>,
    /// Takes `owner/repo`.
    pub publish: Call<String, Listing>,
    /// Says that the person got the app from this `owner/repo`.
    pub got: Call<String, ()>,
    /// Takes a handle. `None` when nobody has it.
    pub find_card: Call<String, Option<Card>>,
    /// Puts the person's own card there, and returns it with their keys.
    pub keep_card: Call<Card, Card>,
    /// Sends a text.
    pub send: Call<Outgoing, ()>,
    /// What arrived since the last time.
    pub receive: Arc<dyn Fn() -> Result<Vec<Arrived>, OsError> + Send + Sync>,
}

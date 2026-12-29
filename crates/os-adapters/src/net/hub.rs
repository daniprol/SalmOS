//! What the host's main thread and all the connections to clients share: who may come in, what was published, and
//! who is here.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use os_core::{Baggage, Desktop, Message, Package, Role, Scope, Version, Welcome};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Utf8Bytes;

use super::pairing::{Asking, Offer};
use super::{People, WakeUp};
use crate::lock::lock;

/// How many updates a client can be behind before it gets a new snapshot instead.
const UPDATE_QUEUE: usize = 64;

/// What the main thread and all connections share.
pub(super) struct Hub {
    /// Whose computer this is.
    pub host: Mutex<String>,
    pub accesses: Mutex<Vec<Access>>,
    pub published: Mutex<BTreeMap<Part, Published>>,
    people: Mutex<People>,
    /// The names of the person's own computers that are connected, once for each connection.
    devices: Mutex<Vec<String>>,
    pub offer: Mutex<Option<Offer>>,
    /// The fingerprint of our certificate.
    pub id: String,
    pub askings: mpsc::Sender<Asking>,
    pub fetches: mpsc::Sender<Fetch>,
    pub updates: broadcast::Sender<Update>,
    pub messages: mpsc::Sender<Message>,
    pub wake: WakeUp,
}

/// Somebody who may come in.
#[derive(Clone, PartialEq, Eq)]
pub struct Access {
    /// The secret in their link.
    pub token: String,
    pub role: Role,
    /// The part of the desktop that they get.
    pub scope: Scope,
    /// The name of that part, such as `Trip plan`. Empty for the whole desktop.
    pub title: String,
    /// The name that they have here. Without one, guests choose it themselves.
    pub name: Option<String>,
    /// The id of the device, while it is a second screen of this computer.
    pub screen: Option<String>,
}

/// What several people see in the same way.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Part {
    pub scope: Scope,
    /// For the person's own computers, which can answer questions.
    pub is_owner: bool,
    /// Only what is on this second screen.
    pub screen: Option<String>,
}

impl Access {
    pub(super) fn part(&self) -> Part {
        let is_owner = self.role == Role::Owner;
        Part { scope: self.scope.clone(), is_owner, screen: self.screen.clone() }
    }

    /// Whether whoever came with `self` can stay. The part may have another title by now, and a device can
    /// have become a second screen.
    pub(super) fn is_still(&self, now: &Access) -> bool {
        Access { title: self.title.clone(), screen: self.screen.clone(), ..now.clone() } == *self
    }
}

/// Another computer of the person wants to take the settings and more from this one.
pub struct Fetch {
    pub what: Baggage,
    /// Dropping it says no.
    pub answer: oneshot::Sender<Package>,
}

/// The latest desktop.
#[derive(Clone, Default)]
pub(super) struct Published {
    pub version: u64,
    pub desktop: Arc<Desktop>,
}

/// Something to send to all subscribed clients, already written as JSON.
#[derive(Clone)]
pub(super) enum Update {
    Patch {
        part: Part,
        version: u64,
        text: Utf8Bytes,
    },
    Presence {
        name: String,
        window_id: Option<String>,
    },
    /// Some links don't count any more.
    Access,
}

impl Hub {
    /// `id` is the fingerprint of our certificate. The receivers of the channels stay with the main thread.
    pub fn new(
        id: String,
        askings: mpsc::Sender<Asking>,
        fetches: mpsc::Sender<Fetch>,
        messages: mpsc::Sender<Message>,
    ) -> Hub {
        Hub {
            host: Mutex::default(),
            accesses: Mutex::default(),
            published: Mutex::default(),
            people: Mutex::default(),
            devices: Mutex::default(),
            offer: Mutex::default(),
            id,
            askings,
            fetches,
            updates: broadcast::Sender::new(UPDATE_QUEUE),
            messages,
            wake: WakeUp::default(),
        }
    }

    /// Empty for a part that nobody published yet.
    pub fn published(&self, part: &Part) -> Published {
        lock(&self.published).get(part).cloned().unwrap_or_default()
    }

    pub fn welcome(&self, access: &Access) -> Welcome {
        let host = lock(&self.host).clone();
        let is_space = matches!(access.scope, Scope::Space { .. });
        let salmos = Version::own().to_string();
        Welcome { host, title: access.title.clone(), role: access.role, is_space, salmos }
    }

    pub fn people(&self) -> MutexGuard<'_, People> {
        lock(&self.people)
    }

    pub fn devices(&self) -> MutexGuard<'_, Vec<String>> {
        lock(&self.devices)
    }

    pub fn is_offering(&self) -> bool {
        lock(&self.offer).as_ref().is_some_and(Offer::is_open)
    }

    /// The words for somebody who wants to try them.
    pub fn take_try(&self) -> Option<String> {
        lock(&self.offer).as_mut().and_then(Offer::take_try)
    }

    /// The words count only once.
    pub fn end_offer(&self) {
        *lock(&self.offer) = None;
    }

    pub fn broadcast(&self, update: Update) {
        // It fails when nobody is connected, and then there is nothing to do.
        let _ = self.updates.send(update);
    }

    /// Whom a token belongs to. Always compares all of them.
    pub fn access(&self, token: &str) -> Option<Access> {
        let mut found = None;
        for access in lock(&self.accesses).iter() {
            if same_secret(token, &access.token) {
                found = Some(access.clone());
            }
        }
        found
    }
}

/// Compares every byte, so that the time it takes doesn't tell how many were right.
pub(super) fn same_secret(given: &str, expected: &str) -> bool {
    let different_bits = given
        .bytes()
        .zip(expected.bytes())
        .fold(0, |bits, (a, b)| std::hint::black_box(bits | (a ^ b)));
    given.len() == expected.len() && different_bits == 0
}

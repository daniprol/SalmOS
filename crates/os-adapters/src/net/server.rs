//! The host's side of sharing: one network thread that serves all clients.
//!
//! The rest of the program is synchronous. It calls [`DesktopServer::publish`] when the desktop
//! may have changed and [`DesktopServer::poll`] to get what remote people did. Neither ever
//! waits for the network.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use os_core::{
    Baggage, Desktop, Message, NetPacket, OsError, Package, Role, Scope, UiNode, Welcome,
};
use serde_json::Value;
use tokio::sync::{Semaphore, broadcast, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Utf8Bytes;

use super::connection;
use super::device_keys::Identity;
use super::diff::diff;
use super::light::light;
use super::link::{Link, Protocol};
use super::nearby;
use super::pairing::{Asking, Offer};
use super::wire::Listener;
use super::{People, Wake, WakeUp};

/// How many clients can be connected at the same time.
const MAX_CLIENTS: usize = 16;
/// How many updates a client can be behind before it gets a new snapshot instead.
const UPDATE_QUEUE: usize = 64;
/// How many messages can wait for `poll`. After that, clients have to wait.
const MESSAGE_QUEUE: usize = 256;
/// The same for devices that want something from the person.
const ASKING_QUEUE: usize = 4;

/// Shares this desktop until it is dropped.
pub struct DesktopServer {
    protocol: Protocol,
    address: SocketAddr,
    nearby: Option<SocketAddr>,
    certificate: String,
    /// What was published last as JSON, to compare the next one with.
    states: BTreeMap<Part, Value>,
    hub: Arc<Hub>,
    messages: mpsc::Receiver<Message>,
    askings: mpsc::Receiver<Asking>,
    fetches: mpsc::Receiver<Fetch>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

/// What the main thread and all connections share.
pub(super) struct Hub {
    /// Whose computer this is.
    host: Mutex<String>,
    accesses: Mutex<Vec<Access>>,
    published: Mutex<BTreeMap<Part, Published>>,
    people: Mutex<People>,
    /// The names of the person's own computers that are connected, once for each connection.
    devices: Mutex<Vec<String>>,
    offer: Mutex<Option<Offer>>,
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

impl DesktopServer {
    /// Starts listening on `addr`, such as `0.0.0.0:7070` for WebSocket or
    /// `quic://0.0.0.0:7070` for QUIC. Port 0 picks a free one.
    /// Nobody can come in before [`DesktopServer::let_in`].
    pub fn start(addr: &str) -> Result<Self, OsError> {
        let identity = Identity::new().map_err(|error| OsError::Network(error.to_string()))?;
        Self::start_as(addr, &identity, None)
    }

    /// The same with a certificate that other computers may know already. With `nearby`, devices of the person
    /// find this computer in their network: it is the UDP address for their questions, see [`nearby`].
    pub fn start_as(
        addr: &str,
        identity: &Identity,
        nearby: Option<SocketAddr>,
    ) -> Result<Self, OsError> {
        let network_error = |error| OsError::Network(format!("can't share on {addr}: {error}"));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(network_error)?;
        let (protocol, place) = Protocol::split(addr).unwrap_or((Protocol::WebSocket, addr));
        let listener = {
            let _inside = runtime.enter();
            Listener::bind(protocol, place, identity).map_err(network_error)?
        };
        let address = listener.address().map_err(network_error)?;
        let certificate = listener.certificate().to_string();
        // Another SalmOS on this computer may have the port. Then only the usual address works.
        let questions = nearby.filter(|_| protocol == Protocol::Quic).and_then(|nearby| {
            let _inside = runtime.enter();
            let socket = std::net::UdpSocket::bind(nearby).ok()?;
            socket.set_nonblocking(true).ok()?;
            tokio::net::UdpSocket::from_std(socket).ok()
        });
        let nearby = questions.as_ref().and_then(|socket| socket.local_addr().ok());

        let (message_sender, messages) = mpsc::channel(MESSAGE_QUEUE);
        let (asking_sender, askings) = mpsc::channel(ASKING_QUEUE);
        let (fetch_sender, fetches) = mpsc::channel(ASKING_QUEUE);
        let hub = Arc::new(Hub {
            host: Mutex::default(),
            accesses: Mutex::default(),
            published: Mutex::default(),
            people: Mutex::default(),
            devices: Mutex::default(),
            offer: Mutex::default(),
            id: certificate.clone(),
            askings: asking_sender,
            fetches: fetch_sender,
            updates: broadcast::Sender::new(UPDATE_QUEUE),
            messages: message_sender,
            wake: WakeUp::default(),
        });

        let (stop, stopped) = oneshot::channel();
        let shared = hub.clone();
        let serve = async move {
            let hub = shared.clone();
            let answer_questions = async move {
                match questions {
                    Some(socket) => {
                        let is_waiting = || hub.is_offering();
                        nearby::answer(socket, &hub.id, address.port(), is_waiting).await;
                    }
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = accept_clients(&listener, shared) => {}
                () = answer_questions => {}
                _ = stopped => {}
            }
            listener.stop().await;
        };
        let thread = std::thread::Builder::new()
            .name("salmos-share".into())
            .spawn(move || runtime.block_on(serve))
            .map_err(network_error)?;

        Ok(DesktopServer {
            protocol,
            address,
            certificate,
            states: BTreeMap::new(),
            hub,
            messages,
            askings,
            fetches,
            nearby,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Where devices ask for this computer. `None` when it doesn't listen for that.
    pub fn nearby(&self) -> Option<SocketAddr> {
        self.nearby
    }

    /// Whether the certificate and the encryption are there that devices need.
    pub fn is_encrypted(&self) -> bool {
        self.protocol == Protocol::Quic
    }

    /// Lets a new device of the person in who knows these words, and nobody any more without words.
    pub fn offer(&self, words: Option<&str>) {
        *lock(&self.hub.offer) = words.map(Offer::new);
    }

    /// Whether the words still count: they are over after some time, and after some wrong tries.
    pub fn is_offering(&self) -> bool {
        self.hub.is_offering()
    }

    /// Somebody knew the words.
    pub fn asking(&mut self) -> Option<Asking> {
        self.askings.try_recv().ok()
    }

    /// A device wants to take something along.
    pub fn fetch(&mut self) -> Option<Fetch> {
        self.fetches.try_recv().ok()
    }

    /// The names of the person's own computers that are connected now.
    pub fn devices(&self) -> BTreeSet<String> {
        lock(&self.hub.devices).iter().cloned().collect()
    }

    /// Says whose computer this is, for the people who come from now on.
    pub fn set_host(&self, name: &str) {
        *lock(&self.hub.host) = name.into();
    }

    /// Decides who may come in. The token that a client sends says which of these it is. Whoever is here
    /// without being one of them has to go.
    pub fn let_in(&mut self, accesses: Vec<Access>) -> Result<(), OsError> {
        let is_known = |(index, it): (usize, &Access)| {
            it.token.is_empty() || accesses[..index].iter().any(|other| other.token == it.token)
        };
        if accesses.iter().enumerate().any(is_known) {
            return Err(OsError::Invalid("everybody needs a token of their own".into()));
        }
        *lock(&self.hub.accesses) = accesses;
        self.hub.broadcast(Update::Access);
        Ok(())
    }

    /// The secret link with this token.
    pub fn link(&self, token: &str) -> Link {
        Link {
            protocol: self.protocol,
            address: self.address.to_string(),
            token: token.into(),
            certificate: self.certificate.clone(),
        }
    }

    /// Sets the function that is called when there is something to `poll`, or when `people`
    /// changed. Only the first one counts.
    pub fn on_wake(&self, wake: Wake) {
        self.hub.wake.set(wake);
    }

    /// Sends everybody what changed in their part. `desktop_of` makes the desktop of a part. Does nothing
    /// when nothing changed.
    pub fn publish(&mut self, mut desktop_of: impl FnMut(&Part) -> Desktop) -> Result<(), OsError> {
        let mut parts: Vec<Part> = lock(&self.hub.accesses).iter().map(Access::part).collect();
        parts.sort();
        parts.dedup();
        for part in &parts {
            let desktop = light(desktop_of(part));
            self.publish_part(part, if part.is_owner { desktop } else { for_guests(desktop) })?;
        }
        // Nobody gets to see what a part was the last time that somebody had it.
        let ended: Vec<Part> =
            self.states.keys().filter(|part| !parts.contains(part)).cloned().collect();
        ended.iter().try_for_each(|part| self.publish_part(part, Desktop::default()))
    }

    fn publish_part(&mut self, part: &Part, desktop: Desktop) -> Result<(), OsError> {
        let before = self.hub.published(part);
        if *before.desktop == desktop {
            return Ok(());
        }
        let state = serde_json::to_value(&desktop)?;
        let old = match self.states.remove(part) {
            Some(old) => old,
            None => serde_json::to_value(Desktop::default())?,
        };
        let ops = diff(&old, &state);
        self.states.insert(part.clone(), state);
        if ops.is_empty() {
            return Ok(());
        }
        let version = before.version + 1;
        let text = serde_json::to_string(&NetPacket::Patch { version, ops })?.into();
        let published = Published { version, desktop: Arc::new(desktop) };
        // First the desktop, then the patch. A client that subscribes in between skips the patch
        // because of its version. The other way round it would miss it.
        lock(&self.hub.published).insert(part.clone(), published);
        self.hub.broadcast(Update::Patch { part: part.clone(), version, text });
        Ok(())
    }

    /// The messages that remote people sent since the last time. They are allowed to send them,
    /// and the actor of each says who they are, see [`Role::actor`].
    pub fn poll(&mut self) -> Vec<Message> {
        let waiting = self.messages.len();
        (0..waiting).filter_map(|_| self.messages.try_recv().ok()).collect()
    }

    /// Everybody else who is connected now.
    pub fn people(&self) -> People {
        self.hub.people().clone()
    }
}

impl Drop for DesktopServer {
    /// Waits for the thread, so that the port is free again.
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            // It only fails when the thread panicked, and then it has ended too.
            let _ = thread.join();
        }
    }
}

/// Guests see the permission questions, but only the person at this computer can answer. Without
/// its id, a question has no buttons. The requests that the person saved are their own business.
fn for_guests(mut desktop: Desktop) -> Desktop {
    for question in &mut desktop.questions {
        if let UiNode::Permission { id, .. } = question {
            id.clear();
        }
    }
    desktop.shortcuts = std::mem::take(&mut desktop.shortcuts).without_requests();
    desktop
}

async fn accept_clients(listener: &Listener, hub: Arc<Hub>) {
    let places = Arc::new(Semaphore::new(MAX_CLIENTS));
    loop {
        match listener.accept().await {
            Ok(caller) => {
                // With no place left, the caller is dropped, which closes the connection.
                if let Ok(place) = places.clone().try_acquire_owned() {
                    let hub = hub.clone();
                    tokio::spawn(async move {
                        connection::serve(caller, &hub).await;
                        drop(place);
                    });
                }
            }
            // For example too many open files. Trying again at once would keep a core busy.
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
}

impl Hub {
    /// Empty for a part that nobody published yet.
    pub fn published(&self, part: &Part) -> Published {
        lock(&self.published).get(part).cloned().unwrap_or_default()
    }

    pub fn welcome(&self, access: &Access) -> Welcome {
        let host = lock(&self.host).clone();
        let is_space = matches!(access.scope, Scope::Space { .. });
        Welcome { host, title: access.title.clone(), role: access.role, is_space }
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

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Compares every byte, so that the time it takes doesn't tell how many were right.
pub(super) fn same_secret(given: &str, expected: &str) -> bool {
    let different_bits = given
        .bytes()
        .zip(expected.bytes())
        .fold(0, |bits, (a, b)| std::hint::black_box(bits | (a ^ b)));
    given.len() == expected.len() && different_bits == 0
}

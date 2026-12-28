//! The host's side of sharing: one network thread that serves all clients.
//!
//! The rest of the program is synchronous. It calls [`DesktopServer::publish`] when the desktop
//! may have changed and [`DesktopServer::poll`] to get what remote people did. Neither ever
//! waits for the network.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use os_core::{Desktop, Message, NetPacket, OsError, UiNode};
use serde_json::Value;
use tokio::runtime::Runtime;
use tokio::sync::{Semaphore, mpsc, oneshot};

use super::connection;
use super::device_keys::Identity;
use super::diff::diff;
use super::hub::{Access, Fetch, Hub, Part, Published, Update};
use super::light::light;
use super::link::{Link, Protocol};
use super::nearby;
use super::pairing::{Asking, Offer};
use super::wire::Listener;
use super::{People, Wake};
use crate::lock::lock;

/// How many clients can be connected at the same time.
const MAX_CLIENTS: usize = 16;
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
        // Devices look only for a computer with a certificate, which needs QUIC.
        let questions = match nearby {
            Some(nearby) if protocol == Protocol::Quic => bind_nearby(&runtime, nearby),
            _ => None,
        };
        let nearby = questions.as_ref().and_then(|socket| socket.local_addr().ok());

        let (message_sender, messages) = mpsc::channel(MESSAGE_QUEUE);
        let (asking_sender, askings) = mpsc::channel(ASKING_QUEUE);
        let (fetch_sender, fetches) = mpsc::channel(ASKING_QUEUE);
        let hub = Hub::new(certificate.clone(), asking_sender, fetch_sender, message_sender);
        let hub = Arc::new(hub);
        let (stop, stopped) = oneshot::channel();
        let thread = spawn_network_thread(
            runtime,
            listener,
            questions,
            address.port(),
            hub.clone(),
            stopped,
        )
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
        self.hub.devices().iter().cloned().collect()
    }

    /// Says whose computer this is, for the people who come from now on.
    pub fn set_host(&self, name: &str) {
        *lock(&self.hub.host) = name.into();
    }

    /// Decides who may come in. The token that a client sends says which of these it is. Whoever is here
    /// without being one of them has to go.
    pub fn let_in(&mut self, accesses: Vec<Access>) -> Result<(), OsError> {
        let is_bad_token = |(index, it): (usize, &Access)| {
            it.token.is_empty() || accesses[..index].iter().any(|other| other.token == it.token)
        };
        if accesses.iter().enumerate().any(is_bad_token) {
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
/// its id, a question has no buttons. The requests that the person saved and their ideas are
/// their own business.
fn for_guests(mut desktop: Desktop) -> Desktop {
    for question in &mut desktop.questions {
        if let UiNode::Permission { id, .. } = question {
            id.clear();
        }
    }
    desktop.shortcuts = std::mem::take(&mut desktop.shortcuts).without_requests();
    desktop.agent.ideas = None;
    desktop
}

/// The UDP socket where devices of the person ask for this computer. `None` when another SalmOS on this computer
/// has the port: then they find it only at the usual address.
fn bind_nearby(runtime: &Runtime, address: SocketAddr) -> Option<tokio::net::UdpSocket> {
    let _inside = runtime.enter();
    let socket = std::net::UdpSocket::bind(address).ok()?;
    socket.set_nonblocking(true).ok()?;
    tokio::net::UdpSocket::from_std(socket).ok()
}

/// The one thread that serves all clients, and answers the devices that look for this computer (`questions`),
/// until `stopped`.
fn spawn_network_thread(
    runtime: Runtime,
    listener: Listener,
    questions: Option<tokio::net::UdpSocket>,
    port: u16,
    hub: Arc<Hub>,
    stopped: oneshot::Receiver<()>,
) -> std::io::Result<JoinHandle<()>> {
    let serve = async move {
        let answer_questions = async {
            match questions {
                Some(socket) => {
                    let is_waiting = || hub.is_offering();
                    nearby::answer(socket, &hub.id, port, is_waiting).await;
                }
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = accept_clients(&listener, hub.clone()) => {}
            () = answer_questions => {}
            _ = stopped => {}
        }
        listener.stop().await;
    };
    std::thread::Builder::new().name("salmos-share".into()).spawn(move || runtime.block_on(serve))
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

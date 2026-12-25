//! The host's side of sharing: one network thread that serves all clients.
//!
//! The rest of the program is synchronous. It calls [`DesktopServer::publish`] when the desktop
//! may have changed and [`DesktopServer::poll`] to get what remote people did. Neither ever
//! waits for the network.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use os_core::{Desktop, Message, NetPacket, OsError, Role, UiNode};
use serde_json::Value;
use tokio::sync::{Semaphore, broadcast, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Utf8Bytes;

use super::connection;
use super::diff::diff;
use super::link::{Link, Protocol};
use super::wire::Listener;
use super::{People, Wake, WakeUp};

/// How many clients can be connected at the same time.
const MAX_CLIENTS: usize = 16;
/// How many updates a client can be behind before it gets a new snapshot instead.
const UPDATE_QUEUE: usize = 64;
/// How many messages can wait for `poll`. After that, clients have to wait.
const MESSAGE_QUEUE: usize = 256;

/// Shares this desktop until it is dropped.
pub struct DesktopServer {
    protocol: Protocol,
    address: SocketAddr,
    certificate: String,
    /// The published desktop as JSON, to compare the next one with.
    state: Value,
    hub: Arc<Hub>,
    messages: mpsc::Receiver<Message>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

/// What the main thread and all connections share.
pub(super) struct Hub {
    viewer_token: String,
    editor_token: String,
    published: Mutex<Published>,
    people: Mutex<People>,
    pub updates: broadcast::Sender<Update>,
    pub messages: mpsc::Sender<Message>,
    pub wake: WakeUp,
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
    Patch { version: u64, text: Utf8Bytes },
    Presence { name: String, text: Utf8Bytes },
}

impl DesktopServer {
    /// Starts listening on `addr`, such as `0.0.0.0:7070` for WebSocket or
    /// `quic://0.0.0.0:7070` for QUIC. Port 0 picks a free one.
    /// The token that a client sends decides whether it is a viewer or an editor.
    pub fn start(addr: &str, viewer_token: &str, editor_token: &str) -> Result<Self, OsError> {
        if viewer_token.is_empty() || editor_token.is_empty() || viewer_token == editor_token {
            return Err(OsError::Invalid("sharing needs two different tokens".into()));
        }
        let network_error = |error| OsError::Network(format!("can't share on {addr}: {error}"));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(network_error)?;
        let (protocol, place) = Protocol::split(addr).unwrap_or((Protocol::WebSocket, addr));
        let listener = {
            let _inside = runtime.enter();
            Listener::bind(protocol, place).map_err(network_error)?
        };
        let address = listener.address().map_err(network_error)?;
        let certificate = listener.certificate().to_string();

        let (message_sender, messages) = mpsc::channel(MESSAGE_QUEUE);
        let hub = Arc::new(Hub {
            viewer_token: viewer_token.into(),
            editor_token: editor_token.into(),
            published: Mutex::default(),
            people: Mutex::default(),
            updates: broadcast::Sender::new(UPDATE_QUEUE),
            messages: message_sender,
            wake: WakeUp::default(),
        });

        let (stop, stopped) = oneshot::channel();
        let shared = hub.clone();
        let serve = async move {
            tokio::select! {
                () = accept_clients(&listener, shared) => {}
                _ = stopped => {}
            }
            listener.stop().await;
        };
        let thread = std::thread::Builder::new()
            .name("salmos-share".into())
            .spawn(move || runtime.block_on(serve))
            .map_err(network_error)?;

        let state = serde_json::to_value(Desktop::default())?;
        Ok(DesktopServer {
            protocol,
            address,
            certificate,
            state,
            hub,
            messages,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The secret link that gives a role.
    pub fn link(&self, role: Role) -> Link {
        let token = match role {
            Role::Viewer => &self.hub.viewer_token,
            Role::Editor => &self.hub.editor_token,
        };
        Link {
            protocol: self.protocol,
            address: self.address.to_string(),
            token: token.clone(),
            certificate: self.certificate.clone(),
        }
    }

    /// Sets the function that is called when there is something to `poll`, or when `people`
    /// changed. Only the first one counts.
    pub fn on_wake(&self, wake: Wake) {
        self.hub.wake.set(wake);
    }

    /// Sends what changed to everybody. Does nothing when nothing changed.
    pub fn publish(&mut self, desktop: &Desktop) -> Result<(), OsError> {
        let desktop = &for_guests(desktop);
        if *self.hub.published().desktop == *desktop {
            return Ok(());
        }
        let state = serde_json::to_value(desktop)?;
        let ops = diff(&self.state, &state);
        if ops.is_empty() {
            return Ok(());
        }
        let version = self.hub.published().version + 1;
        let text = serde_json::to_string(&NetPacket::Patch { version, ops })?.into();
        self.state = state;
        // First the desktop, then the patch. A client that subscribes in between skips the patch
        // because of its version. The other way round it would miss it.
        *self.hub.published_mut() = Published { version, desktop: Arc::new(desktop.clone()) };
        self.hub.broadcast(Update::Patch { version, text });
        Ok(())
    }

    /// The messages that remote people sent since the last time. They are allowed to send them,
    /// and the actor of each is `Actor::Remote` with their name.
    pub fn poll(&mut self) -> Vec<Message> {
        let waiting = self.messages.len();
        (0..waiting).filter_map(|_| self.messages.try_recv().ok()).collect()
    }

    /// Everybody who is connected now.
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
fn for_guests(desktop: &Desktop) -> Desktop {
    let mut desktop = desktop.clone();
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
    pub fn published(&self) -> Published {
        self.published_mut().clone()
    }

    fn published_mut(&self) -> MutexGuard<'_, Published> {
        self.published.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn people(&self) -> MutexGuard<'_, People> {
        self.people.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn broadcast(&self, update: Update) {
        // It fails when nobody is connected, and then there is nothing to do.
        let _ = self.updates.send(update);
    }

    /// The role that a token gives. Always compares both.
    pub fn role(&self, token: &str) -> Option<Role> {
        let editor = same_secret(token, &self.editor_token);
        let viewer = same_secret(token, &self.viewer_token);
        if editor { Some(Role::Editor) } else { viewer.then_some(Role::Viewer) }
    }
}

/// Compares every byte, so that the time it takes doesn't tell how many were right.
fn same_secret(given: &str, expected: &str) -> bool {
    let different_bits = given
        .bytes()
        .zip(expected.bytes())
        .fold(0, |bits, (a, b)| std::hint::black_box(bits | (a ^ b)));
    given.len() == expected.len() && different_bits == 0
}

//! The viewer's side of sharing: a connection to a host, and a live copy of its desktop.

use std::sync::mpsc as std_mpsc;
use std::time::Duration;

use os_core::{Desktop, Message, NetPacket, OsError, Transport};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::mpsc::{self, error::TryRecvError, error::TrySendError};
use tokio::time::timeout;

use super::diff::apply;
use super::link::Link;
use super::wire::{self, Ended, Receiver, Sender};
use super::{People, Wake, WakeUp};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the host gets to notice that we leave.
const LEAVE_TIMEOUT: Duration = Duration::from_secs(1);
/// How many packets can wait in each direction.
const PACKET_QUEUE: usize = 256;
/// A desktop with large pictures can be big.
const MAX_PACKET_BYTES: usize = 64 * 1024 * 1024;

/// A connection to a [`super::DesktopServer`], over WebSocket or QUIC. It runs on its own thread
/// until it is dropped.
pub struct NetworkTransport {
    /// `None` only while it is being dropped.
    outgoing: Option<mpsc::Sender<NetPacket>>,
    /// Packets, and at the end the reason why the connection closed.
    incoming: mpsc::Receiver<Result<NetPacket, OsError>>,
    wake: WakeUp,
    /// Never gets anything. It closes when the thread ends.
    ended: std_mpsc::Receiver<()>,
}

impl NetworkTransport {
    /// Connects to the host of a link and says HELLO. Waits up to ten seconds for the
    /// connection. A wrong token is reported later, by `try_recv`.
    pub fn connect(link: &Link, name: &str) -> Result<Self, OsError> {
        let network_error = |error: String| OsError::Network(format!("{}: {error}", link.address));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| network_error(error.to_string()))?;
        let connecting =
            async { timeout(CONNECT_TIMEOUT, wire::connect(link, MAX_PACKET_BYTES)).await };
        let (sender, receiver) = runtime
            .block_on(connecting)
            .map_err(|_| network_error("no answer".into()))?
            .map_err(network_error)?;

        let (outgoing, to_send) = mpsc::channel(PACKET_QUEUE);
        let (received, incoming) = mpsc::channel(PACKET_QUEUE);
        let (running, ended) = std_mpsc::channel();
        let wake = WakeUp::default();
        let waker = wake.clone();
        let exchange = async move {
            tokio::select! {
                () = send_packets(sender, to_send) => {}
                () = receive_packets(receiver, received, waker) => {}
            }
        };
        std::thread::Builder::new()
            .name("salmos-view".into())
            .spawn(move || {
                runtime.block_on(exchange);
                drop(running);
            })
            .map_err(|error| network_error(error.to_string()))?;

        let mut transport = NetworkTransport { outgoing: Some(outgoing), incoming, wake, ended };
        transport.send(&NetPacket::Hello { name: name.into(), token: link.token.clone() })?;
        Ok(transport)
    }

    /// Sets the function that is called when a packet arrived or the connection closed. Only
    /// the first one counts.
    pub fn on_wake(&self, wake: Wake) {
        self.wake.set(wake);
    }
}

impl Transport for NetworkTransport {
    fn send(&mut self, packet: &NetPacket) -> Result<(), OsError> {
        let closed = || OsError::Network("the connection is closed".into());
        let outgoing = self.outgoing.as_ref().ok_or_else(closed)?;
        outgoing.try_send(packet.clone()).map_err(|error| match error {
            TrySendError::Full(_) => OsError::Network("the connection is too slow".into()),
            TrySendError::Closed(_) => closed(),
        })
    }

    fn try_recv(&mut self) -> Result<Option<NetPacket>, OsError> {
        match self.incoming.try_recv() {
            Ok(packet) => packet.map(Some),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                Err(OsError::Network("the connection is closed".into()))
            }
        }
    }
}

impl Drop for NetworkTransport {
    /// Waits a moment for the goodbye. If the program ended before, a host with QUIC would
    /// think for a while that we are still there.
    fn drop(&mut self) {
        drop(self.outgoing.take());
        // It always fails: because the thread ended, or because that took too long.
        let _ = self.ended.recv_timeout(LEAVE_TIMEOUT);
    }
}

/// Runs until the [`NetworkTransport`] is dropped.
async fn send_packets(mut sender: Sender, mut to_send: mpsc::Receiver<NetPacket>) {
    while let Some(packet) = to_send.recv().await {
        let Ok(text) = serde_json::to_string(&packet) else { continue };
        if sender.send(text.into()).await.is_err() {
            // The connection broke. `receive_packets` is about to find out why and end.
            return std::future::pending().await;
        }
    }
    // If the host doesn't answer, it has to find out by itself.
    let _ = timeout(LEAVE_TIMEOUT, sender.leave()).await;
}

/// Runs until the connection closes.
async fn receive_packets(
    mut receiver: Receiver,
    received: mpsc::Sender<Result<NetPacket, OsError>>,
    wake: WakeUp,
) {
    loop {
        let packet = match receiver.next().await {
            Ok(text) => serde_json::from_str(&text).map_err(OsError::from),
            Err(Ended::Closed(reason)) if reason.is_empty() => {
                Err(OsError::Network("the host closed the connection".into()))
            }
            Err(Ended::Closed(reason)) => {
                Err(OsError::Network(format!("the host closed the connection: {reason}")))
            }
            Err(Ended::Failed(error)) => Err(OsError::Network(error)),
        };
        let ended = packet.is_err();
        if received.send(packet).await.is_err() {
            return;
        }
        wake.call();
        if ended {
            return;
        }
    }
}

/// A copy of somebody else's desktop that stays up to date.
pub struct RemoteDesktop {
    transport: Box<dyn Transport>,
    /// The version of `state`. `None` while waiting for a snapshot.
    version: Option<u64>,
    state: Value,
    desktop: Desktop,
    people: People,
}

impl RemoteDesktop {
    /// Asks the host for its desktop. The first `poll` that returns `true` has it.
    pub fn new(mut transport: Box<dyn Transport>) -> Result<Self, OsError> {
        transport.send(&NetPacket::Subscribe)?;
        Ok(RemoteDesktop {
            transport,
            version: None,
            state: Value::Null,
            desktop: Desktop::default(),
            people: People::new(),
        })
    }

    pub fn desktop(&self) -> &Desktop {
        &self.desktop
    }

    /// The other remote people who are looking at a window.
    pub fn people(&self) -> &People {
        &self.people
    }

    /// Handles what arrived. Returns true when the desktop or the people changed, and an error
    /// when the connection closed.
    pub fn poll(&mut self) -> Result<bool, OsError> {
        let mut desktop_changed = false;
        let mut people_changed = false;
        let connection = loop {
            match self.transport.try_recv() {
                Ok(Some(NetPacket::Snapshot { version, desktop })) => {
                    self.state = serde_json::to_value(desktop)?;
                    self.version = Some(version);
                    // The host sends everybody's place again after a snapshot.
                    self.people.clear();
                    desktop_changed = true;
                }
                Ok(Some(NetPacket::Patch { version, ops })) => {
                    // While waiting for a snapshot, patches are of no use.
                    let Some(current) = self.version else { continue };
                    if version <= current {
                        continue;
                    }
                    if version == current + 1 && apply(&mut self.state, &ops).is_ok() {
                        self.version = Some(version);
                        desktop_changed = true;
                    } else {
                        self.version = None;
                        self.transport.send(&NetPacket::Subscribe)?;
                    }
                }
                Ok(Some(NetPacket::Presence { name, window_id })) => {
                    match window_id {
                        Some(_) => self.people.insert(name, window_id),
                        None => self.people.remove(&name),
                    };
                    people_changed = true;
                }
                Ok(Some(_)) => {}
                Ok(None) => break Ok(()),
                Err(error) => break Err(error),
            }
        };
        // `state` may be half patched while waiting for a snapshot. Then the old desktop stays.
        if desktop_changed && self.version.is_some() {
            self.desktop = Desktop::deserialize(&self.state)?;
        }
        connection.map(|()| desktop_changed || people_changed)
    }

    /// Asks the host to do something. The host puts our name on it, and ignores it when we are
    /// not allowed to do that.
    pub fn send(&mut self, message: Message) -> Result<(), OsError> {
        self.transport.send(&NetPacket::Dispatch { message })
    }

    /// Tells the others which window we are looking at. The host fills in our name.
    pub fn look_at(&mut self, window_id: Option<String>) -> Result<(), OsError> {
        self.transport.send(&NetPacket::Presence { name: String::new(), window_id })
    }
}
